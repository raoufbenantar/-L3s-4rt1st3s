//! Bank Match pipeline: classify → reference rules → customer model → invoice allocation → route.
//!
//! The public API is intentionally small: [`BankMatch`] executes modules and [`ModelIdentifier`]
//! supplies calibrated customer decisions. Other identifiers can implement [`Identifier`].

mod engine;
mod identifier;

pub(crate) use engine::elapsed_ms;
pub use engine::BankMatch;
pub use identifier::{Decision, Identifier, ModelIdentifier};

/// Modules exposed to YAML business processes, in their default execution order.
pub const MODULES: [&str; 6] = [
    "classify_line",
    "match_rules",
    "score_model",
    "match_combo",
    "route_non_customer",
    "detect_cheque_events",
];
