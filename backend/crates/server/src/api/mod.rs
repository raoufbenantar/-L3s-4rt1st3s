//! HTTP route composition and static SPA serving.
//!
//! Domain modules own their handlers; this file only assembles the application and documents the
//! public surface. Request handlers share [`AppState`] but never hold its workspace lock across await.

mod agent;
mod catalog;
mod demo;
mod evidence;
mod gate;
mod imports;
mod jobs;
mod review;
mod sources;
mod system;
mod telemetry;
mod vps;

use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Map, Value};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::error::ApiError;
use crate::workspace::AppState;

const MAX_UPLOAD_BYTES: usize = 50 * 1024 * 1024;

/// Build the complete local HTTP API and serve the built Svelte SPA when present.
pub fn router(state: Arc<AppState>) -> Router {
    let api = Router::new()
        .merge(system::routes())
        .merge(sources::routes())
        .merge(imports::routes())
        .merge(review::routes())
        .merge(evidence::routes())
        .merge(demo::routes())
        .merge(vps::routes())
        .merge(gate::routes())
        .merge(catalog::routes())
        .merge(jobs::routes())
        .merge(agent::routes())
        .merge(telemetry::routes())
        .route("/openapi.json", get(openapi))
        .fallback(api_not_found)
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES));
    let app = Router::new().nest("/api", api).with_state(state.clone());
    let web = state.root.join("web/build");
    let app = if web.exists() {
        let fallback = if web.join("200.html").exists() {
            web.join("200.html")
        } else {
            web.join("index.html")
        };
        app.fallback_service(ServeDir::new(web).fallback(ServeFile::new(fallback)))
    } else {
        app
    };
    app.layer(TraceLayer::new_for_http())
}

fn nonempty(value: &str) -> Option<&str> {
    (!value.is_empty()).then_some(value)
}

async fn api_not_found() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "Not Found")
}

async fn openapi() -> Json<Value> {
    const ROUTES: [(&str, &str); 43] = [
        ("/api/health", "get"),
        ("/api/sources/state", "get"),
        ("/api/sources/switch", "post"),
        ("/api/sources/scan", "get"),
        ("/api/sources/approve", "post"),
        ("/api/processes", "get"),
        ("/api/datasets", "get"),
        ("/api/import/demo/{name}", "post"),
        ("/api/import", "post"),
        ("/api/run", "post"),
        ("/api/status", "get"),
        ("/api/summary", "get"),
        ("/api/lines", "get"),
        ("/api/lines/{line_id}", "get"),
        ("/api/lines/{line_id}/decision", "post"),
        ("/api/customers", "get"),
        ("/api/approve-bulk", "post"),
        ("/api/export/{kind}", "get"),
        ("/api/ledger", "get"),
        ("/api/audit", "get"),
        ("/api/quality", "get"),
        ("/api/results", "get"),
        ("/api/bi/tables", "get"),
        ("/api/engine/logs", "get"),
        ("/api/demo/proof", "get"),
        ("/api/vps/proof", "get"),
        ("/api/gate/manifest", "get"),
        ("/api/gate/scan", "post"),
        ("/api/gate/approve", "post"),
        ("/api/catalog", "get"),
        ("/api/catalog/{id}", "get"),
        ("/api/catalog/{id}/remap", "post"),
        ("/api/ontology", "get"),
        ("/api/jobs", "get"),
        ("/api/jobs/{id}", "get"),
        ("/api/jobs/stream", "get"),
        ("/api/ai/status", "get"),
        ("/api/processes/reports", "get"),
        ("/api/processes/mine", "post"),
        ("/api/processes/evaluate-shadow", "post"),
        ("/api/processes/{id}/activate", "post"),
        ("/api/telemetry/consent", "post"),
        ("/api/telemetry/events", "post"),
    ];
    let paths = ROUTES
        .into_iter()
        .map(|(path, method)| {
            (
                path.to_string(),
                json!({method: {"responses": {"200": {"description": "Successful response"}}}}),
            )
        })
        .collect::<Map<String, Value>>();
    Json(json!({
        "openapi": "3.1.0",
        "info": {"title": "MatchPay", "version": "0.2.0"},
        "paths": paths,
    }))
}
