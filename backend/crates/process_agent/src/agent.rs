//! Orchestration of the three stages: mine (System 0) → score (System 1) → synthesize and
//! validate (System 2 with one corrective retry, then downgrade; deterministic when off).

use std::path::Path;

use matchpay_automations::bank_match::pipeline::MODULES;
use matchpay_core::platform::ProcessAgentConfig;
use matchpay_inference::Inference;
use matchpay_platform::ProcessEvent;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::friction::{self, Friction};
use crate::mine::{cluster, reconstruct, Cluster};
use crate::report::{self, ProcessOptimizationReport};
use crate::validate;

/// A recurring cluster and its friction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// The cluster.
    pub cluster: Cluster,
    /// Its friction and risk.
    pub friction: Friction,
}

/// Stages 1 and 2: clusters with at least `min_runs_per_month`, scored.
pub async fn analyze(
    events: &[ProcessEvent],
    cfg: &ProcessAgentConfig,
    inference: &Inference,
) -> Vec<Finding> {
    let traces = reconstruct(events, cfg.window_minutes);
    let mut out = Vec::new();
    for c in cluster(&traces)
        .into_iter()
        .filter(|c| c.runs_per_month >= cfg.min_runs_per_month && c.variant.len() >= 2)
    {
        let f = friction::score(&c, inference).await;
        out.push(Finding {
            cluster: c,
            friction: f,
        });
    }
    out
}

/// Result of stage 3.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Synthesis {
    /// Validated report.
    pub report: ProcessOptimizationReport,
    /// Model reasoning (audit only).
    pub thinking: String,
    /// `system2` or `rules`.
    pub decided_by: String,
    /// System 2 attempts made.
    pub attempts: u32,
    /// Validation messages (empty when clean).
    pub validation: Vec<String>,
}

/// Validate a report in place; returns the problems found. Format A gets a real dry run and its
/// `dry_run_passed` is overwritten with Rust's verdict.
pub fn validate_report(
    r: &mut ProcessOptimizationReport,
    finding: &Finding,
    root: &Path,
) -> Vec<String> {
    let mut problems = Vec::new();
    let upper = finding.cluster.runs_per_month * finding.cluster.median_duration_s / 3600.0 + 0.05;
    if !(0.0..=upper.max(0.1)).contains(&r.hours()) {
        problems.push(format!(
            "estimated hours {} outside [0, {upper:.1}]",
            r.hours()
        ));
    }
    match r {
        ProcessOptimizationReport::FullyAutomatable {
            generated_yaml_pipeline,
            dry_run_passed,
            ..
        } => {
            let d = validate::dry_run(root, generated_yaml_pipeline);
            *dry_run_passed = d.passed;
            if !d.passed {
                problems.push(format!("dry run failed: {}", d.error));
            }
        }
        ProcessOptimizationReport::HitlOptimizable {
            current_clicks_per_run,
            optimized_clicks_per_run,
            recommended_confidence_theta,
            proposed_review_queue,
            ..
        } => {
            if optimized_clicks_per_run > current_clicks_per_run {
                problems.push("optimized clicks exceed current clicks".into());
            }
            if !(0.5..=1.0).contains(recommended_confidence_theta) {
                problems.push("theta must lie in [0.5, 1]".into());
            }
            if proposed_review_queue.triage_keys.is_empty()
                || proposed_review_queue.columns.is_empty()
            {
                problems.push("review queue needs columns and triage keys".into());
            }
        }
    }
    problems
}

fn user_prompt(f: &Finding, previous_error: Option<&str>) -> String {
    let mut v = json!({
        "cluster": f.cluster, "friction": f.friction, "bi_tables_touched": report::tables_touched(&f.cluster),
        "task": "Return one ProcessOptimizationReport. Format A only if fully deterministic and reversible, using only the L1 module catalog, with human_step: approve. Otherwise Format B.",
    });
    if let Some(e) = previous_error {
        v["previous_attempt_rejected_because"] = Value::String(e.to_string());
    }
    v.to_string()
}

/// Stage 3 for one finding.
pub async fn synthesize(f: &Finding, inference: &Inference, root: &Path) -> Synthesis {
    let theta = inference.routing.accept;
    if inference.system2.enabled() {
        let prefix = matchpay_ontology::prompt::system_prefix(&MODULES);
        let schema = report::output_schema();
        let mut error: Option<String> = None;
        let mut thinking = String::new();
        for attempt in 1..=2u32 {
            match inference
                .system2
                .complete_json(
                    &prefix,
                    &user_prompt(f, error.as_deref()),
                    "ProcessOptimizationReport",
                    &schema,
                )
                .await
            {
                Ok(c) => {
                    thinking = c.thinking;
                    match serde_json::from_value::<ProcessOptimizationReport>(c.output) {
                        Ok(mut r) => {
                            let problems = validate_report(&mut r, f, root);
                            if problems.is_empty() {
                                return Synthesis {
                                    report: r,
                                    thinking,
                                    decided_by: "system2".into(),
                                    attempts: attempt,
                                    validation: vec![],
                                };
                            }
                            if attempt == 2 {
                                // Downgrade: keep the model's report for engineer review, never activatable.
                                return Synthesis {
                                    report: r,
                                    thinking,
                                    decided_by: "system2".into(),
                                    attempts: attempt,
                                    validation: problems,
                                };
                            }
                            error = Some(problems.join("; "));
                        }
                        Err(e) => error = Some(format!("schema: {e}")),
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "System 2 unavailable; deterministic report");
                    break;
                }
            }
        }
        let mut r = report::deterministic(&f.cluster, &f.friction, theta);
        let mut validation = validate_report(&mut r, f, root);
        if let Some(e) = error {
            validation.insert(0, format!("System 2 output rejected: {e}"));
        }
        return Synthesis {
            report: r,
            thinking,
            decided_by: "rules".into(),
            attempts: 2,
            validation,
        };
    }
    let mut r = report::deterministic(&f.cluster, &f.friction, theta);
    let validation = validate_report(&mut r, f, root);
    Synthesis {
        report: r,
        thinking: String::new(),
        decided_by: "rules".into(),
        attempts: 0,
        validation,
    }
}
