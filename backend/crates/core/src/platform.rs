//! Enterprise platform settings (`config/platform.yaml`): inference tiers, discovery gate,
//! staging TTL, process agent and telemetry.
//!
//! This file is deliberately separate from `company_demo.yaml`, whose hash is the
//! `config_version` stamped on every Bank Match proposal. Every field has a default, and the
//! defaults keep both AI tiers OFF, so a missing file gives a fully deterministic system.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result};

/// System 1 (typed decisions) client settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct System1Config {
    /// Call the LAN service at all; false = deterministic rules only.
    pub enabled: bool,
    /// Base URL (`http://host:port`); plain HTTP on the private LAN.
    pub url: String,
    /// Per-request timeout.
    pub timeout_ms: u64,
    /// Maximum concurrent in-flight requests.
    pub max_concurrency: usize,
    /// Coalescing window for identical concurrent questions.
    pub batch_window_ms: u64,
    /// Maximum distinct items dispatched per window.
    pub max_batch: usize,
    /// Size of the in-memory decision cache.
    pub cache_entries: usize,
}

impl Default for System1Config {
    fn default() -> Self {
        Self {
            enabled: false,
            url: "http://127.0.0.1:8002".into(),
            timeout_ms: 3000,
            max_concurrency: 16,
            batch_window_ms: 25,
            max_batch: 32,
            cache_entries: 4096,
        }
    }
}

/// System 2 (reasoning model, OpenAI-compatible) client settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct System2Config {
    /// Call the LAN service at all; false = deterministic synthesis only.
    pub enabled: bool,
    /// Base URL (`http://host:port`).
    pub url: String,
    /// Served model name.
    pub model: String,
    /// Per-request timeout (reasoning chains are long).
    pub timeout_ms: u64,
    /// Cap on generated tokens (caps runaway thinking).
    pub max_tokens: u32,
    /// Sampling temperature.
    pub temperature: f64,
    /// Nucleus sampling.
    pub top_p: f64,
    /// Top-k sampling (vLLM extension).
    pub top_k: u32,
}

impl Default for System2Config {
    fn default() -> Self {
        Self {
            enabled: false,
            url: "http://127.0.0.1:8001".into(),
            model: "Qwen/Qwen3-30B-A3B-Thinking-2507".into(),
            timeout_ms: 300_000,
            max_tokens: 8192,
            temperature: 0.6,
            top_p: 0.95,
            top_k: 20,
        }
    }
}

/// Confidence routing thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutingConfig {
    /// `p >= accept` is committed directly.
    pub accept: f64,
    /// `escalate <= p < accept` goes to System 2; below goes to a human.
    pub escalate: f64,
}

impl Default for RoutingConfig {
    fn default() -> Self {
        Self {
            accept: 0.85,
            escalate: 0.50,
        }
    }
}

/// Circuit breaker settings shared by both clients.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BreakerConfig {
    /// Consecutive failures that open the breaker.
    pub failures: u32,
    /// How long the breaker stays open before a trial call.
    pub cooldown_ms: u64,
}

impl Default for BreakerConfig {
    fn default() -> Self {
        Self {
            failures: 3,
            cooldown_ms: 30_000,
        }
    }
}

/// Both inference tiers.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InferenceConfig {
    /// System 1.
    pub system1: System1Config,
    /// System 2.
    pub system2: System2Config,
    /// Routing thresholds.
    pub routing: RoutingConfig,
    /// Circuit breaker.
    pub breaker: BreakerConfig,
}

/// Discovery gate settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GateConfig {
    /// Hosts the port probe may connect to. Nothing else is ever probed.
    pub hosts: Vec<String>,
    /// Named service ports to probe on those hosts.
    pub ports: BTreeMap<String, u16>,
    /// TCP connect timeout per port.
    pub connect_timeout_ms: u64,
    /// Maximum bytes read from a file header.
    pub header_bytes: usize,
    /// Maximum header rows read.
    pub header_rows: usize,
    /// Anonymized sample rows given to profile synthesis and dry-runs.
    pub sample_rows: usize,
    /// Extensions treated as application logs.
    pub log_globs: Vec<String>,
    /// How often an approved connector polls its source.
    pub poll_interval_ms: u64,
}

impl Default for GateConfig {
    fn default() -> Self {
        Self {
            hosts: vec!["127.0.0.1".into()],
            ports: [
                ("odoo", 8069),
                ("postgres", 5432),
                ("mssql", 1433),
                ("smb", 445),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
            connect_timeout_ms: 300,
            header_bytes: 2048,
            header_rows: 10,
            sample_rows: 30,
            log_globs: vec![".log".into(), ".jsonl".into()],
            poll_interval_ms: 30_000,
        }
    }
}

/// Raw staging retention.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StagingConfig {
    /// Verified envelopes older than this are purged.
    pub envelope_ttl_days: i64,
}

impl Default for StagingConfig {
    fn default() -> Self {
        Self {
            envelope_ttl_days: 30,
        }
    }
}

/// Process agent settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProcessAgentConfig {
    /// Gap that closes a trace.
    pub window_minutes: i64,
    /// Clusters below this frequency are not scored.
    pub min_runs_per_month: f64,
    /// Rolling analysis window (concept drift guard).
    pub lookback_days: i64,
    /// Shadow period before a Format A pipeline may run live.
    pub shadow_days: i64,
}

impl Default for ProcessAgentConfig {
    fn default() -> Self {
        Self {
            window_minutes: 15,
            min_runs_per_month: 10.0,
            lookback_days: 90,
            shadow_days: 14,
        }
    }
}

/// Opt-in workstation telemetry ingestion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TelemetryConfig {
    /// Master switch; events are also refused per host without a consent record.
    pub enabled: bool,
    /// Business applications whose events are accepted (lowercase).
    pub app_allowlist: Vec<String>,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            app_allowlist: ["odoo", "excel", "libreoffice-calc", "sage", "matchpay"]
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
        }
    }
}

/// Where runtime-generated artifacts are written (under `data/`, never the repo config).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PathsConfig {
    /// Synthesized parser profiles.
    pub generated_profiles: PathBuf,
    /// Activated Format A pipelines.
    pub generated_processes: PathBuf,
    /// HMAC key that signs discovery manifests.
    pub manifest_key: PathBuf,
}

impl Default for PathsConfig {
    fn default() -> Self {
        Self {
            generated_profiles: "data/generated/profiles".into(),
            generated_processes: "data/generated/processes".into(),
            manifest_key: "data/generated/manifest.key".into(),
        }
    }
}

impl PathsConfig {
    /// Resolve every relative path against `root`.
    pub fn resolved(&self, root: &Path) -> Self {
        let r = |p: &PathBuf| {
            if p.is_absolute() {
                p.clone()
            } else {
                root.join(p)
            }
        };
        Self {
            generated_profiles: r(&self.generated_profiles),
            generated_processes: r(&self.generated_processes),
            manifest_key: r(&self.manifest_key),
        }
    }
}

/// The complete `config/platform.yaml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlatformConfig {
    /// Inference tiers.
    pub inference: InferenceConfig,
    /// Discovery gate.
    pub gate: GateConfig,
    /// Staging retention.
    pub staging: StagingConfig,
    /// Process agent.
    pub process_agent: ProcessAgentConfig,
    /// Telemetry.
    pub telemetry: TelemetryConfig,
    /// Generated-artifact paths.
    pub paths: PathsConfig,
}

impl PlatformConfig {
    /// Load `path`; a missing file yields the (all-AI-off) defaults.
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read(path) {
            Ok(raw) => serde_yaml::from_slice(&raw).map_err(|source| CoreError::Yaml {
                path: path.to_path_buf(),
                source,
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(CoreError::Io {
                path: path.to_path_buf(),
                source,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_file_keeps_ai_off_and_spec_thresholds() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/platform.yaml");
        let cfg = PlatformConfig::load(&p).unwrap();
        assert!(!cfg.inference.system1.enabled && !cfg.inference.system2.enabled);
        assert_eq!(cfg.inference.routing, RoutingConfig::default());
        assert_eq!(cfg.inference.system1.timeout_ms, 3000);
        assert_eq!(cfg.inference.system1.max_concurrency, 16);
        assert_eq!(cfg.inference.system2.max_tokens, 8192);
        assert_eq!(cfg.gate.ports.get("odoo"), Some(&8069));
        assert_eq!(cfg.process_agent.shadow_days, 14);
        assert!(!cfg.telemetry.enabled);
    }

    #[test]
    fn missing_file_is_defaults() {
        let cfg = PlatformConfig::load(Path::new("/nonexistent/platform.yaml")).unwrap();
        assert_eq!(cfg, PlatformConfig::default());
    }

    #[test]
    fn relative_paths_resolve_under_root() {
        let p = PathsConfig::default().resolved(Path::new("/srv/mp"));
        assert_eq!(
            p.generated_processes,
            Path::new("/srv/mp/data/generated/processes")
        );
    }
}
