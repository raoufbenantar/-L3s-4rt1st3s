//! Gate end to end on a copy of the demo inbox plus a log and a SQLite journal: header-only
//! scan, classification and routing, signed manifest, kill switch, System 1 escalation through a
//! mock, and lazy connector polling for an approved source only.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::routing::post;
use axum::{Json, Router};
use matchpay_collect::{Allowlist, RawRecordEnvelope};
use matchpay_core::platform::{GateConfig, InferenceConfig};
use matchpay_gate::supervisor::{connector_for, sync_once, target_for, EnvelopeSink};
use matchpay_gate::{scan, ConnectorSupervisor, FollowUp};
use matchpay_inference::Inference;
use serde_json::{json, Value};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()));
        } else {
            std::fs::copy(&p, to.join(e.file_name())).unwrap();
        }
    }
}

fn fixture(name: &str) -> (PathBuf, Allowlist) {
    let root = std::env::temp_dir().join(format!("mp-gate-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let inbox = root.join("inbox");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/inbox"),
        &inbox,
    );
    std::fs::create_dir_all(inbox.join("Logs")).unwrap();
    let mut log = String::new();
    for i in 0..50 {
        log.push_str(&format!("2026-11-05 09:{:02}:00,000 4242 INFO demo odoo.addons.account.models: account.payment {i} posted password=x\n", i % 60));
    }
    std::fs::write(inbox.join("Logs/odoo-server.log"), log).unwrap();
    {
        let db = rusqlite::Connection::open(inbox.join("Logs/caisse.sqlite")).unwrap();
        db.execute_batch("CREATE TABLE journal (horodatage TEXT, utilisateur TEXT, operation TEXT, montant TEXT);
            INSERT INTO journal VALUES ('2026-11-05T09:00:00','caissier','encaissement','1500,00');").unwrap();
    }
    std::fs::write(
        root.join("sources.yaml"),
        "enabled: true\nroots: [inbox]\nmax_depth: 4\nmax_files: 500\nmax_bytes: 50000000\n",
    )
    .unwrap();
    let allow = Allowlist::new(root.clone(), root.join("sources.yaml")).with_roots_env(None);
    (root, allow)
}

fn off() -> Arc<Inference> {
    Inference::new(&InferenceConfig::default())
}

#[tokio::test]
async fn scan_is_header_only_classified_routed_and_signed() {
    let (_root, allow) = fixture("scan");
    let started = Instant::now();
    let out = scan(&allow, &GateConfig::default(), &off(), "srv-01", |_| None)
        .await
        .unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "gate scans in < 5 s"
    );
    let by_name = |n: &str| {
        out.decisions
            .iter()
            .find(|d| d.row.location.contains(n))
            .unwrap_or_else(|| panic!("{n}"))
    };
    let stmt = by_name("releve_novembre_2026.csv");
    assert_eq!(
        (stmt.row.source_class.as_str(), stmt.row.route.as_str()),
        ("bank_statement", "accept")
    );
    assert!(stmt.ingestible && stmt.follow_up.is_none());
    assert_eq!(by_name("clients.csv").row.source_class, "customer_master");
    let log = by_name("odoo-server.log");
    assert_eq!(
        (
            log.row.source_class.as_str(),
            log.row.connector_kind.as_str()
        ),
        ("erp_event_log", "log_tailer")
    );
    assert!(by_name("caisse.sqlite#journal").row.connector_kind == "sqlite_journal");
    let pdf = by_name("releve_octobre_2026.pdf");
    assert_eq!(
        pdf.row.route, "human",
        "no OCR: documents always go to a human"
    );
    for d in &out.decisions {
        let read = d
            .row
            .detail
            .get("bytes_read")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        assert!(read <= 2048, "{} read {read} bytes", d.row.location);
        assert!(!d.row.approved, "nothing is approved by the scan");
    }
    let mut m = out.manifest;
    assert_eq!(m.ports.len(), 4);
    m.sign(b"key").unwrap();
    assert!(m.verify(b"key").is_ok());
}

#[tokio::test]
async fn kill_switch_stops_the_probe() {
    let (_root, allow) = fixture("kill");
    allow.set_enabled(false, "admin").unwrap();
    assert!(
        scan(&allow, &GateConfig::default(), &off(), "srv", |_| None)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn system1_mid_confidence_becomes_an_escalation() {
    let app = Router::new().route(
        "/v1/systemone",
        post(|Json(_): Json<Value>| async {
            Json(
                json!({"answers": {"source_class": {"value": "ar_invoices", "confidence": 0.7},
                "contains_restricted_pii": {"value": false, "confidence": 0.9}}}),
            )
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut cfg = InferenceConfig::default();
    cfg.system1.enabled = true;
    cfg.system1.url = format!("http://{addr}");
    let (_root, allow) = fixture("s1");
    let out = scan(
        &allow,
        &GateConfig::default(),
        &Inference::new(&cfg),
        "srv",
        |_| None,
    )
    .await
    .unwrap();
    let budget = out
        .decisions
        .iter()
        .find(|d| d.row.location.ends_with("budget_2026.xlsx"))
        .unwrap();
    assert_eq!(
        (budget.row.decided_by.as_str(), budget.row.route.as_str()),
        ("model", "escalate")
    );
    assert!(matches!(budget.follow_up, Some(FollowUp::Escalate(_))));
    let exact = out
        .decisions
        .iter()
        .find(|d| d.row.location.ends_with("clients.csv"))
        .unwrap();
    assert_eq!(
        exact.row.decided_by, "rules",
        "exact loader hits never reach System 1"
    );
}

#[derive(Default)]
struct MemSink {
    approved: Mutex<Vec<String>>,
    cursor: Mutex<Option<String>>,
    staged: Mutex<Vec<RawRecordEnvelope>>,
}

impl EnvelopeSink for MemSink {
    fn allowed(&self, id: &str) -> bool {
        self.approved.lock().unwrap().iter().any(|a| a == id)
    }
    fn cursor(&self, _: &str) -> Option<String> {
        self.cursor.lock().unwrap().clone()
    }
    fn accept(
        &self,
        _: &str,
        batch: Vec<RawRecordEnvelope>,
        cursor: Option<String>,
    ) -> Result<usize, String> {
        let n = batch.len();
        self.staged.lock().unwrap().extend(batch);
        *self.cursor.lock().unwrap() = cursor;
        Ok(n)
    }
}

#[tokio::test]
async fn only_approved_sources_are_polled() {
    let (root, _allow) = fixture("sup");
    let log = root.join("inbox/Logs/odoo-server.log");
    let target = target_for(
        "src-log",
        "log_tailer",
        log.to_str().unwrap(),
        "srv",
        Value::Null,
    );
    let sink = Arc::new(MemSink::default());
    let conn = connector_for("log_tailer").unwrap();
    assert_eq!(
        sync_once(conn.as_ref(), &target, sink.as_ref(), 10, 100)
            .await
            .unwrap(),
        0,
        "not approved: zero bytes ingested"
    );
    sink.approved.lock().unwrap().push("src-log".into());
    assert_eq!(
        sync_once(conn.as_ref(), &target, sink.as_ref(), 10, 100)
            .await
            .unwrap(),
        50
    );
    assert!(!sink.staged.lock().unwrap()[0]
        .payload_json
        .to_string()
        .contains("password=x"));
    let sup = ConnectorSupervisor::default();
    assert!(sup.active().is_empty(), "idle: no tasks");
    let sink2: Arc<dyn EnvelopeSink> = sink.clone();
    assert!(sup.activate("log_tailer", target, sink2, Duration::from_millis(20)));
    assert_eq!(sup.active().len(), 1);
    assert_eq!(sup.stop_all(), 1);
    assert!(sup.active().is_empty());
}
