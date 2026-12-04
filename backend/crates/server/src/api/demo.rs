//! `/api/demo/proof`: on THIS statement, what the invoice-number rule alone settles versus what
//! MatchPay proposes, plus the accuracy of the current proposals against the synthetic ground truth
//! when the loaded demo dataset ships one (`data/<set>/truth.csv`). Mirrors the Python reference.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use matchpay_core::domain::{Band, FactBankLine, FactPaymentMatch, Method};
use matchpay_core::money::to_da;
use serde_json::{json, Value};

use crate::error::ApiResult;
use crate::workspace::AppState;

pub(super) fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/demo/proof", get(proof))
}

const DEMO_SETS: [&str; 2] = ["demo", "demo2"];

fn truth_by_position(path: &std::path::Path) -> Option<HashMap<i64, String>> {
    let mut reader = csv::Reader::from_path(path).ok()?;
    let headers = reader.headers().ok()?.clone();
    let pos = headers.iter().position(|h| h == "position")?;
    let key = headers.iter().position(|h| h == "customer_key")?;
    let mut out = HashMap::new();
    for record in reader.records().flatten() {
        if let (Some(p), Some(k)) = (
            record.get(pos).and_then(|p| p.parse().ok()),
            record.get(key),
        ) {
            out.insert(p, k.to_string());
        }
    }
    Some(out)
}

async fn proof(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let ws = state.workspace();
    let pay: Vec<(&FactBankLine, &FactPaymentMatch)> = ws
        .lines
        .iter()
        .filter_map(|l| ws.matches.get(&l.line_id).map(|m| (l, m)))
        .filter(|(_, m)| !matches!(m.band, Band::NotCustomer | Band::Event))
        .collect();
    let da = |set: &[&(&FactBankLine, &FactPaymentMatch)]| {
        to_da(set.iter().map(|(l, _)| l.amount).sum())
    };
    let rule: Vec<_> = pay
        .iter()
        .filter(|(_, m)| m.method == Some(Method::Rule))
        .collect();
    let proposed: Vec<_> = pay
        .iter()
        .filter(|(_, m)| m.customer_key.is_some())
        .collect();
    let confident: Vec<_> = pay
        .iter()
        .filter(|(_, m)| m.band == Band::Confident)
        .collect();
    let all: Vec<_> = pay.iter().collect();
    let mut out = json!({
        "payments": pay.len(), "da_total": da(&all),
        "rule_only": {"lines": rule.len(), "da": da(&rule)},
        "matchpay": {"proposed": proposed.len(), "da_proposed": da(&proposed), "confident": confident.len(), "da_confident": da(&confident)},
        "truth": Value::Null,
    });
    let source = ws.meta.get("source").and_then(Value::as_str).unwrap_or("");
    let name = if source.ends_with("(SYNTHETIC)") {
        source.split('/').next().unwrap_or("")
    } else {
        ""
    };
    if DEMO_SETS.contains(&name) {
        if let Some(truth) =
            truth_by_position(&state.root.join("data").join(name).join("truth.csv"))
        {
            let score = |set: &[&(&FactBankLine, &FactPaymentMatch)]| {
                let ok = set
                    .iter()
                    .filter(|(l, m)| {
                        m.customer_key.as_deref() == truth.get(&l.position).map(String::as_str)
                    })
                    .count();
                json!({"n": set.len(), "correct": ok})
            };
            let review: Vec<_> = pay
                .iter()
                .filter(|(_, m)| m.band == Band::Review && m.customer_key.is_some())
                .collect();
            out["truth"] = json!({
                "dataset": name, "rule": score(&rule), "confident": score(&confident), "review_top": score(&review),
                "note": "vérité synthétique connue pour la démo",
            });
        }
    }
    Ok(Json(out))
}
