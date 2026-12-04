//! CSV exports of human-reviewed decisions. Nothing is written into an ERP.
//!
//! Every file starts with a UTF-8 BOM so Excel opens Arabic labels correctly.

use std::collections::HashMap;

use matchpay_core::domain::{Band, DimCustomer, FactBankLine, FactPaymentMatch};
use matchpay_platform::ledger::Ledger;

use crate::error::{AutomationError, Result};

fn decimal(centimes: i64) -> String {
    let sign = if centimes < 0 { "-" } else { "" };
    let absolute = centimes.unsigned_abs();
    format!("{sign}{}.{:02}", absolute / 100, absolute % 100)
}

fn csv_bytes(rows: &[Vec<String>], header: &[&str]) -> Result<Vec<u8>> {
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .flexible(true)
        .from_writer(Vec::new());
    writer
        .write_record(header)
        .map_err(|e| AutomationError::Export(e.to_string()))?;
    for row in rows {
        writer
            .write_record(row)
            .map_err(|e| AutomationError::Export(e.to_string()))?;
    }
    writer
        .flush()
        .map_err(|e| AutomationError::Export(e.to_string()))?;
    let bytes = writer
        .into_inner()
        .map_err(|e| AutomationError::Export(e.into_error().to_string()))?;
    let mut with_bom = b"\xef\xbb\xbf".to_vec();
    with_bom.extend(bytes);
    Ok(with_bom)
}

fn method_name(m: &FactPaymentMatch) -> String {
    m.method
        .and_then(|method| serde_json::to_value(method).ok())
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// One Odoo-style payment row per approved/changed invoice allocation.
pub fn odoo_payments(
    lines: &HashMap<String, FactBankLine>,
    matches: &[FactPaymentMatch],
    customers: &HashMap<String, DimCustomer>,
    journal: &str,
) -> Result<Vec<u8>> {
    let mut rows = Vec::new();
    for m in matches {
        let Some(customer_key) = m.customer_key.as_deref().filter(|_| {
            ["approved", "changed"].contains(&m.status.as_str()) && m.band != Band::Event
        }) else {
            continue;
        };
        let Some(line) = lines.get(&m.line_id) else {
            continue;
        };
        let customer = customers.get(customer_key);
        for allocation in &m.allocations {
            rows.push(vec![
                line.date.format("%Y-%m-%d").to_string(),
                customer.map_or_else(|| customer_key.to_string(), |c| c.name.clone()),
                customer.map_or_else(String::new, |c| c.r#ref.clone()),
                decimal(allocation.amount),
                journal.into(),
                "inbound".into(),
                allocation.invoice_no.clone(),
                format!("{} [{}]", line.label_raw, line.line_id),
            ]);
        }
    }
    csv_bytes(
        &rows,
        &[
            "date",
            "partner_id",
            "partner_ref",
            "amount",
            "journal_id",
            "payment_type",
            "invoice_ref",
            "memo",
        ],
    )
}

/// The whole statement with its decision beside each line.
pub fn matched_statement(
    lines: &[FactBankLine],
    by_line: &HashMap<String, FactPaymentMatch>,
    customers: &HashMap<String, DimCustomer>,
) -> Result<Vec<u8>> {
    let mut rows = Vec::new();
    for line in lines {
        let m = by_line.get(&line.line_id);
        let customer = m
            .and_then(|m| m.customer_key.as_ref())
            .and_then(|key| customers.get(key));
        let allocations = m.map_or_else(String::new, |m| {
            m.allocations
                .iter()
                .map(|a| format!("{}:{}", a.invoice_no, decimal(a.amount)))
                .collect::<Vec<_>>()
                .join(" + ")
        });
        rows.push(vec![
            line.date.format("%Y-%m-%d").to_string(),
            line.label_raw.clone(),
            decimal(line.amount),
            serde_json::to_value(line.line_type)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default(),
            m.map_or_else(String::new, |m| m.band.as_str().into()),
            m.map_or_else(String::new, |m| m.status.clone()),
            customer.map_or_else(String::new, |c| c.name.clone()),
            allocations,
            m.map_or_else(String::new, method_name),
            m.map_or_else(String::new, |m| format!("{:.2}", m.confidence)),
            m.map_or_else(String::new, |m| m.approved_by.clone()),
            m.map_or_else(String::new, |m| m.config_version.clone()),
            line.source_file.clone(),
            (line.position + 2).to_string(),
        ]);
    }
    csv_bytes(
        &rows,
        &[
            "date",
            "label",
            "amount",
            "line_type",
            "band",
            "status",
            "customer",
            "allocations",
            "method",
            "confidence",
            "approved_by",
            "config_version",
            "source_file",
            "source_row",
        ],
    )
}

/// Approved bounced-cheque reversals as receivable/bank journal lines.
pub fn reversal_journal(
    lines: &HashMap<String, FactBankLine>,
    matches: &[FactPaymentMatch],
    customers: &HashMap<String, DimCustomer>,
) -> Result<Vec<u8>> {
    let mut rows = Vec::new();
    for m in matches {
        let Some(customer_key) = m
            .customer_key
            .as_deref()
            .filter(|_| m.band == Band::Event && m.status == "approved")
        else {
            continue;
        };
        let Some(line) = lines.get(&m.line_id) else {
            continue;
        };
        let customer = customers.get(customer_key);
        let amount = decimal(line.amount.saturating_abs());
        let reference = format!("REJET CHQ {}", line.cheque_no);
        let date = line.date.format("%Y-%m-%d").to_string();
        rows.push(vec![
            date.clone(),
            "411 Clients".into(),
            customer.map_or_else(|| customer_key.to_string(), |c| c.name.clone()),
            amount.clone(),
            String::new(),
            reference.clone(),
        ]);
        rows.push(vec![
            date,
            "512 Banque".into(),
            String::new(),
            String::new(),
            amount,
            reference,
        ]);
    }
    csv_bytes(
        &rows,
        &["date", "account", "partner", "debit", "credit", "ref"],
    )
}

/// MPA-1 per-invoice money movements plus statement totals and invariant status.
pub fn money_ledger(ledger: &Ledger, customers: &HashMap<String, DimCustomer>) -> Result<Vec<u8>> {
    let mut invoices = ledger.invoices.iter().collect::<Vec<_>>();
    invoices.sort_by_key(|i| &i.invoice_no);
    let mut rows = Vec::new();
    for invoice in invoices {
        rows.push(vec![
            invoice.invoice_no.clone(),
            invoice.customer_key.clone(),
            customers
                .get(&invoice.customer_key)
                .map_or_else(String::new, |c| c.name.clone()),
            decimal(invoice.residual_before),
            decimal(invoice.committed),
            decimal(invoice.reserved),
            decimal(invoice.reversed),
            decimal(invoice.residual_after),
            decimal(invoice.residual_if_all_approved),
        ]);
    }
    rows.push(vec![]);
    let totals = &ledger.totals;
    rows.push(vec![
        "TOTALS".into(),
        String::new(),
        "credits".into(),
        decimal(totals.credits),
        "allocated_committed".into(),
        decimal(totals.allocated_committed),
        "allocated_reserved".into(),
        decimal(totals.allocated_reserved),
        "unapplied".into(),
        decimal(totals.unapplied),
    ]);
    rows.push(vec![
        "INVARIANTS".into(),
        String::new(),
        if ledger.ok() {
            "OK".into()
        } else {
            ledger
                .violations
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ")
        },
    ]);
    csv_bytes(
        &rows,
        &[
            "invoice_no",
            "customer_key",
            "customer",
            "residual_before",
            "committed",
            "reserved",
            "reversed",
            "residual_after",
            "residual_if_all_approved",
        ],
    )
}
