use matchpay_automations::fuzzy::token_set_ratio;
use matchpay_core::domain::{Band, FactBankLine, Method};
use matchpay_core::money::to_da;
use matchpay_core::normalize as nz;
use serde_json::{json, Map, Value};

use crate::error::{ServerError, ServerResult};
use crate::workspace::Workspace;

pub fn enum_value<T: serde::Serialize>(value: T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

pub fn optional_enum<T: serde::Serialize>(value: Option<T>) -> Value {
    value.map_or(Value::Null, enum_value)
}

/// Compact review-table row (`_line_view` in the Python API).
pub fn line_view(workspace: &Workspace, line: &FactBankLine) -> Value {
    let m = workspace.matches.get(&line.line_id);
    let customer = m
        .and_then(|m| m.customer_key.as_ref())
        .and_then(|key| workspace.customers.get(key));
    let mut out = Map::new();
    out.insert("line_id".into(), line.line_id.clone().into());
    out.insert(
        "date".into(),
        line.date.format("%Y-%m-%d").to_string().into(),
    );
    out.insert("amount".into(), to_da(line.amount).into());
    out.insert("label".into(), line.label_raw.clone().into());
    out.insert("line_type".into(), enum_value(line.line_type));
    out.insert("cheque_no".into(), line.cheque_no.clone().into());
    out.insert("row".into(), (line.position + 2).into());
    out.insert("band".into(), m.map_or(Value::Null, |m| enum_value(m.band)));
    out.insert(
        "status".into(),
        m.map_or(Value::Null, |m| m.status.clone().into()),
    );
    out.insert(
        "method".into(),
        m.map_or(Value::Null, |m| optional_enum(m.method)),
    );
    out.insert(
        "confidence".into(),
        m.map_or(Value::Null, |m| m.confidence.into()),
    );
    out.insert(
        "customer_key".into(),
        m.and_then(|m| m.customer_key.clone())
            .map_or(Value::Null, Value::String),
    );
    out.insert(
        "customer_name".into(),
        customer.map_or(Value::Null, |c| c.name.clone().into()),
    );
    out.insert(
        "allocations".into(),
        json!(m
            .map_or(&[][..], |m| m.allocations.as_slice())
            .iter()
            .map(|a| { json!({"invoice_no": a.invoice_no, "amount": to_da(a.amount)}) })
            .collect::<Vec<_>>()),
    );
    out.insert(
        "flags".into(),
        json!(m.map_or(&[][..], |m| m.flags.as_slice())),
    );
    out.insert(
        "reasons".into(),
        json!(m.map_or(&[][..], |m| m.reasons.as_slice())),
    );
    Value::Object(out)
}

/// Import/run status plus canonical record counts.
pub fn status(workspace: &Workspace) -> Value {
    let mut out = Map::new();
    out.insert("loaded".into(), (!workspace.lines.is_empty()).into());
    out.insert("ran".into(), (!workspace.matches.is_empty()).into());
    out.extend(workspace.meta.clone());
    out.insert("counts".into(), json!({
        "lines": workspace.lines.len(), "customers": workspace.customers.len(), "invoices": workspace.invoices.len()
    }));
    Value::Object(out)
}

/// Money and routing counters shown after a run.
pub fn summary(workspace: &Workspace) -> Value {
    let payments: Vec<&FactBankLine> = workspace
        .lines
        .iter()
        .filter(|line| {
            workspace
                .matches
                .get(&line.line_id)
                .is_some_and(|m| ![Band::NotCustomer, Band::Event].contains(&m.band))
        })
        .collect();
    let (mut by_band, mut by_method, mut by_status) = (Map::new(), Map::new(), Map::new());
    let mut da = Map::new();
    for band in ["confident", "review", "unmatched"] {
        da.insert(band.into(), 0.into());
    }
    for line in &payments {
        let m = &workspace.matches[&line.line_id];
        increment(&mut by_band, m.band.as_str());
        increment(&mut by_method, m.method.map_or("none", method_name));
        increment(&mut by_status, &m.status);
        let old = da.get(m.band.as_str()).and_then(Value::as_i64).unwrap_or(0);
        da.insert(m.band.as_str().into(), (old + line.amount).into());
    }
    let approved: i64 = payments
        .iter()
        .filter(|line| {
            workspace.matches[&line.line_id].status == "approved"
                || workspace.matches[&line.line_id].status == "changed"
        })
        .map(|line| line.amount)
        .sum();
    let total: i64 = payments.iter().map(|line| line.amount).sum();
    let events: Vec<_> = workspace
        .matches
        .values()
        .filter(|m| m.band == Band::Event)
        .collect();
    let da_json = Map::from_iter(
        da.into_iter()
            .map(|(key, value)| {
                let da_value = to_da(value.as_i64().unwrap_or(0)).into();
                (key, da_value)
            })
            .collect::<Vec<_>>(),
    );
    json!({
        "payments": payments.len(), "by_band": by_band, "by_method": by_method, "by_status": by_status,
        "da": da_json, "da_total": to_da(total), "da_approved": to_da(approved), "da_unapplied": to_da(total - approved),
        "events": events.len(), "events_pending": events.iter().filter(|m| m.status == "proposed").count(),
        "not_customer": workspace.matches.values().filter(|m| m.band == Band::NotCustomer).count(),
        "ran_at": workspace.meta.get("ran_at").cloned().unwrap_or(Value::Null),
        "run_seconds": workspace.meta.get("run_seconds").cloned().unwrap_or(Value::Null),
        "config_version": workspace.config_version,
    })
}

fn increment(map: &mut Map<String, Value>, key: &str) {
    let next = map.get(key).and_then(Value::as_i64).unwrap_or(0) + 1;
    map.insert(key.into(), next.into());
}

fn method_name(method: Method) -> &'static str {
    match method {
        Method::Rule => "rule",
        Method::Algorithm => "algorithm",
        Method::Model => "model",
        Method::ModelAlgorithm => "model+algorithm",
        Method::Human => "human",
    }
}

/// Sort key used by the review queue.
pub fn line_sort_key(view: &Value) -> (bool, usize, f64) {
    let band = view["band"].as_str();
    let order = match band {
        Some("event") => 0,
        Some("review") => 1,
        Some("unmatched") => 2,
        Some("confident") => 3,
        Some("not_customer") => 4,
        _ => 5,
    };
    let risk = -view["amount"].as_f64().unwrap_or(0.0)
        * (1.0 - view["confidence"].as_f64().unwrap_or(0.0));
    (view["status"].as_str() != Some("proposed"), order, risk)
}

/// Review evidence, candidate invoices and source lineage for one line.
pub fn line_detail(workspace: &Workspace, line_id: &str) -> ServerResult<Value> {
    let line = workspace
        .lines
        .iter()
        .find(|line| line.line_id == line_id)
        .ok_or_else(|| ServerError::NotFound("line not found".into()))?;
    let m = workspace.matches.get(line_id);
    let mut view = line_view(workspace, line);
    let out = view.as_object_mut().expect("line view is an object");
    out.insert(
        "candidates".into(),
        json!(m.map_or(&[][..], |m| m.candidates.as_slice())),
    );
    let mut open_invoices = Map::new();
    if let Some(m) = m {
        for candidate in &m.candidates {
            let rows: Vec<Value> = workspace.invoices.iter()
                .filter(|i| i.customer_key == candidate.customer_key && i.residual > 0)
                .map(|i| json!({
                    "invoice_no": i.invoice_no, "date": i.date.format("%Y-%m-%d").to_string(),
                    "due_date": i.due_date.format("%Y-%m-%d").to_string(), "amount": to_da(i.amount),
                    "available": to_da(workspace.available(&i.invoice_no, line_id)),
                })).collect();
            open_invoices.insert(candidate.customer_key.clone(), json!(rows));
        }
    }
    out.insert("open_invoices".into(), Value::Object(open_invoices));
    out.insert(
        "approved_by".into(),
        m.map_or("", |m| m.approved_by.as_str()).into(),
    );
    out.insert(
        "config_version".into(),
        m.map_or("", |m| m.config_version.as_str()).into(),
    );
    out.insert("source".into(), json!({
        "file": line.source_file, "row": line.position + 2, "bank": line.bank, "label_clean": line.label_clean
    }));
    Ok(view)
}

/// Customer search for the correction screen.
pub fn customers(workspace: &Workspace, query: &str, limit: usize) -> Vec<Value> {
    let cleaned = nz::clean(query);
    let mut ordered = workspace
        .customer_order
        .iter()
        .filter_map(|key| workspace.customers.get(key))
        .collect::<Vec<_>>();
    if !cleaned.is_empty() {
        ordered.sort_by(|a, b| {
            let score = |customer: &matchpay_core::domain::DimCustomer| {
                std::iter::once(&customer.name)
                    .chain(customer.aliases.iter())
                    .map(|text| token_set_ratio(&cleaned, &nz::clean(text)))
                    .fold(0.0, f64::max)
            };
            score(b)
                .partial_cmp(&score(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    ordered.into_iter().take(limit).map(|customer| {
        let open: Vec<Value> = workspace.invoices.iter()
            .filter(|i| i.customer_key == customer.customer_key && i.residual > 0)
            .map(|i| json!({
                "invoice_no": i.invoice_no, "date": i.date.format("%Y-%m-%d").to_string(),
                "amount": to_da(i.amount), "available": to_da(i.residual)
            })).collect();
        json!({
            "customer_key": customer.customer_key, "name": customer.name, "aliases": customer.aliases,
            "ref": customer.r#ref, "open_invoices": open
        })
    }).collect()
}
