//! Allowlisted source discovery, kill-switch, and admin-approved ingestion.

use std::sync::Arc;

use axum::extract::{Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use matchpay_collect::csv_loader::{
    load_customers_bytes, load_invoices_bytes, load_statement_bytes,
};
use matchpay_collect::{Candidate, Kind, Scan};
use serde::Deserialize;
use serde_json::{json, Value};

use super::nonempty;
use crate::error::{ApiResult, ServerError, ServerResult};
use crate::views::status;
use crate::workspace::AppState;

pub(super) fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/sources/state", get(sources_state))
        .route("/sources/switch", post(sources_switch))
        .route("/sources/scan", get(sources_scan))
        .route("/sources/approve", post(sources_approve))
}

#[derive(Debug, Deserialize)]
struct UserQuery {
    #[serde(default = "admin")]
    user: String,
}

fn admin() -> String {
    "admin".into()
}

#[derive(Debug, Deserialize)]
struct SwitchInput {
    enabled: bool,
    #[serde(default = "admin")]
    user: String,
}

async fn sources_state(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let value = state.discovery.allowlist().state()?;
    Ok(Json(serde_json::to_value(value)?))
}

async fn sources_switch(
    State(state): State<Arc<AppState>>,
    Json(input): Json<SwitchInput>,
) -> ApiResult<Json<Value>> {
    let value = state
        .discovery
        .allowlist()
        .set_enabled(input.enabled, &input.user)?;
    // Kill switch: every running connector task stops with the folder collection.
    let stopped = if input.enabled {
        0
    } else {
        state.enterprise.supervisor.stop_all()
    };
    state.workspace().store.audit(
        &input.user,
        "sources:switch",
        "collect",
        &json!({"enabled": input.enabled, "connectors_stopped": stopped}),
    )?;
    Ok(Json(serde_json::to_value(value)?))
}

async fn sources_scan(
    State(state): State<Arc<AppState>>,
    Query(query): Query<UserQuery>,
) -> ApiResult<Json<Value>> {
    let scan = state.discovery.discover(None)?;
    let mut workspace = state.workspace();
    workspace
        .meta
        .insert("scan".into(), serde_json::to_value(&scan)?);
    workspace.store.audit(
        &query.user,
        "sources:scan",
        &scan.roots.join(";"),
        &json!({
            "scanned": scan.scanned,
            "candidates": scan.candidates.len(),
            "proposal": scan.proposal,
        }),
    )?;
    workspace.scan = Some(scan.clone());
    Ok(Json(serde_json::to_value(scan)?))
}

#[derive(Debug, Deserialize)]
struct ApproveSourcesInput {
    statement: String,
    invoices: String,
    customers: String,
    #[serde(default = "admin")]
    user: String,
}

struct Selection {
    statement: Candidate,
    invoices: Candidate,
    customers: Candidate,
}

async fn sources_approve(
    State(state): State<Arc<AppState>>,
    Json(input): Json<ApproveSourcesInput>,
) -> ApiResult<Json<Value>> {
    let previous = state.workspace().scan.clone();
    let scan = match previous {
        Some(scan) => scan,
        None => state.discovery.discover(None)?,
    };
    let selected = select_candidates(&scan, &input)?;
    let raw_statement = state.discovery.read_approved(&selected.statement.path)?;
    let statement = load_statement_bytes(
        &raw_statement,
        nonempty(&selected.statement.profile),
        &selected.statement.name,
    )?;
    let customers =
        load_customers_bytes(&state.discovery.read_approved(&selected.customers.path)?)?;
    let invoices = load_invoices_bytes(&state.discovery.read_approved(&selected.invoices.path)?)?;
    let source = format!(
        "{}/{} (SYNTHETIC inbox)",
        selected.statement.folder, selected.statement.name
    );

    let mut workspace = state.workspace();
    workspace.load(customers, invoices, statement, &source)?;
    workspace.store.audit(
        &input.user,
        "sources:approve",
        "collect",
        &json!({
            "statement": selected.statement.path,
            "invoices": selected.invoices.path,
            "customers": selected.customers.path,
        }),
    )?;
    Ok(Json(status(&workspace)))
}

fn select_candidates(scan: &Scan, input: &ApproveSourcesInput) -> ServerResult<Selection> {
    Ok(Selection {
        statement: select_candidate(scan, &input.statement, Kind::BankStatement, "statement")?,
        invoices: select_candidate(scan, &input.invoices, Kind::Invoices, "invoices")?,
        customers: select_candidate(scan, &input.customers, Kind::Customers, "customers")?,
    })
}

fn select_candidate(scan: &Scan, id: &str, kind: Kind, role: &str) -> ServerResult<Candidate> {
    scan.candidates
        .iter()
        .find(|candidate| candidate.id == id && candidate.ingestible && candidate.kind == kind)
        .cloned()
        .ok_or_else(|| {
            ServerError::BadRequest(format!(
                "{role}: choose an ingestible '{}' file from the last scan",
                kind_name(kind)
            ))
        })
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::BankStatement => "bank_statement",
        Kind::Invoices => "invoices",
        Kind::Customers => "customers",
        Kind::DocumentPdf => "document_pdf",
        Kind::Image => "image",
        Kind::Unknown => "unknown",
    }
}
