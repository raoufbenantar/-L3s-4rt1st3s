//! Process agent end to end: OCEL events → traces → clusters → friction → Format A/B, with the
//! real dry run through the runner, and System 2 retry/downgrade against a mock.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::routing::post;
use axum::{Json, Router};
use matchpay_core::platform::{InferenceConfig, ProcessAgentConfig};
use matchpay_inference::Inference;
use matchpay_platform::ProcessEvent;
use matchpay_process_agent::{analyze, synthesize, validate, ProcessOptimizationReport};
use serde_json::{json, Value};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

// Fixture builder: one positional argument per event field keeps the scenario table readable.
#[allow(clippy::too_many_arguments)]
fn ev(
    id: String,
    actor: &str,
    ts: String,
    app: &str,
    act: &str,
    kind: &str,
    inv: Option<String>,
    clicks: i64,
) -> ProcessEvent {
    ProcessEvent {
        event_id: id,
        actor_role: actor.into(),
        app_name: app.into(),
        activity: act.into(),
        action_type: kind.into(),
        entity_key: inv.clone().unwrap_or_default(),
        ts,
        clicks,
        duration_ms: 40_000,
        objects: inv
            .map(|i| vec![(i, "invoice".to_string(), "refers_to".to_string())])
            .unwrap_or_default(),
        ..ProcessEvent::default()
    }
}

/// 40 runs of two workflows over 30 days.
fn events() -> Vec<ProcessEvent> {
    let mut out = Vec::new();
    for d in 0..40 {
        let day = format!("2026-11-{:02}", 1 + d % 28);
        let inv = format!("2026-{:04}", d + 1);
        let shift = (d / 28) as u32 * 2;
        let t = |h: u32, m: u32| format!("{day}T{:02}:{m:02}:00", h + shift);
        // Deterministic re-entry of an invoice reference into the ERP payment form.
        out.push(ev(
            format!("a{d}-1"),
            "comptable",
            t(9, 0),
            "excel",
            "copier reference facture",
            "copy",
            Some(inv.clone()),
            3,
        ));
        out.push(ev(
            format!("a{d}-2"),
            "comptable",
            t(9, 2),
            "odoo",
            "coller dans odoo paiement",
            "paste",
            Some(inv.clone()),
            4,
        ));
        out.push(ev(
            format!("a{d}-3"),
            "comptable",
            t(9, 4),
            "odoo",
            "enregistrer paiement",
            "save",
            Some(inv),
            3,
        ));
        // Statement lookup with VLOOKUP before posting: reconciliation, money at stake.
        out.push(ev(
            format!("b{d}-1"),
            "tresorier",
            t(14, 0),
            "odoo",
            "export releve bancaire",
            "export",
            None,
            2,
        ));
        out.push(ev(
            format!("b{d}-2"),
            "tresorier",
            t(14, 3),
            "excel",
            "recherchev client par montant",
            "copy",
            None,
            14,
        ));
        out.push(ev(
            format!("b{d}-3"),
            "tresorier",
            t(14, 11),
            "odoo",
            "saisie paiement client",
            "save",
            None,
            6,
        ));
    }
    out
}

fn off() -> Arc<Inference> {
    Inference::new(&InferenceConfig::default())
}

#[tokio::test]
async fn deterministic_agent_produces_format_a_and_b() {
    let cfg = ProcessAgentConfig::default();
    let findings = analyze(&events(), &cfg, &off()).await;
    assert_eq!(
        findings.len(),
        2,
        "{:?}",
        findings.iter().map(|f| &f.cluster.name).collect::<Vec<_>>()
    );
    let reentry = findings
        .iter()
        .find(|f| f.cluster.actor_roles == ["comptable"])
        .unwrap();
    assert_eq!(reentry.friction.friction_class, "redundant_reentry");
    assert!(reentry.cluster.runs_per_month >= 10.0);
    let lookup = findings
        .iter()
        .find(|f| f.cluster.actor_roles == ["tresorier"])
        .unwrap();
    assert_eq!(lookup.friction.friction_class, "manual_reconciliation");
    assert!(lookup.friction.consequence_risk >= 0.5);

    let a = synthesize(reentry, &off(), &root()).await;
    match &a.report {
        ProcessOptimizationReport::FullyAutomatable {
            dry_run_passed,
            generated_yaml_pipeline,
            detected_clicks_eliminated_per_run,
            ..
        } => {
            assert!(*dry_run_passed, "{:?}", a.validation);
            assert!(
                generated_yaml_pipeline.contains("match_rules")
                    && generated_yaml_pipeline.contains("human_step: approve")
            );
            assert_eq!(*detected_clicks_eliminated_per_run, 9);
        }
        other => panic!("expected Format A, got {other:?}"),
    }
    let b = synthesize(lookup, &off(), &root()).await;
    match &b.report {
        ProcessOptimizationReport::HitlOptimizable {
            current_clicks_per_run,
            optimized_clicks_per_run,
            proposed_review_queue,
            ..
        } => {
            assert_eq!(*current_clicks_per_run, 22);
            assert!(*optimized_clicks_per_run <= 22 * 3 / 10, "cut 70-90 %");
            assert_eq!(proposed_review_queue.triage_keys, ["J", "K", "A", "R"]);
        }
        other => panic!("expected Format B, got {other:?}"),
    }
    assert!(b.validation.is_empty() && a.validation.is_empty());
}

#[test]
fn validator_refuses_unsafe_pipelines() {
    let ok = "name: p1\nsteps: [classify_line, match_rules]\nhuman_step: approve\n";
    assert!(validate::parse(ok).is_ok());
    assert!(validate::parse("name: p1\nsteps: [shell_exec]\nhuman_step: approve\n").is_err());
    assert!(
        validate::parse("name: p1\nsteps: [match_rules]\n").is_err(),
        "silent automation refused"
    );
    assert!(
        validate::parse("name: p1\nsteps: [match_rules]\nhuman_step: approve\ncommand: rm\n")
            .is_err()
    );
    assert!(validate::parse("name: ../x\nsteps: [match_rules]\nhuman_step: approve\n").is_err());
    let bad_order = validate::dry_run(
        &root(),
        "name: p2\nafter: bank_match\nsteps: [detect_cheque_events]\nhuman_step: approve\n",
    );
    assert!(bad_order.passed, "{}", bad_order.error);
}

async fn mock_system2(replies: Vec<Value>) -> (String, Arc<AtomicUsize>) {
    let hits = Arc::new(AtomicUsize::new(0));
    let h = hits.clone();
    let replies = Arc::new(replies);
    let app = Router::new().route(
        "/v1/chat/completions",
        post(move |Json(_): Json<Value>| {
            let i = h.fetch_add(1, Ordering::SeqCst);
            let r = replies[i.min(replies.len() - 1)].clone();
            async move {
                Json(json!({"choices": [{"finish_reason": "stop", "message": {"content": r.to_string(), "reasoning_content": format!("attempt {i}")}}]}))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), hits)
}

fn s2(url: String) -> Arc<Inference> {
    let mut cfg = InferenceConfig::default();
    cfg.system2.enabled = true;
    cfg.system2.url = url;
    Inference::new(&cfg)
}

fn hitl(current: u32, optimized: u32) -> Value {
    json!({"format": "hitl_optimizable", "process_name": "tresorerie_lookup", "current_clicks_per_run": current,
        "optimized_clicks_per_run": optimized, "estimated_hours_saved_per_month": 1.0, "why_human_required": "money",
        "proposed_review_queue": {"queue_name": "q", "columns": ["date"], "evidence_card": ["row"], "triage_keys": ["J","K","A","R"], "bulk_approve_min_confidence": 0.85},
        "recommended_confidence_theta": 0.85})
}

#[tokio::test]
async fn system2_gets_one_corrective_retry() {
    let (url, hits) = mock_system2(vec![hitl(5, 9), hitl(22, 4)]).await;
    let findings = analyze(&events(), &ProcessAgentConfig::default(), &off()).await;
    let lookup = findings
        .iter()
        .find(|f| f.cluster.actor_roles == ["tresorier"])
        .unwrap();
    let out = synthesize(lookup, &s2(url), &root()).await;
    assert_eq!(
        (
            out.decided_by.as_str(),
            out.attempts,
            hits.load(Ordering::SeqCst)
        ),
        ("system2", 2, 2)
    );
    assert!(out.validation.is_empty());
    assert_eq!(out.thinking, "attempt 1");
}

#[tokio::test]
async fn failing_format_a_is_downgraded_never_trusted() {
    let bad = json!({"format": "fully_automatable", "process_name": "x", "detected_clicks_eliminated_per_run": 9,
        "estimated_hours_saved_per_month": 0.5, "bi_tables_touched": ["fact_invoice"],
        "generated_yaml_pipeline": "name: x\nsteps: [post_to_erp]\nhuman_step: approve\n", "dry_run_passed": true, "rollback_strategy": "none"});
    let (url, hits) = mock_system2(vec![bad]).await;
    let findings = analyze(&events(), &ProcessAgentConfig::default(), &off()).await;
    let reentry = findings
        .iter()
        .find(|f| f.cluster.actor_roles == ["comptable"])
        .unwrap();
    let out = synthesize(reentry, &s2(url), &root()).await;
    assert_eq!(hits.load(Ordering::SeqCst), 2);
    match out.report {
        ProcessOptimizationReport::FullyAutomatable { dry_run_passed, .. } => {
            assert!(!dry_run_passed, "model's claim overwritten")
        }
        other => panic!("{other:?}"),
    }
    assert!(out.validation.iter().any(|v| v.contains("unknown module")));
}
