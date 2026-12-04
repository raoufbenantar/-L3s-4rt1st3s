//! Full-dataset normalizer gate: every dataset is loaded through the collect crate and each bank
//! line's `line_id`, `tokens` and `skeleton` must equal the Python oracle fixture.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use matchpay_collect::load_dataset;
use matchpay_core::normalize as nz;
use serde::Deserialize;

#[derive(Deserialize)]
struct Reference {
    tokens: BTreeMap<String, Vec<String>>,
    skeleton: BTreeMap<String, String>,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn check(set: &str) {
    let fixture = repo_root().join(format!("backend/tests/fixtures/reference_{set}.json"));
    let reference: Reference =
        serde_json::from_slice(&std::fs::read(fixture).expect("fixture")).expect("fixture json");
    let ds = load_dataset(&repo_root(), set).expect("dataset");

    let loaded: BTreeSet<&str> = ds.lines.iter().map(|l| l.line_id.as_str()).collect();
    let expected: BTreeSet<&str> = reference.tokens.keys().map(String::as_str).collect();
    assert_eq!(loaded, expected, "{set}: line ids differ from the fixture");
    assert_eq!(ds.lines.len(), expected.len(), "{set}: duplicate line ids");
    assert_eq!(ds.truth.len(), ds.lines.len(), "{set}: truth rows");

    for l in &ds.lines {
        assert_eq!(
            nz::tokens(&l.label_raw),
            reference.tokens[&l.line_id],
            "{set}: tokens of {:?}",
            l.label_raw
        );
        assert_eq!(
            nz::skeleton(&l.label_raw),
            reference.skeleton[&l.line_id],
            "{set}: skeleton of {:?}",
            l.label_raw
        );
    }
}

#[test]
fn demo() {
    check("demo");
}
#[test]
fn demo2() {
    check("demo2");
}
#[test]
fn dev_a() {
    check("dev_A");
}
#[test]
fn test_b() {
    check("test_B");
}
#[test]
fn test_c() {
    check("test_C");
}
