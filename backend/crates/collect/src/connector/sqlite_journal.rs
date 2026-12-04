//! `sqlite_journal`: read-only SQLite application journals (custom software, local tools).
//! Opened with `SQLITE_OPEN_READ_ONLY`; the table must exist in `sqlite_master`; the cursor is
//! the last `rowid` emitted (`rowid:<n>`).

use async_trait::async_trait;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Map, Value};

use super::{
    hint, Connector, Cursor, HealthStatus, ProbeReport, RawRecordEnvelope, SchemaHint, TargetSpec,
};
use crate::error::{CollectError, Result};

/// Read-only SQLite connector. `options.table` names the journal table.
#[derive(Debug, Default)]
pub struct SqliteJournal {
    /// Sample rows returned by `describe_schema`.
    pub sample_rows: usize,
}

fn open(target: &TargetSpec) -> Result<(Connection, String)> {
    let db = Connection::open_with_flags(
        &target.location,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let table = target
        .options
        .get("table")
        .and_then(Value::as_str)
        .ok_or_else(|| CollectError::Connector("options.table is required".into()))?
        .to_string();
    let exists: i64 = db.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type IN ('table','view') AND name = ?",
        [&table],
        |r| r.get(0),
    )?;
    if exists == 0 {
        return Err(CollectError::Connector(format!("no table '{table}'")));
    }
    Ok((db, table))
}

/// One journal row: its rowid and its columns.
type JournalRow = (i64, Map<String, Value>);

fn quote(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

fn cell(v: ValueRef<'_>) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => json!(i),
        ValueRef::Real(f) => json!(f),
        ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
        ValueRef::Blob(b) => json!(format!("<blob {} bytes>", b.len())),
    }
}

fn rows_after(
    db: &Connection,
    table: &str,
    after: i64,
    limit: usize,
) -> Result<(Vec<String>, Vec<JournalRow>)> {
    let mut stmt = db.prepare(&format!(
        "SELECT rowid AS __rowid, * FROM {} WHERE rowid > ? ORDER BY rowid LIMIT ?",
        quote(table)
    ))?;
    let names: Vec<String> = stmt
        .column_names()
        .iter()
        .skip(1)
        .map(|s| (*s).to_string())
        .collect();
    let mut rows = stmt.query(rusqlite::params![after, limit as i64])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let rowid: i64 = r.get(0)?;
        let mut m = Map::new();
        for (i, n) in names.iter().enumerate() {
            m.insert(n.clone(), cell(r.get_ref(i + 1)?));
        }
        out.push((rowid, m));
    }
    Ok((names, out))
}

#[async_trait]
impl Connector for SqliteJournal {
    fn kind(&self) -> &'static str {
        "sqlite_journal"
    }

    async fn probe(&self, target: &TargetSpec) -> Result<ProbeReport> {
        Ok(match open(target) {
            Ok((db, table)) => {
                let n: i64 = db
                    .query_row(
                        &format!("SELECT COUNT(*) FROM {}", quote(&table)),
                        [],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                ProbeReport {
                    ok: true,
                    detail: format!("{n} rows in {table}"),
                    size: n.max(0) as u64,
                }
            }
            Err(e) => ProbeReport {
                ok: false,
                detail: e.to_string(),
                size: 0,
            },
        })
    }

    async fn describe_schema(&self, target: &TargetSpec) -> Result<SchemaHint> {
        let (db, table) = open(target)?;
        let (names, rows) = rows_after(&db, &table, i64::MIN, self.sample_rows.max(1))?;
        let table_rows: Vec<Vec<String>> = rows
            .iter()
            .map(|(_, m)| {
                names
                    .iter()
                    .map(|n| match m.get(n) {
                        Some(Value::String(s)) => s.clone(),
                        Some(Value::Null) | None => String::new(),
                        Some(v) => v.to_string(),
                    })
                    .collect()
            })
            .collect();
        Ok(hint(self.kind(), names, &table_rows))
    }

    async fn poll_batch(
        &self,
        target: &TargetSpec,
        cursor: Option<Cursor>,
        limit: usize,
    ) -> Result<(Vec<RawRecordEnvelope>, Option<Cursor>)> {
        let after: i64 = cursor
            .as_deref()
            .and_then(|c| c.strip_prefix("rowid:"))
            .and_then(|n| n.parse().ok())
            .unwrap_or(i64::MIN);
        let (db, table) = open(target)?;
        let (_, rows) = rows_after(&db, &table, after, limit)?;
        let last = rows.last().map(|(id, _)| *id);
        let envelopes = rows
            .into_iter()
            .map(|(id, m)| {
                RawRecordEnvelope::new(
                    target,
                    self.kind(),
                    format!("{table}:{id}"),
                    Value::Object(m),
                )
            })
            .collect();
        Ok((envelopes, last.map(|id| format!("rowid:{id}")).or(cursor)))
    }

    async fn health(&self) -> HealthStatus {
        HealthStatus::Healthy
    }
}

/// Read-only handle used by the discovery gate to list and fingerprint tables.
pub struct ReadOnlyDb(Connection);

impl ReadOnlyDb {
    /// Open `path` read-only.
    pub fn open(path: &std::path::Path) -> std::result::Result<Self, rusqlite::Error> {
        Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map(Self)
    }

    /// User tables, sorted.
    pub fn tables(&self) -> std::result::Result<Vec<String>, rusqlite::Error> {
        let mut s = self.0.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")?;
        let rows = s.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect()
    }

    /// Column names and the first `n` rows of `table` as text.
    pub fn head(
        &self,
        table: &str,
        n: usize,
    ) -> std::result::Result<(Vec<String>, Vec<Vec<String>>), rusqlite::Error> {
        let mut s = self
            .0
            .prepare(&format!("SELECT * FROM {} LIMIT ?", quote(table)))?;
        let names: Vec<String> = s.column_names().iter().map(|c| (*c).to_string()).collect();
        let mut rows = s.query([n as i64])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let row = (0..names.len())
                .map(|i| match r.get_ref(i).map(cell) {
                    Ok(Value::String(s)) => s,
                    Ok(Value::Null) | Err(_) => String::new(),
                    Ok(v) => v.to_string(),
                })
                .collect();
            out.push(row);
        }
        Ok((names, out))
    }
}
