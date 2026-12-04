//! Error type of the discovery gate.

/// Errors raised by the gate.
#[derive(Debug, thiserror::Error)]
pub enum GateError {
    /// Collection is off, a path is outside the allowlist, or a file is unreadable.
    #[error(transparent)]
    Collect(#[from] matchpay_collect::CollectError),
    /// Platform store failure.
    #[error(transparent)]
    Platform(#[from] matchpay_platform::PlatformError),
    /// File system error.
    #[error("{path}: {source}")]
    Io {
        /// Path involved.
        path: String,
        /// Cause.
        #[source]
        source: std::io::Error,
    },
    /// A manifest signature did not verify.
    #[error("manifest signature mismatch")]
    BadSignature,
    /// A synthesized profile is not valid YAML for its schema.
    #[error("invalid profile: {0}")]
    Profile(String),
    /// A serialization failure.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

/// Convenience alias.
pub type Result<T> = std::result::Result<T, GateError>;
