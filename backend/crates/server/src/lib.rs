#![forbid(unsafe_code)]

//! MatchPay local HTTP backend (Axum).
//!
//! The API is compatible with the existing Svelte client and keeps all processing on the local
//! machine: CSV/Excel collection, canonical SQLite storage, matching, human review and CSV exports.

pub mod api;
pub mod decisions;
pub mod enterprise;
pub mod error;
pub mod jobs;
pub mod views;
pub mod workspace;

use error::ServerResult;
use std::path::PathBuf;
use workspace::AppState;

/// Resolve the repository/runtime root without depending on the build-time working directory.
pub fn repo_root() -> PathBuf {
    if let Some(root) = std::env::var_os("MATCHPAY_ROOT") {
        return PathBuf::from(root);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    for candidate in [&cwd, &cwd.join(".."), &cwd.join("../..")] {
        if candidate.join("config/company_demo.yaml").is_file() {
            return candidate.to_path_buf();
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// Construct shared state and the complete application router.
pub fn app(root: PathBuf, database: PathBuf) -> ServerResult<axum::Router> {
    Ok(api::router(AppState::new(root, &database)?))
}

/// Same with explicit platform settings; also returns the state (tests, embedding).
pub fn app_with(
    root: PathBuf,
    database: PathBuf,
    platform: matchpay_core::platform::PlatformConfig,
) -> ServerResult<(axum::Router, std::sync::Arc<AppState>)> {
    let state = AppState::with_platform(root, &database, platform)?;
    Ok((api::router(state.clone()), state))
}
