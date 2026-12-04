//! Header-only fingerprinting: at most `header_bytes` bytes and `header_rows` rows are read
//! from a file (Excel: the first rows of the first sheet; SQLite: table_info + first rows).

use std::io::Read;
use std::path::Path;

use matchpay_collect::classify::extension;
use matchpay_collect::connector::log_tailer::split_line;
use matchpay_collect::connector::scrub::scrub;
use matchpay_collect::connector::sqlite_journal::ReadOnlyDb;
use matchpay_collect::connector::tabular::sniff_delimiter;
use matchpay_collect::connector::{hint, SchemaHint};
use matchpay_collect::decode::decode;
use matchpay_collect::excel::{xlsx_rows, Source};
use matchpay_collect::CollectError;
use serde::Serialize;
use serde_json::Value;

use crate::error::{GateError, Result};

/// What kind of artifact a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    /// CSV / TXT / XLSX.
    Tabular,
    /// Application or ERP log.
    Log,
    /// SQLite journal table.
    Sqlite,
    /// PDF or image (listed, not ingestible: OCR is not built).
    Document,
}

impl ArtifactKind {
    /// Connector that reads this kind.
    pub fn connector(self) -> &'static str {
        match self {
            Self::Tabular => "tabular_fs",
            Self::Log => "log_tailer",
            Self::Sqlite => "sqlite_journal",
            Self::Document => "document",
        }
    }
}

/// Fingerprint of one artifact.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fingerprint {
    /// Artifact kind.
    pub kind: ArtifactKind,
    /// Header and sample.
    pub schema: SchemaHint,
    /// Bytes actually read.
    pub bytes_read: usize,
    /// Number of PII masks the scrubber applied to the sample.
    pub pii_hits: usize,
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> GateError + '_ {
    move |source| GateError::Io {
        path: path.display().to_string(),
        source,
    }
}

fn head(path: &Path, max: usize) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    std::fs::File::open(path)
        .map_err(io(path))?
        .take(max as u64)
        .read_to_end(&mut buf)
        .map_err(io(path))?;
    Ok(buf)
}

/// Complete lines of a truncated head (the last partial line is dropped when truncated).
fn complete_lines(text: &str, truncated: bool, max: usize) -> Vec<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if truncated && !text.ends_with('\n') {
        lines.pop();
    }
    lines
        .into_iter()
        .filter(|l| !l.trim().is_empty())
        .take(max)
        .collect()
}

fn pii(sample: &[Value]) -> usize {
    sample.iter().map(|v| scrub(&v.to_string()).1).sum()
}

/// Fingerprint a tabular file.
pub fn tabular(path: &Path, header_bytes: usize, header_rows: usize) -> Result<Fingerprint> {
    let (rows, read) = if matches!(extension(path).as_str(), ".xlsx" | ".xlsm") {
        let rows = xlsx_rows(Source::Path(path), Some(header_rows.max(1)))?;
        (rows, 0)
    } else {
        let raw = head(path, header_bytes)?;
        let text = decode(&raw, "utf-8")?;
        let text = text.trim_start_matches('\u{feff}');
        let lines = complete_lines(text, raw.len() >= header_bytes, header_rows.max(1));
        let delimiter = sniff_delimiter(lines.first().map_or("", String::as_str));
        let joined = lines.join("\n");
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .has_headers(false)
            .flexible(true)
            .from_reader(joined.as_bytes());
        let rows = reader
            .records()
            .filter_map(std::result::Result::ok)
            .map(|r| r.iter().map(|c| c.trim().to_string()).collect::<Vec<_>>())
            .collect();
        (rows, raw.len())
    };
    let mut it = rows.into_iter();
    let columns = it.next().unwrap_or_default();
    let sample: Vec<Vec<String>> = it.collect();
    let schema = hint("tabular_fs", columns, &sample);
    Ok(Fingerprint {
        kind: ArtifactKind::Tabular,
        pii_hits: pii(&schema.sample),
        schema,
        bytes_read: read,
    })
}

/// Fingerprint an application log from its first lines (already PII-scrubbed).
pub fn log(path: &Path, header_bytes: usize, header_rows: usize) -> Result<Fingerprint> {
    let raw = head(path, header_bytes)?;
    let text = String::from_utf8_lossy(&raw);
    let lines = complete_lines(&text, raw.len() >= header_bytes, header_rows.max(1));
    let mut hits = 0;
    let objects: Vec<Value> = lines
        .iter()
        .map(|l| {
            let (clean, n) = scrub(l);
            hits += n;
            split_line(&clean)
        })
        .collect();
    let mut columns: Vec<String> = Vec::new();
    for o in &objects {
        if let Value::Object(m) = o {
            for k in m.keys() {
                if !columns.contains(k) {
                    columns.push(k.clone());
                }
            }
        }
    }
    let rows: Vec<Vec<String>> = objects
        .iter()
        .map(|o| {
            columns
                .iter()
                .map(|c| o.get(c).and_then(Value::as_str).unwrap_or("").to_string())
                .collect()
        })
        .collect();
    Ok(Fingerprint {
        kind: ArtifactKind::Log,
        schema: hint("log_tailer", columns, &rows),
        bytes_read: raw.len(),
        pii_hits: hits,
    })
}

/// Tables of a SQLite file (read-only), each fingerprinted from its first rows.
pub fn sqlite_tables(path: &Path, header_rows: usize) -> Result<Vec<(String, Fingerprint)>> {
    let db = ReadOnlyDb::open(path).map_err(CollectError::from)?;
    let mut out = Vec::new();
    for t in db.tables().map_err(CollectError::from)? {
        let (columns, rows) = db
            .head(&t, header_rows.saturating_sub(1).max(1))
            .map_err(CollectError::from)?;
        let schema = hint("sqlite_journal", columns, &rows);
        out.push((
            t,
            Fingerprint {
                kind: ArtifactKind::Sqlite,
                pii_hits: pii(&schema.sample),
                schema,
                bytes_read: 0,
            },
        ));
    }
    Ok(out)
}

/// Is this file a SQLite database (magic header)?
pub fn is_sqlite(path: &Path) -> bool {
    head(path, 16).map_or(false, |h| h.starts_with(b"SQLite format 3\0"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_the_header_window() {
        let dir = std::env::temp_dir().join(format!("mp-fp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("big.csv");
        let mut s = String::from("date;label;amount\n");
        for i in 0..5000 {
            s.push_str(&format!("2026-11-05;VIR CLIENT {i};{i},00\n"));
        }
        std::fs::write(&p, s).unwrap();
        let fp = tabular(&p, 2048, 10).unwrap();
        assert!(fp.bytes_read <= 2048);
        assert_eq!(fp.schema.columns, ["date", "label", "amount"]);
        assert_eq!(fp.schema.sample.len(), 9);
        assert_eq!(fp.schema.types[2], "decimal");
    }
}
