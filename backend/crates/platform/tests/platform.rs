//! Ledger invariants (pass/violate) and store round-trip.

use chrono::NaiveDate;
use matchpay_core::domain::*;
use matchpay_platform::{reconcile, Store};
use serde_json::json;

fn d(s: &str) -> NaiveDate { NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap() }
fn line(id: &str, date: &str, amount: i64, lt: LineType) -> FactBankLine {
    FactBankLine { line_id: id.into(), date: d(date), amount, label_raw: "X".into(), bank: String::new(),
        reference: String::new(), cheque_no: String::new(), source_file: String::new(), position: 0,
        label_clean: String::new(), line_type: lt, quality_score: 1.0 }
}
fn inv(no: &str, ck: &str, date: &str, residual: i64) -> FactInvoice {
    FactInvoice { invoice_no: no.into(), customer_key: ck.into(), date: d(date), due_date: d(date),
        amount: residual, residual, status: "open".into() }
}
fn m(id: &str, ck: &str, allocs: &[(&str, i64)], band: Band, status: &str) -> FactPaymentMatch {
    FactPaymentMatch { line_id: id.into(), customer_key: Some(ck.into()),
        allocations: allocs.iter().map(|(n, a)| Allocation { invoice_no: (*n).into(), amount: *a }).collect(),
        method: Some(Method::Rule), confidence: 0.9, band, reasons: vec![], candidates: vec![],
        status: status.into(), approved_by: String::new(), config_version: String::new(), flags: vec![] }
}
fn invs() -> Vec<FactInvoice> { vec![inv("A", "C1", "2024-01-01", 1000), inv("B", "C2", "2024-03-01", 500)] }

fn viol(lines: &[FactBankLine], ms: &[FactPaymentMatch]) -> Vec<String> { reconcile(lines, &invs(), ms).violations }

#[test]
fn passing_ledger() {
    let lines = vec![line("L1", "2024-02-01", 800, LineType::CustomerPayment), line("L2", "2024-02-02", -100, LineType::Fee),
        line("L3", "2024-02-03", -300, LineType::ChequeRejection)];
    let ms = vec![m("L1", "C1", &[("A", 800)], Band::Confident, "approved"),
        m("L3", "C1", &[("A", -300)], Band::Event, "approved")];
    let l = reconcile(&lines, &invs(), &ms);
    assert!(l.ok(), "{:?}", l.violations);
    assert_eq!(l.totals.fees, 100);
    assert_eq!(l.totals.reversals, 300);
    assert_eq!(l.invoices[0].residual_after, 500);
    let api = l.api_json(true);
    assert_eq!(api["totals"]["credits"], json!(8.0));
    assert_eq!(api["totals"]["lines"], json!(3));
    assert_eq!(api["invoices"][0]["committed"], json!(8.0));
}

#[test]
fn i1_over_allocation() {
    let v = viol(&[line("L1", "2024-04-01", 100, LineType::CustomerPayment)], &[m("L1", "C1", &[("A", 200)], Band::Review, "proposed")]);
    assert!(v.contains(&"I1 L1: allocated 200 > amount 100".to_string()));
    assert!(v.contains(&"I4 credits != allocated + unapplied".to_string()));
}

#[test]
fn i2_residual_exceeded() {
    let lines = vec![line("L1", "2024-04-01", 800, LineType::CustomerPayment), line("L2", "2024-04-01", 800, LineType::CustomerPayment)];
    let v = viol(&lines, &[m("L1", "C1", &[("A", 800)], Band::Review, "proposed"), m("L2", "C1", &[("A", 800)], Band::Review, "approved")]);
    assert_eq!(v, vec!["I2 A: committed 800 + reserved 800 exceed residual 1000".to_string()]);
}

#[test]
fn i3_non_positive() {
    let v = viol(&[line("L1", "2024-04-01", 100, LineType::CustomerPayment)], &[m("L1", "C1", &[("A", -5)], Band::Review, "proposed")]);
    assert_eq!(v, vec!["I3 L1: non-positive allocation on a credit".to_string()]);
}

#[test]
fn i5_unknown_and_wrong_customer() {
    let lines = vec![line("L1", "2024-04-01", 100, LineType::CustomerPayment)];
    assert_eq!(viol(&lines, &[m("L1", "C1", &[("Z", 50)], Band::Review, "proposed")]), vec!["I5 L1: unknown invoice Z".to_string()]);
    assert_eq!(viol(&lines, &[m("L1", "C1", &[("B", 50)], Band::Review, "proposed")]),
        vec!["I5 L1: invoice B belongs to C2, not C1".to_string()]);
}

#[test]
fn i6_invoice_after_payment_only_when_not_committed() {
    let lines = vec![line("L1", "2024-02-01", 100, LineType::CustomerPayment)];
    assert_eq!(viol(&lines, &[m("L1", "C2", &[("B", 50)], Band::Review, "proposed")]),
        vec!["I6 L1: invoice B dated after the payment".to_string()]);
    assert!(viol(&lines, &[m("L1", "C2", &[("B", 50)], Band::Review, "approved")]).is_empty());
}

#[test]
fn rejected_releases() {
    let l = reconcile(&[line("L1", "2024-04-01", 100, LineType::CustomerPayment)], &invs(), &[m("L1", "C1", &[("A", 100)], Band::Review, "rejected")]);
    assert!(l.ok());
    assert_eq!(l.lines[0].kind, "credit_unmatched");
    assert!(l.invoices.is_empty());
}

#[test]
fn store_round_trip() {
    let mut s = Store::open_in_memory().unwrap();
    s.save_master(&[DimCustomer { customer_key: "C1".into(), name: "N".into(), ..Default::default() }], &invs()).unwrap();
    s.save_lines(&[line("L1", "2024-04-01", 100, LineType::CustomerPayment)], "b1").unwrap();
    s.save_matches(&[m("L1", "C1", &[("A", 100)], Band::Review, "proposed")]).unwrap();
    s.lineage("b1", "bank_statement", "f.csv", "h", "p", 1, &json!({"ok": true})).unwrap();
    s.audit("system", "import", "f.csv", &json!({"lines": 1, "nom": "é"})).unwrap();
    s.audit("u", "export", "x", &json!({})).unwrap();
    let a = s.audit_tail(200).unwrap();
    assert_eq!(a.len(), 2);
    assert_eq!(a[0].actor, "u");
    assert_eq!(a[1].detail, json!({"lines": 1, "nom": "é"}));
    let lr = s.lineage_rows().unwrap();
    assert_eq!(lr[0].batch, "b1");
    assert_eq!(lr[0].checks, json!({"ok": true}));
    assert_eq!(s.count("fact_invoice").unwrap(), 2);
    s.reset().unwrap();
    assert_eq!(s.count("fact_payment_match").unwrap(), 0);
    assert_eq!(s.count("audit_log").unwrap(), 2);
}
