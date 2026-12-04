//! The confidence routing contract shared by every System 1 decision:
//! `p >= accept` → commit in Rust; `escalate <= p < accept` → System 2 job; below → human review.

use matchpay_core::platform::RoutingConfig;
use serde::{Deserialize, Serialize};

/// Where a typed decision goes next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionRoute {
    /// Commit directly (System 0 writes it).
    Accept,
    /// Enqueue an `ai_jobs` escalation for System 2.
    Escalate,
    /// Send to the human review queue.
    Human,
}

impl DecisionRoute {
    /// Route a calibrated probability.
    pub fn of(p: f64, cfg: &RoutingConfig) -> Self {
        if !p.is_finite() {
            Self::Human
        } else if p >= cfg.accept {
            Self::Accept
        } else if p >= cfg.escalate {
            Self::Escalate
        } else {
            Self::Human
        }
    }

    /// Stable string form stored in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Accept => "accept",
            Self::Escalate => "escalate",
            Self::Human => "human",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_boundaries() {
        let c = RoutingConfig::default();
        assert_eq!(DecisionRoute::of(0.85, &c), DecisionRoute::Accept);
        assert_eq!(DecisionRoute::of(0.849, &c), DecisionRoute::Escalate);
        assert_eq!(DecisionRoute::of(0.50, &c), DecisionRoute::Escalate);
        assert_eq!(DecisionRoute::of(0.499, &c), DecisionRoute::Human);
        assert_eq!(DecisionRoute::of(f64::NAN, &c), DecisionRoute::Human);
    }
}
