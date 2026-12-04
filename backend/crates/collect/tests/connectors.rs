//! Connector mesh: cursors, idempotency, rotation, read-only enforcement, Odoo over a mock.

use std::sync::{Arc, Mutex};

use axum::routing::post;
use axum::{Json, Router};
use matchpay_collect::connector::log_tailer::LogTailer;
use matchpay_collect::connector::odoo::OdooJsonRpc;
use matchpay_collect::connector::sqlite_journal::SqliteJournal;
use matchpay_collect::connector::tabular::TabularFs;
use matchpay_collect::{Connector, TargetSpec};
use serde_json::{json, Value};

fn target(location: &str, options: Value) -> TargetSpec {
    TargetSpec {
        source_id: "src".into(),
        host_id: "srv".into(),
        location: location.into(),
        options,
    }
}

fn tmp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mp-conn-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn tabular_reads_incrementally_and_keeps_identical_rows() {
    let p = tmp("tab").join("clients.csv");
    std::fs::write(&p, "CodeClient;RaisonSociale;Tel\nC1;SARL BENALI;0551234567\nC1;SARL BENALI;0551234567\nC2;ETS KADER;\n").unwrap();
    let c = TabularFs { sample_rows: 5 };
    let t = target(p.to_str().unwrap(), Value::Null);
    let schema = c.describe_schema(&t).await.unwrap();
    assert_eq!(schema.columns, ["CodeClient", "RaisonSociale", "Tel"]);
    assert_eq!(schema.types, ["text", "text", "int"]);
    let (first, cur) = c.poll_batch(&t, None, 2).await.unwrap();
    assert_eq!(first.len(), 2);
    assert_ne!(
        first[0].content_hash, first[1].content_hash,
        "identical rows stay two records"
    );
    let (rest, cur2) = c.poll_batch(&t, cur.clone(), 10).await.unwrap();
    assert_eq!((rest.len(), cur2.as_deref()), (1, Some("row:3")));
    let (again, _) = c.poll_batch(&t, None, 2).await.unwrap();
    assert_eq!(
        again[0].content_hash, first[0].content_hash,
        "re-read is idempotent"
    );
}

#[tokio::test]
async fn log_tailer_scrubs_mines_and_survives_rotation() {
    let p = tmp("log").join("odoo.log");
    let line = |i: i32| {
        format!("2026-11-05 09:{:02}:00,120 4242 INFO demo odoo.addons.account: payment PAY-{i} posted by user password=s3cr3t\n", i % 60)
    };
    std::fs::write(
        &p,
        (0..5).map(line).collect::<String>() + "partial line without newline",
    )
    .unwrap();
    let c = LogTailer::default();
    let t = target(p.to_str().unwrap(), Value::Null);
    let (batch, cur) = c.poll_batch(&t, None, 100).await.unwrap();
    assert_eq!(batch.len(), 5, "incomplete last line is not consumed");
    let first = &batch[0].payload_json;
    assert_eq!(first["level"], "INFO");
    assert_eq!(first["logger"], "odoo.addons.account");
    assert!(!first.to_string().contains("s3cr3t"));
    assert_eq!(c.templates().len(), 1, "five lines, one template");
    let (none, cur2) = c.poll_batch(&t, cur.clone(), 100).await.unwrap();
    assert!(none.is_empty());
    assert_eq!(cur, cur2);
    std::fs::write(&p, line(9)).unwrap(); // rotated: shorter than the cursor
    let (rot, _) = c.poll_batch(&t, cur, 100).await.unwrap();
    assert_eq!(rot.len(), 1);
    assert_eq!(rot[0].payload_json["rotated"], true);
}

#[tokio::test]
async fn sqlite_journal_is_read_only_and_incremental() {
    let p = tmp("sq").join("journal.db");
    let _ = std::fs::remove_file(&p);
    {
        let db = rusqlite::Connection::open(&p).unwrap();
        db.execute_batch(
            "CREATE TABLE ops (ts TEXT, user TEXT, action TEXT, amount INTEGER);
            INSERT INTO ops VALUES ('2026-11-05T09:00:00','caissier','encaissement',150000),
                                  ('2026-11-05T09:05:00','caissier','annulation',NULL);",
        )
        .unwrap();
    }
    let c = SqliteJournal { sample_rows: 5 };
    let t = target(p.to_str().unwrap(), json!({"table": "ops"}));
    assert!(c.probe(&t).await.unwrap().ok);
    assert_eq!(
        c.describe_schema(&t).await.unwrap().columns,
        ["ts", "user", "action", "amount"]
    );
    let (b, cur) = c.poll_batch(&t, None, 1).await.unwrap();
    assert_eq!((b.len(), cur.as_deref()), (1, Some("rowid:1")));
    let (b2, cur2) = c.poll_batch(&t, cur, 10).await.unwrap();
    assert_eq!((b2.len(), cur2.as_deref()), (1, Some("rowid:2")));
    assert!(c
        .poll_batch(
            &target(p.to_str().unwrap(), json!({"table": "x; DROP TABLE ops"})),
            None,
            1
        )
        .await
        .is_err());
    let bad = target(p.to_str().unwrap(), json!({}));
    assert!(!c.probe(&bad).await.unwrap().ok);
}

#[tokio::test]
async fn odoo_reads_with_write_date_cursor_and_never_writes() {
    let seen: Arc<Mutex<Vec<Value>>> = Arc::default();
    let log = seen.clone();
    let app = Router::new().route(
        "/jsonrpc",
        post(move |Json(body): Json<Value>| {
            let log = log.clone();
            async move {
                log.lock().unwrap().push(body.clone());
                let method = body.pointer("/params/args/4").and_then(Value::as_str).unwrap_or("");
                let result = match (body["params"]["service"].as_str(), method) {
                    (Some("common"), _) => json!({"server_version": "17.0"}),
                    (_, "search_read") => json!([
                        {"id": 7, "write_date": "2026-11-05 09:26:00", "amount": 1250.0, "partner_id": [3, "SARL BENALI"]},
                        {"id": 8, "write_date": "2026-11-05 09:26:00", "amount": 90.0, "partner_id": [4, "ETS KADER"]}
                    ]),
                    _ => json!({}),
                };
                Json(json!({"jsonrpc": "2.0", "id": 1, "result": result}))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    std::env::set_var("MP_TEST_ODOO_KEY", "api-key");
    let c = OdooJsonRpc::default();
    let t = target(
        &format!("http://{addr}"),
        json!({"db": "demo", "uid": 2, "password_env": "MP_TEST_ODOO_KEY", "model": "account.payment"}),
    );
    assert_eq!(c.probe(&t).await.unwrap().detail, "Odoo 17.0");
    let (records, cur) = c
        .poll_batch(&t, Some("2026-11-05 09:00:00|3".into()), 50)
        .await
        .unwrap();
    assert_eq!(
        (records.len(), cur.as_deref()),
        (2, Some("2026-11-05 09:26:00|8"))
    );
    let calls = seen.lock().unwrap();
    let call = calls.last().unwrap();
    assert_eq!(call.pointer("/params/args/4"), Some(&json!("search_read")));
    assert_eq!(
        call.pointer("/params/args/5/0/1/2"),
        Some(&json!("2026-11-05 09:00:00"))
    );
    assert!(calls
        .iter()
        .all(|c| !c.to_string().contains("\"write\"") && !c.to_string().contains("\"create\"")));
}
