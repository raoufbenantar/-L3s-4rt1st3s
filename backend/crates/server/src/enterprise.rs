//! Enterprise platform state shared by the gate, catalog, job worker and process agent routes:
//! platform configuration, both inference clients, the lazy connector supervisor, the signed
//! manifest, and the job event broadcast that feeds `/api/jobs/stream`.

use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use matchpay_collect::RawRecordEnvelope;
use matchpay_core::platform::PlatformConfig;
use matchpay_gate::{ConnectorSupervisor, DiscoveryManifest, EnvelopeSink};
use matchpay_inference::Inference;
use matchpay_platform::{CrosswalkLink, EnvelopeRow, PlatformRepository};
use serde_json::{json, Value};
use tokio::sync::{broadcast, Notify};

use crate::workspace::AppState;

/// Enterprise extensions of the application state.
pub struct Enterprise {
    /// `config/platform.yaml` with paths resolved against the root.
    pub cfg: PlatformConfig,
    /// System 1 / System 2 clients.
    pub inference: Arc<Inference>,
    /// Running connector tasks.
    pub supervisor: ConnectorSupervisor,
    /// Last signed manifest.
    pub manifest: Mutex<Option<DiscoveryManifest>>,
    /// Job status events.
    pub jobs_tx: broadcast::Sender<Value>,
    /// Wakes the job worker.
    pub jobs_notify: Notify,
}

impl Enterprise {
    /// Build from configuration.
    pub fn new(cfg: PlatformConfig) -> Self {
        let (jobs_tx, _) = broadcast::channel(256);
        Self {
            inference: Inference::new(&cfg.inference),
            cfg,
            supervisor: ConnectorSupervisor::default(),
            manifest: Mutex::new(None),
            jobs_tx,
            jobs_notify: Notify::new(),
        }
    }

    /// Publish a job status change (ignored when nobody listens).
    pub fn publish(&self, event: Value) {
        let _ = self.jobs_tx.send(event);
    }
}

/// System 0 write path for connector batches: staging, routing, OCEL events and crosswalk.
pub struct StoreSink {
    state: Weak<AppState>,
}

impl StoreSink {
    /// Sink bound to the application state (weak: running tasks never keep the app alive).
    pub fn new(state: &Arc<AppState>) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::downgrade(state),
        })
    }
}

fn status_for(route: &str) -> &'static str {
    match route {
        "accept" => "mapped",
        "escalate" => "escalated",
        _ => "review",
    }
}

impl EnvelopeSink for StoreSink {
    fn allowed(&self, source_id: &str) -> bool {
        let Some(state) = self.state.upgrade() else {
            return false;
        };
        if state.discovery.allowlist().guard().is_err() {
            return false;
        }
        let ws = state.workspace();
        ws.store
            .source(source_id)
            .ok()
            .flatten()
            .is_some_and(|s| s.approved)
    }

    fn cursor(&self, source_id: &str) -> Option<String> {
        let state = self.state.upgrade()?;
        let ws = state.workspace();
        ws.store.source(source_id).ok().flatten().map(|s| s.cursor)
    }

    fn accept(
        &self,
        source_id: &str,
        batch: Vec<RawRecordEnvelope>,
        cursor: Option<String>,
    ) -> Result<usize, String> {
        let state = self.state.upgrade().ok_or("application stopped")?;
        let ws = state.workspace();
        let source = ws
            .store
            .source(source_id)
            .map_err(|e| e.to_string())?
            .ok_or("unknown source")?;
        let status = status_for(&source.route);
        let app = source
            .detail
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(&source.connector_kind)
            .to_string();
        let mut added = 0usize;
        for env in &batch {
            let row = EnvelopeRow {
                envelope_id: env.envelope_id.clone(),
                source_id: env.source_id.clone(),
                host_id: env.host_id.clone(),
                connector_kind: env.connector_kind.clone(),
                observed_at: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
                content_hash: env.content_hash_hex(),
                cursor_ref: env.cursor_ref.clone(),
                payload: env.payload_json.clone(),
                routing_status: status.into(),
                target_table: source.target_table.clone(),
                confidence: source.confidence,
            };
            if !ws.store.insert_envelope(&row).map_err(|e| e.to_string())? {
                continue;
            }
            added += 1;
            if status != "mapped" {
                continue;
            }
            if source.target_table == "process_events" {
                if let Some(e) = matchpay_process_agent::events::from_envelope(
                    &row,
                    &source.field_map,
                    &app,
                    &json!({}),
                ) {
                    ws.store.insert_event(&e).map_err(|e| e.to_string())?;
                }
            } else if source.target_table == "dim_customer" {
                let col = |f: &str| {
                    source
                        .field_map
                        .get(f)
                        .and_then(Value::as_str)
                        .and_then(|c| row.payload.get(c))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string()
                };
                let (native, name) = (col("customer_key"), col("name"));
                if !native.is_empty() && !name.is_empty() {
                    let canonical = matchpay_core::normalize::name_key(&name);
                    ws.store
                        .crosswalk_link(&CrosswalkLink {
                            canonical_key: &canonical,
                            entity_type: "customer",
                            source_system: &source.location,
                            native_id: &native,
                            method: "name_key",
                            confidence: 1.0,
                            verified_by: "system",
                        })
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        if let Some(c) = cursor {
            ws.store
                .advance_cursor(source_id, &c, added as i64)
                .map_err(|e| e.to_string())?;
        }
        if added > 0 {
            ws.store
                .audit(
                    "connector",
                    "collect:batch",
                    source_id,
                    &json!({"added": added, "routing_status": status}),
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(added)
    }
}

/// Start the job worker and the hourly staging purge (needs a Tokio runtime).
pub fn spawn_background(state: &Arc<AppState>) {
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let weak = Arc::downgrade(state);
    handle.spawn(async move {
        let mut last_purge = std::time::Instant::now() - Duration::from_secs(7200);
        loop {
            let Some(state) = weak.upgrade() else { return };
            if last_purge.elapsed() > Duration::from_secs(3600) {
                let ttl = state.enterprise.cfg.staging.envelope_ttl_days;
                if let Ok(n) = state.workspace().store.purge_envelopes(ttl) {
                    if n > 0 {
                        tracing::info!(purged = n, "staging TTL purge");
                    }
                }
                last_purge = std::time::Instant::now();
            }
            while crate::jobs::run_next(&state).await {}
            tokio::select! {
                _ = state.enterprise.jobs_notify.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
            }
        }
    });
}
