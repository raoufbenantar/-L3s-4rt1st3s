//! Dynamic Discovery Gate: scan (probe + classify, zero ingestion), the signed manifest, and
//! per-source admin approval that lazily starts or stops the matching connector task.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use matchpay_gate::manifest::load_or_create_key;
use matchpay_gate::supervisor::target_for;
use matchpay_gate::FollowUp;
use matchpay_platform::{MappingRow, PlatformRepository};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::enterprise::StoreSink;
use crate::error::{ApiResult, ServerError};
use crate::workspace::AppState;

pub(super) fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/gate/manifest", get(manifest))
        .route("/gate/scan", post(scan))
        .route("/gate/approve", post(approve))
}

fn host_id() -> String {
    std::env::var("HOSTNAME")
        .ok()
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "local".into())
}

fn key(state: &AppState) -> ApiResult<Vec<u8>> {
    load_or_create_key(&state.enterprise.cfg.paths.manifest_key)
        .map_err(|e| ServerError::BadRequest(e.to_string()).into())
}

/// Current manifest merged with live approval state and running connectors.
async fn manifest(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let manifest = state
        .enterprise
        .manifest
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let approvals: Value = {
        let ws = state.workspace();
        ws.store
            .sources()?
            .into_iter()
            .map(|s| (s.source_id, json!({"approved": s.approved, "records": s.records, "route": s.route, "source_class": s.source_class, "decided_by": s.decided_by})))
            .collect::<serde_json::Map<String, Value>>()
            .into()
    };
    let switch = state.discovery.allowlist().state()?;
    Ok(Json(json!({
        "manifest": manifest, "live": approvals, "running": state.enterprise.supervisor.active(),
        "collection_enabled": switch.enabled, "ai": state.enterprise.inference.status(),
    })))
}

#[derive(Debug, Deserialize)]
struct UserInput {
    #[serde(default = "admin")]
    user: String,
}

fn admin() -> String {
    "admin".into()
}

/// Probe and classify; nothing is ingested. Follow-up jobs are queued for the worker.
async fn scan(
    State(state): State<Arc<AppState>>,
    Json(input): Json<UserInput>,
) -> ApiResult<Json<Value>> {
    let ent = &state.enterprise;
    let host = host_id();
    let lookup = |sig: &str| state.workspace().store.cached_mapping(sig).ok().flatten();
    let outcome = matchpay_gate::scan(
        state.discovery.allowlist(),
        &ent.cfg.gate,
        &ent.inference,
        &host,
        lookup,
    )
    .await
    .map_err(|e| match e {
        matchpay_gate::GateError::Collect(c) => ServerError::Collect(c),
        other => ServerError::BadRequest(other.to_string()),
    })?;
    let mut manifest = outcome.manifest;
    manifest
        .sign(&key(&state)?)
        .map_err(|e| ServerError::BadRequest(e.to_string()))?;
    let mut jobs = Vec::new();
    {
        let ws = state.workspace();
        for d in &outcome.decisions {
            ws.store.upsert_source(&d.row)?;
            if d.row.route == "accept"
                && !d.row.schema_signature.is_empty()
                && !d.row.decided_by.starts_with("cache")
            {
                ws.store.put_mapping(&MappingRow {
                    schema_signature: d.row.schema_signature.clone(),
                    target_table: d.row.target_table.clone(),
                    concept: d.row.source_class.clone(),
                    field_map: d.row.field_map.clone(),
                    confidence: d.row.confidence,
                    decided_by: d.row.decided_by.clone(),
                    created_at: String::new(),
                })?;
            }
            let job = match &d.follow_up {
                Some(FollowUp::Escalate(input)) => Some(("escalation", input)),
                Some(FollowUp::Synthesize(input)) => Some(("profile_synthesis", input)),
                None => None,
            };
            if let Some((kind, input)) = job {
                let id = ws.store.enqueue_job(kind, input)?;
                jobs.push(json!({"job_id": id, "job_type": kind, "source_id": d.row.source_id}));
            }
        }
        ws.store.audit(&input.user, "gate:scan", &manifest.roots.join(";"), &json!({
            "manifest_id": manifest.manifest_id, "sources": manifest.sources.len(), "scanned": manifest.scanned,
            "jobs": jobs.len(), "seconds": manifest.seconds,
        }))?;
    }
    for j in &jobs {
        ent.publish(json!({"job_id": j["job_id"], "job_type": j["job_type"], "status": "pending"}));
    }
    ent.jobs_notify.notify_one();
    *ent.manifest.lock().unwrap_or_else(|p| p.into_inner()) = Some(manifest.clone());
    Ok(Json(json!({"manifest": manifest, "jobs": jobs})))
}

#[derive(Debug, Deserialize)]
struct ApproveInput {
    source_id: String,
    #[serde(default = "yes")]
    approved: bool,
    #[serde(default = "admin")]
    user: String,
}

fn yes() -> bool {
    true
}

/// Approve (start) or revoke (stop) one source's connector. The manifest signature is verified first.
async fn approve(
    State(state): State<Arc<AppState>>,
    Json(input): Json<ApproveInput>,
) -> ApiResult<Json<Value>> {
    let ent = &state.enterprise;
    {
        let guard = ent.manifest.lock().unwrap_or_else(|p| p.into_inner());
        let m = guard
            .as_ref()
            .ok_or_else(|| ServerError::BadRequest("scan first".into()))?;
        m.verify(&key(&state)?)
            .map_err(|_| ServerError::BadRequest("manifest signature mismatch".into()))?;
        if !m.sources.iter().any(|s| s.source_id == input.source_id) {
            return Err(ServerError::NotFound("source not in the manifest".into()).into());
        }
    }
    if input.approved {
        state.discovery.allowlist().guard()?;
    }
    let source = {
        let ws = state.workspace();
        if !ws
            .store
            .set_source_approved(&input.source_id, input.approved, &input.user)?
        {
            return Err(ServerError::NotFound("unknown source".into()).into());
        }
        ws.store.audit(
            &input.user,
            if input.approved {
                "gate:approve"
            } else {
                "gate:revoke"
            },
            &input.source_id,
            &json!({}),
        )?;
        ws.store
            .source(&input.source_id)?
            .ok_or_else(|| ServerError::NotFound("unknown source".into()))?
    };
    let running = if input.approved {
        let target = target_for(
            &source.source_id,
            &source.connector_kind,
            &source.location,
            &source.host_id,
            Value::Null,
        );
        ent.supervisor.activate(
            &source.connector_kind,
            target,
            StoreSink::new(&state),
            Duration::from_millis(ent.cfg.gate.poll_interval_ms.max(200)),
        )
    } else {
        ent.supervisor.deactivate(&source.source_id);
        false
    };
    Ok(Json(
        json!({"source_id": source.source_id, "approved": source.approved, "connector_running": running,
        "connector_kind": source.connector_kind}),
    ))
}
