//! Enterprise BI tables beside the canonical star schema, and the repository trait over them.
//!
//! * `bi_ontology_concepts`     the seeded semantic layer (SCF, REA, required fields, synonyms)
//! * `source_registry`          every discovered source, its class, route, approval and cursor
//! * `raw_record_envelopes`     immutable staging, idempotent on `content_hash` (Data Vault style)
//! * `schema_mapping_cache`     one classification per schema signature, never per row
//! * `dim_entity_crosswalk`     insert-only cross-system identity links
//! * `ocel_object`, `process_events`, `process_event_object`  OCEL 2.0 object-centric event log
//! * `ai_jobs`                  persistent asynchronous System 2 queue
//! * `process_optimization_reports`, `shadow_runs`  Format A/B reports and their shadow period
//! * `telemetry_consent`        per-host opt-in records
//!
//! Only Rust (System 0) writes here; AI tiers only ever produce inputs that Rust validates.

use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::Result;
use crate::store::{now, Store};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS bi_ontology_concepts (concept_id TEXT PRIMARY KEY, domain TEXT, scf_account TEXT,
    canonical_table TEXT, required_fields_json TEXT, fr_ar_synonyms_json TEXT, rea TEXT);
CREATE TABLE IF NOT EXISTS source_registry (source_id TEXT PRIMARY KEY, connector_kind TEXT, location TEXT, host_id TEXT,
    schema_signature TEXT, source_class TEXT, confidence REAL, route TEXT, decided_by TEXT, contains_pii INTEGER,
    target_table TEXT, field_map_json TEXT, approved INTEGER DEFAULT 0, approved_by TEXT, approved_at TEXT,
    cursor TEXT, last_polled_at TEXT, records INTEGER DEFAULT 0, detail_json TEXT, discovered_at TEXT);
CREATE TABLE IF NOT EXISTS raw_record_envelopes (envelope_id TEXT PRIMARY KEY, source_id TEXT, host_id TEXT,
    connector_kind TEXT, observed_at TEXT, content_hash TEXT UNIQUE, cursor_ref TEXT, payload_json TEXT,
    routing_status TEXT, target_table TEXT, confidence REAL);
CREATE INDEX IF NOT EXISTS ix_env_source ON raw_record_envelopes(source_id);
CREATE TABLE IF NOT EXISTS schema_mapping_cache (schema_signature TEXT PRIMARY KEY, target_table TEXT, concept TEXT,
    field_map_json TEXT, confidence REAL, decided_by TEXT, created_at TEXT);
CREATE TABLE IF NOT EXISTS dim_entity_crosswalk (id INTEGER PRIMARY KEY AUTOINCREMENT, canonical_key TEXT, entity_type TEXT,
    source_system TEXT, source_native_id TEXT, matched_method TEXT, confidence REAL, verified_by TEXT, created_at TEXT,
    UNIQUE(source_system, source_native_id, canonical_key));
CREATE TABLE IF NOT EXISTS ocel_object (object_id TEXT PRIMARY KEY, object_type TEXT, attributes_json TEXT);
CREATE TABLE IF NOT EXISTS process_events (event_id TEXT PRIMARY KEY, host_id TEXT, actor_role TEXT, app_name TEXT,
    action_type TEXT, activity TEXT, entity_key TEXT, amount_centimes INTEGER, ts TEXT, effective_date TEXT,
    clicks INTEGER, duration_ms INTEGER, template_id INTEGER, source_envelope_id TEXT);
CREATE INDEX IF NOT EXISTS ix_events_ts ON process_events(ts);
CREATE TABLE IF NOT EXISTS process_event_object (event_id TEXT, object_id TEXT, qualifier TEXT,
    PRIMARY KEY (event_id, object_id, qualifier));
CREATE TABLE IF NOT EXISTS ai_jobs (job_id TEXT PRIMARY KEY, job_type TEXT, status TEXT, input_json TEXT,
    thinking_trace TEXT, output_json TEXT, validation_ok INTEGER, error TEXT, attempts INTEGER DEFAULT 0,
    decided_by TEXT, created_at TEXT, completed_at TEXT);
CREATE INDEX IF NOT EXISTS ix_jobs_status ON ai_jobs(status, created_at);
CREATE TABLE IF NOT EXISTS process_optimization_reports (report_id TEXT PRIMARY KEY, format TEXT, process_name TEXT,
    cluster_id TEXT, waste_hours_mo REAL, payload_json TEXT, status TEXT, created_at TEXT, activated_by TEXT,
    activated_at TEXT, shadow_until TEXT, pipeline_path TEXT);
CREATE TABLE IF NOT EXISTS shadow_runs (id INTEGER PRIMARY KEY AUTOINCREMENT, report_id TEXT, run_at TEXT,
    compared INTEGER, divergences INTEGER, invariant_violations INTEGER, detail_json TEXT);
CREATE TABLE IF NOT EXISTS telemetry_consent (host_id TEXT PRIMARY KEY, user_label TEXT, granted_by TEXT,
    granted_at TEXT, revoked_at TEXT);
";

/// Enterprise tables (diagnostics through [`Store::count`]).
pub const TABLES: [&str; 12] = [
    "bi_ontology_concepts",
    "source_registry",
    "raw_record_envelopes",
    "schema_mapping_cache",
    "dim_entity_crosswalk",
    "ocel_object",
    "process_events",
    "process_event_object",
    "ai_jobs",
    "process_optimization_reports",
    "shadow_runs",
    "telemetry_consent",
];

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Unique, sortable-enough identifier: `<prefix>-<16 hex>`.
pub fn new_id(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let digest = Sha256::digest(format!("{nanos}:{n}:{}", std::process::id()));
    format!("{prefix}-{}", &hex::encode(digest)[..16])
}

/// A discovered (and possibly approved) source.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SourceRow {
    /// Stable id (hash of kind + location).
    pub source_id: String,
    /// `tabular_fs`, `log_tailer`, `sqlite_journal`, `odoo_jsonrpc`, `telemetry`, `service_port`.
    pub connector_kind: String,
    /// Path, URL or `host:port`.
    pub location: String,
    /// Host the source lives on.
    pub host_id: String,
    /// Schema signature of its header.
    pub schema_signature: String,
    /// Assigned source class.
    pub source_class: String,
    /// Confidence of that class.
    pub confidence: f64,
    /// `accept`, `escalate` or `human`.
    pub route: String,
    /// `model`, `cache`, `rules`, `system2`, `admin`.
    pub decided_by: String,
    /// Restricted personal data detected in the header.
    pub contains_pii: bool,
    /// Canonical table records land in.
    pub target_table: String,
    /// canonical field → source column.
    pub field_map: Value,
    /// Admin approved the connector.
    pub approved: bool,
    /// Who approved.
    pub approved_by: String,
    /// When approved.
    pub approved_at: String,
    /// Incremental cursor.
    pub cursor: String,
    /// Last poll time.
    pub last_polled_at: String,
    /// Envelopes ingested so far.
    pub records: i64,
    /// Extra detail (columns, size, header sample).
    pub detail: Value,
    /// First seen.
    pub discovered_at: String,
}

/// One staged raw record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvelopeRow {
    /// Id.
    pub envelope_id: String,
    /// Source.
    pub source_id: String,
    /// Host.
    pub host_id: String,
    /// Connector kind.
    pub connector_kind: String,
    /// Observation time.
    pub observed_at: String,
    /// SHA-256 of the payload (idempotency key).
    pub content_hash: String,
    /// `file:row`, `table:rowid`, `log:offset`.
    pub cursor_ref: String,
    /// Record content (already PII-scrubbed for logs and telemetry).
    pub payload: Value,
    /// `staged`, `mapped`, `escalated`, `review`, `verified`.
    pub routing_status: String,
    /// Target canonical table.
    pub target_table: String,
    /// Mapping confidence.
    pub confidence: f64,
}

/// Cached classification of a schema signature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MappingRow {
    /// Signature.
    pub schema_signature: String,
    /// Target table.
    pub target_table: String,
    /// Ontology concept.
    pub concept: String,
    /// canonical field → source column.
    pub field_map: Value,
    /// Confidence.
    pub confidence: f64,
    /// Who decided.
    pub decided_by: String,
    /// When.
    pub created_at: String,
}

/// One object-centric process event (OCEL 2.0) with its related objects.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ProcessEvent {
    /// Id.
    pub event_id: String,
    /// Host.
    pub host_id: String,
    /// Role of the actor (never a personal identifier).
    pub actor_role: String,
    /// Application.
    pub app_name: String,
    /// `create`, `edit`, `export`, `copy`, `paste`, `save`, `approve`, `reject`, `error`, `undo`, `open`.
    pub action_type: String,
    /// Activity label (`odoo_payment_form_save`).
    pub activity: String,
    /// Main business object key.
    pub entity_key: String,
    /// Amount carried, in centimes.
    pub amount_centimes: i64,
    /// Recorded (posting) time `YYYY-MM-DDTHH:MM:SS`.
    pub ts: String,
    /// Business effective date when known (posting time ≠ doing time).
    pub effective_date: String,
    /// UI clicks attributed to the event.
    pub clicks: i64,
    /// Active duration.
    pub duration_ms: i64,
    /// Drain template id for log-derived events.
    pub template_id: i64,
    /// Staging envelope it came from.
    pub source_envelope_id: String,
    /// `(object_id, object_type, qualifier)` links.
    pub objects: Vec<(String, String, String)>,
}

/// One asynchronous System 2 job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    /// Id.
    pub job_id: String,
    /// `profile_synthesis`, `escalation`, `process_report`.
    pub job_type: String,
    /// `pending`, `running`, `validated`, `ready`, `failed`.
    pub status: String,
    /// Input.
    pub input: Value,
    /// Reasoning trace of the model (audit only).
    pub thinking_trace: String,
    /// Validated output.
    pub output: Value,
    /// Output passed Rust validation.
    pub validation_ok: bool,
    /// Last error.
    pub error: String,
    /// Attempts made.
    pub attempts: i64,
    /// `system2` or `rules`.
    pub decided_by: String,
    /// Created.
    pub created_at: String,
    /// Completed.
    pub completed_at: String,
}

/// A stored process optimization report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportRow {
    /// Id.
    pub report_id: String,
    /// `fully_automatable` or `hitl_optimizable`.
    pub format: String,
    /// Process name.
    pub process_name: String,
    /// Trace cluster.
    pub cluster_id: String,
    /// Estimated hours saved per month.
    pub waste_hours_mo: f64,
    /// The full report.
    pub payload: Value,
    /// `proposed`, `shadow`, `live`, `paused`, `rejected`.
    pub status: String,
    /// Created.
    pub created_at: String,
    /// Admin who activated.
    pub activated_by: String,
    /// Activation time.
    pub activated_at: String,
    /// End of the shadow period.
    pub shadow_until: String,
    /// Written pipeline file (under `data/`).
    pub pipeline_path: String,
}

/// Aggregate of a report's shadow runs.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct ShadowSummary {
    /// Runs recorded.
    pub runs: i64,
    /// Records compared.
    pub compared: i64,
    /// Divergences from what the employee did.
    pub divergences: i64,
    /// MPA-1 violations.
    pub invariant_violations: i64,
}

/// One cross-system identity link (an insert-only Data Vault "link" row).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrosswalkLink<'a> {
    /// Canonical key shared by every system (e.g. the consonant-skeleton name key).
    pub canonical_key: &'a str,
    /// `customer`, `supplier`, `sku`.
    pub entity_type: &'a str,
    /// System or file the native id comes from.
    pub source_system: &'a str,
    /// Identifier in that system.
    pub native_id: &'a str,
    /// How the link was established.
    pub method: &'a str,
    /// Link confidence.
    pub confidence: f64,
    /// `system` or the approving user.
    pub verified_by: &'a str,
}

/// Outcome written back to an `ai_jobs` row by the worker.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JobOutcome<'a> {
    /// `ready`, `failed`, `needs_human`.
    pub status: &'a str,
    /// Validated output.
    pub output: &'a Value,
    /// Model reasoning (audit only).
    pub thinking: &'a str,
    /// Output passed Rust validation.
    pub validation_ok: bool,
    /// Error message, empty when none.
    pub error: &'a str,
    /// `system2` or `rules`.
    pub decided_by: &'a str,
}

/// Storage operations of the enterprise platform. Implemented by the SQLite [`Store`] (WAL);
/// a multi-host PostgreSQL implementation would implement the same trait.
pub trait PlatformRepository {
    /// Replace the ontology concept rows.
    fn seed_ontology(&self, rows: &[[String; 7]]) -> Result<()>;
    /// Ontology concept rows.
    fn ontology_rows(&self) -> Result<Vec<Value>>;
    /// Insert or refresh a discovered source (approval and cursor are preserved).
    fn upsert_source(&self, s: &SourceRow) -> Result<()>;
    /// All sources.
    fn sources(&self) -> Result<Vec<SourceRow>>;
    /// One source.
    fn source(&self, id: &str) -> Result<Option<SourceRow>>;
    /// Approve or revoke a source connector.
    fn set_source_approved(&self, id: &str, approved: bool, by: &str) -> Result<bool>;
    /// Admin (or System 2) mapping override.
    fn remap_source(
        &self,
        id: &str,
        class: &str,
        table: &str,
        field_map: &Value,
        decided_by: &str,
    ) -> Result<bool>;
    /// Advance a connector cursor.
    fn advance_cursor(&self, id: &str, cursor: &str, added: i64) -> Result<()>;
    /// Stage an envelope; `false` when its content hash is already staged.
    fn insert_envelope(&self, e: &EnvelopeRow) -> Result<bool>;
    /// Envelopes of a source, newest first.
    fn envelopes(&self, source_id: &str, limit: i64) -> Result<Vec<EnvelopeRow>>;
    /// Set the route of every staged envelope of a source.
    fn route_envelopes(
        &self,
        source_id: &str,
        status: &str,
        table: &str,
        confidence: f64,
    ) -> Result<usize>;
    /// Delete verified/mapped envelopes older than `ttl_days`.
    fn purge_envelopes(&self, ttl_days: i64) -> Result<usize>;
    /// Cached schema mapping.
    fn cached_mapping(&self, signature: &str) -> Result<Option<MappingRow>>;
    /// Cache a schema mapping.
    fn put_mapping(&self, m: &MappingRow) -> Result<()>;
    /// Insert-only identity link; `false` when it already exists.
    fn crosswalk_link(&self, link: &CrosswalkLink<'_>) -> Result<bool>;
    /// Links of a canonical key.
    fn crosswalk(&self, canonical_key: &str) -> Result<Vec<Value>>;
    /// Insert an OCEL event and its object links (idempotent on `event_id`).
    fn insert_event(&self, e: &ProcessEvent) -> Result<bool>;
    /// Events with `ts >= since`, oldest first, with their objects.
    fn events_since(&self, since: &str) -> Result<Vec<ProcessEvent>>;
    /// Enqueue a System 2 job.
    fn enqueue_job(&self, job_type: &str, input: &Value) -> Result<String>;
    /// Claim the oldest pending job (pending → running).
    fn claim_job(&self) -> Result<Option<Job>>;
    /// Record a job outcome.
    fn finish_job(&self, id: &str, outcome: &JobOutcome<'_>) -> Result<()>;
    /// One job.
    fn job(&self, id: &str) -> Result<Option<Job>>;
    /// Most recent jobs.
    fn jobs(&self, limit: i64) -> Result<Vec<Job>>;
    /// Store a report.
    fn save_report(&self, r: &ReportRow) -> Result<()>;
    /// All reports, newest first.
    fn reports(&self) -> Result<Vec<ReportRow>>;
    /// One report.
    fn report(&self, id: &str) -> Result<Option<ReportRow>>;
    /// Update a report's lifecycle.
    fn set_report_state(
        &self,
        id: &str,
        status: &str,
        by: &str,
        shadow_until: &str,
        pipeline_path: &str,
    ) -> Result<bool>;
    /// Record one shadow comparison.
    fn record_shadow(
        &self,
        report_id: &str,
        compared: i64,
        divergences: i64,
        violations: i64,
        detail: &Value,
    ) -> Result<()>;
    /// Aggregate shadow runs.
    fn shadow_summary(&self, report_id: &str) -> Result<ShadowSummary>;
    /// Record (or renew) a host's telemetry consent.
    fn grant_consent(&self, host: &str, user_label: &str, by: &str) -> Result<()>;
    /// Revoke a host's consent.
    fn revoke_consent(&self, host: &str) -> Result<bool>;
    /// Whether a host has an active consent record.
    fn has_consent(&self, host: &str) -> Result<bool>;
}

fn json_col(r: &Row<'_>, i: usize) -> rusqlite::Result<Value> {
    let s: Option<String> = r.get(i)?;
    Ok(s.and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null))
}

fn text(r: &Row<'_>, i: usize) -> rusqlite::Result<String> {
    Ok(r.get::<_, Option<String>>(i)?.unwrap_or_default())
}

const SOURCE_COLS: &str = "source_id, connector_kind, location, host_id, schema_signature, source_class, confidence, route, decided_by, contains_pii, target_table, field_map_json, approved, approved_by, approved_at, cursor, last_polled_at, records, detail_json, discovered_at";

fn source_row(r: &Row<'_>) -> rusqlite::Result<SourceRow> {
    Ok(SourceRow {
        source_id: text(r, 0)?,
        connector_kind: text(r, 1)?,
        location: text(r, 2)?,
        host_id: text(r, 3)?,
        schema_signature: text(r, 4)?,
        source_class: text(r, 5)?,
        confidence: r.get::<_, Option<f64>>(6)?.unwrap_or(0.0),
        route: text(r, 7)?,
        decided_by: text(r, 8)?,
        contains_pii: r.get::<_, Option<i64>>(9)?.unwrap_or(0) != 0,
        target_table: text(r, 10)?,
        field_map: json_col(r, 11)?,
        approved: r.get::<_, Option<i64>>(12)?.unwrap_or(0) != 0,
        approved_by: text(r, 13)?,
        approved_at: text(r, 14)?,
        cursor: text(r, 15)?,
        last_polled_at: text(r, 16)?,
        records: r.get::<_, Option<i64>>(17)?.unwrap_or(0),
        detail: json_col(r, 18)?,
        discovered_at: text(r, 19)?,
    })
}

const ENVELOPE_COLS: &str = "envelope_id, source_id, host_id, connector_kind, observed_at, content_hash, cursor_ref, payload_json, routing_status, target_table, confidence";

fn envelope_row(r: &Row<'_>) -> rusqlite::Result<EnvelopeRow> {
    Ok(EnvelopeRow {
        envelope_id: text(r, 0)?,
        source_id: text(r, 1)?,
        host_id: text(r, 2)?,
        connector_kind: text(r, 3)?,
        observed_at: text(r, 4)?,
        content_hash: text(r, 5)?,
        cursor_ref: text(r, 6)?,
        payload: json_col(r, 7)?,
        routing_status: text(r, 8)?,
        target_table: text(r, 9)?,
        confidence: r.get::<_, Option<f64>>(10)?.unwrap_or(0.0),
    })
}

const JOB_COLS: &str = "job_id, job_type, status, input_json, thinking_trace, output_json, validation_ok, error, attempts, decided_by, created_at, completed_at";

fn job_row(r: &Row<'_>) -> rusqlite::Result<Job> {
    Ok(Job {
        job_id: text(r, 0)?,
        job_type: text(r, 1)?,
        status: text(r, 2)?,
        input: json_col(r, 3)?,
        thinking_trace: text(r, 4)?,
        output: json_col(r, 5)?,
        validation_ok: r.get::<_, Option<i64>>(6)?.unwrap_or(0) != 0,
        error: text(r, 7)?,
        attempts: r.get::<_, Option<i64>>(8)?.unwrap_or(0),
        decided_by: text(r, 9)?,
        created_at: text(r, 10)?,
        completed_at: text(r, 11)?,
    })
}

const REPORT_COLS: &str = "report_id, format, process_name, cluster_id, waste_hours_mo, payload_json, status, created_at, activated_by, activated_at, shadow_until, pipeline_path";

fn report_row(r: &Row<'_>) -> rusqlite::Result<ReportRow> {
    Ok(ReportRow {
        report_id: text(r, 0)?,
        format: text(r, 1)?,
        process_name: text(r, 2)?,
        cluster_id: text(r, 3)?,
        waste_hours_mo: r.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
        payload: json_col(r, 5)?,
        status: text(r, 6)?,
        created_at: text(r, 7)?,
        activated_by: text(r, 8)?,
        activated_at: text(r, 9)?,
        shadow_until: text(r, 10)?,
        pipeline_path: text(r, 11)?,
    })
}

fn collect<T>(rows: impl Iterator<Item = rusqlite::Result<T>>) -> Result<Vec<T>> {
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Local timestamp `days` ago, in the store's `YYYY-MM-DDTHH:MM:SS` format.
pub fn days_ago(days: i64) -> String {
    (chrono::Local::now() - chrono::Duration::days(days))
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string()
}

impl PlatformRepository for Store {
    fn seed_ontology(&self, rows: &[[String; 7]]) -> Result<()> {
        self.db.execute("DELETE FROM bi_ontology_concepts", [])?;
        let mut s = self
            .db
            .prepare("INSERT INTO bi_ontology_concepts VALUES (?,?,?,?,?,?,?)")?;
        for r in rows {
            s.execute(params![r[0], r[1], r[2], r[3], r[4], r[5], r[6]])?;
        }
        Ok(())
    }

    fn ontology_rows(&self) -> Result<Vec<Value>> {
        let mut s = self.db.prepare("SELECT concept_id, domain, scf_account, canonical_table, required_fields_json, rea FROM bi_ontology_concepts ORDER BY concept_id")?;
        let rows = s.query_map([], |r| {
            Ok(serde_json::json!({"concept_id": text(r, 0)?, "domain": text(r, 1)?, "scf_account": text(r, 2)?,
                "canonical_table": text(r, 3)?, "required_fields": json_col(r, 4)?, "rea": text(r, 5)?}))
        })?;
        collect(rows)
    }

    fn upsert_source(&self, s: &SourceRow) -> Result<()> {
        self.db.execute(
            "INSERT INTO source_registry (source_id, connector_kind, location, host_id, schema_signature, source_class,
                confidence, route, decided_by, contains_pii, target_table, field_map_json, detail_json, discovered_at)
             VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)
             ON CONFLICT(source_id) DO UPDATE SET schema_signature=excluded.schema_signature,
                source_class=CASE WHEN source_registry.decided_by='admin' THEN source_registry.source_class ELSE excluded.source_class END,
                confidence=CASE WHEN source_registry.decided_by='admin' THEN source_registry.confidence ELSE excluded.confidence END,
                route=CASE WHEN source_registry.decided_by='admin' THEN source_registry.route ELSE excluded.route END,
                target_table=CASE WHEN source_registry.decided_by='admin' THEN source_registry.target_table ELSE excluded.target_table END,
                field_map_json=CASE WHEN source_registry.decided_by='admin' THEN source_registry.field_map_json ELSE excluded.field_map_json END,
                decided_by=CASE WHEN source_registry.decided_by='admin' THEN 'admin' ELSE excluded.decided_by END,
                contains_pii=excluded.contains_pii, detail_json=excluded.detail_json",
            params![
                s.source_id, s.connector_kind, s.location, s.host_id, s.schema_signature, s.source_class,
                s.confidence, s.route, s.decided_by, s.contains_pii as i64, s.target_table,
                s.field_map.to_string(), s.detail.to_string(),
                if s.discovered_at.is_empty() { now() } else { s.discovered_at.clone() }
            ],
        )?;
        Ok(())
    }

    fn sources(&self) -> Result<Vec<SourceRow>> {
        let mut s = self.db.prepare(&format!(
            "SELECT {SOURCE_COLS} FROM source_registry ORDER BY approved DESC, confidence DESC, location"
        ))?;
        let rows = s.query_map([], source_row)?;
        collect(rows)
    }

    fn source(&self, id: &str) -> Result<Option<SourceRow>> {
        Ok(self
            .db
            .query_row(
                &format!("SELECT {SOURCE_COLS} FROM source_registry WHERE source_id=?"),
                [id],
                source_row,
            )
            .optional()?)
    }

    fn set_source_approved(&self, id: &str, approved: bool, by: &str) -> Result<bool> {
        let n = self.db.execute(
            "UPDATE source_registry SET approved=?, approved_by=?, approved_at=? WHERE source_id=?",
            params![approved as i64, by, now(), id],
        )?;
        Ok(n == 1)
    }

    fn remap_source(
        &self,
        id: &str,
        class: &str,
        table: &str,
        field_map: &Value,
        decided_by: &str,
    ) -> Result<bool> {
        let n = self.db.execute(
            "UPDATE source_registry SET source_class=?, target_table=?, field_map_json=?, decided_by=?, route='accept',
                confidence=CASE WHEN ?='admin' THEN 1.0 ELSE confidence END WHERE source_id=?",
            params![class, table, field_map.to_string(), decided_by, decided_by, id],
        )?;
        Ok(n == 1)
    }

    fn advance_cursor(&self, id: &str, cursor: &str, added: i64) -> Result<()> {
        self.db.execute(
            "UPDATE source_registry SET cursor=?, last_polled_at=?, records=records+? WHERE source_id=?",
            params![cursor, now(), added, id],
        )?;
        Ok(())
    }

    fn insert_envelope(&self, e: &EnvelopeRow) -> Result<bool> {
        let n = self.db.execute(
            &format!("INSERT OR IGNORE INTO raw_record_envelopes ({ENVELOPE_COLS}) VALUES (?,?,?,?,?,?,?,?,?,?,?)"),
            params![
                e.envelope_id, e.source_id, e.host_id, e.connector_kind, e.observed_at, e.content_hash,
                e.cursor_ref, e.payload.to_string(), e.routing_status, e.target_table, e.confidence
            ],
        )?;
        Ok(n == 1)
    }

    fn envelopes(&self, source_id: &str, limit: i64) -> Result<Vec<EnvelopeRow>> {
        let mut s = self.db.prepare(&format!(
            "SELECT {ENVELOPE_COLS} FROM raw_record_envelopes WHERE source_id=? ORDER BY rowid DESC LIMIT ?"
        ))?;
        let rows = s.query_map(params![source_id, limit], envelope_row)?;
        collect(rows)
    }

    fn route_envelopes(
        &self,
        source_id: &str,
        status: &str,
        table: &str,
        confidence: f64,
    ) -> Result<usize> {
        Ok(self.db.execute(
            "UPDATE raw_record_envelopes SET routing_status=?, target_table=?, confidence=? WHERE source_id=? AND routing_status IN ('staged','review','escalated')",
            params![status, table, confidence, source_id],
        )?)
    }

    fn purge_envelopes(&self, ttl_days: i64) -> Result<usize> {
        Ok(self.db.execute(
            "DELETE FROM raw_record_envelopes WHERE routing_status IN ('mapped','verified') AND observed_at < ?",
            [days_ago(ttl_days)],
        )?)
    }

    fn cached_mapping(&self, signature: &str) -> Result<Option<MappingRow>> {
        Ok(self
            .db
            .query_row(
                "SELECT schema_signature, target_table, concept, field_map_json, confidence, decided_by, created_at FROM schema_mapping_cache WHERE schema_signature=?",
                [signature],
                |r| {
                    Ok(MappingRow {
                        schema_signature: text(r, 0)?,
                        target_table: text(r, 1)?,
                        concept: text(r, 2)?,
                        field_map: json_col(r, 3)?,
                        confidence: r.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
                        decided_by: text(r, 5)?,
                        created_at: text(r, 6)?,
                    })
                },
            )
            .optional()?)
    }

    fn put_mapping(&self, m: &MappingRow) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO schema_mapping_cache VALUES (?,?,?,?,?,?,?)",
            params![
                m.schema_signature,
                m.target_table,
                m.concept,
                m.field_map.to_string(),
                m.confidence,
                m.decided_by,
                now()
            ],
        )?;
        Ok(())
    }

    fn crosswalk_link(&self, l: &CrosswalkLink<'_>) -> Result<bool> {
        let n = self.db.execute(
            "INSERT OR IGNORE INTO dim_entity_crosswalk (canonical_key, entity_type, source_system, source_native_id, matched_method, confidence, verified_by, created_at) VALUES (?,?,?,?,?,?,?,?)",
            params![l.canonical_key, l.entity_type, l.source_system, l.native_id, l.method, l.confidence, l.verified_by, now()],
        )?;
        Ok(n == 1)
    }

    fn crosswalk(&self, canonical_key: &str) -> Result<Vec<Value>> {
        let mut s = self.db.prepare("SELECT entity_type, source_system, source_native_id, matched_method, confidence, verified_by, created_at FROM dim_entity_crosswalk WHERE canonical_key=? ORDER BY id")?;
        let rows = s.query_map([canonical_key], |r| {
            Ok(serde_json::json!({"entity_type": text(r, 0)?, "source_system": text(r, 1)?, "source_native_id": text(r, 2)?,
                "matched_method": text(r, 3)?, "confidence": r.get::<_, Option<f64>>(4)?, "verified_by": text(r, 5)?, "created_at": text(r, 6)?}))
        })?;
        collect(rows)
    }

    fn insert_event(&self, e: &ProcessEvent) -> Result<bool> {
        let n = self.db.execute(
            "INSERT OR IGNORE INTO process_events VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            params![
                e.event_id,
                e.host_id,
                e.actor_role,
                e.app_name,
                e.action_type,
                e.activity,
                e.entity_key,
                e.amount_centimes,
                e.ts,
                e.effective_date,
                e.clicks,
                e.duration_ms,
                e.template_id,
                e.source_envelope_id
            ],
        )?;
        if n == 1 {
            for (object_id, object_type, qualifier) in &e.objects {
                self.db.execute(
                    "INSERT OR IGNORE INTO ocel_object (object_id, object_type, attributes_json) VALUES (?,?,'{}')",
                    params![object_id, object_type],
                )?;
                self.db.execute(
                    "INSERT OR IGNORE INTO process_event_object VALUES (?,?,?)",
                    params![e.event_id, object_id, qualifier],
                )?;
            }
        }
        Ok(n == 1)
    }

    fn events_since(&self, since: &str) -> Result<Vec<ProcessEvent>> {
        let mut s = self.db.prepare("SELECT event_id, host_id, actor_role, app_name, action_type, activity, entity_key, amount_centimes, ts, effective_date, clicks, duration_ms, template_id, source_envelope_id FROM process_events WHERE ts >= ? ORDER BY ts, event_id")?;
        let rows = s.query_map([since], |r| {
            Ok(ProcessEvent {
                event_id: text(r, 0)?,
                host_id: text(r, 1)?,
                actor_role: text(r, 2)?,
                app_name: text(r, 3)?,
                action_type: text(r, 4)?,
                activity: text(r, 5)?,
                entity_key: text(r, 6)?,
                amount_centimes: r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                ts: text(r, 8)?,
                effective_date: text(r, 9)?,
                clicks: r.get::<_, Option<i64>>(10)?.unwrap_or(0),
                duration_ms: r.get::<_, Option<i64>>(11)?.unwrap_or(0),
                template_id: r.get::<_, Option<i64>>(12)?.unwrap_or(0),
                source_envelope_id: text(r, 13)?,
                objects: Vec::new(),
            })
        })?;
        let mut events = collect(rows)?;
        let mut links = self.db.prepare("SELECT eo.object_id, o.object_type, eo.qualifier FROM process_event_object eo JOIN ocel_object o ON o.object_id = eo.object_id WHERE eo.event_id=? ORDER BY eo.object_id")?;
        for e in &mut events {
            let rows = links.query_map([&e.event_id], |r| {
                Ok((text(r, 0)?, text(r, 1)?, text(r, 2)?))
            })?;
            e.objects = collect(rows)?;
        }
        Ok(events)
    }

    fn enqueue_job(&self, job_type: &str, input: &Value) -> Result<String> {
        let id = new_id("job");
        self.db.execute(
            "INSERT INTO ai_jobs (job_id, job_type, status, input_json, attempts, created_at) VALUES (?,?,'pending',?,0,?)",
            params![id, job_type, input.to_string(), now()],
        )?;
        Ok(id)
    }

    fn claim_job(&self) -> Result<Option<Job>> {
        let job = self
            .db
            .query_row(
                &format!("SELECT {JOB_COLS} FROM ai_jobs WHERE status='pending' ORDER BY created_at, rowid LIMIT 1"),
                [],
                job_row,
            )
            .optional()?;
        if let Some(j) = &job {
            self.db.execute(
                "UPDATE ai_jobs SET status='running', attempts=attempts+1 WHERE job_id=? AND status='pending'",
                [&j.job_id],
            )?;
        }
        Ok(job.map(|mut j| {
            j.status = "running".into();
            j.attempts += 1;
            j
        }))
    }

    fn finish_job(&self, id: &str, o: &JobOutcome<'_>) -> Result<()> {
        self.db.execute(
            "UPDATE ai_jobs SET status=?, output_json=?, thinking_trace=?, validation_ok=?, error=?, decided_by=?, completed_at=? WHERE job_id=?",
            params![o.status, o.output.to_string(), o.thinking, o.validation_ok as i64, o.error, o.decided_by, now(), id],
        )?;
        Ok(())
    }

    fn job(&self, id: &str) -> Result<Option<Job>> {
        Ok(self
            .db
            .query_row(
                &format!("SELECT {JOB_COLS} FROM ai_jobs WHERE job_id=?"),
                [id],
                job_row,
            )
            .optional()?)
    }

    fn jobs(&self, limit: i64) -> Result<Vec<Job>> {
        let mut s = self.db.prepare(&format!(
            "SELECT {JOB_COLS} FROM ai_jobs ORDER BY created_at DESC, rowid DESC LIMIT ?"
        ))?;
        let rows = s.query_map([limit], job_row)?;
        collect(rows)
    }

    fn save_report(&self, r: &ReportRow) -> Result<()> {
        self.db.execute(
            &format!("INSERT OR REPLACE INTO process_optimization_reports ({REPORT_COLS}) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)"),
            params![
                r.report_id, r.format, r.process_name, r.cluster_id, r.waste_hours_mo, r.payload.to_string(),
                r.status, if r.created_at.is_empty() { now() } else { r.created_at.clone() },
                r.activated_by, r.activated_at, r.shadow_until, r.pipeline_path
            ],
        )?;
        Ok(())
    }

    fn reports(&self) -> Result<Vec<ReportRow>> {
        let mut s = self.db.prepare(&format!(
            "SELECT {REPORT_COLS} FROM process_optimization_reports ORDER BY waste_hours_mo DESC, created_at DESC"
        ))?;
        let rows = s.query_map([], report_row)?;
        collect(rows)
    }

    fn report(&self, id: &str) -> Result<Option<ReportRow>> {
        Ok(self
            .db
            .query_row(
                &format!(
                    "SELECT {REPORT_COLS} FROM process_optimization_reports WHERE report_id=?"
                ),
                [id],
                report_row,
            )
            .optional()?)
    }

    fn set_report_state(
        &self,
        id: &str,
        status: &str,
        by: &str,
        shadow_until: &str,
        pipeline_path: &str,
    ) -> Result<bool> {
        let n = self.db.execute(
            "UPDATE process_optimization_reports SET status=?, activated_by=?, activated_at=?, shadow_until=?, pipeline_path=? WHERE report_id=?",
            params![status, by, now(), shadow_until, pipeline_path, id],
        )?;
        Ok(n == 1)
    }

    fn record_shadow(
        &self,
        report_id: &str,
        compared: i64,
        divergences: i64,
        violations: i64,
        detail: &Value,
    ) -> Result<()> {
        self.db.execute(
            "INSERT INTO shadow_runs (report_id, run_at, compared, divergences, invariant_violations, detail_json) VALUES (?,?,?,?,?,?)",
            params![report_id, now(), compared, divergences, violations, detail.to_string()],
        )?;
        Ok(())
    }

    fn shadow_summary(&self, report_id: &str) -> Result<ShadowSummary> {
        Ok(self.db.query_row(
            "SELECT COUNT(*), COALESCE(SUM(compared),0), COALESCE(SUM(divergences),0), COALESCE(SUM(invariant_violations),0) FROM shadow_runs WHERE report_id=?",
            [report_id],
            |r| Ok(ShadowSummary { runs: r.get(0)?, compared: r.get(1)?, divergences: r.get(2)?, invariant_violations: r.get(3)? }),
        )?)
    }

    fn grant_consent(&self, host: &str, user_label: &str, by: &str) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO telemetry_consent VALUES (?,?,?,?,NULL)",
            params![host, user_label, by, now()],
        )?;
        Ok(())
    }

    fn revoke_consent(&self, host: &str) -> Result<bool> {
        let n = self.db.execute(
            "UPDATE telemetry_consent SET revoked_at=? WHERE host_id=? AND revoked_at IS NULL",
            params![now(), host],
        )?;
        Ok(n == 1)
    }

    fn has_consent(&self, host: &str) -> Result<bool> {
        Ok(self
            .db
            .query_row(
                "SELECT 1 FROM telemetry_consent WHERE host_id=? AND revoked_at IS NULL",
                [host],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }
}
