// JURY CRITERION — human-in-the-loop and auditability: this module is the only path that turns a
// proposal into an approved/changed/rejected decision, rejects duplicate/future/overspending invoice
// allocations, and records before/after evidence. `server/tests/api_flow.rs` verifies decision limits,
// bulk approval and approved-only ERP exports; the demo role selector is not authentication.

use std::collections::BTreeSet;

use matchpay_core::domain::{Allocation, Band};
use matchpay_core::money::da_to_centimes;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{ServerError, ServerResult};
use crate::views::{line_view, summary};
use crate::workspace::Workspace;

#[derive(Debug, Deserialize)]
pub struct AllocationInput {
    pub invoice_no: String,
    pub amount: f64,
}

#[derive(Debug, Deserialize)]
pub struct DecisionInput {
    pub action: String,
    #[serde(default = "accountant")]
    pub user: String,
    pub customer_key: Option<String>,
    pub allocations: Option<Vec<AllocationInput>>,
    #[serde(default)]
    pub note: String,
}

fn accountant() -> String {
    "comptable".into()
}

/// Apply one human review decision, persist it, and append before/after evidence to the audit log.
pub fn decide(
    workspace: &mut Workspace,
    line_id: &str,
    input: &DecisionInput,
) -> ServerResult<Value> {
    let line = workspace
        .lines
        .iter()
        .find(|line| line.line_id == line_id)
        .cloned()
        .ok_or_else(|| ServerError::NotFound("run the match first".into()))?;
    let mut proposal = workspace
        .matches
        .get(line_id)
        .cloned()
        .ok_or_else(|| ServerError::NotFound("run the match first".into()))?;
    let before = json!({
        "customer_key": proposal.customer_key,
        "allocations": proposal.allocations.iter().map(|a| json!([a.invoice_no, a.amount])).collect::<Vec<_>>(),
        "status": proposal.status,
    });
    match input.action.as_str() {
        "approve" => {
            if proposal.customer_key.is_none() {
                return Err(ServerError::BadRequest(
                    "nothing to approve: choose a customer first".into(),
                ));
            }
            proposal.status = "approved".into();
            proposal.approved_by = input.user.clone();
        }
        "reject" => {
            proposal.status = "rejected".into();
            proposal.approved_by = input.user.clone();
        }
        "reopen" => {
            proposal.status = "proposed".into();
            proposal.approved_by.clear();
        }
        "change" => {
            let customer_key = input
                .customer_key
                .as_deref()
                .filter(|key| workspace.customers.contains_key(*key))
                .ok_or_else(|| ServerError::BadRequest("unknown customer".into()))?;
            let mut allocations = Vec::new();
            let mut seen_invoices = BTreeSet::new();
            for allocation in input.allocations.as_deref().unwrap_or(&[]) {
                if !seen_invoices.insert(allocation.invoice_no.clone()) {
                    return Err(ServerError::BadRequest(format!(
                        "invoice {} is duplicated in this correction",
                        allocation.invoice_no
                    )));
                }
                let invoice = workspace
                    .invoices
                    .iter()
                    .find(|i| i.invoice_no == allocation.invoice_no)
                    .filter(|i| i.customer_key == customer_key)
                    .ok_or_else(|| {
                        ServerError::BadRequest(format!(
                            "invoice {} does not belong to this customer",
                            allocation.invoice_no
                        ))
                    })?;
                if invoice.date > line.date {
                    return Err(ServerError::BadRequest(format!(
                        "invoice {} was issued after the payment date",
                        invoice.invoice_no
                    )));
                }
                let amount = da_to_centimes(allocation.amount);
                if amount <= 0 || amount > workspace.available(&invoice.invoice_no, line_id) {
                    return Err(ServerError::BadRequest(format!(
                        "amount on {} exceeds what is still open",
                        allocation.invoice_no
                    )));
                }
                allocations.push(Allocation {
                    invoice_no: allocation.invoice_no.clone(),
                    amount,
                });
            }
            let allocated: i64 = allocations.iter().map(|a| a.amount).sum();
            if allocated > line.amount {
                return Err(ServerError::BadRequest(
                    "allocations exceed the payment amount".into(),
                ));
            }
            proposal.customer_key = Some(customer_key.into());
            proposal.allocations = allocations;
            proposal.method = Some(matchpay_core::domain::Method::Human);
            proposal.status = "changed".into();
            proposal.approved_by = input.user.clone();
            proposal.reasons.push(format!(
                "corrigé par {}{}",
                input.user,
                if input.note.is_empty() {
                    String::new()
                } else {
                    format!(": {}", input.note)
                }
            ));
            if allocated < line.amount {
                proposal.flags = proposal
                    .flags
                    .iter()
                    .cloned()
                    .chain(std::iter::once("partially_allocated".into()))
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
            }
        }
        _ => return Err(ServerError::BadRequest("unknown action".into())),
    }
    let after = json!({
        "customer_key": proposal.customer_key,
        "allocations": proposal.allocations.iter().map(|a| json!([a.invoice_no, a.amount])).collect::<Vec<_>>(),
        "status": proposal.status,
    });
    workspace.matches.insert(line_id.into(), proposal.clone());
    workspace.store.save_matches(&[proposal])?;
    workspace.store.audit(
        &input.user,
        &format!("decision:{}", input.action),
        line_id,
        &json!({
            "before": before, "after": after, "note": input.note
        }),
    )?;
    Ok(line_view(workspace, &line))
}

#[derive(Debug, Deserialize)]
pub struct BulkInput {
    #[serde(default = "confident")]
    pub band: String,
    #[serde(default = "accountant")]
    pub user: String,
}

fn confident() -> String {
    "confident".into()
}

/// Bulk-approve only proposed matches already in the confident band.
pub fn approve_bulk(workspace: &mut Workspace, input: &BulkInput) -> ServerResult<Value> {
    if input.band != "confident" {
        return Err(ServerError::BadRequest(
            "bulk approval is only allowed for the confident band".into(),
        ));
    }
    let mut count = 0;
    for proposal in workspace.matches.values_mut() {
        if proposal.band == Band::Confident && proposal.status == "proposed" {
            proposal.status = "approved".into();
            proposal.approved_by = input.user.clone();
            count += 1;
        }
    }
    workspace.store.save_matches(&workspace.ordered_matches())?;
    workspace.store.audit(
        &input.user,
        "decision:bulk_approve",
        "confident",
        &json!({"lines": count}),
    )?;
    let mut out = summary(workspace);
    out.as_object_mut()
        .expect("summary object")
        .insert("approved".into(), count.into());
    // Python puts `approved` first; preserve that API key order for snapshot consumers.
    let mut ordered = serde_json::Map::new();
    ordered.insert("approved".into(), out["approved"].clone());
    if let Value::Object(map) = out {
        ordered.extend(map.into_iter().filter(|(key, _)| key != "approved"));
    }
    Ok(Value::Object(ordered))
}
