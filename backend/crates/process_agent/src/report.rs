//! The two report formats and their deterministic (System 0) synthesis.
//!
//! * Format A `fully_automatable`: deterministic, zero judgment variance, reversible. It carries
//!   a YAML pipeline composed ONLY of existing L1 modules, which must pass a dry run.
//! * Format B `hitl_optimizable`: ambiguity or financial/legal consequence. The human stays, and
//!   clicks are cut 70–90 % through a review queue with evidence and J/K/A/R triage.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::friction::Friction;
use crate::mine::Cluster;

/// Review queue proposed by a Format B report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewQueueSpec {
    /// Queue name.
    pub queue_name: String,
    /// Table columns.
    pub columns: Vec<String>,
    /// Evidence card fields.
    pub evidence_card: Vec<String>,
    /// Keyboard triage.
    pub triage_keys: Vec<String>,
    /// Bulk approval is offered only at or above this confidence.
    pub bulk_approve_min_confidence: f64,
}

/// A process optimization report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "format", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProcessOptimizationReport {
    /// Format A.
    FullyAutomatable {
        /// Process name.
        process_name: String,
        /// Clicks removed per run.
        detected_clicks_eliminated_per_run: u32,
        /// Hours saved per month.
        estimated_hours_saved_per_month: f64,
        /// Canonical BI tables touched.
        bi_tables_touched: Vec<String>,
        /// Declarative pipeline over L1 modules (validated by the runner).
        generated_yaml_pipeline: String,
        /// Rust dry run result (set by Rust, never trusted from the model).
        dry_run_passed: bool,
        /// How to undo.
        rollback_strategy: String,
    },
    /// Format B.
    HitlOptimizable {
        /// Process name.
        process_name: String,
        /// Clicks per run today.
        current_clicks_per_run: u32,
        /// Clicks per run with the queue.
        optimized_clicks_per_run: u32,
        /// Hours saved per month.
        estimated_hours_saved_per_month: f64,
        /// Why a human must stay.
        why_human_required: String,
        /// The proposed queue.
        proposed_review_queue: ReviewQueueSpec,
        /// Bulk-approval cutoff for the calibrated model / System 1.
        recommended_confidence_theta: f64,
    },
}

impl ProcessOptimizationReport {
    /// `fully_automatable` or `hitl_optimizable`.
    pub fn format(&self) -> &'static str {
        match self {
            Self::FullyAutomatable { .. } => "fully_automatable",
            Self::HitlOptimizable { .. } => "hitl_optimizable",
        }
    }

    /// Process name.
    pub fn process_name(&self) -> &str {
        match self {
            Self::FullyAutomatable { process_name, .. }
            | Self::HitlOptimizable { process_name, .. } => process_name,
        }
    }

    /// Hours saved per month.
    pub fn hours(&self) -> f64 {
        match self {
            Self::FullyAutomatable {
                estimated_hours_saved_per_month: h,
                ..
            }
            | Self::HitlOptimizable {
                estimated_hours_saved_per_month: h,
                ..
            } => *h,
        }
    }
}

/// Strict JSON schema for System 2 constrained decoding (mirrors the enum above).
pub fn output_schema() -> Value {
    let queue = json!({
        "type": "object", "additionalProperties": false,
        "required": ["queue_name", "columns", "evidence_card", "triage_keys", "bulk_approve_min_confidence"],
        "properties": {
            "queue_name": {"type": "string"}, "columns": {"type": "array", "items": {"type": "string"}},
            "evidence_card": {"type": "array", "items": {"type": "string"}},
            "triage_keys": {"type": "array", "items": {"type": "string"}},
            "bulk_approve_min_confidence": {"type": "number"}
        }
    });
    json!({"anyOf": [
        {"type": "object", "additionalProperties": false,
         "required": ["format", "process_name", "detected_clicks_eliminated_per_run", "estimated_hours_saved_per_month",
                      "bi_tables_touched", "generated_yaml_pipeline", "dry_run_passed", "rollback_strategy"],
         "properties": {
            "format": {"const": "fully_automatable"}, "process_name": {"type": "string"},
            "detected_clicks_eliminated_per_run": {"type": "integer", "minimum": 0},
            "estimated_hours_saved_per_month": {"type": "number", "minimum": 0},
            "bi_tables_touched": {"type": "array", "items": {"type": "string"}},
            "generated_yaml_pipeline": {"type": "string"}, "dry_run_passed": {"type": "boolean"},
            "rollback_strategy": {"type": "string"}}},
        {"type": "object", "additionalProperties": false,
         "required": ["format", "process_name", "current_clicks_per_run", "optimized_clicks_per_run",
                      "estimated_hours_saved_per_month", "why_human_required", "proposed_review_queue", "recommended_confidence_theta"],
         "properties": {
            "format": {"const": "hitl_optimizable"}, "process_name": {"type": "string"},
            "current_clicks_per_run": {"type": "integer", "minimum": 0},
            "optimized_clicks_per_run": {"type": "integer", "minimum": 0},
            "estimated_hours_saved_per_month": {"type": "number", "minimum": 0},
            "why_human_required": {"type": "string"}, "proposed_review_queue": queue,
            "recommended_confidence_theta": {"type": "number", "minimum": 0, "maximum": 1}}}
    ]})
}

/// Canonical tables a cluster touches.
pub fn tables_touched(c: &Cluster) -> Vec<String> {
    let joined = c.variant.join(" ").to_lowercase();
    let mut t = Vec::new();
    let mut add = |s: &str| {
        if !t.iter().any(|x: &String| x == s) {
            t.push(s.to_string());
        }
    };
    for o in &c.object_types {
        match o.as_str() {
            "invoice" => add("fact_invoice"),
            "payment" => add("fact_payment_match"),
            "customer" => add("dim_customer"),
            _ => {}
        }
    }
    if ["releve", "statement", "banque", "bank", "virement"]
        .iter()
        .any(|w| joined.contains(w))
    {
        add("fact_bank_line");
    }
    if ["paiement", "payment", "encaiss"]
        .iter()
        .any(|w| joined.contains(w))
    {
        add("fact_payment_match");
    }
    if ["client", "customer", "partner"]
        .iter()
        .any(|w| joined.contains(w))
    {
        add("dim_customer");
    }
    add("process_events");
    t
}

/// File-safe process name of a cluster.
pub fn slug(c: &Cluster) -> String {
    let base: String = c
        .name
        .to_lowercase()
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect();
    let base: Vec<&str> = base.split('_').filter(|s| !s.is_empty()).take(6).collect();
    format!("auto_{}_{}", base.join("_"), &c.cluster_id[3..9])
}

/// The deterministic exact-reference pipeline: invoice numbers in labels, no model, no judgment.
pub fn reference_pipeline(name: &str, title: &str) -> String {
    format!(
        "# Generated by the MatchPay process agent. Declarative only: Rust validates and runs it.\nname: {name}\ntitle: \"{}\"\nlayer: serve\nsteps:\n  - classify_line\n  - match_rules\n  - route_non_customer\nhuman_step: approve\noutputs: [odoo_payments.csv]\n",
        title.replace('"', "'")
    )
}

fn hours_saved(c: &Cluster, share_removed: f64) -> f64 {
    let h = c.runs_per_month * c.median_duration_s * share_removed.clamp(0.0, 1.0) / 3600.0;
    (h * 10.0).round() / 10.0
}

/// System 0 report for a scored cluster.
pub fn deterministic(c: &Cluster, f: &Friction, theta: f64) -> ProcessOptimizationReport {
    let name = slug(c);
    let clicks = c.mean_clicks.round().max(0.0) as u32;
    let exact_money = c.money && c.object_types.iter().any(|o| o == "invoice");
    let deterministic = c.exception_rate == 0.0
        && c.rework_rate == 0.0
        && matches!(
            f.friction_class.as_str(),
            "redundant_reentry" | "deterministic_sync"
        );
    if deterministic && exact_money && f.consequence_risk < 0.9 {
        let eliminated = clicks.saturating_sub(1);
        return ProcessOptimizationReport::FullyAutomatable {
            detected_clicks_eliminated_per_run: eliminated,
            estimated_hours_saved_per_month: hours_saved(c, if clicks > 0 { eliminated as f64 / clicks as f64 } else { 0.0 }),
            bi_tables_touched: tables_touched(c),
            generated_yaml_pipeline: reference_pipeline(&name, &c.name),
            dry_run_passed: false,
            rollback_strategy: "Pipeline output stays a proposal; pause the pipeline (status 'paused') and reject its open proposals. Ledger invariants I1-I6 halt it automatically on any violation.".into(),
            process_name: name,
        };
    }
    let optimized = ((clicks as f64) * 0.2).round().max(1.0) as u32;
    let why = if f.friction_class == "genuine_judgment" {
        format!(
            "Exception rate {:.0}%: decisions vary from run to run and need a person.",
            c.exception_rate * 100.0
        )
    } else if f.consequence_risk >= 0.5 {
        format!("Consequence risk {:.2}: it moves money or credit status (SCF 411/512); a person approves, the queue removes the lookups.", f.consequence_risk)
    } else if deterministic {
        "No existing L1 module covers this workflow yet; keep the human and remove re-entry with a prepared queue.".into()
    } else {
        format!(
            "Friction '{}' with rework {:.0}%: ambiguity remains.",
            f.friction_class,
            c.rework_rate * 100.0
        )
    };
    ProcessOptimizationReport::HitlOptimizable {
        current_clicks_per_run: clicks,
        optimized_clicks_per_run: optimized.min(clicks.max(1)),
        estimated_hours_saved_per_month: hours_saved(
            c,
            if clicks > 0 {
                1.0 - optimized as f64 / clicks as f64
            } else {
                0.0
            },
        ),
        why_human_required: why,
        proposed_review_queue: ReviewQueueSpec {
            queue_name: format!("{name}_queue"),
            columns: vec![
                "date".into(),
                "montant".into(),
                "libellé".into(),
                "proposition".into(),
                "confiance".into(),
                "statut".into(),
            ],
            evidence_card: vec![
                "source row and file".into(),
                "top candidates with probability".into(),
                "reasons".into(),
                "ledger impact".into(),
            ],
            triage_keys: vec!["J".into(), "K".into(), "A".into(), "R".into()],
            bulk_approve_min_confidence: theta,
        },
        recommended_confidence_theta: theta,
        process_name: name,
    }
}
