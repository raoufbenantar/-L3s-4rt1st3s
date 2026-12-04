//! SQLite store of the canonical star schema (port of `organize/store.py`). BI tools can read
//! these tables directly. The audit log is append-only.

use std::path::Path;

use matchpay_core::domain::{DimCustomer, FactBankLine, FactInvoice, FactPaymentMatch};
use rusqlite::{params, Connection};
use serde_json::Value;

use crate::audit::{AuditEntry, LineageRow};
use crate::error::{PlatformError, Result};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS dim_customer (customer_key TEXT PRIMARY KEY, name TEXT, aliases TEXT, ref TEXT, segment TEXT);
CREATE TABLE IF NOT EXISTS fact_invoice (invoice_no TEXT PRIMARY KEY, customer_key TEXT, date TEXT, due_date TEXT,
    amount_centimes INTEGER, residual_centimes INTEGER, status TEXT);
CREATE TABLE IF NOT EXISTS fact_bank_line (line_id TEXT PRIMARY KEY, date TEXT, amount_centimes INTEGER, bank TEXT,
    label_raw TEXT, label_clean TEXT, line_type TEXT, reference TEXT, cheque_no TEXT, source_file TEXT, source_row INTEGER,
    import_batch TEXT, quality_score REAL);
CREATE TABLE IF NOT EXISTS fact_payment_match (line_id TEXT PRIMARY KEY, customer_key TEXT, allocations TEXT,
    method TEXT, confidence REAL, band TEXT, status TEXT, approved_by TEXT, approved_at TEXT, config_version TEXT,
    reasons TEXT, flags TEXT);
CREATE TABLE IF NOT EXISTS meta_lineage (import_batch TEXT PRIMARY KEY, kind TEXT, source TEXT, file_hash TEXT,
    profile TEXT, records INTEGER, imported_at TEXT, checks TEXT);
CREATE TABLE IF NOT EXISTS audit_log (id INTEGER PRIMARY KEY AUTOINCREMENT, at TEXT, actor TEXT, action TEXT,
    object TEXT, detail TEXT);
";

/// Tables rebuilt by [`Store::reset`] (the audit log is never cleared).
const RESETTABLE: [&str; 5] = [
    "dim_customer",
    "fact_invoice",
    "fact_bank_line",
    "fact_payment_match",
    "meta_lineage",
];

/// Local wall-clock timestamp, like Python `time.strftime("%Y-%m-%dT%H:%M:%S")`.
pub(crate) fn now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// Serialize a plain enum (`Method`, `Band`, `LineType`) to its snake_case string.
fn enum_str<T: serde::Serialize>(v: &T) -> Option<String> {
    match serde_json::to_value(v) {
        Ok(Value::String(s)) => Some(s),
        _ => None,
    }
}

/// Lineage metadata for one import batch.
pub struct LineageInput<'a> {
    /// Import batch identifier.
    pub batch: &'a str,
    /// Imported record kind.
    pub kind: &'a str,
    /// Source file or connector.
    pub source: &'a str,
    /// Source content hash.
    pub file_hash: &'a str,
    /// Bank profile used for parsing.
    pub profile: &'a str,
    /// Number of imported records.
    pub records: i64,
    /// Import quality checks.
    pub checks: &'a Value,
}

/// SQLite-backed store. Wrap in a `Mutex` to share between request handlers.
pub struct Store {
    pub(crate) db: Connection,
}

impl Store {
    /// Open (creating directories and tables as needed) the database at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|source| PlatformError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        Self::init(Connection::open(path)?)
    }

    /// In-memory database (tests).
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(db: Connection) -> Result<Self> {
        // WAL lets BI tools read while the server writes; in-memory databases ignore it.
        db.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
        db.execute_batch(SCHEMA)?;
        db.execute_batch(crate::enterprise::SCHEMA)?;
        Ok(Self { db })
    }

    /// Empty every table except the audit log.
    pub fn reset(&self) -> Result<()> {
        for t in RESETTABLE {
            self.db.execute(&format!("DELETE FROM {t}"), [])?;
        }
        Ok(())
    }

    /// Upsert customers and invoices.
    pub fn save_master(
        &mut self,
        customers: &[DimCustomer],
        invoices: &[FactInvoice],
    ) -> Result<()> {
        let tx = self.db.transaction()?;
        {
            let mut c = tx.prepare("INSERT OR REPLACE INTO dim_customer VALUES (?,?,?,?,?)")?;
            for x in customers {
                c.execute(params![
                    x.customer_key,
                    x.name,
                    x.aliases.join("|"),
                    x.r#ref,
                    x.segment
                ])?;
            }
            let mut i = tx.prepare("INSERT OR REPLACE INTO fact_invoice VALUES (?,?,?,?,?,?,?)")?;
            for x in invoices {
                i.execute(params![
                    x.invoice_no,
                    x.customer_key,
                    x.date.format("%Y-%m-%d").to_string(),
                    x.due_date.format("%Y-%m-%d").to_string(),
                    x.amount,
                    x.residual,
                    x.status
                ])?;
            }
        }
        Ok(tx.commit()?)
    }

    /// Upsert bank lines of an import batch (`source_row` is the spreadsheet row, position + 2).
    pub fn save_lines(&mut self, lines: &[FactBankLine], batch: &str) -> Result<()> {
        let tx = self.db.transaction()?;
        {
            let mut s = tx.prepare(
                "INSERT OR REPLACE INTO fact_bank_line VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)",
            )?;
            for l in lines {
                s.execute(params![
                    l.line_id,
                    l.date.format("%Y-%m-%d").to_string(),
                    l.amount,
                    l.bank,
                    l.label_raw,
                    l.label_clean,
                    enum_str(&l.line_type),
                    l.reference,
                    l.cheque_no,
                    l.source_file,
                    l.position + 2,
                    batch,
                    l.quality_score
                ])?;
            }
        }
        Ok(tx.commit()?)
    }

    /// Upsert match proposals/decisions. `approved_at` is stamped when `approved_by` is set.
    pub fn save_matches(&mut self, matches: &[FactPaymentMatch]) -> Result<()> {
        let tx = self.db.transaction()?;
        {
            let mut s = tx.prepare(
                "INSERT OR REPLACE INTO fact_payment_match VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
            )?;
            for m in matches {
                let allocations: Vec<(&str, i64)> = m
                    .allocations
                    .iter()
                    .map(|a| (a.invoice_no.as_str(), a.amount))
                    .collect();
                let approved_at = (!m.approved_by.is_empty()).then(now);
                s.execute(params![
                    m.line_id,
                    m.customer_key,
                    py_json(&serde_json::to_value(&allocations)?),
                    m.method.as_ref().and_then(enum_str),
                    m.confidence,
                    enum_str(&m.band),
                    m.status,
                    m.approved_by,
                    approved_at,
                    m.config_version,
                    py_json(&serde_json::to_value(&m.reasons)?),
                    py_json(&serde_json::to_value(&m.flags)?)
                ])?;
            }
        }
        Ok(tx.commit()?)
    }

    /// Record the lineage of an import batch.
    pub fn lineage(&self, input: LineageInput<'_>) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO meta_lineage VALUES (?,?,?,?,?,?,?,?)",
            params![
                input.batch,
                input.kind,
                input.source,
                input.file_hash,
                input.profile,
                input.records,
                now(),
                py_json(input.checks)
            ],
        )?;
        Ok(())
    }

    /// Append an audit entry.
    pub fn audit(&self, actor: &str, action: &str, object: &str, detail: &Value) -> Result<()> {
        self.db.execute(
            "INSERT INTO audit_log (at, actor, action, object, detail) VALUES (?,?,?,?,?)",
            params![now(), actor, action, object, py_json(detail)],
        )?;
        Ok(())
    }

    /// The `n` most recent audit entries, newest first.
    pub fn audit_tail(&self, n: i64) -> Result<Vec<AuditEntry>> {
        let mut s = self.db.prepare(
            "SELECT at, actor, action, object, detail FROM audit_log ORDER BY id DESC LIMIT ?",
        )?;
        let rows = s.query_map([n], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (at, actor, action, object, detail) = row?;
            out.push(AuditEntry {
                at,
                actor,
                action,
                object,
                detail: serde_json::from_str(&detail)?,
            });
        }
        Ok(out)
    }

    /// All lineage rows, oldest import first.
    pub fn lineage_rows(&self) -> Result<Vec<LineageRow>> {
        let mut s = self.db.prepare(
            "SELECT import_batch, kind, source, file_hash, profile, records, imported_at, checks FROM meta_lineage ORDER BY imported_at",
        )?;
        let rows = s.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (batch, kind, source, file_hash, profile, records, imported_at, checks) = row?;
            out.push(LineageRow {
                batch,
                kind,
                source,
                file_hash,
                profile,
                records,
                imported_at,
                checks: serde_json::from_str(&checks)?,
            });
        }
        Ok(out)
    }

    /// Row count of a store table (tests, diagnostics). Unknown tables are an error.
    pub fn count(&self, table: &str) -> Result<i64> {
        if !RESETTABLE.contains(&table)
            && table != "audit_log"
            && !crate::enterprise::TABLES.contains(&table)
        {
            return Err(PlatformError::UnknownTable(table.to_owned()));
        }
        Ok(self
            .db
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?)
    }
}

/// JSON text the way Python's `json.dumps` writes it (`", "` and `": "` separators, non-ASCII kept).
pub(crate) fn py_json(v: &Value) -> String {
    let mut out = String::new();
    write_py(v, &mut out);
    out
}

fn write_py(v: &Value, out: &mut String) {
    match v {
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_py(x, out);
            }
            out.push(']');
        }
        Value::Object(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&Value::String(k.clone()).to_string());
                out.push_str(": ");
                write_py(x, out);
            }
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}
