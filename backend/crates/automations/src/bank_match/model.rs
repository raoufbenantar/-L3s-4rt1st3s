//! Pairwise customer-identification model inference (port of `model.py`; weights from
//! `models/bank_match.json`, see `eval/export_model.py`): a fold average of Platt-calibrated
//! logistic regressions, plus per-feature contributions from the explainer regression.

use std::path::Path;

use serde::Deserialize;
use serde_json::{Map, Value};
use thiserror::Error;

use super::features::{FeatureVec, FEATURES};

/// Model loading errors.
#[derive(Debug, Error)]
pub enum ModelError {
    /// The model file could not be read.
    #[error("cannot read model {path}: {source}")]
    Io {
        /// File path.
        path: String,
        /// Underlying error.
        source: std::io::Error,
    },
    /// The model JSON is malformed.
    #[error("invalid model JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// The model does not match the engine's feature set.
    #[error("model mismatch: {0}")]
    Mismatch(String),
}

#[derive(Debug, Clone, Deserialize)]
struct Lr {
    mean: Vec<f64>,
    scale: Vec<f64>,
    coef: Vec<f64>,
    intercept: f64,
}

impl Lr {
    fn decision(&self, x: &FeatureVec) -> f64 {
        let mut z = 0.0;
        for (i, value) in x.iter().enumerate() {
            z += self.coef[i] * (*value - self.mean[i]) / self.scale[i];
        }
        z + self.intercept
    }
}

#[derive(Debug, Clone, Deserialize)]
struct Fold {
    #[serde(flatten)]
    lr: Lr,
    a: f64,
    b: f64,
}

#[derive(Debug, Clone, Deserialize)]
struct Raw {
    features: Vec<String>,
    theta: f64,
    margin: f64,
    folds: Vec<Fold>,
    explainer: Lr,
    #[serde(default)]
    meta: Map<String, Value>,
}

/// One feature's contribution to a candidate's score.
#[derive(Debug, Clone, PartialEq)]
pub struct Evidence {
    /// Feature name.
    pub feature: &'static str,
    /// French sentence describing the feature value.
    pub label: String,
    /// Feature value, rounded to 3 decimals.
    pub value: f64,
    /// Signed contribution, rounded to 3 decimals.
    pub effect: f64,
}

/// The trained model.
#[derive(Debug, Clone)]
pub struct MatchModel {
    folds: Vec<Fold>,
    explainer: Lr,
    /// Confident-band probability threshold.
    pub theta: f64,
    /// Required gap between the best and second candidate.
    pub margin: f64,
    /// Training metadata.
    pub meta: Map<String, Value>,
}

impl MatchModel {
    /// Load `models/bank_match.json`.
    pub fn load(path: &Path) -> Result<Self, ModelError> {
        let bytes = std::fs::read(path).map_err(|source| ModelError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::from_json(&bytes)
    }

    /// Parse the exported model JSON.
    pub fn from_json(bytes: &[u8]) -> Result<Self, ModelError> {
        let raw: Raw = serde_json::from_slice(bytes)?;
        if raw.features.iter().map(String::as_str).ne(FEATURES) {
            return Err(ModelError::Mismatch(
                "feature list differs from the engine's".into(),
            ));
        }
        let n = FEATURES.len();
        let sized = |l: &Lr| l.mean.len() == n && l.scale.len() == n && l.coef.len() == n;
        if raw.folds.is_empty() || !raw.folds.iter().all(|f| sized(&f.lr)) || !sized(&raw.explainer)
        {
            return Err(ModelError::Mismatch(
                "weight vectors do not have 18 entries".into(),
            ));
        }
        Ok(MatchModel {
            folds: raw.folds,
            explainer: raw.explainer,
            theta: raw.theta,
            margin: raw.margin,
            meta: raw.meta,
        })
    }

    /// Calibrated probability that this pair is the right customer.
    pub fn proba(&self, x: &FeatureVec) -> f64 {
        let mut sum = 0.0;
        for f in &self.folds {
            sum += 1.0 / (1.0 + (f.a * f.lr.decision(x) + f.b).exp());
        }
        sum / self.folds.len() as f64
    }

    /// The `top` strongest feature contributions (largest absolute effect first).
    pub fn explain(&self, x: &FeatureVec, top: usize) -> Vec<Evidence> {
        let e = &self.explainer;
        let contrib: Vec<f64> = (0..x.len())
            .map(|i| (x[i] - e.mean[i]) / e.scale[i] * e.coef[i])
            .collect();
        let mut order: Vec<usize> = (0..x.len()).collect();
        order.sort_by(|&a, &b| {
            contrib[b]
                .abs()
                .partial_cmp(&contrib[a].abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        order
            .into_iter()
            .take(top)
            .map(|i| Evidence {
                feature: FEATURES[i],
                label: describe(FEATURES[i], x[i]),
                value: round_dp(x[i], 3),
                effect: round_dp(contrib[i], 3),
            })
            .collect()
    }
}

/// Python `round(x, n)`: correctly rounded decimal expansion (ties to even on the exact value).
fn round_dp(x: f64, digits: usize) -> f64 {
    format!("{x:.digits$}").parse().unwrap_or(x)
}

/// Python `round(x)` for a float: half to even.
fn round_half_even(x: f64) -> i64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 && r % 2.0 != 0.0 {
        (r - x.signum()) as i64
    } else {
        r as i64
    }
}

fn binary_text(feature: &str) -> Option<(&'static str, &'static str)> {
    Some(match feature {
        "exact_key" => (
            "tous les mots du nom sont dans le libellé",
            "le nom complet n'apparaît pas",
        ),
        "arabic_label" => ("libellé en écriture arabe", "libellé en écriture latine"),
        "alias_best" => (
            "reconnu via un alias / nom commercial",
            "reconnu via le nom légal",
        ),
        "is_top_tsr" => (
            "meilleur nom parmi les candidats",
            "un autre nom ressemble davantage",
        ),
        "amt_single" => (
            "une facture ouverte a exactement ce montant",
            "aucune facture seule à ce montant",
        ),
        "amt_combo" => (
            "plusieurs factures ouvertes font exactement ce montant",
            "pas de combinaison exacte",
        ),
        "amt_partial" => (
            "le montant correspond à un paiement partiel",
            "pas de lecture en paiement partiel",
        ),
        "amt_none" => (
            "le montant ne correspond à aucune facture ouverte",
            "le montant correspond aux factures ouvertes",
        ),
        _ => return None,
    })
}

fn continuous_text(feature: &str) -> &'static str {
    match feature {
        "tsr" => "similarité des noms",
        "partial" => "recouvrement partiel du nom",
        "jw_sorted" => "similarité Jaro-Winkler",
        "skel_tsr" => "squelette consonantique (arabe/latin)",
        "name_cov" => "part du nom retrouvée dans le libellé",
        "label_cov" => "part du libellé expliquée par le nom",
        "prefix_hit" => "mots tronqués reconnus",
        "initial_hit" => "initiales reconnues",
        "gap_tsr" => "avance sur le nom suivant",
        _ => "nombre de factures ouvertes", // log_open
    }
}

/// French wording of one feature value for the evidence card (Python `describe`).
pub fn describe(feature: &str, value: f64) -> String {
    if let Some((yes, no)) = binary_text(feature) {
        return (if value >= 0.5 { yes } else { no }).to_string();
    }
    let label = continuous_text(feature);
    match feature {
        "prefix_hit" | "initial_hit" => format!("{label} : {}", value as i64),
        "log_open" => format!("{label} : {}", round_half_even(value.exp_m1())),
        "gap_tsr" => format!("{label} : {value:+.2}"),
        _ => format!("{label} : {:.0}%", value * 100.0),
    }
}
