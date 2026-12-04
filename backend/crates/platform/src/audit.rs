//! Row types read back from the audit log and the lineage table.

use serde::Serialize;
use serde_json::Value;

/// One audit-log entry (`/api/audit`): `{at, actor, action, object, detail}`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AuditEntry {
    /// Local timestamp `YYYY-MM-DDTHH:MM:SS`.
    pub at: String,
    /// Who did it (user name or `system`).
    pub actor: String,
    /// What was done, e.g. `import`, `decision:approve`.
    pub action: String,
    /// What it was done to.
    pub object: String,
    /// Free-form JSON detail.
    pub detail: Value,
}

/// One `meta_lineage` row (`/api/quality`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LineageRow {
    /// Import batch id.
    pub batch: String,
    /// Kind of import, e.g. `bank_statement`.
    pub kind: String,
    /// Source file.
    pub source: String,
    /// Hash of the source file.
    pub file_hash: String,
    /// Bank profile used.
    pub profile: String,
    /// Number of records imported.
    pub records: i64,
    /// Local timestamp `YYYY-MM-DDTHH:MM:SS`.
    pub imported_at: String,
    /// Import quality checks.
    pub checks: Value,
}
