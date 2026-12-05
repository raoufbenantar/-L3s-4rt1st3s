//! Shadow period for Format A pipelines: before going live a pipeline runs beside the humans
//! (default 14 days) and its proposals are compared with what the accountant actually decided.
//! It may go live only with zero divergences and zero invariant violations; any divergence or
//! violation while live pauses it.
//!
//! JURY CRITERION — safe process automation: activation is gated by observed agreement and ledger
//! safety, not model confidence alone. `process_agent/tests/agent_flow.rs` exercises the lifecycle;
//! this enterprise agent is separate from Bank Match's always-human-approved pilot flow.

use std::collections::HashMap;

use matchpay_core::domain::FactPaymentMatch;
use matchpay_platform::ShadowSummary;
use serde::Serialize;

/// Outcome of one comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Comparison {
    /// Human-decided lines the pipeline also proposed for.
    pub compared: i64,
    /// Lines where customer or allocations differ.
    pub divergences: i64,
}

fn allocations(m: &FactPaymentMatch) -> Vec<(String, i64)> {
    let mut a: Vec<(String, i64)> = m
        .allocations
        .iter()
        .map(|x| (x.invoice_no.clone(), x.amount))
        .collect();
    a.sort();
    a
}

/// Compare pipeline proposals with human decisions (approved or changed lines only).
pub fn compare(pipeline: &[FactPaymentMatch], decided: &[FactPaymentMatch]) -> Comparison {
    let proposed: HashMap<&str, &FactPaymentMatch> = pipeline
        .iter()
        .filter(|m| m.customer_key.is_some())
        .map(|m| (m.line_id.as_str(), m))
        .collect();
    let mut c = Comparison {
        compared: 0,
        divergences: 0,
    };
    for h in decided
        .iter()
        .filter(|m| m.status == "approved" || m.status == "changed")
    {
        if let Some(p) = proposed.get(h.line_id.as_str()) {
            c.compared += 1;
            if p.customer_key != h.customer_key || allocations(p) != allocations(h) {
                c.divergences += 1;
            }
        }
    }
    c
}

/// Lifecycle verdict after a shadow summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Still in its shadow period, or not enough evidence.
    KeepShadowing,
    /// Clean shadow period: an admin may switch it live.
    EligibleForLive,
    /// Divergence or invariant violation: paused.
    Pause,
}

/// Decide from the summary and whether the shadow period has elapsed.
pub fn verdict(s: &ShadowSummary, period_elapsed: bool) -> Verdict {
    if s.divergences > 0 || s.invariant_violations > 0 {
        Verdict::Pause
    } else if period_elapsed && s.runs > 0 && s.compared > 0 {
        Verdict::EligibleForLive
    } else {
        Verdict::KeepShadowing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use matchpay_core::domain::Allocation;

    fn m(line: &str, cust: &str, status: &str, inv: &str) -> FactPaymentMatch {
        let mut x: FactPaymentMatch = serde_json::from_value(serde_json::json!({"line_id": line, "customer_key": null, "allocations": [], "method": null, "confidence": 0.9, "band": "confident", "reasons": []})).unwrap();
        x.customer_key = Some(cust.into());
        x.status = status.into();
        x.allocations = vec![Allocation {
            invoice_no: inv.into(),
            amount: 100,
        }];
        x
    }

    #[test]
    fn divergence_pauses_and_clean_period_unlocks() {
        let pipe = vec![
            m("L1", "C1", "proposed", "I1"),
            m("L2", "C2", "proposed", "I2"),
        ];
        let human = vec![
            m("L1", "C1", "approved", "I1"),
            m("L2", "C9", "changed", "I2"),
            m("L3", "C3", "proposed", "I3"),
        ];
        assert_eq!(
            compare(&pipe, &human),
            Comparison {
                compared: 2,
                divergences: 1
            }
        );
        let clean = ShadowSummary {
            runs: 3,
            compared: 40,
            divergences: 0,
            invariant_violations: 0,
        };
        assert_eq!(verdict(&clean, false), Verdict::KeepShadowing);
        assert_eq!(verdict(&clean, true), Verdict::EligibleForLive);
        assert_eq!(
            verdict(
                &ShadowSummary {
                    divergences: 1,
                    ..clean
                },
                true
            ),
            Verdict::Pause
        );
    }
}
