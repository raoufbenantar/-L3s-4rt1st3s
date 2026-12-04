use std::collections::HashMap;
use std::path::{Path, PathBuf};

use matchpay_automations::bank_match::index::CustomerIndex;
use matchpay_automations::bank_match::model::MatchModel;
use matchpay_automations::bank_match::pipeline::{BankMatch, ModelIdentifier};
use matchpay_automations::runner::{default_process_dir, run_processes};
use matchpay_collect::load_dataset;
use matchpay_core::config::load_config;
use matchpay_core::domain::{Band, DimCustomer, FactBankLine, FactPaymentMatch, LineType};
use matchpay_platform::ledger::reconcile;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn line(label: &str, amount: i64) -> FactBankLine {
    serde_json::from_value(serde_json::json!({
        "line_id": "L", "date": "2026-11-05", "amount": amount, "label_raw": label
    }))
    .unwrap()
}

#[test]
fn near_twin_detector_matches_reference_cases() {
    let customers = vec![
        DimCustomer {
            customer_key: "C1".into(),
            name: "SARL GHERBI SAID".into(),
            ..Default::default()
        },
        DimCustomer {
            customer_key: "C2".into(),
            name: "EURL GHERBI SALAH".into(),
            ..Default::default()
        },
        DimCustomer {
            customer_key: "C3".into(),
            name: "SPA GHERBI KARIM".into(),
            ..Default::default()
        },
    ];
    let index = CustomerIndex::new(&customers, &[]);
    let keys = vec!["C1".to_string(), "C2".to_string(), "C3".to_string()];
    assert_eq!(
        ModelIdentifier::near_twins(&line("VIR GHERBI S", 1000), &index, &keys),
        ["C1", "C2"]
    );
    assert!(ModelIdentifier::near_twins(&line("VIR GHERBI KARIM", 1000), &index, &keys).is_empty());
    assert!(ModelIdentifier::near_twins(
        &line("REMISE CHQ N 1234567 GHERBI", 1000),
        &index,
        &keys[..2]
    )
    .is_empty());
}

#[test]
fn demo_pipeline_runner_and_ledger_match_contract() {
    let root = root();
    let ds = load_dataset(&root, "demo").unwrap();
    let model = MatchModel::load(&root.join("models/bank_match.json")).unwrap();
    let (config, version) = load_config(&root.join("config/company_demo.yaml")).unwrap();
    let identifier = ModelIdentifier::with_config(model.clone(), &config.matching);
    let mut direct_lines = ds.lines.clone();
    let direct = BankMatch::new(&ds.customers, &ds.invoices, &identifier, &config, &version)
        .run(&mut direct_lines)
        .unwrap();
    assert_eq!(direct.len(), ds.lines.len());
    assert!(direct.iter().all(|m| m.status == "proposed"));
    assert!(direct.iter().filter(|m| m.band == Band::Confident).count() > 200);
    assert!(direct.iter().filter(|m| m.band == Band::Event).all(|m| {
        m.flags.iter().any(|f| f.starts_with("linked:"))
            && m.allocations.iter().all(|a| a.amount < 0)
    }));
    let mut used = HashMap::<&str, i64>::new();
    for m in direct.iter().filter(|m| m.band != Band::Event) {
        for a in &m.allocations {
            *used.entry(&a.invoice_no).or_default() += a.amount;
        }
    }
    for invoice in &ds.invoices {
        assert!(used.get(invoice.invoice_no.as_str()).copied().unwrap_or(0) <= invoice.residual);
    }
    assert!(reconcile(&direct_lines, &ds.invoices, &direct).ok());

    let mut runner_lines = ds.lines.clone();
    let run = run_processes(
        &mut runner_lines,
        &ds.customers,
        &ds.invoices,
        &identifier,
        &config,
        &version,
        &default_process_dir(),
    )
    .unwrap();
    assert!(run.ledger_ok, "{:?}", run.violations);
    assert_eq!(run.trace.first().unwrap()["module"], "classify_line");
    assert_eq!(run.trace.last().unwrap()["module"], "verify_ledger");
    let signature = |matches: &[matchpay_core::domain::FactPaymentMatch]| {
        matches
            .iter()
            .map(|m| {
                (
                    m.line_id.clone(),
                    m.customer_key.clone(),
                    m.band,
                    m.method,
                    m.allocations.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(signature(&run.matches), signature(&direct));
}

fn check_python_pipeline(set: &str) {
    let root = root();
    let ds = load_dataset(&root, set).unwrap();
    let model = MatchModel::load(&root.join("models/bank_match.json")).unwrap();
    let (config, version) = load_config(&root.join("config/company_demo.yaml")).unwrap();
    let identifier = ModelIdentifier::with_config(model, &config.matching);
    let mut lines = ds.lines.clone();
    let got = BankMatch::new(&ds.customers, &ds.invoices, &identifier, &config, &version)
        .run(&mut lines)
        .unwrap();
    let fixture: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join(format!("backend/tests/fixtures/pipeline_{set}.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(fixture["config_version"], version);
    let expected = fixture["matches"].as_array().unwrap();
    assert_eq!(got.len(), expected.len());
    let line_types: HashMap<String, LineType> = lines
        .iter()
        .map(|line| (line.line_id.clone(), line.line_type))
        .collect();
    for (actual, expected) in got.iter().zip(expected) {
        let expected_match: FactPaymentMatch = serde_json::from_value(expected.clone()).unwrap();
        assert_eq!(
            actual, &expected_match,
            "{}: full proposal mismatch",
            actual.line_id
        );
        let expected_type: LineType =
            serde_json::from_value(expected["line_type"].clone()).unwrap();
        assert_eq!(
            line_types[&actual.line_id], expected_type,
            "{}: classification mismatch",
            actual.line_id
        );
    }
}

#[test]
fn pipeline_demo_matches_python_oracle() {
    check_python_pipeline("demo");
}

#[test]
fn pipeline_demo2_matches_python_oracle() {
    check_python_pipeline("demo2");
}
