//! Error type of the inference clients. Every variant means "use the deterministic fallback".

/// Errors raised by the System 1 / System 2 clients.
#[derive(Debug, thiserror::Error)]
pub enum InferenceError {
    /// The tier is switched off in `config/platform.yaml`.
    #[error("{0} is disabled")]
    Disabled(&'static str),
    /// The circuit breaker is open after repeated failures.
    #[error("{0} is unavailable (circuit breaker open)")]
    Unavailable(&'static str),
    /// The configured URL is not a plain `http://host:port[/path]` LAN URL.
    #[error("bad endpoint URL '{0}'")]
    BadUrl(String),
    /// Connection, write or read failed.
    #[error("network error: {0}")]
    Io(#[from] std::io::Error),
    /// The request exceeded its deadline.
    #[error("request timed out after {0} ms")]
    Timeout(u64),
    /// The HTTP response could not be parsed.
    #[error("malformed HTTP response: {0}")]
    Http(String),
    /// The server answered with a non-2xx status.
    #[error("upstream returned HTTP {status}: {body}")]
    Status {
        /// HTTP status code.
        status: u16,
        /// First bytes of the body.
        body: String,
    },
    /// The body was not the expected JSON.
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// The answer did not satisfy the typed question contract.
    #[error("contract violation: {0}")]
    Contract(String),
}

/// Convenience alias.
pub type Result<T> = std::result::Result<T, InferenceError>;
