//! Pairwise features for "which customer paid?" (port of `features.py`).

use std::collections::HashSet;

use matchpay_core::domain::{FactBankLine, FactInvoice};
use matchpay_core::normalize as nz;

use super::combos::subset_sums;
use super::index::{CustomerIndex, NameForm};
use crate::fuzzy::{jaro_winkler, partial_ratio, token_set_ratio};

/// Feature names, in model order.
pub const FEATURES: [&str; 18] = [
    "tsr",
    "partial",
    "jw_sorted",
    "skel_tsr",
    "name_cov",
    "label_cov",
    "exact_key",
    "prefix_hit",
    "initial_hit",
    "arabic_label",
    "alias_best",
    "gap_tsr",
    "is_top_tsr",
    "amt_single",
    "amt_combo",
    "amt_partial",
    "amt_none",
    "log_open",
];

const TSR: usize = 0;
const PARTIAL: usize = 1;
const JW_SORTED: usize = 2;
const SKEL_TSR: usize = 3;
const NAME_COV: usize = 4;
const LABEL_COV: usize = 5;
const EXACT_KEY: usize = 6;
const PREFIX_HIT: usize = 7;
const INITIAL_HIT: usize = 8;
const ARABIC_LABEL: usize = 9;
const ALIAS_BEST: usize = 10;
const GAP_TSR: usize = 11;
const IS_TOP_TSR: usize = 12;
const AMT_SINGLE: usize = 13;
const AMT_COMBO: usize = 14;
const AMT_PARTIAL: usize = 15;
const AMT_NONE: usize = 16;
const LOG_OPEN: usize = 17;

/// A feature vector in [`FEATURES`] order.
pub type FeatureVec = [f64; 18];

/// Features of one (line, candidate customer) pair.
#[derive(Debug, Clone, PartialEq)]
pub struct FeatureRow {
    /// Candidate customer key.
    pub customer_key: String,
    /// The 18 features.
    pub vec: FeatureVec,
    /// Text of the best-matching name form (`meta["matched_form"]`).
    pub matched_form: String,
}

struct TokenHits {
    name_cov: f64,
    label_cov: f64,
    prefix: usize,
    initials: usize,
}

/// Share of name tokens found in the label, share of label tokens explained, prefix and initial hits.
fn token_hits(label_toks: &[String], label_skels: &[String], form: &NameForm) -> TokenHits {
    let mut name_hit = 0usize;
    let mut prefix = 0usize;
    let mut used_label: HashSet<usize> = HashSet::new();
    for (nt, ns) in form.tokens.iter().zip(&form.skel_tokens) {
        let mut hit = false;
        for (j, (lt, ls)) in label_toks.iter().zip(label_skels).enumerate() {
            if lt == nt || (!ls.is_empty() && ls == ns && ns.chars().count() >= 2) {
                hit = true;
            } else if lt.chars().count() >= 3
                && (nt.starts_with(lt.as_str()) || lt.starts_with(nt.as_str()))
            {
                hit = true;
                prefix += 1;
            }
            if hit {
                used_label.insert(j);
                break;
            }
        }
        name_hit += usize::from(hit);
    }
    let mut initials = 0usize;
    for (j, lt) in label_toks.iter().enumerate() {
        if lt.chars().count() <= 2
            && !used_label.contains(&j)
            && form.tokens.iter().any(|nt| nt.starts_with(lt.as_str()))
        {
            initials += 1;
            used_label.insert(j);
        }
    }
    TokenHits {
        name_cov: name_hit as f64 / form.tokens.len().max(1) as f64,
        label_cov: used_label.len() as f64 / label_toks.len().max(1) as f64,
        prefix,
        initials,
    }
}

/// `(single, combo, partial)` flags: an invoice with exactly this amount, a combination of
/// invoices, or a larger invoice (partial payment).
pub fn amount_fit(amount: i64, invoices: &[&FactInvoice]) -> (u8, u8, u8) {
    if amount <= 0 || invoices.is_empty() {
        return (0, 0, 0);
    }
    let single = invoices.iter().any(|i| i.residual == amount);
    let combo = !single && !subset_sums(invoices.iter().copied(), amount, 6, 1, 20_000).is_empty();
    let partial = !single && !combo && invoices.iter().any(|i| i.residual > amount);
    (u8::from(single), u8::from(combo), u8::from(partial))
}

struct LabelParts {
    toks: Vec<String>,
    clean: String,
    skels: Vec<String>,
    skel: String,
}

fn label_parts(label: &str) -> LabelParts {
    let toks = nz::tokens(label);
    let skels: Vec<String> = toks.iter().map(|t| nz::skeleton_token(t)).collect();
    LabelParts {
        clean: toks.join(" "),
        skel: skels
            .iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" "),
        toks,
        skels,
    }
}

/// Features of `line` against customer `ck` (list-level `gap_tsr` / `is_top_tsr` are left at 0).
fn pair_features(
    line: &FactBankLine,
    ck: &str,
    label: &LabelParts,
    index: &CustomerIndex,
) -> (FeatureVec, String) {
    let mut sorted_toks = label.toks.clone();
    sorted_toks.sort();
    let label_key = sorted_toks.join(" ");
    let label_set: HashSet<&str> = label.toks.iter().map(String::as_str).collect();
    let mut best = [0.0f64; 18];
    let mut best_score = f64::NEG_INFINITY;
    let mut best_form = String::new();
    for f in index.forms.get(ck).map(Vec::as_slice).unwrap_or(&[]) {
        let tsr = token_set_ratio(&label.clean, &f.clean) / 100.0;
        let skel_tsr = if !label.skel.is_empty() && !f.skel.is_empty() {
            token_set_ratio(&label.skel, &f.skel) / 100.0
        } else {
            0.0
        };
        let part = partial_ratio(&label.clean, &f.clean) / 100.0;
        let jw = jaro_winkler(&label_key, &f.key);
        let hits = token_hits(&label.toks, &label.skels, f);
        let exact = f.tokens.iter().all(|t| label_set.contains(t.as_str()));
        let score = tsr + skel_tsr + hits.name_cov;
        if score > best_score {
            best_score = score;
            best = [0.0; 18];
            best[TSR] = tsr;
            best[PARTIAL] = part;
            best[JW_SORTED] = jw;
            best[SKEL_TSR] = skel_tsr;
            best[NAME_COV] = hits.name_cov;
            best[LABEL_COV] = hits.label_cov;
            best[EXACT_KEY] = f64::from(u8::from(exact));
            best[PREFIX_HIT] = hits.prefix.min(2) as f64;
            best[INITIAL_HIT] = hits.initials.min(2) as f64;
            best[ALIAS_BEST] = f64::from(u8::from(f.is_alias));
            best_form = f.text.clone();
        }
    }
    let invs: Vec<&FactInvoice> = index
        .open_by_customer
        .get(ck)
        .map(|v| v.iter().filter(|i| i.date <= line.date).collect())
        .unwrap_or_default();
    let (s, c, p) = amount_fit(line.amount, &invs);
    best[ARABIC_LABEL] = f64::from(u8::from(nz::has_arabic(&line.label_raw)));
    best[AMT_SINGLE] = f64::from(s);
    best[AMT_COMBO] = f64::from(c);
    best[AMT_PARTIAL] = f64::from(p);
    best[AMT_NONE] = f64::from(u8::from(s == 0 && c == 0 && p == 0));
    best[LOG_OPEN] = (invs.len() as f64).ln_1p();
    (best, best_form)
}

/// Feature vectors for every candidate customer of one line, list-level features filled in.
pub fn line_feature_rows(line: &FactBankLine, index: &CustomerIndex, k: usize) -> Vec<FeatureRow> {
    let label = label_parts(&line.label_raw);
    let mut rows: Vec<FeatureRow> = index
        .candidates(&label.clean, &label.skel, k)
        .into_iter()
        .map(|ck| {
            let (vec, matched_form) = pair_features(line, &ck, &label, index);
            FeatureRow {
                customer_key: ck,
                vec,
                matched_form,
            }
        })
        .collect();
    if !rows.is_empty() {
        let mut tsrs: Vec<f64> = rows.iter().map(|r| r.vec[TSR] + r.vec[SKEL_TSR]).collect();
        tsrs.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        for r in &mut rows {
            let own = r.vec[TSR] + r.vec[SKEL_TSR];
            let other = if own == tsrs[0] && tsrs.len() > 1 {
                tsrs[1]
            } else {
                tsrs[0]
            };
            r.vec[GAP_TSR] = own - other;
            r.vec[IS_TOP_TSR] = f64::from(u8::from(own == tsrs[0]));
        }
    }
    rows
}
