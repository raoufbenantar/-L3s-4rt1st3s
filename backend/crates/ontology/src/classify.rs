//! Deterministic (System 0) header → concept classifier and field mapper.
//!
//! This is both the rule fallback when System 1 is off and the exact-signature path. Headers are
//! normalized (accents stripped, lowercase, punctuation → space), matched against the FR / AR /
//! Darija / EN synonyms, then every concept is scored by required-field coverage.

use std::collections::BTreeMap;

use matchpay_core::normalize::strip_accents;
use serde::Serialize;

use crate::concepts::{Concept, CONCEPTS, FIELD_SYNONYMS};

/// Score of one concept for a header row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConceptScore {
    /// Concept id.
    pub concept: &'static str,
    /// Target canonical table.
    pub canonical_table: &'static str,
    /// Heuristic probability in [0, 0.97].
    pub p: f64,
    /// canonical field → source column.
    pub field_map: BTreeMap<String, String>,
    /// Required fields not found.
    pub missing: Vec<&'static str>,
}

/// Normalize a header cell: no accents, lowercase, `n°` → `n`, punctuation → single spaces.
pub fn normalize_header(h: &str) -> String {
    let s = strip_accents(h).to_lowercase().replace('°', " ");
    let spaced: String = s
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Best canonical field for a header and the match quality (1.0 exact, 0.8 contained).
pub fn field_for(header: &str) -> Option<(&'static str, f64)> {
    let h = normalize_header(header);
    if h.is_empty() {
        return None;
    }
    let compact = h.replace(' ', "");
    let mut best: Option<(&'static str, f64, usize)> = None;
    for (field, synonyms) in FIELD_SYNONYMS {
        for syn in synonyms.iter() {
            let quality = if h == *syn || compact == syn.replace(' ', "") {
                1.0
            } else if contains_words(&h, syn) {
                0.8
            } else {
                continue;
            };
            let better = best.map_or(true, |(_, q, len)| {
                quality > q || (quality == q && syn.len() > len)
            });
            if better {
                best = Some((field, quality, syn.len()));
            }
        }
    }
    best.map(|(f, q, _)| (f, q))
}

fn contains_words(haystack: &str, needle: &str) -> bool {
    let words: Vec<&str> = haystack.split(' ').collect();
    let n: Vec<&str> = needle.split(' ').collect();
    words.windows(n.len()).any(|w| w == n.as_slice())
}

/// Score every concept for `columns`, best first.
pub fn classify_columns(columns: &[String]) -> Vec<ConceptScore> {
    let fields: Vec<Option<(&'static str, f64)>> = columns.iter().map(|c| field_for(c)).collect();
    let mut scores: Vec<ConceptScore> = CONCEPTS
        .iter()
        .map(|c| score_concept(c, columns, &fields))
        .collect();
    scores.sort_by(|a, b| b.p.partial_cmp(&a.p).unwrap_or(std::cmp::Ordering::Equal));
    // Ambiguity shrinks confidence: two concepts fitting equally well is not a decision. Concepts
    // that land in the same canonical table (an ERP log vs a custom-app log) are not a conflict.
    if let Some(best) = scores.first().filter(|s| s.p > 0.0) {
        let rival = scores
            .iter()
            .skip(1)
            .find(|s| s.canonical_table != best.canonical_table)
            .map_or(0.0, |s| s.p);
        let margin = ((best.p - rival) / 0.3).clamp(0.0, 1.0);
        scores[0].p = round(scores[0].p * (0.55 + 0.45 * margin));
    }
    scores
}

fn score_concept(
    c: &Concept,
    columns: &[String],
    fields: &[Option<(&'static str, f64)>],
) -> ConceptScore {
    let mut map = BTreeMap::new();
    let mut quality = Vec::new();
    for wanted in c.required.iter().chain(c.optional) {
        if let Some((i, (_, q))) = fields
            .iter()
            .enumerate()
            .filter_map(|(i, f)| f.map(|f| (i, f)))
            .find(|(i, (f, _))| f == wanted && !map.values().any(|v: &String| v == &columns[*i]))
        {
            map.insert((*wanted).to_string(), columns[i].clone());
            quality.push(q);
        }
    }
    let debit_credit = map.contains_key("debit") && map.contains_key("credit");
    let missing: Vec<&'static str> = c
        .required
        .iter()
        .copied()
        .filter(|f| !map.contains_key(*f) && (*f != "amount" || !debit_credit))
        .collect();
    let req = c.required.len().max(1) as f64;
    let coverage = (req - missing.len() as f64) / req;
    let optional = c.optional.iter().filter(|f| map.contains_key(**f)).count() as f64
        / c.optional.len().max(1) as f64;
    let mean_q = if quality.is_empty() {
        0.0
    } else {
        quality.iter().sum::<f64>() / quality.len() as f64
    };
    let unmapped =
        fields.iter().filter(|f| f.is_none()).count() as f64 / fields.len().max(1) as f64;
    let raw = (0.85 * coverage + 0.15 * optional) * coverage * mean_q * (1.0 - 0.25 * unmapped);
    ConceptScore {
        concept: c.id,
        canonical_table: c.canonical_table,
        p: round(raw.min(0.97)),
        field_map: map,
        missing,
    }
}

fn round(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cols(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn headers_normalize_across_languages() {
        assert_eq!(field_for("N° Facture").map(|f| f.0), Some("invoice_no"));
        assert_eq!(field_for("RaisonSociale").map(|f| f.0), Some("name"));
        assert_eq!(field_for("Date opération").map(|f| f.0), Some("date"));
        assert_eq!(field_for("المبلغ").map(|f| f.0), Some("amount"));
        assert_eq!(field_for("Montant TTC (DA)").map(|f| f.0), Some("amount"));
        assert_eq!(field_for("zzz"), None);
    }

    #[test]
    fn spec_example_is_a_customer_master() {
        let s = classify_columns(&cols(&[
            "CodeClient",
            "RaisonSociale",
            "NIF",
            "Solde411",
            "Tel",
        ]));
        assert_eq!(s[0].concept, "customer_master");
        assert!(s[0].p >= 0.85, "{}", s[0].p);
        assert_eq!(
            s[0].field_map.get("customer_key").map(String::as_str),
            Some("CodeClient")
        );
    }

    #[test]
    fn bank_statement_with_debit_credit_columns() {
        let s = classify_columns(&cols(&[
            "Date opération",
            "Libellé",
            "Débit",
            "Crédit",
            "Date valeur",
        ]));
        assert_eq!(s[0].concept, "bank_statement");
        assert!(s[0].missing.is_empty());
    }

    #[test]
    fn event_journals_are_not_ambiguous_between_log_concepts() {
        let s = classify_columns(&cols(&[
            "horodatage",
            "utilisateur",
            "operation",
            "document",
            "montant",
        ]));
        assert_eq!(s[0].canonical_table, "process_events");
        assert!(s[0].p >= 0.85, "{}", s[0].p);
    }

    #[test]
    fn invoices_and_noise() {
        let s = classify_columns(&cols(&[
            "invoice_no",
            "customer_key",
            "date",
            "due_date",
            "amount",
            "residual",
        ]));
        assert_eq!(s[0].concept, "ar_invoices");
        let n = classify_columns(&cols(&["foo", "bar"]));
        assert!(n[0].p < 0.5);
    }
}
