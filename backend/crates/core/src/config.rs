//! Company and process configuration (`config/company_demo.yaml`, `config/processes/*.yaml`)
//! plus the config version string recorded on every proposal
//! (first 8 hex chars of the SHA-256 of the raw file, as in `pipeline.load_config`).

use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{CoreError, Result};

/// Processes run when the config lists none (`runner.run_processes`).
pub const DEFAULT_PROCESSES: [&str; 2] = ["bank_match", "bounced_cheque_guard"];

/// Matching thresholds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchingConfig {
    /// Candidates kept per line.
    pub candidates_per_line: usize,
    /// Maximum invoices in a combination.
    pub max_invoices_per_combination: usize,
    /// Top-2 probability margin below which a line goes to review.
    pub margin_top2: f64,
    /// Probability below which a line is unmatched.
    pub min_probability: f64,
    /// Decision threshold; `None` uses the one stored with the model.
    #[serde(default)]
    pub theta: Option<f64>,
    /// Route near-twin names to review.
    #[serde(default)]
    pub near_twin_review: bool,
}

/// Pilot-mode switches.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PilotConfig {
    /// A human approves every line.
    #[serde(default)]
    pub everything_is_a_proposal: bool,
    /// Auto-apply confident lines (future option).
    #[serde(default)]
    pub auto_apply: bool,
}

/// Export settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportConfig {
    /// Accounting journal code.
    pub journal: String,
    /// Enabled export formats.
    #[serde(default)]
    pub formats: Vec<String>,
}

/// Per-company configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompanyConfig {
    /// Company label.
    pub company: String,
    /// Active processes, in run order.
    #[serde(default)]
    pub processes: Vec<String>,
    /// Matching thresholds.
    pub matching: MatchingConfig,
    /// Pilot switches.
    #[serde(default)]
    pub pilot: PilotConfig,
    /// Export settings.
    pub export: ExportConfig,
}

impl CompanyConfig {
    /// Active process names, falling back to the defaults when none are configured.
    pub fn active_processes(&self) -> Vec<String> {
        if self.processes.is_empty() {
            DEFAULT_PROCESSES.iter().map(|s| (*s).to_string()).collect()
        } else {
            self.processes.clone()
        }
    }
}

/// A business-process definition (`config/processes/<name>.yaml`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessDef {
    /// Process id (file stem).
    pub name: String,
    /// Display title.
    #[serde(default)]
    pub title: String,
    /// Layer tag.
    #[serde(default)]
    pub layer: String,
    /// Process that must have run before this one.
    #[serde(default)]
    pub after: Option<String>,
    /// Ordered module names.
    #[serde(default)]
    pub steps: Vec<String>,
    /// Human step name.
    #[serde(default)]
    pub human_step: Option<String>,
    /// Output file names.
    #[serde(default)]
    pub outputs: Vec<String>,
}

/// First 8 hex chars of the SHA-256 of `raw`.
pub fn config_version(raw: &[u8]) -> String {
    hex::encode(Sha256::digest(raw))[..8].to_string()
}

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|source| CoreError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Parse a company configuration from raw YAML bytes, returning it with its version.
pub fn parse_config(raw: &[u8], origin: &Path) -> Result<(CompanyConfig, String)> {
    let cfg = serde_yaml::from_slice(raw).map_err(|source| CoreError::Yaml {
        path: origin.to_path_buf(),
        source,
    })?;
    Ok((cfg, config_version(raw)))
}

/// Load a company configuration and its version string (`pipeline.load_config`).
pub fn load_config(path: &Path) -> Result<(CompanyConfig, String)> {
    parse_config(&read(path)?, path)
}

/// Load `<dir>/<name>.yaml` (`runner.load_process`, without module validation).
pub fn load_process(dir: &Path, name: &str) -> Result<ProcessDef> {
    let path = dir.join(format!("{name}.yaml"));
    if !path.exists() {
        return Err(CoreError::UnknownProcess(name.to_string()));
    }
    serde_yaml::from_slice(&read(&path)?).map_err(|source| CoreError::Yaml { path, source })
}

/// Every process definition in `dir`, sorted by file name (`runner.list_processes`).
pub fn list_processes(dir: &Path) -> Result<Vec<ProcessDef>> {
    let io = |source| CoreError::Io {
        path: dir.to_path_buf(),
        source,
    };
    let mut stems = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(io)? {
        let p = entry.map_err(io)?.path();
        if p.extension().is_some_and(|e| e == "yaml") {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                stems.push(stem.to_string());
            }
        }
    }
    stems.sort();
    stems.iter().map(|s| load_process(dir, s)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn repo_config() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config")
    }

    #[test]
    fn loads_company_demo_with_python_version() {
        let (cfg, ver) = load_config(&repo_config().join("company_demo.yaml")).unwrap();
        assert_eq!(cfg.company, "DEMO WHOLESALER (SYNTHETIC)");
        assert_eq!(cfg.processes, ["bank_match", "bounced_cheque_guard"]);
        assert_eq!(cfg.matching.candidates_per_line, 12);
        assert_eq!(cfg.matching.max_invoices_per_combination, 6);
        assert_eq!(cfg.matching.theta, None);
        assert!(!cfg.matching.near_twin_review);
        assert!(cfg.pilot.everything_is_a_proposal && !cfg.pilot.auto_apply);
        assert_eq!(cfg.export.journal, "BANQUE");
        assert_eq!(ver, PY_VERSION);
    }

    // sha256(config/company_demo.yaml)[:8] printed by the Python loader.
    const PY_VERSION: &str = "b7dea65f";

    #[test]
    fn loads_processes() {
        let dir = repo_config().join("processes");
        let all = list_processes(&dir).unwrap();
        let names: Vec<_> = all.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["bank_match", "bounced_cheque_guard"]);
        assert_eq!(all[0].steps.len(), 5);
        assert_eq!(all[1].after.as_deref(), Some("bank_match"));
        assert!(matches!(
            load_process(&dir, "nope"),
            Err(CoreError::UnknownProcess(_))
        ));
    }

    #[test]
    fn default_processes_when_empty() {
        let raw = b"company: X\nmatching: {candidates_per_line: 1, max_invoices_per_combination: 2, margin_top2: 0.1, min_probability: 0.2}\nexport: {journal: J}\n";
        let (cfg, _) = parse_config(raw, Path::new("mem")).unwrap();
        assert_eq!(
            cfg.active_processes(),
            ["bank_match", "bounced_cheque_guard"]
        );
    }
}
