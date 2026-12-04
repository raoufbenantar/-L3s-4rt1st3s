#![forbid(unsafe_code)]

//! `matchpay-process-agent`: the Business Modular Processing Agent.
//!
//! * [`events`]   envelopes → OCEL 2.0 events (pseudonymized roles, related objects)
//! * [`mine`]     stage 1, System 0: trace reconstruction, clustering, frequency and timing
//! * [`friction`] stage 2, System 1: friction class and consequence risk (rule fallback)
//! * [`report`]   Format A / Format B reports and their deterministic synthesis
//! * [`validate`] hard gate: strict YAML, module catalog, read-only dry run through the runner
//! * [`agent`]    stage 3, System 2 synthesis with one corrective retry, then downgrade
//! * [`shadow`]   14-day shadow comparison before any Format A pipeline can go live

pub mod agent;
pub mod error;
pub mod events;
pub mod friction;
pub mod mine;
pub mod report;
pub mod shadow;
pub mod validate;

pub use agent::{analyze, synthesize, Finding, Synthesis};
pub use error::{AgentError, Result};
pub use report::{ProcessOptimizationReport, ReviewQueueSpec};
