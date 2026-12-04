//! The modular connector mesh: one trait every source type implements, so a new ERP or log
//! format never touches the platform or the server.
//!
//! * [`tabular::TabularFs`]          CSV / TXT / XLSX files in allowlisted folders
//! * [`log_tailer::LogTailer`]       rotating application logs (byte-offset cursor, Drain, PII scrub)
//! * [`sqlite_journal::SqliteJournal`] read-only SQLite application journals (rowid cursor)
//! * [`odoo::OdooJsonRpc`]           read-only Odoo `search_read` over JSON-RPC (write_date cursor)
//! * [`telemetry`]                   consent-gated, app-allowlisted workstation events (ingestion only)
//!
//! Connectors only read. Every record leaves as a [`RawRecordEnvelope`] whose SHA-256 content
//! hash makes re-ingestion idempotent.

pub mod drain;
pub mod log_tailer;
pub mod odoo;
pub mod scrub;
pub mod sqlite_journal;
pub mod tabular;
pub mod telemetry;

use async_trait::async_trait;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::Result;

/// What to connect to.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TargetSpec {
    /// Registry id.
    pub source_id: String,
    /// Host the source lives on.
    pub host_id: String,
    /// Path, URL or DSN.
    pub location: String,
    /// Connector-specific options (table, model, fields, …). Never secrets.
    pub options: Value,
}

/// Result of a cheap reachability check.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProbeReport {
    /// Reachable and readable.
    pub ok: bool,
    /// Human-readable detail.
    pub detail: String,
    /// Size in bytes (files) or record estimate.
    pub size: u64,
}

/// Schema of a source from its header and a few sample rows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SchemaHint {
    /// Column names.
    pub columns: Vec<String>,
    /// Inferred type per column (`int`, `decimal`, `date`, `text`, `empty`).
    pub types: Vec<String>,
    /// First rows as column → value objects.
    pub sample: Vec<Value>,
    /// Schema signature (see [`schema_signature`]).
    pub signature: String,
}

/// Incremental position (`row:120`, `offset:40960`, `rowid:77`, `write_date|id`).
pub type Cursor = String;

/// One raw record leaving a connector.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RawRecordEnvelope {
    /// Deterministic id (UUID layout) derived from source, cursor and content.
    pub envelope_id: String,
    /// Source registry id.
    pub source_id: String,
    /// Host.
    pub host_id: String,
    /// Connector kind.
    pub connector_kind: String,
    /// Observation time (UTC, RFC 3339).
    pub observed_at: String,
    /// SHA-256 of source, position and payload JSON.
    #[serde(serialize_with = "hex_hash")]
    pub content_hash: [u8; 32],
    /// `file:row`, `table:rowid`, `log:byte_offset`.
    pub cursor_ref: String,
    /// Record content.
    pub payload_json: Value,
}

fn hex_hash<S: serde::Serializer>(h: &[u8; 32], s: S) -> std::result::Result<S::Ok, S::Error> {
    s.serialize_str(&hex::encode(h))
}

impl RawRecordEnvelope {
    /// Build an envelope; the id and hash are derived, never random.
    pub fn new(target: &TargetSpec, kind: &str, cursor_ref: String, payload: Value) -> Self {
        // The position is part of the identity: two genuine identical rows stay two records,
        // while re-reading the same file at the same positions is a no-op.
        let content_hash: [u8; 32] = Sha256::digest(
            format!("{}\u{1f}{}\u{1f}{}", target.source_id, cursor_ref, payload).as_bytes(),
        )
        .into();
        let idh = Sha256::digest(format!(
            "{}|{}|{}",
            target.source_id,
            cursor_ref,
            hex::encode(content_hash)
        ));
        let h = hex::encode(&idh[..16]);
        Self {
            envelope_id: format!(
                "{}-{}-{}-{}-{}",
                &h[..8],
                &h[8..12],
                &h[12..16],
                &h[16..20],
                &h[20..32]
            ),
            source_id: target.source_id.clone(),
            host_id: target.host_id.clone(),
            connector_kind: kind.to_string(),
            observed_at: chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            content_hash,
            cursor_ref,
            payload_json: payload,
        }
    }

    /// Hex content hash (the staging idempotency key).
    pub fn content_hash_hex(&self) -> String {
        hex::encode(self.content_hash)
    }
}

/// Connector health.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    /// Working.
    Healthy,
    /// Partially working (e.g. slow, rotated file).
    Degraded,
    /// Not reachable.
    Down,
}

/// The uniform connector contract.
#[async_trait]
pub trait Connector: Send + Sync {
    /// Connector kind, e.g. `tabular_fs`.
    fn kind(&self) -> &'static str;
    /// Cheap reachability check; reads nothing but metadata.
    async fn probe(&self, target: &TargetSpec) -> Result<ProbeReport>;
    /// Header and a few sample rows.
    async fn describe_schema(&self, target: &TargetSpec) -> Result<SchemaHint>;
    /// Next batch after `cursor` (`None` = from the start) and the new cursor.
    async fn poll_batch(
        &self,
        target: &TargetSpec,
        cursor: Option<Cursor>,
        limit: usize,
    ) -> Result<(Vec<RawRecordEnvelope>, Option<Cursor>)>;
    /// Current health.
    async fn health(&self) -> HealthStatus;
}

/// Schema signature: SHA-256 of the connector kind, the sorted normalized column names and
/// their inferred types. The source id is deliberately excluded so every monthly export with
/// the same layout shares one cached classification (classify schemas, never rows).
pub fn schema_signature(kind: &str, columns: &[String], types: &[String]) -> String {
    let mut cols: Vec<(String, String)> = columns
        .iter()
        .enumerate()
        .map(|(i, c)| {
            (
                matchpay_ontology::classify::normalize_header(c),
                types.get(i).cloned().unwrap_or_default(),
            )
        })
        .collect();
    cols.sort();
    let joined: Vec<String> = cols.iter().map(|(c, t)| format!("{c}:{t}")).collect();
    hex::encode(Sha256::digest(format!("{kind}|{}", joined.join(","))))
}

/// Infer a column type from sample values.
pub fn infer_type<'a>(values: impl Iterator<Item = &'a str>) -> String {
    let vals: Vec<&str> = values.map(str::trim).filter(|v| !v.is_empty()).collect();
    if vals.is_empty() {
        return "empty".into();
    }
    let all = |f: fn(&str) -> bool| vals.iter().all(|v| f(v));
    if all(|v| v.parse::<i64>().is_ok()) {
        "int".into()
    } else if all(|v| v.replace(' ', "").replace(',', ".").parse::<f64>().is_ok()) {
        "decimal".into()
    } else if all(looks_like_date) {
        "date".into()
    } else {
        "text".into()
    }
}

fn looks_like_date(v: &str) -> bool {
    ["%Y-%m-%d", "%d/%m/%Y", "%d-%m-%Y", "%Y/%m/%d", "%d.%m.%Y"]
        .iter()
        .any(|f| chrono::NaiveDate::parse_from_str(v.get(..10).unwrap_or(v), f).is_ok())
}

/// Build a hint from columns and sample rows.
pub fn hint(kind: &str, columns: Vec<String>, rows: &[Vec<String>]) -> SchemaHint {
    let types: Vec<String> = (0..columns.len())
        .map(|i| infer_type(rows.iter().filter_map(|r| r.get(i).map(String::as_str))))
        .collect();
    let sample = rows.iter().map(|r| row_object(&columns, r)).collect();
    let signature = schema_signature(kind, &columns, &types);
    SchemaHint {
        columns,
        types,
        sample,
        signature,
    }
}

/// `{column: value}` for one row.
pub fn row_object(columns: &[String], row: &[String]) -> Value {
    Value::Object(
        columns
            .iter()
            .enumerate()
            .map(|(i, c)| {
                (
                    c.clone(),
                    Value::String(row.get(i).cloned().unwrap_or_default()),
                )
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_ignores_column_order_and_case_but_not_types() {
        let a = schema_signature(
            "tabular_fs",
            &["Nom".into(), "Code Client".into()],
            &["text".into(), "int".into()],
        );
        let b = schema_signature(
            "tabular_fs",
            &["code client".into(), "NOM".into()],
            &["int".into(), "text".into()],
        );
        let c = schema_signature(
            "tabular_fs",
            &["code client".into(), "NOM".into()],
            &["text".into(), "text".into()],
        );
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn types_and_deterministic_envelopes() {
        assert_eq!(infer_type(["1", "22"].into_iter()), "int");
        assert_eq!(infer_type(["1,50", "3.2"].into_iter()), "decimal");
        assert_eq!(infer_type(["05/11/2026"].into_iter()), "date");
        assert_eq!(infer_type(["", " "].into_iter()), "empty");
        let t = TargetSpec {
            source_id: "s".into(),
            host_id: "h".into(),
            location: "x".into(),
            options: Value::Null,
        };
        let a = RawRecordEnvelope::new(&t, "k", "x:1".into(), serde_json::json!({"a": 1}));
        let b = RawRecordEnvelope::new(&t, "k", "x:1".into(), serde_json::json!({"a": 1}));
        assert_eq!((a.envelope_id.len(), a.content_hash), (36, b.content_hash));
        assert_eq!(a.envelope_id, b.envelope_id);
    }
}
