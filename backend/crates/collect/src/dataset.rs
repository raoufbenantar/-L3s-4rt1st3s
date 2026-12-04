//! Generated dataset directories: customers, invoices, statement and ground truth
//! (port of `eval/common.load_dataset`).

use std::collections::HashMap;
use std::path::Path;

use matchpay_core::domain::{DimCustomer, FactBankLine, FactInvoice};
use matchpay_core::money::da_to_centimes;

use crate::csv_loader::{load_customers, load_invoices, load_statement, read_file};
use crate::error::{CollectError, Result};

/// Ground truth of one statement line (`truth.csv`).
#[derive(Debug, Clone, PartialEq)]
pub struct Truth {
    /// Scenario kind (`ref_in_label`, `partial`, ...).
    pub kind: String,
    /// Name family.
    pub family: String,
    /// True customer.
    pub customer_key: String,
    /// True invoices.
    pub invoices: Vec<String>,
    /// True allocations, centimes.
    pub allocations: Vec<i64>,
    /// Twin customer, when any.
    pub twin: String,
}

/// A loaded dataset.
#[derive(Debug, Clone)]
pub struct Dataset {
    /// Directory name (`demo`, `dev_A`, ...).
    pub name: String,
    /// Customers.
    pub customers: Vec<DimCustomer>,
    /// Invoices.
    pub invoices: Vec<FactInvoice>,
    /// Statement lines.
    pub lines: Vec<FactBankLine>,
    /// Ground truth by `line_id`.
    pub truth: HashMap<String, Truth>,
}

fn pipe_list(s: &str) -> Vec<&str> {
    s.split('|').filter(|x| !x.is_empty()).collect()
}

fn read_truth(path: &Path) -> Result<HashMap<i64, Truth>> {
    let raw = read_file(path)?;
    let bad = |m: String| CollectError::invalid(format!("truth.csv: {m}"));
    let mut reader = csv::Reader::from_reader(raw.as_slice());
    let headers = reader.headers().map_err(|e| bad(e.to_string()))?.clone();
    let col = |rec: &csv::StringRecord, name: &str| -> Result<String> {
        let i = headers
            .iter()
            .position(|h| h == name)
            .ok_or_else(|| bad(format!("missing column '{name}'")))?;
        Ok(rec.get(i).unwrap_or("").to_string())
    };
    let mut out = HashMap::new();
    for rec in reader.records() {
        let rec = rec.map_err(|e| bad(e.to_string()))?;
        let position: i64 = col(&rec, "position")?
            .trim()
            .parse()
            .map_err(|_| bad("bad position".into()))?;
        let allocations = pipe_list(&col(&rec, "allocations")?)
            .into_iter()
            .map(|x| {
                x.trim()
                    .parse::<f64>()
                    .map(da_to_centimes)
                    .map_err(|_| bad(format!("bad allocation '{x}'")))
            })
            .collect::<Result<Vec<_>>>()?;
        let invoices = pipe_list(&col(&rec, "invoice_nos")?)
            .into_iter()
            .map(str::to_owned)
            .collect();
        out.insert(
            position,
            Truth {
                kind: col(&rec, "kind")?,
                family: col(&rec, "family")?,
                customer_key: col(&rec, "customer_key")?,
                invoices,
                allocations,
                twin: col(&rec, "twin")?,
            },
        );
    }
    Ok(out)
}

/// Load `<root>/data/<name>/{statement,truth,customers,invoices}.csv`.
pub fn load_dataset(root: &Path, name: &str) -> Result<Dataset> {
    let dir = root.join("data").join(name);
    if !dir.exists() {
        return Err(CollectError::DatasetMissing(dir));
    }
    let stmt = load_statement(&dir.join("statement.csv"), None)?;
    let mut by_pos = read_truth(&dir.join("truth.csv"))?;
    let mut truth = HashMap::new();
    for l in &stmt.lines {
        let t = by_pos.remove(&l.position).ok_or_else(|| {
            CollectError::invalid(format!("truth.csv: no row for position {}", l.position))
        })?;
        truth.insert(l.line_id.clone(), t);
    }
    Ok(Dataset {
        name: name.to_string(),
        customers: load_customers(&dir.join("customers.csv"))?,
        invoices: load_invoices(&dir.join("invoices.csv"))?,
        lines: stmt.lines,
        truth,
    })
}
