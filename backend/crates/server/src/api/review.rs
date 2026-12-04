//! Matching execution and human-review endpoints.

use std::sync::Arc;

use axum::extract::{Path as AxumPath, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::decisions::{approve_bulk, decide, BulkInput, DecisionInput};
use crate::error::ApiResult;
use crate::views::{
    customers as customer_views, line_detail, line_sort_key, line_view, status, summary,
};
use crate::workspace::AppState;

pub(super) fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/run", post(run))
        .route("/status", get(get_status))
        .route("/summary", get(get_summary))
        .route("/lines", get(lines))
        .route("/lines/:line_id", get(detail))
        .route("/lines/:line_id/decision", post(decision))
        .route("/customers", get(customers))
        .route("/approve-bulk", post(bulk))
}

#[derive(Debug, Deserialize)]
struct Actor {
    #[serde(default = "accountant")]
    user: String,
}

fn accountant() -> String {
    "comptable".into()
}

async fn run(
    State(state): State<Arc<AppState>>,
    actor: Option<Json<Actor>>,
) -> ApiResult<Json<Value>> {
    let actor = actor
        .map(|Json(actor)| actor.user)
        .unwrap_or_else(accountant);
    let mut workspace = state.workspace();
    workspace.run(&state.root, &actor)?;
    Ok(Json(summary(&workspace)))
}

async fn get_status(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(status(&state.workspace()))
}

async fn get_summary(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(summary(&state.workspace()))
}

#[derive(Debug, Default, Deserialize)]
struct LinesQuery {
    #[serde(default)]
    band: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    q: String,
}

async fn lines(State(state): State<Arc<AppState>>, Query(query): Query<LinesQuery>) -> Json<Value> {
    let workspace = state.workspace();
    let mut rows = workspace
        .lines
        .iter()
        .map(|line| line_view(&workspace, line))
        .filter(|view| matches_filters(view, &query))
        .collect::<Vec<_>>();
    rows.sort_by(compare_line_views);
    Json(Value::Array(rows))
}

fn matches_filters(view: &Value, query: &LinesQuery) -> bool {
    if !query.band.is_empty() && view["band"].as_str() != Some(&query.band) {
        return false;
    }
    if !query.status.is_empty() && view["status"].as_str() != Some(&query.status) {
        return false;
    }
    if query.q.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {}",
        view["label"].as_str().unwrap_or(""),
        view["customer_name"].as_str().unwrap_or("")
    )
    .to_lowercase();
    haystack.contains(&query.q.to_lowercase())
}

fn compare_line_views(a: &Value, b: &Value) -> std::cmp::Ordering {
    let a = line_sort_key(a);
    let b = line_sort_key(b);
    a.0.cmp(&b.0)
        .then_with(|| a.1.cmp(&b.1))
        .then_with(|| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal))
}

async fn detail(
    State(state): State<Arc<AppState>>,
    AxumPath(line_id): AxumPath<String>,
) -> ApiResult<Json<Value>> {
    Ok(Json(line_detail(&state.workspace(), &line_id)?))
}

#[derive(Debug, Deserialize)]
struct CustomersQuery {
    #[serde(default)]
    q: String,
    #[serde(default = "default_limit")]
    limit: usize,
}

fn default_limit() -> usize {
    20
}

async fn customers(
    State(state): State<Arc<AppState>>,
    Query(query): Query<CustomersQuery>,
) -> Json<Value> {
    Json(json!(customer_views(
        &state.workspace(),
        &query.q,
        query.limit
    )))
}

async fn decision(
    State(state): State<Arc<AppState>>,
    AxumPath(line_id): AxumPath<String>,
    Json(input): Json<DecisionInput>,
) -> ApiResult<Json<Value>> {
    Ok(Json(decide(&mut state.workspace(), &line_id, &input)?))
}

async fn bulk(
    State(state): State<Arc<AppState>>,
    input: Option<Json<BulkInput>>,
) -> ApiResult<Json<Value>> {
    let input = input.map(|Json(input)| input).unwrap_or(BulkInput {
        band: "confident".into(),
        user: accountant(),
    });
    Ok(Json(approve_bulk(&mut state.workspace(), &input)?))
}
