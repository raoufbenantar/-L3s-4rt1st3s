//! BI KPI definitions (formula text for the catalog and the System 2 prefix) and their exact
//! computations on integer centimes / seconds. A zero denominator yields `None`, never NaN.

use serde::Serialize;

/// One KPI definition.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Kpi {
    /// Stable id.
    pub id: &'static str,
    /// BI domain and SCF anchor.
    pub domain: &'static str,
    /// Formula as text.
    pub formula: &'static str,
    /// Friction / automation signal the process agent reads from it.
    pub signal: &'static str,
}

/// The KPI matrix loaded into the ontology.
pub const KPIS: &[Kpi] = &[
    Kpi {
        id: "unapplied_cash_ratio",
        domain: "Treasury & AR (411/512)",
        formula: "sum(unapplied_centimes) / sum(credit_centimes)",
        signal: "High ratio + repeated spreadsheet lookups -> Format B: bank_match review queue",
    },
    Kpi {
        id: "dso",
        domain: "Treasury & AR",
        formula: "AR balance (411) / credit sales (70) * period days",
        signal: "Rising DSO with REJET CHQ events -> bounced_cheque_guard credit-hold proposals",
    },
    Kpi {
        id: "confident_rate",
        domain: "Cash operations",
        formula: "lines in confident band / customer payment lines",
        signal:
            "Compare with the exact-rule baseline; auto_apply only after >= 300 reviewed real cases",
    },
    Kpi {
        id: "rework_ratio",
        domain: "Process efficiency (OCEL 2.0)",
        formula: "traces with repeated edit/re-entry / traces in 30-day window",
        signal: "Deterministic copy between two apps with 0% exceptions -> Format A pipeline",
    },
    Kpi {
        id: "flow_efficiency",
        domain: "Process efficiency",
        formula: "sum(active_task_sec) / (end_ts - start_ts)",
        signal: "Low flow efficiency from file hand-offs -> scheduled connector sync",
    },
    Kpi {
        id: "three_way_variance",
        domain: "Inventory & AP (30/401)",
        formula: "supplier invoices where PO != GRN != bill / supplier invoices",
        signal: "Systematic under/over-billing -> Format B review queue",
    },
    Kpi {
        id: "lineage_completeness",
        domain: "Data quality (PROV-O)",
        formula: "rows linked to meta_lineage / rows; I1-I6 violations = 0",
        signal: "Any violation halts Format A execution and flags /audit",
    },
];

fn ratio(num: i64, den: i64) -> Option<f64> {
    (den != 0).then_some(num as f64 / den as f64)
}

/// Unapplied cash ratio.
pub fn unapplied_cash_ratio(unapplied_centimes: i64, credit_centimes: i64) -> Option<f64> {
    ratio(unapplied_centimes, credit_centimes)
}

/// Days sales outstanding.
pub fn dso(ar_balance_centimes: i64, credit_sales_centimes: i64, period_days: i64) -> Option<f64> {
    ratio(ar_balance_centimes, credit_sales_centimes).map(|r| r * period_days as f64)
}

/// Share of customer-payment lines in the confident band.
pub fn confident_rate(confident: i64, customer_lines: i64) -> Option<f64> {
    ratio(confident, customer_lines)
}

/// Share of traces containing rework.
pub fn rework_ratio(rework_traces: i64, traces: i64) -> Option<f64> {
    ratio(rework_traces, traces)
}

/// Active time over elapsed time.
pub fn flow_efficiency(active_seconds: i64, span_seconds: i64) -> Option<f64> {
    ratio(active_seconds, span_seconds)
}

/// Share of supplier invoices with a PO / GRN / bill mismatch.
pub fn three_way_variance(mismatched: i64, supplier_invoices: i64) -> Option<f64> {
    ratio(mismatched, supplier_invoices)
}

/// Share of rows with lineage.
pub fn lineage_completeness(linked_rows: i64, rows: i64) -> Option<f64> {
    ratio(linked_rows, rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_safe() {
        assert_eq!(unapplied_cash_ratio(2_500, 10_000), Some(0.25));
        assert_eq!(dso(5_000_000, 15_000_000, 90), Some(30.0));
        assert_eq!(flow_efficiency(0, 0), None);
        assert_eq!(KPIS.len(), 7);
    }
}
