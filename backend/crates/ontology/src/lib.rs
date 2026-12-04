#![forbid(unsafe_code)]

//! `matchpay-ontology`: the semantic BI knowledge the platform and the agents share.
//!
//! * [`scf`]       Algerian SCF classes and key accounts (Loi 07-11)
//! * [`concepts`]  canonical concepts (REA role, target table, required fields) and FR/AR/Darija synonyms
//! * [`classify`]  deterministic header → concept classifier and field mapper (System 0 fallback)
//! * [`kpi`]       KPI formulas computed on integer centimes
//! * [`prompt`]    the static System 2 prompt prefix (prefix-cache friendly)
//! * [`references`] the scientific and standards sources

pub mod classify;
pub mod concepts;
pub mod kpi;
pub mod prompt;
pub mod references;
pub mod scf;

use serde_json::{json, Value};

pub use classify::{classify_columns, field_for, ConceptScore};
pub use concepts::{concept, Concept, Rea, CONCEPTS, SOURCE_CLASSES};

/// Rows for the `bi_ontology_concepts` table:
/// `(concept_id, domain, scf_account, canonical_table, required_fields_json, synonyms_json, rea)`.
pub fn seed_rows() -> Vec<[String; 7]> {
    CONCEPTS
        .iter()
        .map(|c| {
            let fields: Vec<&str> = c.required.iter().chain(c.optional).copied().collect();
            let synonyms: Value = fields
                .iter()
                .filter_map(|f| {
                    concepts::FIELD_SYNONYMS
                        .iter()
                        .find(|(k, _)| k == f)
                        .map(|(k, v)| ((*k).to_string(), json!(v)))
                })
                .collect::<serde_json::Map<String, Value>>()
                .into();
            [
                c.id.to_string(),
                c.domain.to_string(),
                c.scf_account.to_string(),
                c.canonical_table.to_string(),
                json!(c.required).to_string(),
                synonyms.to_string(),
                format!("{:?}", c.rea).to_lowercase(),
            ]
        })
        .collect()
}

/// The whole ontology as JSON (`GET /api/ontology`).
pub fn to_json() -> Value {
    json!({
        "scf_classes": scf::CLASSES.iter().map(|(c, l)| json!({"class": c, "label": l})).collect::<Vec<_>>(),
        "scf_accounts": scf::ACCOUNTS,
        "scf_statements": scf::STATEMENTS,
        "concepts": CONCEPTS,
        "source_classes": SOURCE_CLASSES,
        "kpis": kpi::KPIS,
        "references": references::REFERENCES.iter().map(|(t, c)| json!({"topic": t, "citation": c})).collect::<Vec<_>>(),
    })
}
