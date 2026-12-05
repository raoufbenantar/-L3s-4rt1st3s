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
use matchpay_core::domain::Band;
use matchpay_core::money::to_da;
use matchpay_platform::ledger::reconcile;
use matchpay_platform::PlatformRepository;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::error::{ApiError, ApiResult, ServerError};
use crate::views::{enum_value, optional_enum};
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
        .route("/bi/tables", get(bi_tables))
        .route("/engine/logs", get(engine_logs))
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

async fn bi_tables(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let ws = state.workspace();
    let lineage = ws.store.lineage_rows()?;
    let matches_ordered = ws.ordered_matches();
    let ledger =
        (!ws.matches.is_empty()).then(|| reconcile(&ws.lines, &ws.invoices, &matches_ordered));

    let pay: Vec<_> = ws
        .lines
        .iter()
        .filter_map(|l| ws.matches.get(&l.line_id).map(|m| (l, m)))
        .filter(|(_, m)| !matches!(m.band, Band::NotCustomer | Band::Event))
        .collect();
    let confident_n = pay
        .iter()
        .filter(|(_, m)| m.band == Band::Confident)
        .count();

    let credits_cents: i64 = ledger.as_ref().map_or_else(
        || {
            ws.lines
                .iter()
                .filter(|l| l.amount > 0)
                .map(|l| l.amount)
                .sum()
        },
        |l| l.totals.credits,
    );
    let unapplied_cents: i64 = ledger
        .as_ref()
        .map_or(credits_cents, |l| l.totals.unapplied);
    let matched_cents: i64 = ledger.as_ref().map_or(0, |l| {
        l.totals.allocated_committed + l.totals.allocated_reserved
    });

    let mut open_counts: HashMap<&str, usize> = HashMap::new();
    for inv in &ws.invoices {
        if inv.residual > 0 {
            *open_counts.entry(inv.customer_key.as_str()).or_default() += 1;
        }
    }

    let fact_payment_match: Vec<Value> = ws
        .lines
        .iter()
        .take(60)
        .filter_map(|l| {
            let m = ws.matches.get(&l.line_id)?;
            let cust = m.customer_key.as_ref().and_then(|k| ws.customers.get(k));
            let invs: Vec<&str> = m
                .allocations
                .iter()
                .map(|a| a.invoice_no.as_str())
                .collect();
            Some(json!({
                "line_id": l.line_id,
                "row": l.position + 2,
                "date": l.date.format("%Y-%m-%d").to_string(),
                "amount": to_da(l.amount),
                "label": l.label_raw,
                "customer_key": m.customer_key,
                "customer_name": cust.map(|c| c.name.as_str()),
                "invoices": invs,
                "method": optional_enum(m.method),
                "confidence": m.confidence,
                "band": enum_value(m.band),
                "status": m.status,
                "config_version": m.config_version,
            }))
        })
        .collect();

    let fact_invoice: Vec<Value> = if let Some(ref l) = ledger {
        l.invoices
            .iter()
            .take(80)
            .map(|i| {
                let status = if i.residual_if_all_approved == 0 {
                    "soldée"
                } else if i.reserved + i.committed > 0 {
                    "partielle"
                } else {
                    "ouverte"
                };
                json!({
                    "invoice_no": i.invoice_no,
                    "customer_key": i.customer_key,
                    "customer_name": ws.customers.get(&i.customer_key).map(|c| c.name.as_str()),
                    "residual_before": to_da(i.residual_before),
                    "committed": to_da(i.committed),
                    "reserved": to_da(i.reserved),
                    "reversed": to_da(i.reversed),
                    "residual_after": to_da(i.residual_after),
                    "status": status,
                })
            })
            .collect()
    } else {
        ws.invoices
            .iter()
            .take(80)
            .map(|i| {
                json!({
                    "invoice_no": i.invoice_no,
                    "customer_key": i.customer_key,
                    "customer_name": ws.customers.get(&i.customer_key).map(|c| c.name.as_str()),
                    "residual_before": to_da(i.residual),
                    "committed": 0.0,
                    "reserved": 0.0,
                    "reversed": 0.0,
                    "residual_after": to_da(i.residual),
                    "status": i.status,
                })
            })
            .collect()
    };

    let dim_customer: Vec<Value> = ws
        .customer_order
        .iter()
        .filter_map(|k| ws.customers.get(k))
        .take(80)
        .map(|c| {
            json!({
                "customer_key": c.customer_key,
                "name": c.name,
                "aliases": c.aliases,
                "ref": c.r#ref,
                "open_invoices": open_counts.get(c.customer_key.as_str()).copied().unwrap_or(0),
            })
        })
        .collect();

    let fact_bank_line: Vec<Value> = ws
        .lines
        .iter()
        .take(60)
        .map(|l| {
            json!({
                "line_id": l.line_id,
                "row": l.position + 2,
                "date": l.date.format("%Y-%m-%d").to_string(),
                "amount": to_da(l.amount),
                "line_type": enum_value(l.line_type),
                "label": l.label_raw,
                "label_clean": l.label_clean,
                "cheque_no": l.cheque_no,
            })
        })
        .collect();

    Ok(Json(json!({
        "loaded": !ws.lines.is_empty(),
        "ran": !ws.matches.is_empty(),
        "kpis": {
            "confident_rate": if pay.is_empty() { 0.0 } else { confident_n as f64 / pay.len() as f64 },
            "unapplied_ratio": if credits_cents > 0 { unapplied_cents as f64 / credits_cents as f64 } else { 0.0 },
            "unapplied_da": to_da(unapplied_cents),
            "matched_da": to_da(matched_cents),
            "total_credits_da": to_da(credits_cents),
            "invoices_touched": ledger.as_ref().map_or(0, |l| l.totals.invoices_touched),
            "invoices_closed_if_all_approved": ledger.as_ref().map_or(0, |l| l.totals.invoices_closed_if_all_approved),
            "ledger_ok": ledger.as_ref().map_or(true, |l| l.ok()),
            "violations_count": ledger.as_ref().map_or(0, |l| l.violations.len()),
            "lineage_batches": lineage.len(),
            "customers_count": ws.customers.len(),
            "lines_count": ws.lines.len(),
            "invoices_count": ws.invoices.len(),
        },
        "tables": {
            "fact_payment_match": fact_payment_match,
            "fact_invoice": fact_invoice,
            "dim_customer": dim_customer,
            "fact_bank_line": fact_bank_line,
            "meta_lineage": lineage,
        },
    })))
}

async fn engine_logs(
    State(state): State<Arc<AppState>>,
    Query(query): Query<AuditQuery>,
) -> ApiResult<Json<Value>> {
    let ws = state.workspace();
    let matches_ordered = ws.ordered_matches();
    let ledger =
        (!ws.matches.is_empty()).then(|| reconcile(&ws.lines, &ws.invoices, &matches_ordered));
    let audit = ws.store.audit_tail(query.n.clamp(1, 500))?;
    let jobs = ws.store.jobs(50).unwrap_or_default();
    Ok(Json(json!({
        "trace": ws.meta.get("trace").cloned().unwrap_or_else(|| json!([])),
        "summary": {
            "ran_at": ws.meta.get("ran_at").cloned().unwrap_or(Value::Null),
            "run_seconds": ws.meta.get("run_seconds").cloned().unwrap_or(Value::Null),
            "config_version": ws.config_version,
            "source": ws.meta.get("source").cloned().unwrap_or(Value::Null),
            "profile": ws.meta.get("profile").cloned().unwrap_or(Value::Null),
            "ledger_ok": ledger.as_ref().map(|l| l.ok()),
            "violations": ledger.as_ref().map(|l| &l.violations).cloned().unwrap_or_default(),
        },
        "audit": audit,
        "ai_jobs": jobs,
    })))
}
