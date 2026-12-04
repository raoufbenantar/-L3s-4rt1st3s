#![forbid(unsafe_code)]

//! Pillar 3 "Automatisations": fuzzy scoring, candidate features, the calibrated model, and the
//! Bank Match automation.

pub mod bank_match;
pub mod error;
pub mod fuzzy;
pub mod runner;

pub use error::{AutomationError, Result};
