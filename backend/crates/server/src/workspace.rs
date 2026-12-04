use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use matchpay_automations::bank_match::model::MatchModel;
use matchpay_automations::bank_match::pipeline::ModelIdentifier;
use matchpay_automations::runner::run_processes;
use matchpay_collect::{Allowlist, Discovery};
use matchpay_core::config::{load_config, CompanyConfig};
use matchpay_core::domain::{DimCustomer, FactBankLine, FactInvoice, FactPaymentMatch};
use matchpay_core::money::to_da;
use matchpay_platform::{LineageInput, Store};
use serde_json::{json, Map, Value};

use crate::error::{ServerError, ServerResult};

/// Shared application state: one local workspace plus the allowlisted source scanner.
pub struct AppState {
    pub root: PathBuf,
    workspace: Mutex<Workspace>,
    pub discovery: Discovery,
    /// Gate, connectors, inference tiers, job queue and process agent.
    pub enterprise: crate::enterprise::Enterprise,
}

impl AppState {
    /// Open a workspace using `root/config` and `root/models` (platform settings from
    /// `root/config/platform.yaml`).
    pub fn new(root: PathBuf, database: &Path) -> ServerResult<Arc<Self>> {
        let platform =
            matchpay_core::platform::PlatformConfig::load(&root.join("config/platform.yaml"))?;
        Self::with_platform(root, database, platform)
    }

    /// Same with explicit platform settings (tests point generated paths at a temp dir).
    pub fn with_platform(
        root: PathBuf,
        database: &Path,
        mut platform: matchpay_core::platform::PlatformConfig,
    ) -> ServerResult<Arc<Self>> {
        let workspace = Workspace::new(&root, database)?;
        {
            use matchpay_platform::PlatformRepository;
            workspace
                .store
                .seed_ontology(&matchpay_ontology::seed_rows())?;
        }
        let discovery = Discovery::new(Allowlist::new(
            root.clone(),
            root.join("config/sources.yaml"),
        ));
        platform.paths = platform.paths.resolved(&root);
        let state = Arc::new(Self {
            enterprise: crate::enterprise::Enterprise::new(platform),
            root,
            workspace: Mutex::new(workspace),
            discovery,
        });
        crate::enterprise::spawn_background(&state);
        Ok(state)
    }

    /// Lock the local workspace, recovering state if a previous request panicked.
    ///
    /// Request handlers never hold this guard across an `.await`.
    pub fn workspace(&self) -> MutexGuard<'_, Workspace> {
        self.workspace
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// In-memory working set backed by the canonical SQLite store.
pub struct Workspace {
    pub customers: HashMap<String, DimCustomer>,
    pub customer_order: Vec<String>,
    pub invoices: Vec<FactInvoice>,
    pub lines: Vec<FactBankLine>,
    pub matches: HashMap<String, FactPaymentMatch>,
    pub meta: Map<String, Value>,
    pub config: CompanyConfig,
    pub config_version: String,
    pub model: Option<MatchModel>,
    pub store: Store,
    pub scan: Option<matchpay_collect::Scan>,
}

impl Workspace {
    fn new(root: &Path, database: &Path) -> ServerResult<Self> {
        let (config, config_version) = load_config(&root.join("config/company_demo.yaml"))?;
        Ok(Self {
            customers: HashMap::new(),
            customer_order: vec![],
            invoices: vec![],
            lines: vec![],
            matches: HashMap::new(),
            meta: empty_meta(),
            config,
            config_version,
            model: None,
            store: Store::open(database)?,
            scan: None,
        })
    }

    /// Clear the working set without deleting the append-only audit log or reloading the model.
    pub fn clear(&mut self) {
        self.customers.clear();
        self.customer_order.clear();
        self.invoices.clear();
        self.lines.clear();
        self.matches.clear();
        self.meta = empty_meta();
        self.scan = None;
    }

    /// Validate and atomically replace the current in-memory dataset, then persist it.
    pub fn load(
        &mut self,
        customers: Vec<DimCustomer>,
        invoices: Vec<FactInvoice>,
        statement: matchpay_collect::ImportResult,
        source: &str,
    ) -> ServerResult<()> {
        validate_master_data(&customers, &invoices)?;
        let seen_before = self
            .store
            .lineage_rows()?
            .iter()
            .any(|row| row.file_hash == statement.file_hash);
        self.clear();
        self.customer_order = customers.iter().map(|c| c.customer_key.clone()).collect();
        self.customers = customers
            .into_iter()
            .map(|c| (c.customer_key.clone(), c))
            .collect();
        self.invoices = invoices;
        self.lines = statement.lines;
        let epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let batch = format!("{}-{epoch}", statement.file_hash);
        let credits: i64 = self
            .lines
            .iter()
            .filter(|l| l.amount > 0)
            .map(|l| l.amount)
            .sum();
        let debits: i64 = -self
            .lines
            .iter()
            .filter(|l| l.amount < 0)
            .map(|l| l.amount)
            .sum::<i64>();
        let date_from = self.lines.iter().map(|l| l.date).min().unwrap_or_default();
        let date_to = self.lines.iter().map(|l| l.date).max().unwrap_or_default();
        let checks = json!({
            "rows_parsed": self.lines.len(), "date_from": date_from.format("%Y-%m-%d").to_string(),
            "date_to": date_to.format("%Y-%m-%d").to_string(), "credits": to_da(credits), "debits": to_da(debits),
            "identical_line_warnings": statement.warnings.len(), "customers": self.customers.len(),
            "open_invoices": self.invoices.iter().filter(|i| i.residual > 0).count(), "orphan_invoices": 0,
        });
        self.meta.insert("source".into(), source.into());
        self.meta
            .insert("profile".into(), statement.profile.clone().into());
        self.meta
            .insert("warnings".into(), json!(statement.warnings));
        self.meta.insert(
            "imported_at".into(),
            chrono::Local::now()
                .format("%Y-%m-%dT%H:%M:%S")
                .to_string()
                .into(),
        );
        self.meta
            .insert("file_hash".into(), statement.file_hash.clone().into());
        self.meta.insert("batch".into(), batch.clone().into());
        self.meta.insert("checks".into(), checks.clone());
        self.meta.insert("reimport".into(), seen_before.into());
        self.store.reset()?;
        self.store
            .save_master(&self.customers_in_order(), &self.invoices)?;
        self.store.save_lines(&self.lines, &batch)?;
        self.store.lineage(LineageInput {
            batch: &batch,
            kind: "bank_statement",
            source,
            file_hash: &statement.file_hash,
            profile: &statement.profile,
            records: self.lines.len() as i64,
            checks: &checks,
        })?;
        self.store.audit("system", "import", source, &json!({
            "lines": self.lines.len(), "profile": statement.profile, "file_hash": statement.file_hash
        }))?;
        Ok(())
    }

    /// Run the active YAML business processes and persist every proposal.
    pub fn run(&mut self, root: &Path, actor: &str) -> ServerResult<()> {
        if self.lines.is_empty() {
            return Err(ServerError::BadRequest("import a statement first".into()));
        }
        if self.model.is_none() {
            self.model = Some(MatchModel::load(&root.join("models/bank_match.json"))?);
        }
        let identifier = ModelIdentifier::with_config(
            self.model.clone().expect("model just loaded"),
            &self.config.matching,
        );
        let customers = self.customers_in_order();
        let run = run_processes(
            &mut self.lines,
            &customers,
            &self.invoices,
            &identifier,
            &self.config,
            &self.config_version,
            &root.join("config/processes"),
        )?;
        self.matches = run
            .matches
            .iter()
            .map(|m| (m.line_id.clone(), m.clone()))
            .collect();
        self.meta.insert(
            "ran_at".into(),
            chrono::Local::now()
                .format("%Y-%m-%dT%H:%M:%S")
                .to_string()
                .into(),
        );
        self.meta.insert("run_seconds".into(), run.seconds.into());
        self.meta
            .insert("trace".into(), Value::Array(run.trace.clone()));
        let batch = self
            .meta
            .get("batch")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        self.store.save_lines(&self.lines, &batch)?;
        self.store.save_matches(&run.matches)?;
        self.store.audit(actor, "run_match", &self.config.processes.join(","), &json!({
            "lines": run.matches.len(), "config_version": self.config_version, "seconds": run.seconds,
            "modules": run.trace.len(), "ledger_ok": run.ledger_ok
        }))?;
        Ok(())
    }

    /// Remaining invoice amount after allocations from every other non-rejected payment.
    pub fn available(&self, invoice_no: &str, exclude_line: &str) -> i64 {
        let Some(invoice) = self.invoices.iter().find(|i| i.invoice_no == invoice_no) else {
            return 0;
        };
        let used: i64 = self
            .matches
            .values()
            .filter(|m| {
                m.line_id != exclude_line
                    && m.status != "rejected"
                    && m.band != matchpay_core::domain::Band::Event
            })
            .flat_map(|m| &m.allocations)
            .filter(|a| a.invoice_no == invoice_no)
            .map(|a| a.amount)
            .sum();
        invoice.residual - used
    }

    /// Customers in source-file order, matching the Python workspace's insertion order.
    fn customers_in_order(&self) -> Vec<DimCustomer> {
        self.customer_order
            .iter()
            .filter_map(|key| self.customers.get(key))
            .cloned()
            .collect()
    }

    /// Matches in statement order (Python dict insertion order).
    pub fn ordered_matches(&self) -> Vec<FactPaymentMatch> {
        self.lines
            .iter()
            .filter_map(|line| self.matches.get(&line.line_id).cloned())
            .collect()
    }
}

fn validate_master_data(customers: &[DimCustomer], invoices: &[FactInvoice]) -> ServerResult<()> {
    let known: std::collections::HashSet<&str> = customers
        .iter()
        .map(|customer| customer.customer_key.as_str())
        .collect();
    let mut orphans: Vec<&str> = invoices
        .iter()
        .map(|invoice| invoice.customer_key.as_str())
        .filter(|key| !known.contains(key))
        .collect();
    orphans.sort_unstable();
    orphans.dedup();
    if !orphans.is_empty() {
        let message = format!(
            "invoices reference unknown customers: {}",
            orphans
                .iter()
                .take(5)
                .copied()
                .collect::<Vec<_>>()
                .join(", ")
        );
        return Err(matchpay_collect::CollectError::Validation(vec![message]).into());
    }
    if invoices
        .iter()
        .any(|invoice| invoice.residual > invoice.amount || invoice.residual < 0)
    {
        return Err(matchpay_collect::CollectError::invalid(
            "an invoice has a residual larger than its amount or negative",
        )
        .into());
    }
    Ok(())
}

fn empty_meta() -> Map<String, Value> {
    let mut meta = Map::new();
    meta.insert("source".into(), Value::Null);
    meta.insert("profile".into(), Value::Null);
    meta.insert("warnings".into(), json!([]));
    meta.insert("imported_at".into(), Value::Null);
    meta.insert("ran_at".into(), Value::Null);
    meta
}
