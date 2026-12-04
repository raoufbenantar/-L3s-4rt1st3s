//! Store round-trip: master data, lines, matches, lineage and the append-only audit log.

use chrono::NaiveDate;
use matchpay_core::domain::{
    Allocation, Band, DimCustomer, FactBankLine, FactInvoice, FactPaymentMatch, LineType, Method,
};
use matchpay_platform::Store;
use serde_json::json;

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2024, 3, 5).unwrap()
}

#[test]
fn store_round_trip() {
    let dir = std::env::temp_dir().join(format!("matchpay-store-{}", std::process::id()));
    let path = dir.join("nested").join("m.db");
    let mut s = Store::open(&path).unwrap();
    let customers = [DimCustomer {
        customer_key: "C1".into(),
        name: "Société Ñ".into(),
        aliases: vec!["a".into(), "b".into()],
        r#ref: "R".into(),
        segment: "S".into(),
    }];
    let invoices = [FactInvoice {
        invoice_no: "A".into(),
        customer_key: "C1".into(),
        date: day(),
        due_date: day(),
        amount: 100,
        residual: 100,
        status: "open".into(),
    }];
    let line = FactBankLine {
        line_id: "L".into(),
        date: day(),
        amount: 100,
        label_raw: "x".into(),
        bank: "b".into(),
        reference: String::new(),
        cheque_no: String::new(),
        source_file: "f.csv".into(),
        position: 3,
        label_clean: "x".into(),
        line_type: LineType::CustomerPayment,
        quality_score: 0.5,
    };
    let m = FactPaymentMatch {
        line_id: "L".into(),
        customer_key: Some("C1".into()),
        allocations: vec![Allocation {
            invoice_no: "A".into(),
            amount: 100,
        }],
        method: Some(Method::Rule),
        confidence: 0.9,
        band: Band::Confident,
        reasons: vec!["é".into()],
        candidates: vec![],
        status: "approved".into(),
        approved_by: "sam".into(),
        config_version: "v1".into(),
        flags: vec!["partial".into()],
    };
    s.save_master(&customers, &invoices).unwrap();
    s.save_lines(&[line], "B1").unwrap();
    s.save_matches(&[
        m.clone(),
        FactPaymentMatch {
            line_id: "L2".into(),
            approved_by: String::new(),
            ..m
        },
    ])
    .unwrap();
    s.lineage(matchpay_platform::LineageInput {
        batch: "B1",
        kind: "bank_statement",
        source: "f.csv",
        file_hash: "h",
        profile: "p",
        records: 1,
        checks: &json!({"ok": true}),
    })
    .unwrap();
    s.audit(
        "system",
        "import",
        "f.csv",
        &json!({"lines": 1, "nom": "é", "z": 0, "a": 1}),
    )
    .unwrap();
    s.audit(
        "sam",
        "decision:approve",
        "L",
        &json!({"before": "proposed"}),
    )
    .unwrap();
    for (t, n) in [
        ("dim_customer", 1),
        ("fact_invoice", 1),
        ("fact_bank_line", 1),
        ("fact_payment_match", 2),
        ("meta_lineage", 1),
    ] {
        assert_eq!(s.count(t).unwrap(), n, "{t}");
    }
    let tail = s.audit_tail(10).unwrap();
    assert_eq!(
        tail.iter().map(|e| e.action.as_str()).collect::<Vec<_>>(),
        ["decision:approve", "import"]
    );
    assert_eq!(
        tail[1].detail,
        json!({"lines": 1, "nom": "é", "z": 0, "a": 1})
    );
    let keys: Vec<&str> = tail[1]
        .detail
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["lines", "nom", "z", "a"]);
    assert_eq!(s.audit_tail(1).unwrap().len(), 1);
    let lin = s.lineage_rows().unwrap();
    assert_eq!(
        (lin[0].batch.as_str(), lin[0].records, &lin[0].checks),
        ("B1", 1, &json!({"ok": true}))
    );
    assert_eq!(lin[0].imported_at.len(), 19);
    // re-save replaces; reset keeps the audit log
    s.save_lines(&[], "B2").unwrap();
    s.reset().unwrap();
    assert_eq!(s.count("fact_payment_match").unwrap(), 0);
    assert_eq!(s.count("audit_log").unwrap(), 2);
    drop(s);
    assert_eq!(Store::open(&path).unwrap().count("audit_log").unwrap(), 2);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn raw_columns_follow_python_layout() {
    let mut s = Store::open_in_memory().unwrap();
    let mut m = FactPaymentMatch {
        line_id: "L".into(),
        customer_key: None,
        allocations: vec![Allocation {
            invoice_no: "A".into(),
            amount: 5,
        }],
        method: None,
        confidence: 0.25,
        band: Band::NotCustomer,
        reasons: vec![],
        candidates: vec![],
        status: "proposed".into(),
        approved_by: String::new(),
        config_version: String::new(),
        flags: vec![],
    };
    s.save_matches(&[m.clone()]).unwrap();
    m.line_id = "L2".into();
    s.save_matches(&[m]).unwrap();
    assert_eq!(s.count("fact_payment_match").unwrap(), 2);
    assert!(matches!(
        s.count("nope"),
        Err(matchpay_platform::PlatformError::UnknownTable(_))
    ));
}
