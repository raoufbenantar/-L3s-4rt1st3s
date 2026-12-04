//! Customer name index and candidate blocking (port of `features.CustomerIndex`).

use std::collections::HashMap;

use matchpay_core::domain::{DimCustomer, FactInvoice};
use matchpay_core::normalize as nz;

use crate::fuzzy::{extract, token_set_ratio};

/// One normalised spelling of a customer (legal name or alias).
#[derive(Debug, Clone)]
pub struct NameForm {
    /// Original text.
    pub text: String,
    /// Normalised tokens.
    pub tokens: Vec<String>,
    /// Tokens joined by a space.
    pub clean: String,
    /// Consonant skeleton of the whole text.
    pub skel: String,
    /// Skeleton of each token.
    pub skel_tokens: Vec<String>,
    /// Sorted-token key.
    pub key: String,
    /// Whether the form comes from an alias.
    pub is_alias: bool,
}

/// Name forms of all customers plus their open invoices.
#[derive(Debug, Clone)]
pub struct CustomerIndex {
    /// Customers by key.
    pub customers: HashMap<String, DimCustomer>,
    /// Name forms per customer key.
    pub forms: HashMap<String, Vec<NameForm>>,
    /// Open invoices (residual > 0) per customer key.
    pub open_by_customer: HashMap<String, Vec<FactInvoice>>,
    choices: Vec<String>,
    skel_choices: Vec<String>,
    choice_owner: Vec<String>,
}

impl CustomerIndex {
    /// Build the index from customers and the current invoices.
    pub fn new(customers: &[DimCustomer], invoices: &[FactInvoice]) -> Self {
        let mut index = CustomerIndex {
            customers: customers
                .iter()
                .map(|c| (c.customer_key.clone(), c.clone()))
                .collect(),
            forms: HashMap::new(),
            open_by_customer: HashMap::new(),
            choices: Vec::new(),
            skel_choices: Vec::new(),
            choice_owner: Vec::new(),
        };
        for c in customers {
            let spellings = std::iter::once((c.name.as_str(), false))
                .chain(c.aliases.iter().map(|a| (a.as_str(), true)));
            let mut forms = Vec::new();
            for (text, is_alias) in spellings {
                let tokens = nz::tokens(text);
                if tokens.is_empty() {
                    continue;
                }
                let form = NameForm {
                    text: text.to_string(),
                    clean: tokens.join(" "),
                    skel: nz::skeleton(text),
                    skel_tokens: tokens.iter().map(|t| nz::skeleton_token(t)).collect(),
                    key: nz::name_key(text),
                    tokens,
                    is_alias,
                };
                index.choices.push(form.clean.clone());
                index.skel_choices.push(form.skel.clone());
                index.choice_owner.push(c.customer_key.clone());
                forms.push(form);
            }
            index.forms.insert(c.customer_key.clone(), forms);
        }
        index.set_invoices(invoices);
        index
    }

    /// Replace the open-invoice state (invoices with a positive residual, grouped by customer).
    pub fn set_invoices(&mut self, invoices: &[FactInvoice]) {
        self.open_by_customer.clear();
        for i in invoices.iter().filter(|i| i.residual > 0) {
            self.open_by_customer
                .entry(i.customer_key.clone())
                .or_default()
                .push(i.clone());
        }
    }

    /// Up to `k` candidate customer keys for a label, best name score first (score >= 40).
    pub fn candidates(&self, label_clean: &str, label_skel: &str, k: usize) -> Vec<String> {
        if label_clean.is_empty() {
            return Vec::new();
        }
        // Insertion-ordered (key, best score), as a Python dict.
        let mut found: Vec<(&str, f64)> = Vec::new();
        let mut add = |hits: Vec<(f64, usize)>| {
            for (score, idx) in hits {
                let ck = self.choice_owner[idx].as_str();
                match found.iter_mut().find(|(key, _)| *key == ck) {
                    Some(entry) => entry.1 = entry.1.max(score),
                    None => found.push((ck, score.max(0.0))),
                }
            }
        };
        add(extract(label_clean, &self.choices, token_set_ratio, k * 2));
        if !label_skel.is_empty() {
            add(extract(
                label_skel,
                &self.skel_choices,
                token_set_ratio,
                k * 2,
            ));
        }
        found.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal)); // stable
        found
            .into_iter()
            .take(k)
            .filter(|(_, s)| *s >= 40.0)
            .map(|(ck, _)| ck.to_string())
            .collect()
    }
}
