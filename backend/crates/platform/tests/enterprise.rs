//! Enterprise tables: idempotent staging, schema cache, crosswalk, OCEL events, job queue,
//! reports, shadow runs and consent.

use matchpay_platform::{
    CrosswalkLink, EnvelopeRow, JobOutcome, MappingRow, PlatformRepository, ProcessEvent,
    ReportRow, SourceRow, Store,
};
use serde_json::json;

fn envelope(hash: &str, status: &str, at: &str) -> EnvelopeRow {
    EnvelopeRow {
        envelope_id: format!("e-{hash}"),
        source_id: "s1".into(),
        host_id: "srv".into(),
        connector_kind: "tabular_fs".into(),
        observed_at: at.into(),
        content_hash: hash.into(),
        cursor_ref: "f.csv:2".into(),
        payload: json!({"a": 1}),
        routing_status: status.into(),
        target_table: String::new(),
        confidence: 0.0,
    }
}

#[test]
fn staging_is_idempotent_and_ttl_purges_only_verified() {
    let s = Store::open_in_memory().unwrap();
    assert!(s
        .insert_envelope(&envelope("h1", "mapped", "2000-01-01T00:00:00"))
        .unwrap());
    assert!(
        !s.insert_envelope(&envelope("h1", "mapped", "2000-01-01T00:00:00"))
            .unwrap(),
        "same content hash"
    );
    assert!(s
        .insert_envelope(&envelope("h2", "staged", "2000-01-01T00:00:00"))
        .unwrap());
    assert!(s
        .insert_envelope(&envelope("h3", "mapped", "2999-01-01T00:00:00"))
        .unwrap());
    assert_eq!(s.purge_envelopes(30).unwrap(), 1);
    assert_eq!(s.count("raw_record_envelopes").unwrap(), 2);
    assert_eq!(
        s.route_envelopes("s1", "mapped", "dim_customer", 0.9)
            .unwrap(),
        1
    );
}

#[test]
fn sources_keep_admin_decisions_and_approval() {
    let s = Store::open_in_memory().unwrap();
    let mut src = SourceRow {
        source_id: "s1".into(),
        connector_kind: "tabular_fs".into(),
        location: "data/inbox/x.csv".into(),
        source_class: "noise".into(),
        confidence: 0.3,
        route: "human".into(),
        decided_by: "rules".into(),
        field_map: json!({}),
        detail: json!({}),
        ..SourceRow::default()
    };
    s.upsert_source(&src).unwrap();
    assert!(s
        .remap_source(
            "s1",
            "customer_master",
            "dim_customer",
            &json!({"name": "Nom"}),
            "admin"
        )
        .unwrap());
    assert!(s.set_source_approved("s1", true, "admin").unwrap());
    src.source_class = "noise".into();
    s.upsert_source(&src).unwrap();
    let got = s.source("s1").unwrap().unwrap();
    assert_eq!(
        (
            got.source_class.as_str(),
            got.decided_by.as_str(),
            got.approved
        ),
        ("customer_master", "admin", true)
    );
    assert_eq!(got.confidence, 1.0);
    s.advance_cursor("s1", "row:10", 10).unwrap();
    assert_eq!(s.source("s1").unwrap().unwrap().records, 10);
}

#[test]
fn schema_cache_and_crosswalk() {
    let s = Store::open_in_memory().unwrap();
    assert!(s.cached_mapping("sig").unwrap().is_none());
    s.put_mapping(&MappingRow {
        schema_signature: "sig".into(),
        target_table: "dim_customer".into(),
        concept: "customer_master".into(),
        field_map: json!({"name": "Nom"}),
        confidence: 0.93,
        decided_by: "rules".into(),
        created_at: String::new(),
    })
    .unwrap();
    assert_eq!(
        s.cached_mapping("sig").unwrap().unwrap().concept,
        "customer_master"
    );
    let odoo = CrosswalkLink {
        canonical_key: "C001",
        entity_type: "customer",
        source_system: "odoo",
        native_id: "42",
        method: "skeleton",
        confidence: 0.97,
        verified_by: "system",
    };
    assert!(s.crosswalk_link(&odoo).unwrap());
    assert!(!s.crosswalk_link(&odoo).unwrap(), "insert-only");
    let excel = CrosswalkLink {
        source_system: "excel",
        native_id: "BENALI",
        method: "name_key",
        confidence: 0.9,
        verified_by: "comptable",
        ..odoo
    };
    assert!(s.crosswalk_link(&excel).unwrap());
    assert_eq!(s.crosswalk("C001").unwrap().len(), 2);
}

#[test]
fn ocel_events_link_many_objects_once() {
    let s = Store::open_in_memory().unwrap();
    let e = ProcessEvent {
        event_id: "ev1".into(),
        actor_role: "comptable".into(),
        activity: "odoo_payment_form_save".into(),
        ts: "2026-11-02T09:26:00".into(),
        objects: vec![
            ("INV-1".into(), "invoice".into(), "closes".into()),
            ("INV-2".into(), "invoice".into(), "closes".into()),
            ("PAY-9".into(), "payment".into(), "creates".into()),
        ],
        ..ProcessEvent::default()
    };
    assert!(s.insert_event(&e).unwrap());
    assert!(!s.insert_event(&e).unwrap());
    let got = s.events_since("2026-11-01").unwrap();
    assert_eq!(
        got.len(),
        1,
        "convergence: one payment event, not one per invoice"
    );
    assert_eq!(got[0].objects.len(), 3);
    assert_eq!(s.count("ocel_object").unwrap(), 3);
}

#[test]
fn job_queue_lifecycle() {
    let s = Store::open_in_memory().unwrap();
    let a = s
        .enqueue_job("escalation", &json!({"source_id": "s1"}))
        .unwrap();
    let b = s.enqueue_job("process_report", &json!({})).unwrap();
    let claimed = s.claim_job().unwrap().unwrap();
    assert_eq!(
        (
            claimed.job_id.as_str(),
            claimed.status.as_str(),
            claimed.attempts
        ),
        (a.as_str(), "running", 1)
    );
    s.finish_job(
        &a,
        &JobOutcome {
            status: "ready",
            output: &json!({"x": 1}),
            thinking: "thought",
            validation_ok: true,
            error: "",
            decided_by: "system2",
        },
    )
    .unwrap();
    let done = s.job(&a).unwrap().unwrap();
    assert!(done.validation_ok && done.thinking_trace == "thought" && done.status == "ready");
    assert_eq!(s.claim_job().unwrap().unwrap().job_id, b);
    assert!(s.claim_job().unwrap().is_none());
    assert_eq!(s.jobs(10).unwrap().len(), 2);
}

#[test]
fn reports_shadow_and_consent() {
    let s = Store::open_in_memory().unwrap();
    s.save_report(&ReportRow {
        report_id: "r1".into(),
        format: "fully_automatable".into(),
        process_name: "p".into(),
        cluster_id: "c".into(),
        waste_hours_mo: 12.5,
        payload: json!({}),
        status: "proposed".into(),
        created_at: String::new(),
        activated_by: String::new(),
        activated_at: String::new(),
        shadow_until: String::new(),
        pipeline_path: String::new(),
    })
    .unwrap();
    assert!(s
        .set_report_state(
            "r1",
            "shadow",
            "admin",
            "2026-12-18T00:00:00",
            "data/generated/processes/p.yaml"
        )
        .unwrap());
    s.record_shadow("r1", 40, 0, 0, &json!({})).unwrap();
    s.record_shadow("r1", 35, 1, 0, &json!({})).unwrap();
    let sum = s.shadow_summary("r1").unwrap();
    assert_eq!((sum.runs, sum.compared, sum.divergences), (2, 75, 1));
    assert!(!s.has_consent("pc-07").unwrap());
    s.grant_consent("pc-07", "poste comptable 1", "admin")
        .unwrap();
    assert!(s.has_consent("pc-07").unwrap());
    assert!(s.revoke_consent("pc-07").unwrap());
    assert!(!s.has_consent("pc-07").unwrap());
}
