//! Export, ledger, audit, lineage, and evaluation evidence endpoints.

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use matchpay_automations::bank_match::export;
use matchpay_platform::ledger::reconcile;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::error::{ApiError, ApiResult, ServerError};
use crate::workspace::AppState;

const CANONICAL_TABLES: [&str; 6] = [
    "dim_customer",
    "fact_invoice",
    "fact_bank_line",
    "fact_payment_match",
    "meta_lineage",
    "audit_log",
];

pub(super) fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/export/:kind", get(export_file))
        .route("/ledger", get(ledger))
        .route("/audit", get(audit))
        .route("/quality", get(quality))
        .route("/results", get(results))
}

#[derive(Debug, Deserialize)]
struct ExportQuery {
    #[serde(default = "accountant")]
    user: String,
}

fn accountant() -> String {
    "comptable".into()
}

async fn export_file(
    State(state): State<Arc<AppState>>,
    AxumPath(kind): AxumPath<String>,
    Query(query): Query<ExportQuery>,
) -> ApiResult<Response> {
    let workspace = state.workspace();
    let lines: HashMap<String, _> = workspace
        .lines
        .iter()
        .map(|line| (line.line_id.clone(), line.clone()))
        .collect();
    let matches = workspace.ordered_matches();
    let data = match kind.as_str() {
        "odoo_payments.csv" => export::odoo_payments(
            &lines,
            &matches,
            &workspace.customers,
            &workspace.config.export.journal,
        )?,
        "matched_statement.csv" => {
            export::matched_statement(&workspace.lines, &workspace.matches, &workspace.customers)?
        }
        "cheque_reversals.csv" => export::reversal_journal(&lines, &matches, &workspace.customers)?,
        "money_ledger.csv" => export::money_ledger(
            &reconcile(&workspace.lines, &workspace.invoices, &matches),
            &workspace.customers,
        )?,
        _ => return Err(ServerError::NotFound("unknown export".into()).into()),
    };
    let digest = hex::encode(Sha256::digest(&data))[..16].to_string();
    workspace.store.audit(
        &query.user,
        "export",
        &kind,
        &json!({"bytes": data.len(), "sha256": digest}),
    )?;
    Response::builder()
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{kind}\""),
        )
        .body(Body::from(data))
        .map_err(|error| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))
}

#[derive(Debug, Default, Deserialize)]
struct LedgerQuery {
    #[serde(default)]
    detail: bool,
}

async fn ledger(
    State(state): State<Arc<AppState>>,
    Query(query): Query<LedgerQuery>,
) -> ApiResult<Json<Value>> {
    let workspace = state.workspace();
    if workspace.matches.is_empty() {
        return Err(ServerError::BadRequest("run the match first".into()).into());
    }
    let ledger = reconcile(
        &workspace.lines,
        &workspace.invoices,
        &workspace.ordered_matches(),
    );
    Ok(Json(ledger.api_json(query.detail)))
}

#[derive(Debug, Deserialize)]
struct AuditQuery {
    #[serde(default = "default_audit_limit")]
    n: i64,
}

fn default_audit_limit() -> i64 {
    200
}

async fn audit(
    State(state): State<Arc<AppState>>,
    Query(query): Query<AuditQuery>,
) -> ApiResult<Json<Value>> {
    let entries = state.workspace().store.audit_tail(query.n)?;
    Ok(Json(serde_json::to_value(entries)?))
}

async fn quality(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let workspace = state.workspace();
    Ok(Json(json!({
        "lineage": workspace.store.lineage_rows()?,
        "warnings": workspace.meta.get("warnings").cloned().unwrap_or_else(|| json!([])),
        "checks": workspace.meta.get("checks").cloned().unwrap_or_else(|| json!({})),
        "reimport": workspace.meta.get("reimport").cloned().unwrap_or_else(|| json!(false)),
        "tables": CANONICAL_TABLES,
    })))
}

async fn results(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let path = state.root.join("eval/results.json");
    if !path.exists() {
        return Err(ServerError::NotFound("run `make eval` first".into()).into());
    }
    let raw: Value = serde_json::from_slice(&std::fs::read(path)?)?;
    let systems = raw["results"]
        .as_object()
        .ok_or_else(|| ServerError::BadRequest("invalid eval/results.json".into()))?;
    let slim = systems
        .iter()
        .map(|(name, value)| {
            (
                name.clone(),
                json!({
                    "overall": value["overall"],
                    "no_reference": value["no_reference"],
                    "by_kind": value["by_kind"],
                }),
            )
        })
        .collect::<Map<String, Value>>();
    Ok(Json(json!({
        "set": raw["set"],
        "thresholds": raw["thresholds"],
        "n": raw["n_payment_lines"],
        "systems": slim,
    })))
}
