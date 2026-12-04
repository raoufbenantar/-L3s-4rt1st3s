//! Parity of the Rust normalizer with the Python one on a fixed label set.
//! `normalize_vectors.json` holds the outputs printed by `matchpay.organize.normalize`.

use matchpay_core::normalize as nz;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    label: String,
    tokens: Vec<String>,
    clean: String,
    skeleton: String,
    key: String,
    refs: Vec<String>,
    chq: String,
}

#[test]
fn matches_python_on_all_vectors() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("normalize_vectors.json")).expect("vectors");
    assert!(cases.len() >= 25);
    for c in &cases {
        assert_eq!(nz::tokens(&c.label), c.tokens, "tokens of {:?}", c.label);
        assert_eq!(nz::clean(&c.label), c.clean, "clean of {:?}", c.label);
        assert_eq!(
            nz::skeleton(&c.label),
            c.skeleton,
            "skeleton of {:?}",
            c.label
        );
        assert_eq!(nz::name_key(&c.label), c.key, "name_key of {:?}", c.label);
        assert_eq!(
            nz::extract_invoice_refs(&c.label),
            c.refs,
            "refs of {:?}",
            c.label
        );
        assert_eq!(
            nz::extract_cheque_no(&c.label),
            c.chq,
            "cheque of {:?}",
            c.label
        );
    }
}

#[test]
fn spot_checks() {
    assert_eq!(nz::skeleton("محمد"), "MHMD");
    assert_eq!(nz::skeleton("MOHAMED"), "MHMD");
    assert_eq!(nz::tokens("A.KADER MEZIANE"), ["ABDELKADER", "MEZIANE"]);
    assert_eq!(nz::tokens("B.ALI"), ["BENALI"]);
    assert_eq!(
        nz::extract_invoice_refs("FACT 2024-42x 2024/0117"),
        ["2024-0117"]
    );
    assert_eq!(nz::extract_cheque_no("CHQ N° 1234567"), "1234567");
}
