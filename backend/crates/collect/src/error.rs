//! Error type of the collect crate.

use std::path::PathBuf;

/// Errors raised while profiling, loading, discovering or approving data files.
#[derive(Debug, thiserror::Error)]
pub enum CollectError {
    /// Input rejected with one message per problem (Python `ValidationError`).
    #[error("{}", format_problems(.0))]
    Validation(Vec<String>),
    /// A bank profile was requested by name but does not exist.
    #[error("unknown bank profile '{name}' (available: {available})")]
    UnknownProfile {
        /// Requested profile name.
        name: String,
        /// Comma-separated list of the known profiles.
        available: String,
    },
    /// A bundled bank profile is not valid YAML for its schema.
    #[error("invalid bank profile '{name}': {source}")]
    Profile {
        /// Profile name.
        name: String,
        /// Underlying parse error.
        #[source]
        source: serde_yaml::Error,
    },
    /// A configuration file (`sources.yaml`) is not valid YAML for its schema.
    #[error("invalid YAML in {path}: {source}")]
    Yaml {
        /// File that failed to parse.
        path: PathBuf,
        /// Underlying parse error.
        #[source]
        source: serde_yaml::Error,
    },
    /// A file could not be read.
    #[error("cannot read {path}: {source}")]
    Io {
        /// File that failed to open.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// An Excel workbook could not be opened or read.
    #[error("cannot read workbook: {0}")]
    Excel(String),
    /// A dataset directory does not exist.
    #[error("{0} missing: run `make data`")]
    DatasetMissing(PathBuf),
    /// The administrator switched collection off (config or runtime kill switch).
    #[error("collection is switched off by the administrator")]
    Disabled,
    /// An approved path is outside the allowlisted folders.
    #[error("file outside the allowed folders")]
    OutsideAllowedFolders,
    /// A connector target is misconfigured or unreachable.
    #[error("connector error: {0}")]
    Connector(String),
    /// A read-only SQLite source failed.
    #[error("sqlite source error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// A network source (ERP API) failed.
    #[error("network source error: {0}")]
    Network(#[from] matchpay_inference::InferenceError),
    /// Money parsing error from `matchpay-core`.
    #[error(transparent)]
    Core(#[from] matchpay_core::CoreError),
}

fn format_problems(problems: &[String]) -> String {
    let head = problems
        .iter()
        .take(5)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    match problems.len().checked_sub(5) {
        Some(more) if more > 0 => format!("{head} (+{more} more)"),
        _ => head,
    }
}

impl CollectError {
    /// Validation error with a single message.
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Validation(vec![message.into()])
    }
}

/// Convenience alias.
pub type Result<T> = std::result::Result<T, CollectError>;
