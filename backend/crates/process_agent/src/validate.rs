//! Hard validation gate for generated pipelines: strict YAML parsing, module catalog check, and
//! a read-only dry run through `matchpay-automations::runner` on a cloned dataset. Nothing is
//! written to the store, the ledger or the repository's `config/processes`.

use std::path::{Path, PathBuf};

use matchpay_automations::bank_match::model::MatchModel;
use matchpay_automations::bank_match::pipeline::{ModelIdentifier, MODULES};
use matchpay_automations::runner::{run_processes, RunResult};
use matchpay_core::config::{load_config, CompanyConfig};
use matchpay_core::domain::{DimCustomer, FactBankLine, FactInvoice};
use serde::{Deserialize, Serialize};

use crate::error::{AgentError, Result};

/// Strict shape of a generated pipeline (unknown keys refused).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeneratedProcess {
    /// Process name (file stem).
    pub name: String,
    /// Title.
    #[serde(default)]
    pub title: String,
    /// Layer.
    #[serde(default)]
    pub layer: String,
    /// Required predecessor.
    #[serde(default)]
    pub after: Option<String>,
    /// L1 modules.
    pub steps: Vec<String>,
    /// Human step.
    #[serde(default)]
    pub human_step: Option<String>,
    /// Outputs.
    #[serde(default)]
    pub outputs: Vec<String>,
}

/// Dry-run outcome.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DryRunReport {
    /// Parsed, catalog-valid, ran, ledger OK, every output still a proposal.
    pub passed: bool,
    /// First error, if any.
    pub error: String,
    /// Lines proposed.
    pub proposals: usize,
    /// MPA-1 result.
    pub ledger_ok: bool,
}

/// Parse and check against the module catalog.
pub fn parse(yaml: &str) -> Result<GeneratedProcess> {
    let p: GeneratedProcess =
        serde_yaml::from_str(yaml).map_err(|e| AgentError::Invalid(format!("YAML: {e}")))?;
    if p.name.is_empty()
        || !p
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(AgentError::Invalid("name must be [A-Za-z0-9_]+".into()));
    }
    if p.steps.is_empty() {
        return Err(AgentError::Invalid("no steps".into()));
    }
    if let Some(bad) = p.steps.iter().find(|s| !MODULES.contains(&s.as_str())) {
        return Err(AgentError::Invalid(format!("unknown module '{bad}'")));
    }
    if p.human_step.as_deref() != Some("approve") {
        return Err(AgentError::Invalid(
            "human_step must be 'approve' (no silent automation)".into(),
        ));
    }
    Ok(p)
}

/// Write `yaml` (and its declared predecessor) into a private temporary process dir.
fn stage(root: &Path, p: &GeneratedProcess, yaml: &str) -> Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "mp-dry-{}-{}",
        std::process::id(),
        matchpay_platform::enterprise::new_id("d")
    ));
    let io = |source| AgentError::Io {
        path: dir.display().to_string(),
        source,
    };
    std::fs::create_dir_all(&dir).map_err(io)?;
    std::fs::write(dir.join(format!("{}.yaml", p.name)), yaml).map_err(io)?;
    if let Some(after) = &p.after {
        let src = root.join("config/processes").join(format!("{after}.yaml"));
        std::fs::copy(&src, dir.join(format!("{after}.yaml"))).map_err(|source| {
            AgentError::Io {
                path: src.display().to_string(),
                source,
            }
        })?;
    }
    Ok(dir)
}

/// Run a generated pipeline on copies of the given data.
#[allow(clippy::too_many_arguments)]
pub fn run_pipeline(
    root: &Path,
    yaml: &str,
    lines: &[FactBankLine],
    customers: &[DimCustomer],
    invoices: &[FactInvoice],
    model: &MatchModel,
    base: &CompanyConfig,
    config_version: &str,
) -> Result<RunResult> {
    let p = parse(yaml)?;
    let dir = stage(root, &p, yaml)?;
    let mut cfg = base.clone();
    cfg.processes = p
        .after
        .iter()
        .cloned()
        .chain(std::iter::once(p.name.clone()))
        .collect();
    let identifier = ModelIdentifier::with_config(model.clone(), &cfg.matching);
    let mut lines = lines.to_vec();
    let result = run_processes(
        &mut lines,
        customers,
        invoices,
        &identifier,
        &cfg,
        config_version,
        &dir,
    );
    let _ = std::fs::remove_dir_all(&dir);
    Ok(result?)
}

/// Dry run on the synthetic `data/demo` dataset (the validation fixture).
pub fn dry_run(root: &Path, yaml: &str) -> DryRunReport {
    let attempt = || -> Result<RunResult> {
        let ds = matchpay_collect::load_dataset(root, "demo")?;
        let model = MatchModel::load(&root.join("models/bank_match.json"))
            .map_err(matchpay_automations::AutomationError::from)?;
        let (cfg, ver) = load_config(&root.join("config/company_demo.yaml"))
            .map_err(matchpay_automations::AutomationError::from)?;
        run_pipeline(
            root,
            yaml,
            &ds.lines,
            &ds.customers,
            &ds.invoices,
            &model,
            &cfg,
            &ver,
        )
    };
    match attempt() {
        Ok(run) => {
            let all_proposed = run.matches.iter().all(|m| m.status == "proposed");
            let passed = run.ledger_ok && all_proposed && !run.matches.is_empty();
            DryRunReport {
                passed,
                error: if passed {
                    String::new()
                } else if !run.ledger_ok {
                    format!("ledger: {}", run.violations.join("; "))
                } else {
                    "no proposals or a non-proposal status".into()
                },
                proposals: run.matches.len(),
                ledger_ok: run.ledger_ok,
            }
        }
        Err(e) => DryRunReport {
            passed: false,
            error: e.to_string(),
            proposals: 0,
            ledger_ok: false,
        },
    }
}
