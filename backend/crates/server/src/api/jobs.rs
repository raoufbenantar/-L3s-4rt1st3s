//! Asynchronous System 2 jobs: the list, one job, and the SSE status stream.

use std::convert::Infallible;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::get;
use axum::{Json, Router};
use futures_util::stream::Stream;
use matchpay_platform::PlatformRepository;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::broadcast::error::RecvError;

use crate::error::{ApiResult, ServerError};
use crate::workspace::AppState;

pub(super) fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/jobs", get(list))
        .route("/jobs/stream", get(stream))
        .route("/jobs/:id", get(one))
        .route("/ai/status", get(ai_status))
}

#[derive(Debug, Deserialize)]
struct Limit {
    #[serde(default = "fifty")]
    n: i64,
}

fn fifty() -> i64 {
    50
}

async fn list(
    State(state): State<Arc<AppState>>,
    Query(q): Query<Limit>,
) -> ApiResult<Json<Value>> {
    let jobs = state.workspace().store.jobs(q.n.clamp(1, 500))?;
    Ok(Json(json!({"jobs": jobs})))
}

async fn one(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let job = state
        .workspace()
        .store
        .job(&id)?
        .ok_or_else(|| ServerError::NotFound("unknown job".into()))?;
    Ok(Json(json!(job)))
}

/// `text/event-stream` of job status changes; a `lagged` event tells the client to refetch.
async fn stream(
    State(state): State<Arc<AppState>>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.enterprise.jobs_tx.subscribe();
    let events = futures_util::stream::unfold(rx, |mut rx| async move {
        let event = match rx.recv().await {
            Ok(v) => Event::default().event("job").data(v.to_string()),
            Err(RecvError::Lagged(n)) => Event::default().event("lagged").data(n.to_string()),
            Err(RecvError::Closed) => return None,
        };
        Some((Ok(event), rx))
    });
    Sse::new(events).keep_alive(KeepAlive::default())
}

async fn ai_status(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let ent = &state.enterprise;
    let pending = state
        .workspace()
        .store
        .jobs(500)?
        .iter()
        .filter(|j| j.status == "pending" || j.status == "running")
        .count();
    Ok(Json(json!({
        "inference": ent.inference.status(), "connectors_running": ent.supervisor.active(), "jobs_open": pending,
        "bank_match_uses_ai": false,
    })))
}
