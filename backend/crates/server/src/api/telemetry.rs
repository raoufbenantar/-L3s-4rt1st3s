//! Opt-in workstation telemetry: consent records and event ingestion through the admission gate
//! (enabled + consent + business-app allowlist + scrubbing; keystrokes never accepted).

use std::sync::Arc;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use matchpay_collect::connector::telemetry::{admit, TelemetryEvent};
use matchpay_platform::{PlatformRepository, ProcessEvent};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::error::ApiResult;
use crate::workspace::AppState;

pub(super) fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/telemetry/consent", post(consent))
        .route("/telemetry/events", post(events))
}

#[derive(Debug, Deserialize)]
struct ConsentInput {
    host_id: String,
    #[serde(default)]
    user_label: String,
    granted: bool,
    #[serde(default = "admin")]
    user: String,
}

fn admin() -> String {
    "admin".into()
}

async fn consent(
    State(state): State<Arc<AppState>>,
    Json(input): Json<ConsentInput>,
) -> ApiResult<Json<Value>> {
    let ws = state.workspace();
    if input.granted {
        ws.store
            .grant_consent(&input.host_id, &input.user_label, &input.user)?;
    } else {
        ws.store.revoke_consent(&input.host_id)?;
    }
    ws.store.audit(
        &input.user,
        if input.granted {
            "telemetry:consent"
        } else {
            "telemetry:revoke"
        },
        &input.host_id,
        &json!({"label": input.user_label}),
    )?;
    Ok(Json(
        json!({"host_id": input.host_id, "consent": ws.store.has_consent(&input.host_id)?}),
    ))
}

#[derive(Debug, Deserialize)]
struct EventsInput {
    events: Vec<TelemetryEvent>,
}

async fn events(
    State(state): State<Arc<AppState>>,
    Json(input): Json<EventsInput>,
) -> ApiResult<Json<Value>> {
    let cfg = &state.enterprise.cfg.telemetry;
    let ws = state.workspace();
    let mut accepted = 0;
    let mut rejected = serde_json::Map::new();
    for e in &input.events {
        let consented = ws.store.has_consent(&e.host_id)?;
        match admit(e, consented, cfg) {
            Ok(clean) => {
                let id = hex::encode(Sha256::digest(serde_json::to_vec(&clean)?));
                let refs = matchpay_core::normalize::extract_invoice_refs(&clean.entity_key);
                let objects: Vec<(String, String, String)> = if !refs.is_empty() {
                    refs.into_iter()
                        .map(|r| (r, "invoice".to_string(), "refers_to".to_string()))
                        .collect()
                } else if clean.entity_key.is_empty() {
                    vec![]
                } else {
                    vec![(
                        clean.entity_key.clone(),
                        "document".to_string(),
                        "acts_on".to_string(),
                    )]
                };
                let ev = ProcessEvent {
                    event_id: format!("tel-{}", &id[..16]),
                    host_id: clean.host_id.clone(),
                    actor_role: if clean.actor_role.is_empty() {
                        "poste".into()
                    } else {
                        clean.actor_role.clone()
                    },
                    app_name: clean.app_name.clone(),
                    action_type: clean.action_type.clone(),
                    activity: if clean.activity.is_empty() {
                        format!("{}:{}", clean.app_name, clean.action_type)
                    } else {
                        clean.activity.clone()
                    },
                    entity_key: clean.entity_key.clone(),
                    amount_centimes: clean.amount_centimes,
                    ts: clean.ts.chars().take(19).collect(),
                    clicks: clean.clicks,
                    duration_ms: clean.duration_ms,
                    objects,
                    ..ProcessEvent::default()
                };
                if ws.store.insert_event(&ev)? {
                    accepted += 1;
                }
            }
            Err(reason) => {
                let k = serde_json::to_value(reason)?
                    .as_str()
                    .unwrap_or("rejected")
                    .to_string();
                let n = rejected.get(&k).and_then(Value::as_u64).unwrap_or(0) + 1;
                rejected.insert(k, json!(n));
            }
        }
    }
    Ok(Json(json!({"accepted": accepted, "rejected": rejected})))
}
