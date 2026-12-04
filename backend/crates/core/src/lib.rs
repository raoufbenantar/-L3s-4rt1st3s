//! `matchpay-core`: the base crate of the MatchPay backend.
//!
//! * [`domain`]    canonical business model (port of `matchpay/schema.py`)
//! * [`money`]     integer-centimes helpers
//! * [`normalize`] Arabic/Latin name normalizer (exact port of `matchpay/organize/normalize.py`)
//! * [`config`]    company and process configuration with its version hash

pub mod config;
pub mod domain;
pub mod error;
pub mod money;
pub mod normalize;
mod normalize_tables;

pub use error::{CoreError, Result};
