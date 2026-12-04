//! Business modular processing: YAML L2 processes compose the L1 Bank Match modules.
//!
//! The platform ledger is always appended as `verify_ledger`, so every run includes an MPA-1
//! invariant check regardless of the configured business processes.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use matchpay_core::config::{self, CompanyConfig, ProcessDef};
use matchpay_core::domain::{DimCustomer, FactBankLine, FactInvoice, FactPaymentMatch};
use matchpay_platform::ledger::reconcile;
use serde_json::{json, Value};

use crate::bank_match::pipeline::{elapsed_ms, BankMatch, Identifier, MODULES};
use crate::error::{AutomationError, Result};

/// Default `config/processes` directory in the source repository.
pub fn default_process_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/processes")
}

/// Load and validate one process definition.
pub fn load_process(dir: &Path, name: &str) -> Result<ProcessDef> {
    let process = config::load_process(dir, name).map_err(|error| match error {
        matchpay_core::CoreError::UnknownProcess(name) => AutomationError::UnknownProcess(name),
        other => AutomationError::Core(other),
    })?;
    for step in &process.steps {
        if !MODULES.contains(&step.as_str()) {
            return Err(AutomationError::UnknownModule(step.clone()));
        }
    }
    Ok(process)
}

/// Every valid process definition, sorted by file name.
pub fn list_processes(dir: &Path) -> Result<Vec<ProcessDef>> {
    let processes = config::list_processes(dir)?;
    for process in &processes {
        for step in &process.steps {
            if !MODULES.contains(&step.as_str()) {
                return Err(AutomationError::UnknownModule(step.clone()));
            }
        }
    }
    Ok(processes)
}

/// Output of a complete business-process run.
#[derive(Debug)]
pub struct RunResult {
    /// One proposal per routed statement line, in statement order.
    pub matches: Vec<FactPaymentMatch>,
    /// Per-module timings and summaries, ending with `verify_ledger`.
    pub trace: Vec<Value>,
    /// True when MPA-1 invariants I1-I6 all hold.
    pub ledger_ok: bool,
    /// Ledger violations, normally empty.
    pub violations: Vec<String>,
    /// Whole-run duration in seconds, rounded to three decimals.
    pub seconds: f64,
}

/// Execute the company's active processes on shared proposal state and verify the money ledger.
pub fn run_processes(
    lines: &mut [FactBankLine],
    customers: &[DimCustomer],
    invoices: &[FactInvoice],
    identifier: &dyn Identifier,
    config: &CompanyConfig,
    config_version: &str,
    process_dir: &Path,
) -> Result<RunResult> {
    let started = Instant::now();
    let mut engine = BankMatch::new(customers, invoices, identifier, config, config_version);
    let mut results = std::collections::HashMap::new();
    let mut trace = Vec::new();
    let mut done = HashSet::new();
    for name in config.active_processes() {
        let process = load_process(process_dir, &name)?;
        if let Some(after) = process
            .after
            .as_ref()
            .filter(|after| !done.contains(after.as_str()))
        {
            return Err(AutomationError::ProcessOrder {
                name,
                after: after.clone(),
            });
        }
        for step in &process.steps {
            let module_started = Instant::now();
            let output = engine.execute(step, lines, &mut results)?;
            trace.push(json!({"process": name, "module": step, "ms": elapsed_ms(module_started), "out": output}));
        }
        done.insert(name);
    }
    let matches: Vec<FactPaymentMatch> = lines
        .iter()
        .filter_map(|line| results.get(&line.line_id).cloned())
        .collect();
    let ledger_started = Instant::now();
    let ledger = reconcile(lines, invoices, &matches);
    trace.push(json!({
        "process": "platform", "module": "verify_ledger", "ms": elapsed_ms(ledger_started),
        "out": {"ok": ledger.ok(), "violations": ledger.violations.len()}
    }));
    Ok(RunResult {
        matches,
        trace,
        ledger_ok: ledger.ok(),
        violations: ledger.violations,
        seconds: (started.elapsed().as_secs_f64() * 1000.0).round() / 1000.0,
    })
}
