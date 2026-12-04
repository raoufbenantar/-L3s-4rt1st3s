//! Error type of the platform crate (SQLite store, audit log).

/// Errors raised by `matchpay-platform`.
#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    /// The SQLite database rejected a statement.
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    /// The database directory could not be created.
    #[error("cannot create {path}: {source}")]
    Io {
        /// Directory that failed to be created.
        path: std::path::PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A table name that is not part of the store schema.
    #[error("unknown table '{0}'")]
    UnknownTable(String),
    /// A JSON column could not be encoded or decoded.
    #[error("invalid JSON in store: {0}")]
    Json(#[from] serde_json::Error),
}

/// Convenience alias.
pub type Result<T> = std::result::Result<T, PlatformError>;
