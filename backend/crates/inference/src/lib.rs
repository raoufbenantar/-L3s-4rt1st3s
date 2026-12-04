#![forbid(unsafe_code)]

//! `matchpay-inference`: clients for the two optional, self-hosted AI tiers.
//!
//! * [`system1`] typed decisions (choice / score / bool + calibrated p) over `/v1/systemone`
//! * [`system2`] asynchronous reasoning over an OpenAI-compatible `/v1/chat/completions`
//! * [`route`]   the confidence routing contract (accept / escalate / human)
//! * [`breaker`], [`cache`], [`http`] circuit breaker, LRU memo cache, LAN HTTP client
//!
//! Both tiers are OFF by default (`config/platform.yaml`). Every error is a signal to use the
//! deterministic System 0 fallback; neither tier ever writes to the database or the ledger, and
//! Bank Match never calls this crate.

pub mod breaker;
pub mod cache;
pub mod error;
pub mod http;
pub mod route;
pub mod system1;
pub mod system2;

use std::sync::Arc;

use matchpay_core::platform::InferenceConfig;
use serde_json::{json, Value};

pub use error::{InferenceError, Result};
pub use route::DecisionRoute;
pub use system1::{Decision, DecisionSource, Question, Request, System1};
pub use system2::{Completion, System2};

/// Both clients plus the routing thresholds, shared by gate, catalog and process agent.
pub struct Inference {
    /// System 1 client.
    pub system1: Arc<System1>,
    /// System 2 client.
    pub system2: Arc<System2>,
    /// Routing thresholds.
    pub routing: matchpay_core::platform::RoutingConfig,
}

impl Inference {
    /// Build both clients from configuration.
    pub fn new(cfg: &InferenceConfig) -> Arc<Self> {
        Arc::new(Self {
            system1: System1::new(cfg.system1.clone(), cfg.breaker),
            system2: Arc::new(System2::new(cfg.system2.clone(), cfg.breaker)),
            routing: cfg.routing,
        })
    }

    /// Route a probability with the configured thresholds.
    pub fn route(&self, p: f64) -> DecisionRoute {
        DecisionRoute::of(p, &self.routing)
    }

    /// Status of both tiers.
    pub fn status(&self) -> Value {
        json!({
            "system1": self.system1.status(), "system2": self.system2.status(),
            "routing": {"accept": self.routing.accept, "escalate": self.routing.escalate},
        })
    }
}
