//! Error type shared by the core crate (money parsing, configuration loading).

use std::path::PathBuf;

/// Errors raised by `matchpay-core`.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    /// An amount string could not be parsed (Python: `ValueError("bad amount ...")`).
    #[error("bad amount '{0}'")]
    BadAmount(String),
    /// A configuration file could not be read.
    #[error("cannot read {path}: {source}")]
    Io {
        /// File that failed to open.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A configuration file is not valid YAML for its schema.
    #[error("invalid YAML in {path}: {source}")]
    Yaml {
        /// File that failed to parse.
        path: PathBuf,
        /// Underlying parse error.
        #[source]
        source: serde_yaml::Error,
    },
    /// A process definition was requested by name but does not exist.
    #[error("unknown process '{0}'")]
    UnknownProcess(String),
}

/// Convenience alias.
pub type Result<T> = std::result::Result<T, CoreError>;
