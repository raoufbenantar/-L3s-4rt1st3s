//! `tabular_fs`: CSV / TXT / XLSX files. Delimiter and encoding are sniffed from the header;
//! the cursor is the number of data rows already emitted (`row:<n>`).

use std::path::Path;

use async_trait::async_trait;

use super::{
    hint, row_object, Connector, Cursor, HealthStatus, ProbeReport, RawRecordEnvelope, SchemaHint,
    TargetSpec,
};
use crate::classify::extension;
use crate::decode::decode;
use crate::error::{CollectError, Result};
use crate::excel::{xlsx_rows, Source};

/// File connector.
#[derive(Debug, Default)]
pub struct TabularFs {
    /// Sample rows returned by `describe_schema`.
    pub sample_rows: usize,
}

/// Most frequent of `;`, `,`, tab and `|` in the header line.
pub fn sniff_delimiter(header: &str) -> u8 {
    [b';', b',', b'\t', b'|']
        .into_iter()
        .max_by_key(|d| header.bytes().filter(|b| b == d).count())
        .unwrap_or(b',')
}

/// Read all rows (header first) of a tabular file.
pub fn read_rows(path: &Path, max_rows: Option<usize>) -> Result<Vec<Vec<String>>> {
    match extension(path).as_str() {
        ".xlsx" | ".xlsm" => xlsx_rows(Source::Path(path), max_rows),
        _ => {
            let raw = std::fs::read(path).map_err(|source| CollectError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            let text = decode(&raw, "utf-8")?;
            let text = text.trim_start_matches('\u{feff}');
            let delimiter = sniff_delimiter(text.lines().next().unwrap_or(""));
            let mut reader = csv::ReaderBuilder::new()
                .delimiter(delimiter)
                .has_headers(false)
                .flexible(true)
                .from_reader(text.as_bytes());
            let mut rows = Vec::new();
            for record in reader.records() {
                let record = record.map_err(|e| CollectError::invalid(e.to_string()))?;
                rows.push(record.iter().map(|c| c.trim().to_string()).collect());
                if max_rows.is_some_and(|m| rows.len() >= m) {
                    break;
                }
            }
            Ok(rows)
        }
    }
}

fn row_cursor(cursor: Option<&str>) -> usize {
    cursor
        .and_then(|c| c.strip_prefix("row:"))
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

#[async_trait]
impl Connector for TabularFs {
    fn kind(&self) -> &'static str {
        "tabular_fs"
    }

    async fn probe(&self, target: &TargetSpec) -> Result<ProbeReport> {
        let meta = std::fs::metadata(&target.location);
        Ok(match meta {
            Ok(m) if m.is_file() => ProbeReport {
                ok: true,
                detail: format!("{} bytes", m.len()),
                size: m.len(),
            },
            Ok(_) => ProbeReport {
                ok: false,
                detail: "not a file".into(),
                size: 0,
            },
            Err(e) => ProbeReport {
                ok: false,
                detail: e.to_string(),
                size: 0,
            },
        })
    }

    async fn describe_schema(&self, target: &TargetSpec) -> Result<SchemaHint> {
        let rows = read_rows(
            Path::new(&target.location),
            Some(self.sample_rows.max(1) + 1),
        )?;
        let mut it = rows.into_iter();
        let columns = it
            .next()
            .ok_or_else(|| CollectError::invalid("empty file"))?;
        let sample: Vec<Vec<String>> = it.collect();
        Ok(hint(self.kind(), columns, &sample))
    }

    async fn poll_batch(
        &self,
        target: &TargetSpec,
        cursor: Option<Cursor>,
        limit: usize,
    ) -> Result<(Vec<RawRecordEnvelope>, Option<Cursor>)> {
        let rows = read_rows(Path::new(&target.location), None)?;
        let Some((columns, data)) = rows.split_first() else {
            return Ok((Vec::new(), cursor));
        };
        let start = row_cursor(cursor.as_deref()).min(data.len());
        let end = (start + limit).min(data.len());
        let name = Path::new(&target.location)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let envelopes = data[start..end]
            .iter()
            .enumerate()
            .filter(|(_, r)| r.iter().any(|c| !c.is_empty()))
            .map(|(i, r)| {
                RawRecordEnvelope::new(
                    target,
                    self.kind(),
                    format!("{name}:{}", start + i + 2),
                    row_object(columns, r),
                )
            })
            .collect();
        Ok((envelopes, Some(format!("row:{end}"))))
    }

    async fn health(&self) -> HealthStatus {
        HealthStatus::Healthy
    }
}
