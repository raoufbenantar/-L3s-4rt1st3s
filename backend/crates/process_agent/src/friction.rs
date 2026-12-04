//! Friction class and consequence risk of a cluster: System 1 typed calls (`friction_class`
//! choice, `consequence_risk` score) with a deterministic System 0 fallback.

use matchpay_inference::system1::rules_decision;
use matchpay_inference::{DecisionRoute, Inference, Question, Request};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::mine::Cluster;

/// System 1 `friction_class` options.
pub const FRICTION_CLASSES: [&str; 6] = [
    "redundant_reentry",
    "deterministic_sync",
    "manual_reconciliation",
    "repetitive_approval_chain",
    "genuine_judgment",
    "normal",
];

/// Scored cluster.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Friction {
    /// Friction class.
    pub friction_class: String,
    /// Its confidence.
    pub confidence: f64,
    /// Consequence risk in [0, 1].
    pub consequence_risk: f64,
    /// Route of the classification.
    pub route: DecisionRoute,
    /// `model`, `cache` or `rules`.
    pub decided_by: String,
}

/// Deterministic friction class and risk.
pub fn rules(c: &Cluster) -> (&'static str, f64, f64) {
    let joined = c.variant.join(" ").to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|w| joined.contains(w));
    let mut risk: f64 = if has(&[
        "tva",
        "g50",
        "declaration",
        "ibs",
        "tap",
        "mise en demeure",
        "legal",
    ]) {
        0.85
    } else if c.money
        || has(&[
            "paiement", "payment", "encaiss", "credit", "journal", "411", "512", "cheque",
        ])
    {
        0.7
    } else {
        0.2
    };
    risk = (risk + 0.2 * c.exception_rate).min(1.0);
    let approvals = c
        .variant
        .iter()
        .filter(|a| a.to_lowercase().contains("approv") || a.to_lowercase().contains("valid"))
        .count();
    let class = if c.mean_clicks < 5.0 && c.median_duration_s < 60.0 {
        "normal"
    } else if c.exception_rate > 0.3 {
        "genuine_judgment"
    } else if has(&[
        "rapproch",
        "lettrage",
        "reconcil",
        "vlookup",
        "recherchev",
        "pointage",
    ]) {
        "manual_reconciliation"
    } else if approvals >= 2 {
        "repetitive_approval_chain"
    } else if (has(&["copy", "copier"]) && has(&["paste", "coller"]))
        || c.apps.len() >= 2 && has(&["saisie", "re-entry", "ressaisie"])
    {
        "redundant_reentry"
    } else if has(&["export"]) && has(&["import"]) {
        "deterministic_sync"
    } else {
        "normal"
    };
    (class, 0.7, (risk * 100.0).round() / 100.0)
}

/// Score one cluster.
pub async fn score(c: &Cluster, inference: &Inference) -> Friction {
    let (class, p, risk) = rules(c);
    let request = Request {
        input: format!(
            "TRACE: {} | APPS: {} | RUNS/MONTH: {} | CLICKS: {} | MEDIAN_S: {} | EXCEPTIONS: {:.2} | OBJECTS: {}",
            c.variant.join(" -> "), c.apps.join(","), c.runs_per_month, c.mean_clicks, c.median_duration_s,
            c.exception_rate, c.object_types.join(",")
        ),
        questions: vec![Question::choice("friction_class", &FRICTION_CLASSES), Question::score("consequence_risk")],
    };
    let fallback = rules_decision([
        ("friction_class".to_string(), json!(class), p),
        ("consequence_risk".to_string(), json!(risk), 1.0),
    ]);
    let d = inference.system1.decide_or(&request, || fallback).await;
    let answer = d.get("friction_class");
    let confidence = answer.map_or(p, |a| a.confidence);
    Friction {
        friction_class: answer
            .map(|a| a.label().to_string())
            .unwrap_or_else(|| class.into()),
        confidence,
        // Never trust a lower model risk than the deterministic money/legal floor.
        consequence_risk: d
            .get("consequence_risk")
            .map_or(risk, |a| a.score().max(risk)),
        route: inference.route(confidence),
        decided_by: serde_json::to_value(d.source)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default(),
    }
}
