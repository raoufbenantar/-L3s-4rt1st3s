//! One passing and one violating case per ledger invariant (I1-I6), plus the API JSON shape.

use chrono::NaiveDate;
use matchpay_core::domain::{
    Allocation, Band, FactBankLine, FactInvoice, FactPaymentMatch, LineType, Method,
};
use matchpay_platform::reconcile;

fn d(day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2024, 3, day).unwrap()
}

fn invoice(no: &str, cust: &str, day: u32, residual: i64) -> FactInvoice {
    FactInvoice {
        invoice_no: no.into(),
        customer_key: cust.into(),
        date: d(day),
        due_date: d(28),
        amount: residual,
        residual,
        status: "open".into(),
    }
}

fn line(id: &str, day: u32, amount: i64, line_type: LineType) -> FactBankLine {
    FactBankLine {
        line_id: id.into(),
        date: d(day),
        amount,
        label_raw: String::new(),
        bank: String::new(),
        reference: String::new(),
        cheque_no: String::new(),
        source_file: String::new(),
        position: 0,
        label_clean: String::new(),
        line_type,
        quality_score: 1.0,
    }
}

fn mtch(
    id: &str,
    cust: Option<&str>,
    status: &str,
    band: Band,
    allocs: &[(&str, i64)],
) -> FactPaymentMatch {
    FactPaymentMatch {
        line_id: id.into(),
        customer_key: cust.map(Into::into),
        allocations: allocs
            .iter()
            .map(|(n, a)| Allocation {
                invoice_no: (*n).into(),
                amount: *a,
            })
            .collect(),
        method: Some(Method::Rule),
        confidence: 0.9,
        band,
        reasons: vec![],
        candidates: vec![],
        status: status.into(),
        approved_by: String::new(),
        config_version: String::new(),
        flags: vec![],
    }
}

fn violations(l: &[FactBankLine], i: &[FactInvoice], m: &[FactPaymentMatch]) -> Vec<String> {
    reconcile(l, i, m).violations
}

#[test]
fn i1_allocation_within_line_amount() {
    let inv = [invoice("A", "C1", 1, 10_000)];
    let ok = violations(
        &[line("L", 5, 10_000, LineType::CustomerPayment)],
        &inv,
        &[mtch(
            "L",
            Some("C1"),
            "proposed",
            Band::Confident,
            &[("A", 10_000)],
        )],
    );
    assert!(ok.is_empty());
    let bad = violations(
        &[line("L", 5, 6_000, LineType::CustomerPayment)],
        &inv,
        &[mtch(
            "L",
            Some("C1"),
            "proposed",
            Band::Confident,
            &[("A", 10_000)],
        )],
    );
    assert!(bad.contains(&"I1 L: allocated 10000 > amount 6000".to_string()));
    assert!(bad.contains(&"I4 credits != allocated + unapplied".to_string()));
}

#[test]
fn i2_invoice_never_overspent() {
    let inv = [invoice("A", "C1", 1, 10_000)];
    let lines = [
        line("L1", 5, 6_000, LineType::CustomerPayment),
        line("L2", 6, 6_000, LineType::CustomerPayment),
    ];
    let ok = [
        mtch(
            "L1",
            Some("C1"),
            "approved",
            Band::Confident,
            &[("A", 6_000)],
        ),
        mtch("L2", Some("C1"), "rejected", Band::Review, &[("A", 6_000)]),
    ];
    assert!(violations(&lines, &inv, &ok).is_empty());
    let bad = [
        mtch(
            "L1",
            Some("C1"),
            "approved",
            Band::Confident,
            &[("A", 6_000)],
        ),
        mtch("L2", Some("C1"), "proposed", Band::Review, &[("A", 6_000)]),
    ];
    assert_eq!(
        violations(&lines, &inv, &bad),
        vec!["I2 A: committed 6000 + reserved 6000 exceed residual 10000"]
    );
}

#[test]
fn i3_positive_allocations_on_credits() {
    let inv = [invoice("A", "C1", 1, 10_000)];
    let l = [line("L", 5, 10_000, LineType::CustomerPayment)];
    assert!(violations(
        &l,
        &inv,
        &[mtch(
            "L",
            Some("C1"),
            "proposed",
            Band::Confident,
            &[("A", 1)]
        )]
    )
    .is_empty());
    let bad = violations(
        &l,
        &inv,
        &[mtch(
            "L",
            Some("C1"),
            "proposed",
            Band::Confident,
            &[("A", 0)],
        )],
    );
    assert_eq!(bad, vec!["I3 L: non-positive allocation on a credit"]);
}

#[test]
fn i4_statement_conservation() {
    let inv = [invoice("A", "C1", 1, 10_000)];
    let lines = [
        line("L", 5, 10_000, LineType::CustomerPayment),
        line("F", 5, -150, LineType::Fee),
        line("O", 5, -700, LineType::OtherDebit),
    ];
    let led = reconcile(
        &lines,
        &inv,
        &[mtch(
            "L",
            Some("C1"),
            "approved",
            Band::Confident,
            &[("A", 4_000)],
        )],
    );
    assert!(led.ok());
    let t = &led.totals;
    assert_eq!(
        (
            t.credits,
            t.allocated_committed,
            t.unapplied,
            t.fees,
            t.other_debits,
            t.net
        ),
        (10_000, 4_000, 6_000, 150, 700, 9_150)
    );
    // Over-allocation makes unapplied clamp at zero, so conservation fails.
    let bad = violations(
        &lines[..1],
        &inv,
        &[mtch(
            "L",
            Some("C1"),
            "approved",
            Band::Confident,
            &[("A", 12_000)],
        )],
    );
    assert!(bad.contains(&"I4 credits != allocated + unapplied".to_string()));
}

#[test]
fn i5_known_invoice_of_the_matched_customer() {
    let inv = [invoice("A", "C1", 1, 10_000)];
    let l = [line("L", 5, 10_000, LineType::CustomerPayment)];
    let unknown = violations(
        &l,
        &inv,
        &[mtch(
            "L",
            Some("C1"),
            "proposed",
            Band::Confident,
            &[("Z", 100)],
        )],
    );
    assert_eq!(unknown, vec!["I5 L: unknown invoice Z"]);
    let other = violations(
        &l,
        &inv,
        &[mtch(
            "L",
            Some("C2"),
            "proposed",
            Band::Confident,
            &[("A", 100)],
        )],
    );
    assert_eq!(other, vec!["I5 L: invoice A belongs to C1, not C2"]);
}

#[test]
fn i6_invoice_not_dated_after_payment_unless_committed() {
    let inv = [invoice("A", "C1", 20, 10_000)];
    let l = [line("L", 5, 10_000, LineType::CustomerPayment)];
    assert!(violations(
        &l,
        &inv,
        &[mtch(
            "L",
            Some("C1"),
            "approved",
            Band::Confident,
            &[("A", 100)]
        )]
    )
    .is_empty());
    let bad = violations(
        &l,
        &inv,
        &[mtch(
            "L",
            Some("C1"),
            "proposed",
            Band::Confident,
            &[("A", 100)],
        )],
    );
    assert_eq!(bad, vec!["I6 L: invoice A dated after the payment"]);
}

#[test]
fn reversals_reopen_invoices_and_kinds_are_classified() {
    let inv = [invoice("A", "C1", 1, 10_000)];
    let lines = [
        line("P", 5, 10_000, LineType::CustomerPayment),
        line("R", 9, -10_000, LineType::ChequeRejection),
        line("U", 9, 300, LineType::Unknown),
    ];
    let ms = [
        mtch(
            "P",
            Some("C1"),
            "approved",
            Band::Confident,
            &[("A", 10_000)],
        ),
        mtch("R", Some("C1"), "approved", Band::Event, &[("A", -10_000)]),
    ];
    let led = reconcile(&lines, &inv, &ms);
    assert!(led.ok(), "{:?}", led.violations);
    let kinds: Vec<_> = led.lines.iter().map(|l| l.kind.as_str()).collect();
    assert_eq!(kinds, ["credit_matched", "reversal", "credit_unmatched"]);
    let i = &led.invoices[0];
    assert_eq!(
        (i.committed, i.reversed, i.residual_after),
        (10_000, 10_000, 10_000)
    );
    assert_eq!(led.totals.invoices_closed_if_all_approved, 0);
    assert_eq!(led.totals.unapplied_unmatched, 300);
}

#[test]
fn api_json_matches_python_shape() {
    let inv = [invoice("A", "C1", 1, 10_050)];
    let l = [line("L", 5, 10_050, LineType::CustomerPayment)];
    let led = reconcile(
        &l,
        &inv,
        &[mtch(
            "L",
            Some("C1"),
            "proposed",
            Band::Confident,
            &[("A", 10_050)],
        )],
    );
    let v = led.api_json(true);
    assert_eq!(v["ok"], true);
    assert_eq!(v["totals"]["credits"], 100.5);
    assert_eq!(v["totals"]["lines"], 1);
    assert_eq!(v["invoices"][0]["residual_if_all_approved"], 0.0);
    assert!(led.api_json(false).get("invoices").is_none());
    assert_eq!(led.to_dict()["lines"][0]["unapplied"], 0);
}

/// Expected values printed by the Python `reconcile` + `/api/ledger?detail` formatting on the same dataset.
#[test]
fn parity_with_python_output() {
    let inv = [
        invoice("A", "C1", 1, 10_050),
        invoice("B", "C1", 20, 500),
        invoice("Z", "C2", 1, 9),
    ];
    let lines = [
        line("P", 5, 10_050, LineType::CustomerPayment),
        line("R", 9, -10_050, LineType::ChequeRejection),
        line("F", 9, -150, LineType::Fee),
        line("U", 9, 300, LineType::Unknown),
        line("Q", 6, 500, LineType::CustomerPayment),
    ];
    let ms = [
        mtch(
            "P",
            Some("C1"),
            "approved",
            Band::Confident,
            &[("A", 10_050)],
        ),
        mtch("R", Some("C1"), "approved", Band::Event, &[("A", -10_050)]),
        mtch("Q", Some("C1"), "proposed", Band::Review, &[("B", 500)]),
    ];
    let led = reconcile(&lines, &inv, &ms);
    let expected_api: serde_json::Value = serde_json::from_str(r#"{"ok": false, "violations": ["I6 Q: invoice B dated after the payment"], "totals": {"credits": 108.5, "debits": 102.0, "allocated_committed": 100.5, "allocated_reserved": 5.0, "unapplied": 3.0, "unapplied_unmatched": 3.0, "fees": 1.5, "reversals": 100.5, "other_debits": 0.0, "lines": 5, "net": 6.5, "invoices_touched": 2, "invoices_closed_if_all_approved": 1}, "invoices": [{"invoice_no": "A", "customer_key": "C1", "residual_before": 100.5, "committed": 100.5, "reserved": 0.0, "reversed": 100.5, "residual_after": 100.5, "residual_if_all_approved": 100.5}, {"invoice_no": "B", "customer_key": "C1", "residual_before": 5.0, "committed": 0.0, "reserved": 5.0, "reversed": 0.0, "residual_after": 5.0, "residual_if_all_approved": 0.0}]}"#).unwrap();
    assert_eq!(led.api_json(true), expected_api);
    let expected_lines: serde_json::Value = serde_json::from_str(r#"[{"line_id": "P", "date": "2024-03-05", "amount": 10050, "kind": "credit_matched", "customer_key": "C1", "allocated": 10050, "unapplied": 0, "status": "approved", "band": "confident"}, {"line_id": "R", "date": "2024-03-09", "amount": -10050, "kind": "reversal", "customer_key": "C1", "allocated": -10050, "unapplied": 0, "status": "approved", "band": "event"}, {"line_id": "F", "date": "2024-03-09", "amount": -150, "kind": "fee", "customer_key": null, "allocated": 0, "unapplied": 0, "status": "none", "band": "none"}, {"line_id": "U", "date": "2024-03-09", "amount": 300, "kind": "credit_unmatched", "customer_key": null, "allocated": 0, "unapplied": 300, "status": "none", "band": "none"}, {"line_id": "Q", "date": "2024-03-06", "amount": 500, "kind": "credit_matched", "customer_key": "C1", "allocated": 500, "unapplied": 0, "status": "proposed", "band": "review"}]"#).unwrap();
    assert_eq!(led.to_dict()["lines"], expected_lines);
}

#[test]
fn rejected_releases_allocations() {
    let l = reconcile(
        &[line("L1", 10, 100, LineType::CustomerPayment)],
        &[invoice("A", "C1", 1, 1000)],
        &[mtch(
            "L1",
            Some("C1"),
            "rejected",
            Band::Review,
            &[("A", 100)],
        )],
    );
    assert!(l.ok());
    assert_eq!(l.lines[0].kind, "credit_unmatched");
    assert_eq!(l.lines[0].unapplied, 100);
    assert!(l.invoices.is_empty());
}

#[test]
fn json_keys_in_python_order() {
    let l = reconcile(
        &[line("L1", 10, 100, LineType::CustomerPayment)],
        &[invoice("A", "C1", 1, 1000)],
        &[mtch(
            "L1",
            Some("C1"),
            "proposed",
            Band::Review,
            &[("A", 100)],
        )],
    );
    let keys = |v: &serde_json::Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(
        keys(&l.to_dict()),
        ["ok", "totals", "violations", "lines", "invoices"]
    );
    let api = l.api_json(true);
    assert_eq!(keys(&api), ["ok", "violations", "totals", "invoices"]);
    assert_eq!(
        keys(&api["totals"]),
        [
            "credits",
            "debits",
            "allocated_committed",
            "allocated_reserved",
            "unapplied",
            "unapplied_unmatched",
            "fees",
            "reversals",
            "other_debits",
            "lines",
            "net",
            "invoices_touched",
            "invoices_closed_if_all_approved"
        ]
    );
    assert_eq!(
        keys(&api["invoices"][0]),
        [
            "invoice_no",
            "customer_key",
            "residual_before",
            "committed",
            "reserved",
            "reversed",
            "residual_after",
            "residual_if_all_approved"
        ]
    );
}
