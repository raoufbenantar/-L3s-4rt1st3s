//! System 1 / System 2 clients against mock LAN servers on 127.0.0.1.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use matchpay_core::platform::{BreakerConfig, InferenceConfig, System1Config, System2Config};
use matchpay_inference::{
    DecisionRoute, DecisionSource, Inference, InferenceError, Question, Request, System1, System2,
};
use serde_json::{json, Value};

#[derive(Clone)]
struct Mock {
    hits: Arc<AtomicUsize>,
    warm: Arc<AtomicUsize>,
    delay_ms: u64,
    status: StatusCode,
    reply: Value,
}

async fn decide(State(m): State<Mock>, Json(_req): Json<Value>) -> (StatusCode, Json<Value>) {
    m.hits.fetch_add(1, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(m.delay_ms)).await;
    (m.status, Json(m.reply.clone()))
}

async fn warmup(State(m): State<Mock>) -> Json<Value> {
    m.warm.fetch_add(1, Ordering::SeqCst);
    Json(json!({"ok": true}))
}

async fn serve(delay_ms: u64, status: StatusCode, reply: Value) -> (String, Mock) {
    let mock = Mock {
        hits: Arc::default(),
        warm: Arc::default(),
        delay_ms,
        status,
        reply,
    };
    let app = Router::new()
        .route("/v1/systemone", post(decide))
        .route("/v1/chat/completions", post(decide))
        .route("/v1/warmup", post(warmup))
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), mock)
}

fn s1(url: &str, timeout_ms: u64, failures: u32) -> Arc<System1> {
    System1::new(
        System1Config {
            enabled: true,
            url: url.into(),
            timeout_ms,
            ..System1Config::default()
        },
        BreakerConfig {
            failures,
            cooldown_ms: 60_000,
        },
    )
}

fn request(input: &str) -> Request {
    Request {
        input: input.into(),
        questions: vec![
            Question::choice(
                "source_class",
                &["bank_statement", "customer_master", "noise"],
            ),
            Question::boolean("contains_restricted_pii"),
        ],
    }
}

fn reply(class: &str, p: f64) -> Value {
    json!({"answers": {
        "source_class": {"value": class, "confidence": p},
        "contains_restricted_pii": {"value": false, "confidence": 0.97}
    }})
}

#[tokio::test]
async fn typed_answer_routes_and_is_cached() {
    let (url, mock) = serve(0, StatusCode::OK, reply("customer_master", 0.91)).await;
    let client = s1(&url, 2000, 3);
    client.warmup().await.unwrap();
    assert_eq!(mock.warm.load(Ordering::SeqCst), 1);
    let d = client
        .decide(&request(
            "FILE: clients.xlsx | COLS: CodeClient, RaisonSociale",
        ))
        .await
        .unwrap();
    assert_eq!(d.source, DecisionSource::Model);
    let a = d.get("source_class").unwrap();
    assert_eq!(a.label(), "customer_master");
    let inf = Inference::new(&InferenceConfig::default());
    assert_eq!(inf.route(a.confidence), DecisionRoute::Accept);
    // Same input modulo case/whitespace: served from RAM.
    let again = client
        .decide(&request(
            "file: clients.xlsx |  COLS: codeclient, raisonsociale",
        ))
        .await
        .unwrap();
    assert_eq!(again.source, DecisionSource::Cache);
    assert_eq!(mock.hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn identical_concurrent_questions_share_one_call() {
    let (url, mock) = serve(60, StatusCode::OK, reply("bank_statement", 0.7)).await;
    let client = s1(&url, 2000, 3);
    let reqs: Vec<Request> = (0..8).map(|_| request("FILE: releve.csv")).collect();
    let out = client.decide_many(&reqs).await;
    assert!(out
        .iter()
        .all(|r| r.as_ref().is_ok_and(|d| d.get("source_class").is_some())));
    assert_eq!(mock.hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn inadmissible_choice_is_rejected_and_falls_back() {
    let (url, _mock) = serve(0, StatusCode::OK, reply("payroll", 0.99)).await;
    let client = s1(&url, 2000, 3);
    let req = request("FILE: x.csv");
    assert!(matches!(
        client.decide(&req).await,
        Err(InferenceError::Contract(_))
    ));
    let fb = client
        .decide_or(&req, || {
            matchpay_inference::system1::rules_decision([(
                "source_class".to_string(),
                json!("noise"),
                0.4,
            )])
        })
        .await;
    assert_eq!(fb.source, DecisionSource::Rules);
}

#[tokio::test]
async fn timeout_then_breaker_stops_network_calls() {
    let (url, mock) = serve(300, StatusCode::OK, reply("noise", 0.9)).await;
    let client = s1(&url, 50, 2);
    for i in 0..2 {
        let e = client.decide(&request(&format!("t{i}"))).await.unwrap_err();
        assert!(matches!(e, InferenceError::Timeout(50)), "{e}");
    }
    let e = client.decide(&request("t3")).await.unwrap_err();
    assert!(matches!(e, InferenceError::Unavailable(_)));
    assert_eq!(client.network_calls(), 2, "open breaker makes no call");
    assert_eq!(mock.hits.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn server_errors_count_as_failures() {
    let (url, _mock) = serve(
        0,
        StatusCode::INTERNAL_SERVER_ERROR,
        json!({"error": "oom"}),
    )
    .await;
    let client = s1(&url, 1000, 3);
    assert!(matches!(
        client.decide(&request("e")).await,
        Err(InferenceError::Status { status: 500, .. })
    ));
}

#[tokio::test]
async fn disabled_tiers_never_touch_the_network() {
    let off = System1::new(System1Config::default(), BreakerConfig::default());
    assert!(matches!(
        off.decide(&request("x")).await,
        Err(InferenceError::Disabled(_))
    ));
    assert_eq!(off.network_calls(), 0);
    let s2 = System2::new(System2Config::default(), BreakerConfig::default());
    assert!(matches!(
        s2.complete_json("p", "u", "S", &json!({})).await,
        Err(InferenceError::Disabled(_))
    ));
}

#[tokio::test]
async fn system2_returns_structured_output_and_reasoning() {
    let completion = json!({"choices": [{"finish_reason": "stop", "message": {
        "content": "{\"format\":\"hitl_optimizable\"}", "reasoning_content": "411 vs 512"}}]});
    let (url, mock) = serve(0, StatusCode::OK, completion).await;
    let s2 = System2::new(
        System2Config {
            enabled: true,
            url,
            ..System2Config::default()
        },
        BreakerConfig::default(),
    );
    let c = s2
        .complete_json("PREFIX", "cluster", "Report", &json!({"type": "object"}))
        .await
        .unwrap();
    assert_eq!(c.output["format"], "hitl_optimizable");
    assert_eq!(c.thinking, "411 vs 512");
    assert_eq!(mock.hits.load(Ordering::SeqCst), 1);
}
