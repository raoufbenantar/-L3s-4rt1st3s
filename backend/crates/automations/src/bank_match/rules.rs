//! Deterministic line classification and invoice-reference rules.
//!
//! Rules run before the model: an exact invoice reference is stronger evidence than a name score.
//! Future invoices are deliberately ignored (MPA-1 invariant I6).

use std::collections::HashMap;

use matchpay_core::domain::{Allocation, FactBankLine, FactInvoice, LineType};
use matchpay_core::normalize as nz;
use once_cell::sync::Lazy;
use regex::Regex;

static FEE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(FRAIS|COMMISSION|COMM|AGIOS|TENUE DE COMPTE|TIMBRE|TVA SUR FRAIS)\b")
        .expect("static regex")
});
static REJECT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(REJET|IMPAYE|RETOUR)\b.*\b(CHQ|CHEQUE)\b|\b(CHQ|CHEQUE)\b.*\b(REJET|IMPAYE|RETOUR)\b")
        .expect("static regex")
});

/// Format centimes like Python's `f"{centimes / 100:,.2f} DA".replace(",", " ")`.
pub(crate) fn da(centimes: i64) -> String {
    let negative = centimes < 0;
    let absolute = centimes.unsigned_abs();
    let whole = absolute / 100;
    let digits = whole.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(' ');
        }
        grouped.push(ch);
    }
    format!(
        "{}{grouped}.{:02} DA",
        if negative { "-" } else { "" },
        absolute % 100
    )
}

/// Classify into the closed set used by the canonical schema.
pub fn classify_line(line: &FactBankLine) -> LineType {
    match line.amount.cmp(&0) {
        std::cmp::Ordering::Less if REJECT.is_match(&line.label_raw) => LineType::ChequeRejection,
        std::cmp::Ordering::Less if FEE.is_match(&line.label_raw) => LineType::Fee,
        std::cmp::Ordering::Less => LineType::OtherDebit,
        std::cmp::Ordering::Greater => LineType::CustomerPayment,
        std::cmp::Ordering::Equal => LineType::Unknown,
    }
}

/// Result of matching invoice references found in a bank label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleMatch {
    /// The single customer owning every referenced invoice.
    pub customer_key: String,
    /// Proposed allocations, in label order for partial payments.
    pub allocations: Vec<Allocation>,
    /// Human-readable evidence.
    pub reasons: Vec<String>,
    /// `partial` or `overpayment`, when applicable.
    pub flags: Vec<String>,
    /// False when the payment does not exactly equal the referenced open residuals.
    pub exact: bool,
}

/// Match invoice number(s) in a label only when all of them belong to one customer.
pub fn reference_match(
    line: &FactBankLine,
    open_by_no: &HashMap<String, FactInvoice>,
) -> Option<RuleMatch> {
    let mut refs = Vec::<String>::new();
    for reference in nz::extract_invoice_refs(&line.label_raw) {
        if refs.contains(&reference) {
            continue;
        }
        if open_by_no
            .get(&reference)
            .is_some_and(|invoice| invoice.date <= line.date)
        {
            refs.push(reference);
        }
    }
    if refs.is_empty() {
        return None;
    }
    let invoices: Vec<&FactInvoice> = refs.iter().filter_map(|r| open_by_no.get(r)).collect();
    let customer_key = invoices.first()?.customer_key.clone();
    if invoices.iter().any(|i| i.customer_key != customer_key) {
        return None;
    }
    let total: i64 = invoices.iter().map(|i| i.residual).sum();
    let reasons = vec![format!(
        "n° de facture {} trouvé dans le libellé",
        refs.join(", ")
    )];
    if line.amount == total {
        return Some(RuleMatch {
            customer_key,
            allocations: invoices
                .iter()
                .map(|i| Allocation {
                    invoice_no: i.invoice_no.clone(),
                    amount: i.residual,
                })
                .collect(),
            reasons: [reasons, vec!["montant égal au solde ouvert".into()]].concat(),
            flags: vec![],
            exact: true,
        });
    }
    if line.amount < total {
        let mut left = line.amount;
        let mut allocations = Vec::new();
        for invoice in invoices {
            let amount = left.min(invoice.residual);
            if amount > 0 {
                allocations.push(Allocation {
                    invoice_no: invoice.invoice_no.clone(),
                    amount,
                });
            }
            left -= amount;
        }
        return Some(RuleMatch {
            customer_key,
            allocations,
            reasons: [
                reasons,
                vec![format!(
                    "paie {} sur {} ouverts",
                    da(line.amount),
                    da(total)
                )],
            ]
            .concat(),
            flags: vec!["partial".into()],
            exact: false,
        });
    }
    Some(RuleMatch {
        customer_key,
        allocations: invoices
            .iter()
            .map(|i| Allocation {
                invoice_no: i.invoice_no.clone(),
                amount: i.residual,
            })
            .collect(),
        reasons: [
            reasons,
            vec![format!(
                "montant supérieur de {} aux factures citées",
                da(line.amount - total)
            )],
        ]
        .concat(),
        flags: vec!["overpayment".into()],
        exact: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn line(label: &str, amount: i64) -> FactBankLine {
        FactBankLine {
            line_id: "L".into(),
            date: NaiveDate::from_ymd_opt(2026, 11, 5).unwrap(),
            amount,
            label_raw: label.into(),
            ..serde_json::from_value(serde_json::json!({
                "line_id":"L", "date":"2026-11-05", "amount":amount, "label_raw":label
            }))
            .unwrap()
        }
    }

    fn invoice(no: &str, customer: &str, amount: i64, date: NaiveDate) -> FactInvoice {
        FactInvoice {
            invoice_no: no.into(),
            customer_key: customer.into(),
            date,
            due_date: date,
            amount,
            residual: amount,
            status: "open".into(),
        }
    }

    #[test]
    fn classifies_closed_line_types() {
        assert_eq!(
            classify_line(&line("FRAIS TENUE DE COMPTE", -15_000)),
            LineType::Fee
        );
        assert_eq!(
            classify_line(&line("REJET CHQ N 1234567 IMPAYE", -100_000)),
            LineType::ChequeRejection
        );
        assert_eq!(
            classify_line(&line("VIR X", 100_000)),
            LineType::CustomerPayment
        );
        assert_eq!(classify_line(&line("OTHER", -1)), LineType::OtherDebit);
        assert_eq!(classify_line(&line("ZERO", 0)), LineType::Unknown);
    }

    #[test]
    fn reference_full_partial_and_future() {
        let date = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
        let inv = invoice("2026-0001", "C1", 50_000, date);
        let open = HashMap::from([(inv.invoice_no.clone(), inv)]);
        let full = reference_match(&line("REGLEMENT FA 2026-0001", 50_000), &open).unwrap();
        assert!(full.exact);
        assert_eq!(full.customer_key, "C1");
        let partial = reference_match(&line("REGLEMENT FA 2026-0001", 20_000), &open).unwrap();
        assert!(!partial.exact);
        assert_eq!(partial.flags, ["partial"]);
        assert_eq!(partial.allocations[0].amount, 20_000);
        assert_eq!(da(124_500_010), "1 245 000.10 DA");

        let future = invoice(
            "2026-0009",
            "C1",
            50_000,
            NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(),
        );
        let open = HashMap::from([(future.invoice_no.clone(), future)]);
        assert!(reference_match(&line("REGLEMENT FA 2026-0009", 50_000), &open).is_none());
    }
}
