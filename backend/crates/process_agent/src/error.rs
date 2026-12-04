//! Error type of the process agent.

/// Errors raised by the process agent.
#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    /// Store failure.
    #[error(transparent)]
    Platform(#[from] matchpay_platform::PlatformError),
    /// Automation (runner, model) failure during a dry run.
    #[error(transparent)]
    Automation(#[from] matchpay_automations::AutomationError),
    /// Dataset loading failure during a dry run.
    #[error(transparent)]
    Collect(#[from] matchpay_collect::CollectError),
    /// A generated pipeline or report is invalid.
    #[error("invalid: {0}")]
    Invalid(String),
    /// File system error.
    #[error("{path}: {source}")]
    Io {
        /// Path.
        path: String,
        /// Cause.
        #[source]
        source: std::io::Error,
    },
}

/// Convenience alias.
pub type Result<T> = std::result::Result<T, AgentError>;
