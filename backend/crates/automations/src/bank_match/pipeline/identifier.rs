//! Customer identification: candidate scoring, confidence routing, and ambiguity safeguards.

use std::collections::HashSet;

use matchpay_core::domain::{Candidate, FactBankLine, Method};
use matchpay_core::normalize as nz;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};

use super::super::features::{line_feature_rows, FeatureRow};
use super::super::index::CustomerIndex;
use super::super::model::MatchModel;

/// Customer-identification decision before invoice allocation.
#[derive(Debug, Clone)]
pub struct Decision {
    /// Selected customer, or `None` when the identifier abstains.
    pub customer_key: Option<String>,
    /// Whether name evidence alone is in the confident band.
    pub confident: bool,
    /// Up to three ranked candidates and their evidence.
    pub candidates: Vec<Candidate>,
    /// Human-readable evidence and routing reasons.
    pub reasons: Vec<String>,
}

/// Pluggable customer identifier used by [`super::BankMatch`].
pub trait Identifier {
    /// Method recorded on single-invoice proposals.
    fn method(&self) -> Method;

    /// Identify the customer for one line.
    fn identify(&self, line: &FactBankLine, index: &CustomerIndex) -> Decision;
}

/// Calibrated logistic-regression customer identifier.
#[derive(Debug, Clone)]
pub struct ModelIdentifier {
    /// Local trained model.
    pub model: MatchModel,
    /// Confident-band probability threshold.
    pub theta: f64,
    /// Required top-2 probability margin.
    pub margin: f64,
    /// Minimum probability before abstaining.
    pub min_p: f64,
    /// Candidate-blocking width.
    pub k: usize,
    /// Optional D-13 near-twin safeguard.
    pub near_twin_review: bool,
}

impl ModelIdentifier {
    /// Identifier using the model's own threshold and default routing settings.
    pub fn new(model: MatchModel) -> Self {
        let theta = model.theta;
        Self {
            model,
            theta,
            margin: 0.10,
            min_p: 0.20,
            k: 12,
            near_twin_review: false,
        }
    }

    /// Identifier configured from `company_demo.yaml` values.
    pub fn with_config(model: MatchModel, config: &matchpay_core::config::MatchingConfig) -> Self {
        Self {
            theta: config.theta.unwrap_or(model.theta),
            model,
            margin: config.margin_top2,
            min_p: config.min_probability,
            k: config.candidates_per_line,
            near_twin_review: config.near_twin_review,
        }
    }

    /// D-13: detect surname+initial labels shared by at least two candidate customers.
    pub fn near_twins(line: &FactBankLine, index: &CustomerIndex, keys: &[String]) -> Vec<String> {
        let initials = label_initials(&line.label_raw);
        if initials.is_empty() {
            return vec![];
        }
        let label_words: HashSet<String> = nz::tokens(&line.label_raw)
            .into_iter()
            .filter(|token| token.chars().count() >= 3)
            .collect();
        let mut twins = Vec::new();
        for customer_key in keys {
            let matched = index.forms.get(customer_key).map_or(false, |forms| {
                forms.iter().any(|form| {
                    let tokens: HashSet<&str> = form.tokens.iter().map(String::as_str).collect();
                    let shares_word = tokens.iter().any(|token| label_words.contains(*token));
                    let has_initial = tokens.iter().any(|token| {
                        !label_words.contains(*token)
                            && token.chars().next().is_some_and(|c| initials.contains(&c))
                    });
                    shares_word && has_initial
                })
            });
            if matched {
                twins.push(customer_key.clone());
            }
        }
        if twins.len() >= 2 {
            twins
        } else {
            vec![]
        }
    }

    fn candidates(&self, rows: &[FeatureRow], index: &CustomerIndex) -> Vec<Candidate> {
        let mut scored: Vec<(usize, f64)> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| (i, self.model.proba(&row.vec)))
            .collect();
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        scored
            .iter()
            .take(3)
            .map(|(row_index, probability)| {
                let row = &rows[*row_index];
                let mut evidence = Map::new();
                evidence.insert("matched_form".into(), row.matched_form.clone().into());
                evidence.insert(
                    "top_features".into(),
                    json!(self.model.explain(&row.vec, 4).iter().map(|e| {
                        json!({"feature": e.feature, "label": e.label, "value": e.value, "effect": e.effect})
                    }).collect::<Vec<_>>()),
                );
                Candidate {
                    customer_key: row.customer_key.clone(),
                    name: index
                        .customers
                        .get(&row.customer_key)
                        .map_or_else(|| row.customer_key.clone(), |c| c.name.clone()),
                    probability: round_probability(*probability),
                    evidence,
                }
            })
            .collect()
    }
}

/// Single-letter tokens that are initials rather than a cheque/invoice "N" marker.
fn label_initials(label: &str) -> HashSet<char> {
    static NON_AZ: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^A-Z ]").expect("static regex"));
    let upper = nz::strip_accents(label).to_uppercase();
    let normalized = NON_AZ.replace_all(&upper, " ");
    let raw: Vec<&str> = normalized.split_whitespace().collect();
    raw.iter()
        .enumerate()
        .filter(|(j, token)| {
            token.chars().count() == 1
                && !(**token == "N"
                    && *j > 0
                    && ["CHQ", "CHEQUE", "CH", "FACTURE", "FACT", "FA"].contains(&raw[*j - 1]))
        })
        .filter_map(|(_, token)| token.chars().next())
        .collect()
}

fn round_probability(value: f64) -> f64 {
    format!("{value:.4}").parse().unwrap_or(value)
}

impl Identifier for ModelIdentifier {
    fn method(&self) -> Method {
        Method::Model
    }

    fn identify(&self, line: &FactBankLine, index: &CustomerIndex) -> Decision {
        let rows = line_feature_rows(line, index, self.k);
        if rows.is_empty() {
            return Decision {
                customer_key: None,
                confident: false,
                candidates: vec![],
                reasons: vec!["aucun nom de client reconnu dans le libellé".into()],
            };
        }
        let candidates = self.candidates(&rows, index);
        let p1 = candidates[0].probability;
        let p2 = candidates.get(1).map_or(0.0, |c| c.probability);
        if p1 < self.min_p {
            return Decision {
                customer_key: None,
                confident: false,
                candidates,
                reasons: vec![format!(
                    "meilleur candidat à {p1:.2} seulement : preuves insuffisantes"
                )],
            };
        }
        let mut reasons = vec![format!(
            "nom reconnu : « {} » (p={p1:.2})",
            candidates[0]
                .evidence
                .get("matched_form")
                .and_then(Value::as_str)
                .unwrap_or("")
        )];
        let mut confident = p1 >= self.theta && p1 - p2 >= self.margin;
        if p1 - p2 < self.margin {
            reasons.push(format!(
                "second candidat trop proche ({}, p={p2:.2})",
                candidates[1].name
            ));
        } else if p1 < self.theta {
            reasons.push(format!(
                "probabilité {p1:.2} sous le seuil de confiance {:.2}",
                self.theta
            ));
        }
        if confident && self.near_twin_review {
            let keys: Vec<String> = rows.iter().map(|r| r.customer_key.clone()).collect();
            let twins = Self::near_twins(line, index, &keys);
            if !twins.is_empty() {
                confident = false;
                let names = twins
                    .iter()
                    .take(3)
                    .filter_map(|key| index.customers.get(key))
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                reasons.push(format!(
                    "libellé « nom + initiale » partagé par plusieurs clients ({names}) : à vérifier"
                ));
            }
        }
        Decision {
            customer_key: Some(candidates[0].customer_key.clone()),
            confident,
            candidates,
            reasons,
        }
    }
}
