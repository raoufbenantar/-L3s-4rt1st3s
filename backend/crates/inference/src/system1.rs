//! System 1 client: fast typed decisions (`choice`, `score`, `bool`) with a calibrated
//! confidence and no generated prose, over `POST /v1/systemone`.
//!
//! Every answer is validated against its question (a choice must be one of the options, a score
//! lies in [0, 1]). Calls are bounded by a semaphore, memoized in an LRU cache, de-duplicated
//! while in flight, and skipped while the circuit breaker is open. Any failure is an error the
//! caller answers with its deterministic rule ([`System1::decide_or`]).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use matchpay_core::platform::{BreakerConfig, System1Config};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::{oneshot, Semaphore};

use crate::breaker::Breaker;
use crate::cache::Lru;
use crate::error::{InferenceError, Result};
use crate::http::{post_json, Endpoint};

const TIER: &str = "System 1";

/// The type of a question and its admissible answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum QuestionKind {
    /// Pick one of `options`.
    Choice {
        /// Admissible labels.
        options: Vec<String>,
    },
    /// A number in [0, 1].
    Score,
    /// True or false.
    Bool,
}

/// One typed question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    /// Answer key.
    pub id: String,
    /// Question type.
    #[serde(flatten)]
    pub kind: QuestionKind,
}

impl Question {
    /// A choice question.
    pub fn choice(id: &str, options: &[&str]) -> Self {
        Self {
            id: id.into(),
            kind: QuestionKind::Choice {
                options: options.iter().map(|s| (*s).to_string()).collect(),
            },
        }
    }

    /// A score question.
    pub fn score(id: &str) -> Self {
        Self {
            id: id.into(),
            kind: QuestionKind::Score,
        }
    }

    /// A boolean question.
    pub fn boolean(id: &str) -> Self {
        Self {
            id: id.into(),
            kind: QuestionKind::Bool,
        }
    }
}

/// A System 1 request: one input and its questions (the wire format of `/v1/systemone`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// Compact textual input (e.g. `FILE: x.xlsx | COLS: a, b`).
    pub input: String,
    /// Questions to answer.
    pub questions: Vec<Question>,
}

/// One typed answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    /// The label (choice), number (score) or boolean.
    pub value: Value,
    /// Calibrated probability of the answer, in [0, 1].
    pub confidence: f64,
}

impl Answer {
    /// The answer as a label.
    pub fn label(&self) -> &str {
        self.value.as_str().unwrap_or("")
    }

    /// The answer as a score.
    pub fn score(&self) -> f64 {
        self.value.as_f64().unwrap_or(0.0)
    }

    /// The answer as a boolean.
    pub fn flag(&self) -> bool {
        self.value.as_bool().unwrap_or(false)
    }
}

/// Who produced a decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionSource {
    /// The System 1 model.
    Model,
    /// The memo cache (an earlier model answer).
    Cache,
    /// The deterministic System 0 rule (model off, failing or breaker open).
    Rules,
}

/// Answers keyed by question id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    /// Validated answers.
    pub answers: BTreeMap<String, Answer>,
    /// Origin of the decision.
    pub source: DecisionSource,
}

impl Decision {
    /// Answer to `id`, if present.
    pub fn get(&self, id: &str) -> Option<&Answer> {
        self.answers.get(id)
    }
}

type Waiters = HashMap<String, Vec<oneshot::Sender<std::result::Result<Decision, String>>>>;

/// System 1 client.
pub struct System1 {
    cfg: System1Config,
    endpoint: Option<Endpoint>,
    permits: Semaphore,
    breaker: Breaker,
    cache: Mutex<Lru<Decision>>,
    inflight: Mutex<Waiters>,
    calls: std::sync::atomic::AtomicU64,
}

impl System1 {
    /// Build the client. An unparsable URL leaves the tier permanently unavailable.
    pub fn new(cfg: System1Config, breaker: BreakerConfig) -> Arc<Self> {
        let endpoint = Endpoint::parse(&cfg.url).ok();
        Arc::new(Self {
            permits: Semaphore::new(cfg.max_concurrency.max(1)),
            cache: Mutex::new(Lru::new(cfg.cache_entries)),
            breaker: Breaker::new(breaker),
            inflight: Mutex::new(HashMap::new()),
            calls: std::sync::atomic::AtomicU64::new(0),
            endpoint,
            cfg,
        })
    }

    /// Whether the tier is configured on.
    pub fn enabled(&self) -> bool {
        self.cfg.enabled
    }

    /// Status for `/api/ai/status`.
    pub fn status(&self) -> Value {
        json!({
            "enabled": self.cfg.enabled, "url": self.cfg.url, "breaker_open": self.breaker.is_open(),
            "network_calls": self.calls.load(std::sync::atomic::Ordering::Relaxed),
            "cached": self.cache.lock().map(|c| c.len()).unwrap_or(0),
        })
    }

    /// Number of HTTP calls made so far (tests, diagnostics).
    pub fn network_calls(&self) -> u64 {
        self.calls.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn endpoint(&self) -> Result<&Endpoint> {
        if !self.cfg.enabled {
            return Err(InferenceError::Disabled(TIER));
        }
        self.endpoint
            .as_ref()
            .ok_or_else(|| InferenceError::BadUrl(self.cfg.url.clone()))
    }

    /// `POST /v1/warmup` once at boot so the first real call does not hit a cold start.
    pub async fn warmup(&self) -> Result<()> {
        let endpoint = self.endpoint()?;
        let budget = Duration::from_millis(self.cfg.timeout_ms.max(1) * 20);
        post_json(endpoint, "/v1/warmup", &json!({}), budget).await?;
        Ok(())
    }

    /// Decide, or answer with `fallback()` when the model is off, failing or invalid.
    pub async fn decide_or(
        &self,
        request: &Request,
        fallback: impl FnOnce() -> Decision,
    ) -> Decision {
        match self.decide(request).await {
            Ok(d) => d,
            Err(e) => {
                if !matches!(e, InferenceError::Disabled(_)) {
                    tracing::warn!(error = %e, "System 1 fallback to rules");
                }
                let mut d = fallback();
                d.source = DecisionSource::Rules;
                d
            }
        }
    }

    /// Ask the model. Errors mean the caller must use its deterministic rule.
    pub async fn decide(&self, request: &Request) -> Result<Decision> {
        let endpoint = self.endpoint()?;
        let key = cache_key(request);
        if let Some(mut hit) = self.cache.lock().ok().and_then(|mut c| c.get(&key)) {
            hit.source = DecisionSource::Cache;
            return Ok(hit);
        }
        // Single flight: identical concurrent questions share one network call.
        let waiter = {
            let mut inflight = self.inflight.lock().unwrap_or_else(|p| p.into_inner());
            match inflight.get_mut(&key) {
                Some(list) => {
                    let (tx, rx) = oneshot::channel();
                    list.push(tx);
                    Some(rx)
                }
                None => {
                    inflight.insert(key.clone(), Vec::new());
                    None
                }
            }
        };
        if let Some(rx) = waiter {
            return match rx.await {
                Ok(Ok(d)) => Ok(d),
                Ok(Err(msg)) => Err(InferenceError::Contract(msg)),
                Err(_) => Err(InferenceError::Unavailable(TIER)),
            };
        }
        let result = self.call(endpoint, request).await;
        if let Ok(d) = &result {
            if let Ok(mut c) = self.cache.lock() {
                c.put(key.clone(), d.clone());
            }
        }
        let waiters = self
            .inflight
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&key)
            .unwrap_or_default();
        for tx in waiters {
            let shared = match &result {
                Ok(d) => Ok(d.clone()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(shared);
        }
        result
    }

    /// Decide many requests: duplicates are asked once, at most `max_batch` run concurrently.
    pub async fn decide_many(self: &Arc<Self>, requests: &[Request]) -> Vec<Result<Decision>> {
        let mut out: Vec<Option<Result<Decision>>> = (0..requests.len()).map(|_| None).collect();
        let mut first: HashMap<String, usize> = HashMap::new();
        let mut unique = Vec::new();
        for (i, r) in requests.iter().enumerate() {
            first.entry(cache_key(r)).or_insert_with(|| {
                unique.push(i);
                i
            });
        }
        for chunk in unique.chunks(self.cfg.max_batch.max(1)) {
            let mut set = tokio::task::JoinSet::new();
            for &i in chunk {
                let me = Arc::clone(self);
                let req = requests[i].clone();
                set.spawn(async move { (i, me.decide(&req).await) });
            }
            while let Some(joined) = set.join_next().await {
                if let Ok((i, r)) = joined {
                    out[i] = Some(r);
                }
            }
        }
        requests
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let src = first.get(&cache_key(r)).copied().unwrap_or(i);
                match &out[src] {
                    Some(Ok(d)) => Ok(d.clone()),
                    Some(Err(e)) => Err(InferenceError::Contract(e.to_string())),
                    None => Err(InferenceError::Unavailable(TIER)),
                }
            })
            .collect()
    }

    async fn call(&self, endpoint: &Endpoint, request: &Request) -> Result<Decision> {
        if !self.breaker.allow() {
            return Err(InferenceError::Unavailable(TIER));
        }
        let _permit = self
            .permits
            .acquire()
            .await
            .map_err(|_| InferenceError::Unavailable(TIER))?;
        self.calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let body = serde_json::to_value(request)?;
        let timeout = Duration::from_millis(self.cfg.timeout_ms.max(1));
        let result = post_json(endpoint, "/v1/systemone", &body, timeout)
            .await
            .and_then(|v| validate(request, &v));
        self.breaker.record(result.is_ok());
        result
    }
}

/// SHA-256 of the question set and the whitespace/case-normalized input.
pub fn cache_key(request: &Request) -> String {
    let normalized: String = request
        .input
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let questions = serde_json::to_string(&request.questions).unwrap_or_default();
    hex::encode(Sha256::digest(format!("{questions}\u{1f}{normalized}")))
}

/// Check a raw `{answers: {id: {value|choice|answer, confidence}}}` reply against the questions.
pub fn validate(request: &Request, reply: &Value) -> Result<Decision> {
    let answers = reply
        .get("answers")
        .and_then(Value::as_object)
        .ok_or_else(|| InferenceError::Contract("missing 'answers' object".into()))?;
    let mut out = BTreeMap::new();
    for q in &request.questions {
        let raw = answers
            .get(&q.id)
            .ok_or_else(|| InferenceError::Contract(format!("no answer for '{}'", q.id)))?;
        let value = ["value", "choice", "answer", "score"]
            .iter()
            .find_map(|k| raw.get(*k))
            .cloned()
            .ok_or_else(|| InferenceError::Contract(format!("'{}' has no value", q.id)))?;
        let confidence = raw
            .get("confidence")
            .or_else(|| raw.get("probability"))
            .and_then(Value::as_f64)
            .filter(|p| (0.0..=1.0).contains(p))
            .ok_or_else(|| {
                InferenceError::Contract(format!("'{}' has no confidence in [0,1]", q.id))
            })?;
        let ok = match &q.kind {
            QuestionKind::Choice { options } => value
                .as_str()
                .is_some_and(|v| options.iter().any(|o| o == v)),
            QuestionKind::Score => value.as_f64().is_some_and(|v| (0.0..=1.0).contains(&v)),
            QuestionKind::Bool => value.is_boolean(),
        };
        if !ok {
            return Err(InferenceError::Contract(format!(
                "'{}' answer {value} is not admissible",
                q.id
            )));
        }
        out.insert(q.id.clone(), Answer { value, confidence });
    }
    Ok(Decision {
        answers: out,
        source: DecisionSource::Model,
    })
}

/// Build a rule decision (the System 0 fallback) from `(id, value, confidence)` triples.
pub fn rules_decision(answers: impl IntoIterator<Item = (String, Value, f64)>) -> Decision {
    Decision {
        answers: answers
            .into_iter()
            .map(|(id, value, confidence)| (id, Answer { value, confidence }))
            .collect(),
        source: DecisionSource::Rules,
    }
}
