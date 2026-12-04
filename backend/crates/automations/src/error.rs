//! Errors produced while loading models or executing business processes.

/// Automation engine error.
#[derive(Debug, thiserror::Error)]
pub enum AutomationError {
    /// A process references a module the engine does not expose.
    #[error("unknown module '{0}'")]
    UnknownModule(String),
    /// A configured process has no YAML definition.
    #[error("unknown process '{0}'")]
    UnknownProcess(String),
    /// A process dependency was not executed first.
    #[error("process '{name}' must run after '{after}'")]
    ProcessOrder {
        /// Process that cannot run yet.
        name: String,
        /// Required predecessor.
        after: String,
    },
    /// Company/process configuration could not be loaded.
    #[error(transparent)]
    Core(#[from] matchpay_core::CoreError),
    /// The local trained model could not be loaded.
    #[error(transparent)]
    Model(#[from] crate::bank_match::model::ModelError),
    /// An in-memory CSV export failed.
    #[error("CSV export failed: {0}")]
    Export(String),
}

/// Convenience result alias.
pub type Result<T> = std::result::Result<T, AutomationError>;
