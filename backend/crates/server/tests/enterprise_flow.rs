//! Enterprise API end to end: gate scan → signed manifest → approval → lazy connector →
//! catalog/crosswalk → remap; consent-gated telemetry → mining → System 0 Format A report via the
//! job worker → shadow activation (written under the temp generated dir) → live refused → shadow
//! comparison; SSE stream; kill switch stops connectors.

use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use matchpay_core::platform::PlatformConfig;
use serde_json::{json, Value};
use tower::ServiceExt;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn app(tag: &str) -> (Router, PathBuf) {
    let tmp = std::env::temp_dir().join(format!("mp-ent-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let mut cfg = PlatformConfig::load(&root().join("config/platform.yaml")).unwrap();
    cfg.paths.generated_profiles = tmp.join("profiles");
    cfg.paths.generated_processes = tmp.join("processes");
    cfg.paths.manifest_key = tmp.join("manifest.key");
    cfg.telemetry.enabled = true;
    let (router, _state) = matchpay_server::app_with(root(), tmp.join("t.db"), cfg).unwrap();
    (router, tmp)
}

async fn call(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let b = Request::builder().method(method).uri(uri);
    let req = match body {
        Some(v) => b
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => b.body(Body::empty()).unwrap(),
    };
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn until(app: &Router, uri: &str, ok: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..100 {
        let (_, v) = call(app, "GET", uri, None).await;
        if ok(&v) {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timeout waiting on {uri}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gate_catalog_and_connectors() {
    let (app, tmp) = app("gate");
    let (_, ai) = call(&app, "GET", "/api/ai/status", None).await;
    assert_eq!(ai["bank_match_uses_ai"], false);
    assert_eq!(ai["inference"]["system1"]["enabled"], false);
    let (s, _) = call(
        &app,
        "POST",
        "/api/gate/approve",
        Some(json!({"source_id": "x"})),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "no approval before a scan");

    let (s, scan) = call(
        &app,
        "POST",
        "/api/gate/scan",
        Some(json!({"user": "admin"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{scan}");
    let sources = scan["manifest"]["sources"].as_array().unwrap();
    assert!(scan["manifest"]["signature"].as_str().unwrap().len() == 64);
    assert!(
        tmp.join("manifest.key").exists(),
        "key under the generated dir, not the repo"
    );
    let clients = sources.iter().find(|s| s["name"] == "clients.csv").unwrap();
    assert_eq!(
        (clients["source_class"].as_str(), clients["route"].as_str()),
        (Some("customer_master"), Some("accept"))
    );
    let (_, man) = call(&app, "GET", "/api/gate/manifest", None).await;
    assert!(
        man["running"].as_object().unwrap().is_empty(),
        "nothing runs before approval"
    );
    let (_, cat) = call(&app, "GET", "/api/catalog", None).await;
    assert_eq!(
        cat["counts"]["envelopes"], 0,
        "zero bytes ingested before approval"
    );

    let id = clients["source_id"].as_str().unwrap();
    let (s, ap) = call(
        &app,
        "POST",
        "/api/gate/approve",
        Some(json!({"source_id": id, "user": "admin"})),
    )
    .await;
    assert_eq!(
        (s, ap["connector_running"].as_bool()),
        (StatusCode::OK, Some(true)),
        "{ap}"
    );
    let cat = until(&app, "/api/catalog", |v| {
        v["counts"]["crosswalk"].as_i64().unwrap_or(0) > 0
    })
    .await;
    assert!(cat["counts"]["envelopes"].as_i64().unwrap() > 0);
    let (_, detail) = call(&app, "GET", &format!("/api/catalog/{id}"), None).await;
    assert_eq!(detail["envelopes"][0]["routing_status"], "mapped");

    let budget = sources
        .iter()
        .find(|s| s["name"] == "budget_2026.xlsx")
        .unwrap()["source_id"]
        .as_str()
        .unwrap()
        .to_string();
    let (s, rm) = call(
        &app,
        "POST",
        &format!("/api/catalog/{budget}/remap"),
        Some(json!({"source_class": "expenses", "user": "daf"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{rm}");
    assert_eq!(
        (
            rm["source"]["decided_by"].as_str(),
            rm["source"]["target_table"].as_str()
        ),
        (Some("admin"), Some("fact_expense"))
    );
    let (s, _) = call(
        &app,
        "POST",
        &format!("/api/catalog/{budget}/remap"),
        Some(json!({"source_class": "payroll"})),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let (_, off) = call(
        &app,
        "POST",
        "/api/sources/switch",
        Some(json!({"enabled": false, "user": "admin"})),
    )
    .await;
    assert_eq!(off["enabled"], false);
    let (_, man) = call(&app, "GET", "/api/gate/manifest", None).await;
    assert!(
        man["running"].as_object().unwrap().is_empty(),
        "kill switch stopped the connectors"
    );
    let (s, _) = call(&app, "POST", "/api/gate/scan", Some(json!({}))).await;
    assert_eq!(s, StatusCode::LOCKED);

    let (_, ont) = call(&app, "GET", "/api/ontology", None).await;
    assert!(ont["stored_concepts"].as_array().unwrap().len() >= 10);
    let req = Request::builder()
        .uri("/api/jobs/stream")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.headers()["content-type"], "text/event-stream");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn telemetry_mining_reports_and_shadow() {
    let (app, tmp) = app("agent");
    let ev = |host: &str,
              app_name: &str,
              d: u32,
              m: u32,
              act: &str,
              kind: &str,
              inv: &str,
              clicks: i64| {
        json!({
            "host_id": host, "actor_role": "comptable", "app_name": app_name, "action_type": kind, "activity": act,
            "entity_key": inv, "ts": format!("2026-11-{:02}T{:02}:{m:02}:00", 1 + d % 28, 9 + (d / 28) * 2),
            "clicks": clicks, "duration_ms": 40000, "keystrokes": "never stored",
        })
    };
    let mut events = Vec::new();
    for d in 0..40u32 {
        let inv = format!("FA 2026-{:04}", d + 1);
        events.push(ev(
            "pc-07",
            "EXCEL.EXE",
            d,
            0,
            "copier reference facture",
            "copy",
            &inv,
            3,
        ));
        events.push(ev(
            "pc-07",
            "odoo",
            d,
            2,
            "coller dans odoo paiement",
            "paste",
            &inv,
            4,
        ));
        events.push(ev(
            "pc-07",
            "odoo",
            d,
            4,
            "enregistrer paiement",
            "save",
            &inv,
            3,
        ));
    }
    events.push(ev("pc-07", "chrome", 0, 5, "browse", "open", "", 1));
    let (_, r) = call(
        &app,
        "POST",
        "/api/telemetry/events",
        Some(json!({"events": events})),
    )
    .await;
    assert_eq!(
        (r["accepted"].as_i64(), r["rejected"]["no_consent"].as_i64()),
        (Some(0), Some(121)),
        "{r}"
    );
    let (_, c) = call(
        &app,
        "POST",
        "/api/telemetry/consent",
        Some(json!({"host_id": "pc-07", "granted": true, "user_label": "poste compta"})),
    )
    .await;
    assert_eq!(c["consent"], true);
    let (_, r) = call(
        &app,
        "POST",
        "/api/telemetry/events",
        Some(json!({"events": events})),
    )
    .await;
    assert_eq!(
        (
            r["accepted"].as_i64(),
            r["rejected"]["app_not_allowed"].as_i64()
        ),
        (Some(120), Some(1)),
        "{r}"
    );

    let (s, mined) = call(
        &app,
        "POST",
        "/api/processes/mine",
        Some(json!({"user": "daf"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{mined}");
    assert_eq!(mined["jobs"].as_array().unwrap().len(), 1, "{mined}");
    let reports = until(&app, "/api/processes/reports", |v| {
        v["reports"].as_array().is_some_and(|a| !a.is_empty())
    })
    .await;
    let rep = &reports["reports"][0]["report"];
    assert_eq!(rep["format"], "fully_automatable");
    assert_eq!(rep["payload"]["report"]["dry_run_passed"], true);
    let id = rep["report_id"].as_str().unwrap();
    let job = until(&app, "/api/jobs", |v| v["jobs"][0]["status"] == "ready").await;
    assert_eq!(job["jobs"][0]["decided_by"], "rules");

    let (s, live) = call(
        &app,
        "POST",
        &format!("/api/processes/{id}/activate"),
        Some(json!({"action": "live"})),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT, "{live}");
    let (s, sh) = call(
        &app,
        "POST",
        &format!("/api/processes/{id}/activate"),
        Some(json!({"action": "shadow", "user": "admin"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{sh}");
    assert_eq!(sh["report"]["status"], "shadow");
    let path = sh["report"]["pipeline_path"].as_str().unwrap();
    assert!(
        path.starts_with(tmp.to_str().unwrap()),
        "generated pipelines never land in config/processes"
    );
    let (s, live) = call(
        &app,
        "POST",
        &format!("/api/processes/{id}/activate"),
        Some(json!({"action": "live"})),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT, "14-day shadow first: {live}");

    call(&app, "POST", "/api/import/demo/demo", None).await;
    call(&app, "POST", "/api/run", Some(json!({"user": "comptable"}))).await;
    let (s, ev) = call(
        &app,
        "POST",
        "/api/processes/evaluate-shadow",
        Some(json!({"user": "admin"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{ev}");
    assert_eq!(ev["results"].as_array().unwrap().len(), 1);
    assert!(!root()
        .join("config/processes")
        .read_dir()
        .unwrap()
        .any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("auto_")));
}
