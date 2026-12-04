//! `log_tailer`: rotating application / ERP server logs. The cursor is a byte offset; a file
//! shorter than the cursor was rotated and is read again from the start. Only complete lines are
//! consumed. Every line is PII-scrubbed, then mined into a Drain template before it is staged.

use std::io::{Read, Seek, SeekFrom};
use std::sync::Mutex;

use async_trait::async_trait;
use serde_json::{json, Value};

use super::drain::Drain;
use super::scrub::scrub;
use super::{
    hint, Connector, Cursor, HealthStatus, ProbeReport, RawRecordEnvelope, SchemaHint, TargetSpec,
};
use crate::error::{CollectError, Result};

/// Largest chunk read per poll.
const MAX_CHUNK: u64 = 4 * 1024 * 1024;

/// Log connector; its Drain state persists across polls.
#[derive(Debug, Default)]
pub struct LogTailer {
    drain: Mutex<Drain>,
    /// Lines returned by `describe_schema`.
    pub sample_lines: usize,
}

/// Split a structured line into `(ts, level, logger, message)` when it starts with a timestamp.
pub fn split_line(line: &str) -> Value {
    if let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(line) {
        return v;
    }
    let mut parts = line.splitn(5, ' ');
    let (d, t) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let is_ts = d.len() == 10
        && d.as_bytes().get(4) == Some(&b'-')
        && t.len() >= 8
        && t.as_bytes().get(2) == Some(&b':');
    if !is_ts {
        return json!({"message": line});
    }
    let rest: Vec<&str> = parts.collect();
    // Odoo: "<date> <time,ms> <pid> <LEVEL> <db> <logger>: <message>"
    let (level, tail) = match rest.as_slice() {
        [pid, level, tail @ ..] if pid.chars().all(|c| c.is_ascii_digit()) => {
            (*level, tail.join(" "))
        }
        [level, tail @ ..] => (*level, tail.join(" ")),
        [] => ("", String::new()),
    };
    let (logger, message) = match tail.split_once(": ") {
        Some((l, m)) => (l.rsplit(' ').next().unwrap_or(l).to_string(), m.to_string()),
        None => (String::new(), tail),
    };
    json!({"ts": format!("{d}T{}", &t[..8]), "level": level, "logger": logger, "message": message})
}

fn read_from(path: &str, offset: u64) -> Result<(String, u64, bool)> {
    let io = |source| CollectError::Io {
        path: path.into(),
        source,
    };
    let mut f = std::fs::File::open(path).map_err(io)?;
    let len = f.metadata().map_err(io)?.len();
    let (offset, rotated) = if len < offset {
        (0, true)
    } else {
        (offset, false)
    };
    f.seek(SeekFrom::Start(offset)).map_err(io)?;
    let mut buf = Vec::new();
    f.take(MAX_CHUNK).read_to_end(&mut buf).map_err(io)?;
    let complete = buf.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    buf.truncate(complete);
    Ok((String::from_utf8_lossy(&buf).into_owned(), offset, rotated))
}

#[async_trait]
impl Connector for LogTailer {
    fn kind(&self) -> &'static str {
        "log_tailer"
    }

    async fn probe(&self, target: &TargetSpec) -> Result<ProbeReport> {
        Ok(match std::fs::metadata(&target.location) {
            Ok(m) => ProbeReport {
                ok: m.is_file(),
                detail: format!("{} bytes", m.len()),
                size: m.len(),
            },
            Err(e) => ProbeReport {
                ok: false,
                detail: e.to_string(),
                size: 0,
            },
        })
    }

    async fn describe_schema(&self, target: &TargetSpec) -> Result<SchemaHint> {
        let (text, _, _) = read_from(&target.location, 0)?;
        let rows: Vec<Value> = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .take(self.sample_lines.max(1))
            .map(|l| split_line(&scrub(l).0))
            .collect();
        let mut columns: Vec<String> = Vec::new();
        for r in &rows {
            if let Value::Object(m) = r {
                for k in m.keys() {
                    if !columns.contains(k) {
                        columns.push(k.clone());
                    }
                }
            }
        }
        let table: Vec<Vec<String>> = rows
            .iter()
            .map(|r| {
                columns
                    .iter()
                    .map(|c| match r.get(c) {
                        Some(Value::String(s)) => s.clone(),
                        Some(v) => v.to_string(),
                        None => String::new(),
                    })
                    .collect()
            })
            .collect();
        Ok(hint(self.kind(), columns, &table))
    }

    async fn poll_batch(
        &self,
        target: &TargetSpec,
        cursor: Option<Cursor>,
        limit: usize,
    ) -> Result<(Vec<RawRecordEnvelope>, Option<Cursor>)> {
        let start: u64 = cursor
            .as_deref()
            .and_then(|c| c.strip_prefix("offset:"))
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        let (text, mut offset, rotated) = read_from(&target.location, start)?;
        let mut out = Vec::new();
        let mut drain = self.drain.lock().unwrap_or_else(|p| p.into_inner());
        for raw in text.split_inclusive('\n') {
            if out.len() >= limit {
                break;
            }
            let line_offset = offset;
            offset += raw.len() as u64;
            let line = raw.trim_end_matches(['\r', '\n']);
            if line.trim().is_empty() {
                continue;
            }
            let (clean, masked) = scrub(line);
            let group = drain.add(&clean);
            let mut payload = split_line(&clean);
            if let Value::Object(m) = &mut payload {
                m.insert("template_id".into(), json!(group.id));
                m.insert("template".into(), json!(group.text()));
                m.insert("pii_masked".into(), json!(masked));
                if rotated && out.is_empty() {
                    m.insert("rotated".into(), json!(true));
                }
            }
            out.push(RawRecordEnvelope::new(
                target,
                self.kind(),
                format!("log:{line_offset}"),
                payload,
            ));
        }
        Ok((out, Some(format!("offset:{offset}"))))
    }

    async fn health(&self) -> HealthStatus {
        HealthStatus::Healthy
    }
}

impl LogTailer {
    /// Current templates (for System 1 template classification).
    pub fn templates(&self) -> Vec<super::drain::LogGroup> {
        self.drain
            .lock()
            .map(|d| d.groups().to_vec())
            .unwrap_or_default()
    }
}
