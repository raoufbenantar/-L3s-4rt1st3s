//! Health and business-process discovery endpoints.

use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use matchpay_automations::bank_match::pipeline::MODULES;
use matchpay_automations::runner::list_processes;
use matchpay_collect::profile::list_profiles;
use serde_json::{json, Value};

use crate::error::ApiResult;
use crate::workspace::AppState;

pub(super) fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/health", get(health))
        .route("/processes", get(processes))
}

async fn health(State(state): State<Arc<AppState>>) -> Json<Value> {
    let workspace = state.workspace();
    Json(json!({
        "ok": true,
        "model": state.root.join("models/bank_match.json").exists(),
        "config_version": workspace.config_version,
        "external_calls": false,
        "profiles": list_profiles(),
    }))
}

async fn processes(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let workspace = state.workspace();
    let active = workspace.config.active_processes();
    let processes = list_processes(&state.root.join("config/processes"))?
        .into_iter()
        .map(|process| {
            let mut value = serde_json::to_value(&process)?;
            value
                .as_object_mut()
                .expect("ProcessDef serializes as an object")
                .insert("active".into(), active.contains(&process.name).into());
            Ok(value)
        })
        .collect::<ApiResult<Vec<_>>>()?;
    let modules = MODULES
        .iter()
        .map(|name| (*name).to_string())
        .chain(std::iter::once("verify_ledger".into()))
        .collect::<Vec<_>>();
    Ok(Json(json!({
        "modules": modules,
        "active": active,
        "processes": processes,
        "last_trace": workspace.meta.get("trace").cloned().unwrap_or_else(|| json!([])),
    })))
}
