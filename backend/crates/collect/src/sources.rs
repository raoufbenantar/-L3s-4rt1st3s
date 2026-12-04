//! Admin allowlist (`config/sources.yaml`) and the collection kill switch.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::Local;
use serde::{Deserialize, Serialize};

use crate::error::{CollectError, Result};

/// Environment variable overriding the configured roots (path-separator list).
pub const SCAN_ROOTS_ENV: &str = "MATCHPAY_SCAN_ROOTS";

fn default_roots() -> Vec<String> {
    vec!["data/inbox".to_string()]
}
fn default_depth() -> usize {
    4
}
fn default_files() -> usize {
    500
}
fn default_bytes() -> u64 {
    50_000_000
}
fn default_enabled() -> bool {
    true
}

/// Allowlist and scan limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sources {
    /// Folders the engine may scan (relative paths resolve against the repo root).
    #[serde(default = "default_roots")]
    pub roots: Vec<String>,
    /// Maximum folder depth below a root.
    #[serde(default = "default_depth")]
    pub max_depth: usize,
    /// Maximum number of files examined per scan.
    #[serde(default = "default_files")]
    pub max_files: usize,
    /// Files larger than this are skipped.
    #[serde(default = "default_bytes")]
    pub max_bytes: u64,
    /// Config-level kill switch.
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            roots: default_roots(),
            max_depth: default_depth(),
            max_files: default_files(),
            max_bytes: default_bytes(),
            enabled: true,
        }
    }
}

impl Sources {
    /// Load `path` (missing file = defaults), then apply [`SCAN_ROOTS_ENV`] when set.
    pub fn load(path: &Path) -> Result<Self> {
        Self::load_with_env(path, std::env::var(SCAN_ROOTS_ENV).ok().as_deref())
    }

    /// Like [`Sources::load`] with the roots override given explicitly.
    pub fn load_with_env(path: &Path, roots_env: Option<&str>) -> Result<Self> {
        let mut cfg = if path.exists() {
            let raw = std::fs::read(path).map_err(|source| CollectError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            serde_yaml::from_slice(&raw).map_err(|source| CollectError::Yaml {
                path: path.to_path_buf(),
                source,
            })?
        } else {
            Self::default()
        };
        if let Some(env) = roots_env.filter(|e| !e.is_empty()) {
            cfg.roots = std::env::split_paths(env)
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
        }
        Ok(cfg)
    }
}

/// Kill-switch state as reported to the API.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SwitchState {
    /// Effective state: config on and runtime not switched off.
    pub enabled: bool,
    /// Config-level flag.
    pub config_enabled: bool,
    /// Who switched collection off at runtime (empty when on).
    pub switched_off_by: String,
    /// When the runtime switch last changed (`YYYY-MM-DDTHH:MM:SS`, local time).
    pub at: String,
}

#[derive(Debug, Default)]
struct RuntimeSwitch {
    off: bool,
    by: String,
    at: String,
}

/// Allowlist plus runtime kill switch, bound to a repo root and a `sources.yaml` path.
#[derive(Debug)]
pub struct Allowlist {
    repo_root: PathBuf,
    sources_path: PathBuf,
    roots_env: Option<String>,
    runtime: Mutex<RuntimeSwitch>,
}

impl Allowlist {
    /// Allowlist reading `sources_path` on every call; relative roots resolve against `repo_root`.
    pub fn new(repo_root: impl Into<PathBuf>, sources_path: impl Into<PathBuf>) -> Self {
        Self {
            repo_root: repo_root.into(),
            sources_path: sources_path.into(),
            roots_env: std::env::var(SCAN_ROOTS_ENV).ok(),
            runtime: Mutex::new(RuntimeSwitch::default()),
        }
    }

    /// Same, with the roots override fixed instead of read from the environment.
    pub fn with_roots_env(mut self, roots_env: Option<String>) -> Self {
        self.roots_env = roots_env;
        self
    }

    /// Repo root used to resolve relative roots.
    pub fn repo_root(&self) -> &Path {
        &self.repo_root
    }

    /// Current configuration.
    pub fn sources(&self) -> Result<Sources> {
        Sources::load_with_env(&self.sources_path, self.roots_env.as_deref())
    }

    /// Turn collection on or off at runtime and report the new state.
    pub fn set_enabled(&self, enabled: bool, by: &str) -> Result<SwitchState> {
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|p| p.into_inner());
            *rt = RuntimeSwitch {
                off: !enabled,
                by: by.to_string(),
                at: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
            };
        }
        self.state()
    }

    /// Current kill-switch state.
    pub fn state(&self) -> Result<SwitchState> {
        let config_enabled = self.sources()?.enabled;
        let rt = self.runtime.lock().unwrap_or_else(|p| p.into_inner());
        Ok(SwitchState {
            enabled: config_enabled && !rt.off,
            config_enabled,
            switched_off_by: if rt.off { rt.by.clone() } else { String::new() },
            at: rt.at.clone(),
        })
    }

    /// Fail with [`CollectError::Disabled`] when collection is off.
    pub fn guard(&self) -> Result<()> {
        if self.state()?.enabled {
            Ok(())
        } else {
            Err(CollectError::Disabled)
        }
    }

    /// Absolute, normalised form of a configured root (`~` expanded, relative to the repo root).
    pub fn resolve_root(&self, root: &str) -> PathBuf {
        resolve(&self.repo_root, root)
    }
}

/// `expanduser` + join to `base` + canonicalise (lexical normalisation when the path does not exist).
pub(crate) fn resolve(base: &Path, raw: &str) -> PathBuf {
    let expanded = match (raw.strip_prefix('~'), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
            PathBuf::from(home).join(rest.trim_start_matches('/'))
        }
        _ => PathBuf::from(raw),
    };
    let abs = if expanded.is_absolute() {
        expanded
    } else {
        base.join(expanded)
    };
    normalize_path(&abs)
}

/// Canonical path, or the lexically normalised one when it cannot be canonicalised.
pub(crate) fn normalize_path(p: &Path) -> PathBuf {
    if let Ok(c) = p.canonicalize() {
        return c;
    }
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_override() {
        let cfg = Sources::load_with_env(Path::new("/nonexistent/sources.yaml"), None).unwrap();
        assert_eq!(cfg, Sources::default());
        let cfg = Sources::load_with_env(Path::new("/nonexistent"), Some("/a:/b::")).unwrap();
        assert_eq!(cfg.roots, ["/a", "/b"]);
    }

    #[test]
    fn partial_yaml_keeps_defaults() {
        let dir = std::env::temp_dir().join(format!("mp_sources_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("sources.yaml");
        std::fs::write(&f, "enabled: false\nroots: [x]\nmax_depth: 2\n").unwrap();
        let cfg = Sources::load_with_env(&f, None).unwrap();
        assert_eq!(
            (cfg.enabled, cfg.roots.clone(), cfg.max_depth, cfg.max_files),
            (false, vec!["x".to_string()], 2, 500)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn kill_switch_toggles() {
        let a = Allowlist::new("/nonexistent", "/nonexistent/sources.yaml").with_roots_env(None);
        assert!(a.guard().is_ok());
        let s = a.set_enabled(false, "admin").unwrap();
        assert!(!s.enabled && s.config_enabled && s.switched_off_by == "admin");
        assert!(matches!(a.guard(), Err(CollectError::Disabled)));
        assert!(a.set_enabled(true, "admin").unwrap().enabled);
    }
}
