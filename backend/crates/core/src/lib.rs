#![forbid(unsafe_code)]

//! `matchpay-core`: the base crate of the MatchPay backend.
//!
//! * [`domain`]    canonical business model (port of `matchpay/schema.py`)
//! * [`money`]     integer-centimes helpers
//! * [`normalize`] Arabic/Latin name normalizer (exact port of `matchpay/organize/normalize.py`)
//! * [`config`]    company and process configuration with its version hash
//! * [`platform`]  enterprise platform settings (`config/platform.yaml`), AI tiers off by default

pub mod config;
pub mod domain;
pub mod error;
pub mod money;
pub mod normalize;
mod normalize_tables;
pub mod platform;

pub use error::{CoreError, Result};
