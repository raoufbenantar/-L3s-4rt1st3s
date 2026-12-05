use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use chrono::NaiveDate;
use http_body_util::BodyExt;
use matchpay_core::domain::FactInvoice;
use matchpay_server::workspace::AppState;
use serde_json::{json, Value};
use std::sync::Arc;
use tower::ServiceExt;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn app_with_state() -> (Router, Arc<AppState>) {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let db = std::env::temp_dir().join(format!("matchpay_api_{}_{nonce}.db", std::process::id()));
    let state = AppState::new(root(), &db).unwrap();
    (matchpay_server::api::router(state.clone()), state)
}

fn app() -> Router {
    app_with_state().0
}

async fn response(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Vec<u8>) {
    let builder = Request::builder().method(method).uri(uri);
    let request = match body {
        Some(value) => builder
            .header("content-type", "application/json")
            .body(Body::from(value.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, bytes)
}

async fn json_response(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let (status, bytes) = response(app, method, uri, body).await;
    (
        status,
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned())),
    )
}

#[tokio::test]
async fn complete_demo_review_export_flow() {
    let (app, state) = app_with_state();
    let (status, health) = json_response(&app, "GET", "/api/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(health["external_calls"], false);
    assert_eq!(health["model"], true);
    assert_eq!(health["profiles"], json!(["generic_csv", "semicolon_fr"]));
    let (_, openapi) = json_response(&app, "GET", "/api/openapi.json", None).await;
    assert_eq!(openapi["paths"].as_object().unwrap().len(), 43);

    let (status, error) =
        json_response(&app, "POST", "/api/run", Some(json!({"user":"comptable"}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["detail"], "import a statement first");

    let (status, imported) = json_response(&app, "POST", "/api/import/demo/demo2", None).await;
    assert_eq!(status, StatusCode::OK, "{imported}");
    assert_eq!(imported["loaded"], true);
    assert_eq!(imported["profile"], "semicolon_fr");
    assert!(imported["counts"]["lines"].as_i64().unwrap() > 400);

    let (status, run) =
        json_response(&app, "POST", "/api/run", Some(json!({"user":"comptable"}))).await;
    assert_eq!(status, StatusCode::OK, "{run}");
    assert_eq!(run["payments"], 400);
    assert!(run["by_band"]["confident"].as_i64().unwrap() > 200);

    let (_, process) = json_response(&app, "GET", "/api/processes", None).await;
    assert_eq!(process["modules"].as_array().unwrap().len(), 7);
    assert_eq!(process["processes"].as_array().unwrap().len(), 2);
    assert_eq!(
        process["last_trace"].as_array().unwrap().last().unwrap()["module"],
        "verify_ledger"
    );

    let (_, rows) = json_response(&app, "GET", "/api/lines?band=review", None).await;
    let review = &rows.as_array().unwrap()[0];
    let line_id = review["line_id"].as_str().unwrap();
    let (_, detail) = json_response(&app, "GET", &format!("/api/lines/{line_id}"), None).await;
    let customer_key = detail["candidates"][0]["customer_key"].as_str().unwrap();
    let invoice = detail["open_invoices"][customer_key]
        .as_array()
        .unwrap()
        .iter()
        .find(|invoice| invoice["available"].as_f64().unwrap() > 0.0)
        .unwrap();
    let invoice_no = invoice["invoice_no"].as_str().unwrap();
    let amount = invoice["available"]
        .as_f64()
        .unwrap()
        .min(review["amount"].as_f64().unwrap());
    let change = json!({
        "action": "change", "user": "comptable", "customer_key": customer_key,
        "allocations": [{"invoice_no": invoice_no, "amount": amount}], "note": "API test"
    });
    let (status, changed) = json_response(
        &app,
        "POST",
        &format!("/api/lines/{line_id}/decision"),
        Some(change.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["status"], "changed");
    assert_eq!(changed["method"], "human");

    // Duplicate IDs must not each pass the individual residual check and over-commit I2.
    let (_, before_duplicate) =
        json_response(&app, "GET", &format!("/api/lines/{line_id}"), None).await;
    let duplicate = json!({
        "action": "change", "user": "comptable", "customer_key": customer_key,
        "allocations": [
            {"invoice_no": invoice_no, "amount": amount},
            {"invoice_no": invoice_no, "amount": amount}
        ]
    });
    let (status, _) = json_response(
        &app,
        "POST",
        &format!("/api/lines/{line_id}/decision"),
        Some(duplicate),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, after_duplicate) =
        json_response(&app, "GET", &format!("/api/lines/{line_id}"), None).await;
    assert_eq!(after_duplicate["status"], before_duplicate["status"]);
    assert_eq!(
        after_duplicate["allocations"],
        before_duplicate["allocations"]
    );

    // I6 also guards human corrections; automatic allocation is not the only write path.
    state.workspace().invoices.push(FactInvoice {
        invoice_no: "FUTURE-REJECT".into(),
        customer_key: customer_key.to_string(),
        date: NaiveDate::from_ymd_opt(2099, 1, 1).unwrap(),
        due_date: NaiveDate::from_ymd_opt(2099, 1, 1).unwrap(),
        amount: 100,
        residual: 100,
        status: "open".into(),
    });
    let future_change = json!({
        "action": "change", "user": "comptable", "customer_key": customer_key,
        "allocations": [{"invoice_no": "FUTURE-REJECT", "amount": 1.0}]
    });
    let (status, future_error) = json_response(
        &app,
        "POST",
        &format!("/api/lines/{line_id}/decision"),
        Some(future_change),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(future_error["detail"]
        .as_str()
        .unwrap()
        .contains("after the payment"));
    state
        .workspace()
        .invoices
        .retain(|invoice| invoice.invoice_no != "FUTURE-REJECT");

    let mut excessive = change;
    excessive["allocations"][0]["amount"] = json!(invoice["available"].as_f64().unwrap() + 1e9);
    let (status, _) = json_response(
        &app,
        "POST",
        &format!("/api/lines/{line_id}/decision"),
        Some(excessive),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, bulk) = json_response(
        &app,
        "POST",
        "/api/approve-bulk",
        Some(json!({"band":"confident", "user":"comptable"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(bulk["approved"].as_i64().unwrap() > 200);
    let (status, csv) = response(&app, "GET", "/api/export/odoo_payments.csv", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(csv.starts_with(b"\xef\xbb\xbf"));
    let csv = String::from_utf8(csv).unwrap();
    assert!(csv.lines().count() > 200);
    assert!(csv.contains("partner_id"));

    let (_, events) = json_response(&app, "GET", "/api/lines?band=event", None).await;
    let event_id = events.as_array().unwrap()[0]["line_id"].as_str().unwrap();
    let (status, approved_event) = json_response(
        &app,
        "POST",
        &format!("/api/lines/{event_id}/decision"),
        Some(json!({
            "action":"approve", "user":"comptable"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{approved_event}");
    let (status, reversals) = response(&app, "GET", "/api/export/cheque_reversals.csv", None).await;
    assert_eq!(status, StatusCode::OK);
    let reversals = String::from_utf8(reversals).unwrap();
    assert!(reversals.contains("411 Clients"));
    assert!(reversals.contains("512 Banque"));

    let (status, statement) =
        response(&app, "GET", "/api/export/matched_statement.csv", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(String::from_utf8(statement).unwrap().contains("source_row"));
    let (status, money) = response(&app, "GET", "/api/export/money_ledger.csv", None).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&money)
    );
    assert!(String::from_utf8(money).unwrap().contains("INVARIANTS,,OK"));

    let (_, ledger) = json_response(&app, "GET", "/api/ledger?detail=true", None).await;
    assert_eq!(ledger["ok"], true);
    assert!(ledger["invoices"].is_array());
    let (_, quality) = json_response(&app, "GET", "/api/quality", None).await;
    assert_eq!(quality["lineage"].as_array().unwrap().len(), 1);
    let (_, audit) = json_response(&app, "GET", "/api/audit", None).await;
    assert!(audit
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["action"] == "decision:change"));
    assert!(audit
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["action"] == "export"));
    let (_, results) = json_response(&app, "GET", "/api/results", None).await;
    assert!(results["systems"]["MatchPay model"].is_object());

    let (status, _) = json_response(
        &app,
        "POST",
        "/api/sources/switch",
        Some(json!({"enabled":false,"user":"admin"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, disabled) = json_response(&app, "GET", "/api/sources/scan", None).await;
    assert_eq!(status, StatusCode::LOCKED);
    assert_eq!(
        disabled["detail"],
        "collection is switched off by the administrator"
    );
    let (status, _) = json_response(
        &app,
        "POST",
        "/api/sources/switch",
        Some(json!({"enabled":true,"user":"admin"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, scan) = json_response(&app, "GET", "/api/sources/scan", None).await;
    assert_eq!(status, StatusCode::OK, "{scan}");
    assert!(scan["candidates"].is_array());
    let approve = json!({
        "statement": scan["proposal"]["bank_statement"], "invoices": scan["proposal"]["invoices"],
        "customers": scan["proposal"]["customers"], "user": "admin"
    });
    let (status, approved_sources) =
        json_response(&app, "POST", "/api/sources/approve", Some(approve)).await;
    assert_eq!(status, StatusCode::OK, "{approved_sources}");
    assert_eq!(approved_sources["loaded"], true);
    assert!(approved_sources["source"]
        .as_str()
        .unwrap()
        .contains("SYNTHETIC inbox"));

    let (status, html) = response(&app, "GET", "/", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(String::from_utf8_lossy(&html).contains("<html"));
}

#[tokio::test]
async fn multipart_import_and_validation_errors() {
    let app = app();
    let boundary = "matchpay-test-boundary";
    let statement = "date,label,amount,reference\n2026-11-01,VIR ACME,100.00,\n";
    let invoices = "invoice_no,customer_key,date,due_date,amount,residual\n2026-0001,C1,2026-10-01,2026-11-01,100,100\n";
    let customers = "customer_key,name,aliases,ref\nC1,ACME,Acme Alger,R1\n";
    let mut body = Vec::new();
    for (name, filename, content) in [
        ("statement", "statement.csv", statement),
        ("invoices", "invoices.csv", invoices),
        ("customers", "customers.csv", customers),
    ] {
        body.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: text/csv\r\n\r\n{content}\r\n").as_bytes());
    }
    body.extend(format!("--{boundary}--\r\n").as_bytes());
    let request = Request::builder()
        .method("POST")
        .uri("/api/import")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let value: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(
        value["counts"],
        json!({"lines":1,"customers":1,"invoices":1})
    );

    let (status, error) = json_response(&app, "GET", "/api/lines/not-a-line", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error["detail"], "line not found");
    let (status, _) = json_response(
        &app,
        "POST",
        "/api/approve-bulk",
        Some(json!({"band":"review"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = json_response(&app, "GET", "/api/export/nope.csv", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
