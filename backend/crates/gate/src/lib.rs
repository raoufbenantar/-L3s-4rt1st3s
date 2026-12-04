#![forbid(unsafe_code)]

//! `matchpay-gate`: the Dynamic Discovery Gate.
//!
//! * [`probe`]       zero-ingestion probe of allowlisted folders and allowlisted host:ports
//! * [`fingerprint`] header-only fingerprints (≤ `header_bytes`, ≤ `header_rows`)
//! * [`classify`]    exact rule → cached signature → System 1 (rule fallback) → route
//! * [`manifest`]    the HMAC-signed `DiscoveryManifest`
//! * [`synthesis`]   declarative parser profiles + mandatory zero-error dry run
//! * [`supervisor`]  lazy connector tasks, only for admin-approved sources
//!
//! Nothing is ingested before an admin approves a source, and the kill switch stops the probe,
//! the reads and the running connectors.

pub mod classify;
pub mod error;
pub mod fingerprint;
pub mod manifest;
pub mod probe;
pub mod supervisor;
pub mod synthesis;

use std::time::Instant;

use matchpay_collect::Allowlist;
use matchpay_core::platform::GateConfig;
use matchpay_inference::Inference;
use matchpay_platform::MappingRow;

pub use classify::{FollowUp, GateDecision};
pub use error::{GateError, Result};
pub use manifest::{DiscoveryManifest, ManifestEntry, ManifestPort};
pub use supervisor::{ConnectorSupervisor, EnvelopeSink};

/// Outcome of one gate scan (the manifest is unsigned until the caller signs it).
pub struct ScanOutcome {
    /// Manifest for `/sources`.
    pub manifest: DiscoveryManifest,
    /// Registry rows and follow-up jobs.
    pub decisions: Vec<GateDecision>,
}

/// Probe, fingerprint and classify. `cached` returns a stored mapping for a schema signature.
pub async fn scan(
    allowlist: &Allowlist,
    cfg: &GateConfig,
    inference: &Inference,
    host_id: &str,
    cached: impl Fn(&str) -> Option<MappingRow>,
) -> Result<ScanOutcome> {
    let started = Instant::now();
    let (findings, scanned, roots) = probe::probe_files(allowlist, cfg)?;
    let ports = probe::probe_ports(cfg).await;
    let mut decisions = Vec::with_capacity(findings.len());
    for f in &findings {
        let hit = f
            .fingerprint
            .as_ref()
            .and_then(|fp| cached(&fp.schema.signature));
        decisions.push(classify::classify(f, hit, inference, host_id).await);
    }
    let sources = decisions
        .iter()
        .map(|d| ManifestEntry {
            source_id: d.row.source_id.clone(),
            connector_kind: d.row.connector_kind.clone(),
            location: d.row.location.clone(),
            name: d
                .row
                .detail
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            size: d
                .row
                .detail
                .get("size")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0),
            source_class: d.row.source_class.clone(),
            confidence: d.row.confidence,
            route: d.row.route.clone(),
            decided_by: d.row.decided_by.clone(),
            contains_pii: d.row.contains_pii,
            target_table: d.row.target_table.clone(),
            ingestible: d.ingestible,
            columns: d
                .row
                .detail
                .get("columns")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default(),
        })
        .collect();
    let manifest = DiscoveryManifest {
        manifest_id: matchpay_platform::enterprise::new_id("man"),
        host_id: host_id.into(),
        generated_at: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        roots,
        scanned,
        seconds: (started.elapsed().as_secs_f64() * 1000.0).round() / 1000.0,
        sources,
        ports: ports
            .into_iter()
            .map(|p| ManifestPort {
                host: p.host,
                service: p.service,
                port: p.port,
                open: p.open,
            })
            .collect(),
        signature: String::new(),
    };
    Ok(ScanOutcome {
        manifest,
        decisions,
    })
}
