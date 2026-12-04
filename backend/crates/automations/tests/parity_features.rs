//! Parity gates against the Python oracle: `features_first_60` on all five datasets (1e-9) and
//! model probabilities / explanations on Python-printed feature vectors (1e-12).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use matchpay_automations::bank_match::features::{line_feature_rows, FEATURES};
use matchpay_automations::bank_match::index::CustomerIndex;
use matchpay_automations::bank_match::model::MatchModel;
use matchpay_automations::bank_match::rules::classify_line;
use matchpay_collect::load_dataset;
use matchpay_core::domain::LineType;
use serde::de::{MapAccess, Visitor};
use serde::Deserialize;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// Candidate rows of one line in the oracle's (Python dict insertion) order.
struct Ordered(Vec<(String, Vec<f64>)>);

impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Ordered;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a map of customer key to feature vector")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Ordered, A::Error> {
                let mut rows = Vec::new();
                while let Some(kv) = m.next_entry::<String, Vec<f64>>()? {
                    rows.push(kv);
                }
                Ok(Ordered(rows))
            }
        }
        d.deserialize_map(V)
    }
}

#[derive(Deserialize)]
struct Reference {
    features_first_60: BTreeMap<String, Ordered>,
}

fn is_customer_payment(line: &matchpay_core::domain::FactBankLine) -> bool {
    classify_line(line) == LineType::CustomerPayment
}

fn check(set: &str) {
    let root = repo_root();
    let fixture = root.join(format!("backend/tests/fixtures/reference_{set}.json"));
    let reference: Reference =
        serde_json::from_slice(&std::fs::read(fixture).expect("fixture")).expect("json");
    let ds = load_dataset(&root, set).expect("dataset");
    let index = CustomerIndex::new(&ds.customers, &ds.invoices);
    let mut seen = 0;
    for line in ds.lines.iter().take(60).filter(|l| is_customer_payment(l)) {
        let want = &reference.features_first_60[&line.line_id];
        let rows = line_feature_rows(line, &index, 12);
        let got: Vec<&str> = rows.iter().map(|r| r.customer_key.as_str()).collect();
        let want_keys: Vec<&str> = want.0.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            got, want_keys,
            "{set}: candidate order of {:?}",
            line.label_raw
        );
        for (r, (_, w)) in rows.iter().zip(&want.0) {
            for (i, name) in FEATURES.iter().enumerate() {
                assert!(
                    (r.vec[i] - w[i]).abs() <= 1e-9,
                    "{set} {:?} {} {name}: {} vs {}",
                    line.label_raw,
                    r.customer_key,
                    r.vec[i],
                    w[i]
                );
            }
            seen += 1;
        }
    }
    assert!(seen > 0, "{set}: no rows compared");
    assert_eq!(
        reference.features_first_60.len(),
        ds.lines
            .iter()
            .take(60)
            .filter(|l| is_customer_payment(l))
            .count()
    );
}

#[test]
fn features_demo() {
    check("demo");
}
#[test]
fn features_demo2() {
    check("demo2");
}
#[test]
fn features_dev_a() {
    check("dev_A");
}
#[test]
fn features_test_b() {
    check("test_B");
}
#[test]
fn features_test_c() {
    check("test_C");
}

#[derive(Deserialize)]
struct Sample {
    x: Vec<f64>,
    proba: f64,
    explain: Vec<SampleEvidence>,
}

#[derive(Deserialize)]
struct SampleEvidence {
    feature: String,
    label: String,
    value: f64,
    effect: f64,
}

#[test]
fn model_matches_python() {
    let root = repo_root();
    let model = MatchModel::load(&root.join("models/bank_match.json")).expect("model");
    assert_eq!((model.theta, model.margin), (0.5, 0.1));
    let samples: Vec<Sample> = serde_json::from_slice(
        &std::fs::read(root.join("backend/tests/fixtures/model_vectors.json")).expect("vectors"),
    )
    .expect("json");
    assert!(samples.len() >= 20);
    for s in &samples {
        let mut x = [0.0; 18];
        x.copy_from_slice(&s.x);
        let p = model.proba(&x);
        assert!((p - s.proba).abs() <= 1e-12, "proba {p} vs {}", s.proba);
        let ev = model.explain(&x, 4);
        assert_eq!(ev.len(), s.explain.len());
        for (a, b) in ev.iter().zip(&s.explain) {
            assert_eq!((a.feature, &a.label), (b.feature.as_str(), &b.label));
            assert_eq!((a.value, a.effect), (b.value, b.effect));
        }
    }
}
