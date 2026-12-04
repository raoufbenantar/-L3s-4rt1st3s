//! `/api/demo/proof` on the synthetic demo set matches the Python reference figures.

use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::Request;
use axum::Router;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

async fn call(app: &Router, method: &str, uri: &str, body: Option<Value>) -> Value {
    let b = Request::builder().method(method).uri(uri);
    let req = match body {
        Some(v) => b
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => b.body(Body::empty()).unwrap(),
    };
    let res = app.clone().oneshot(req).await.unwrap();
    serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes())
        .unwrap_or(Value::Null)
}

#[tokio::test]
async fn proof_matches_python_reference_on_demo() {
    let db = std::env::temp_dir().join(format!("mp-proof-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&db);
    let app = matchpay_server::app(root(), db).unwrap();
    let empty = call(&app, "GET", "/api/demo/proof", None).await;
    assert_eq!(
        (empty["payments"].as_u64(), &empty["truth"]),
        (Some(0), &Value::Null)
    );
    call(&app, "POST", "/api/import/demo/demo", None).await;
    call(&app, "POST", "/api/run", Some(json!({"user": "comptable"}))).await;
    let p = call(&app, "GET", "/api/demo/proof", None).await;
    assert_eq!(p["payments"], 400);
    assert_eq!(p["rule_only"], json!({"lines": 120, "da": 79323500.0}));
    assert_eq!(p["matchpay"]["proposed"], 392);
    assert_eq!(p["matchpay"]["confident"], 310);
    assert_eq!(p["truth"]["confident"], json!({"n": 310, "correct": 309}));
    assert_eq!(p["truth"]["review_top"], json!({"n": 82, "correct": 60}));
    assert_eq!(p["truth"]["rule"], json!({"n": 120, "correct": 120}));
}
