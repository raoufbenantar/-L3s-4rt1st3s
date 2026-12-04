//! Canonical business model (port of `matchpay/schema.py`).
//!
//! Field names are identical to the Python dataclasses so serialized JSON matches. Amounts are
//! integer centimes (`i64`). Dates serialize as ISO `YYYY-MM-DD` strings like `date.isoformat()`.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// ISO-8601 date (de)serialization for `chrono::NaiveDate`.
pub mod iso_date {
    use chrono::NaiveDate;
    use serde::{Deserialize, Deserializer, Serializer};

    /// Serialize as `YYYY-MM-DD`.
    pub fn serialize<S: Serializer>(d: &NaiveDate, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(&d.format("%Y-%m-%d"))
    }

    /// Deserialize from `YYYY-MM-DD`.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<NaiveDate, D::Error> {
        let s = String::deserialize(d)?;
        NaiveDate::parse_from_str(&s, "%Y-%m-%d").map_err(serde::de::Error::custom)
    }
}

/// Classification of a bank line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineType {
    /// A customer paying an invoice.
    CustomerPayment,
    /// Bank fee.
    Fee,
    /// Rejected cheque.
    ChequeRejection,
    /// Any other debit.
    OtherDebit,
    /// Not classified yet.
    #[default]
    Unknown,
}

/// How a proposal was produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// Invoice number found in the label.
    Rule,
    /// Deterministic algorithm.
    Algorithm,
    /// Calibrated model.
    Model,
    /// Model-selected customer plus algorithmic invoice allocation.
    #[serde(rename = "model+algorithm")]
    ModelAlgorithm,
    /// Human decision.
    Human,
}

/// Routing band of a proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Band {
    /// High confidence.
    Confident,
    /// Needs human review.
    Review,
    /// No customer found.
    Unmatched,
    /// Line is not a customer payment.
    NotCustomer,
    /// Cheque event (rejection, reversal).
    Event,
}

impl Band {
    /// Snake-case name, as serialized.
    pub fn as_str(self) -> &'static str {
        match self {
            Band::Confident => "confident",
            Band::Review => "review",
            Band::Unmatched => "unmatched",
            Band::NotCustomer => "not_customer",
            Band::Event => "event",
        }
    }
}

/// Customer dimension row.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DimCustomer {
    /// Stable id, e.g. `C0214`.
    pub customer_key: String,
    /// Legal name as in the ERP.
    pub name: String,
    /// Latin/Arabic aliases, trade names.
    #[serde(default)]
    pub aliases: Vec<String>,
    /// External reference.
    #[serde(default)]
    pub r#ref: String,
    /// Customer segment.
    #[serde(default)]
    pub segment: String,
}

impl DimCustomer {
    /// Flat row with aliases joined by `|` (Python `to_row`).
    pub fn to_row(&self) -> Value {
        let mut m = Map::new();
        m.insert("customer_key".into(), self.customer_key.clone().into());
        m.insert("name".into(), self.name.clone().into());
        m.insert("aliases".into(), self.aliases.join("|").into());
        m.insert("ref".into(), self.r#ref.clone().into());
        m.insert("segment".into(), self.segment.clone().into());
        Value::Object(m)
    }
}

/// Invoice fact row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactInvoice {
    /// Invoice number, e.g. `2024-0042`.
    pub invoice_no: String,
    /// Owning customer.
    pub customer_key: String,
    /// Issue date.
    #[serde(with = "iso_date")]
    pub date: NaiveDate,
    /// Due date.
    #[serde(with = "iso_date")]
    pub due_date: NaiveDate,
    /// Total, centimes.
    pub amount: i64,
    /// Still open, centimes.
    pub residual: i64,
    /// Status, default `open`.
    #[serde(default = "default_invoice_status")]
    pub status: String,
}

fn default_invoice_status() -> String {
    "open".to_string()
}

/// Bank statement line fact row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactBankLine {
    /// Stable hash: file hash + position.
    pub line_id: String,
    /// Value date.
    #[serde(with = "iso_date")]
    pub date: NaiveDate,
    /// Signed centimes, credit > 0.
    pub amount: i64,
    /// Label as in the statement.
    pub label_raw: String,
    /// Bank name.
    #[serde(default)]
    pub bank: String,
    /// Bank reference.
    #[serde(default)]
    pub reference: String,
    /// Cheque number, when any.
    #[serde(default)]
    pub cheque_no: String,
    /// Source file name.
    #[serde(default)]
    pub source_file: String,
    /// Row position in the file.
    #[serde(default)]
    pub position: i64,
    /// Cleaned label.
    #[serde(default)]
    pub label_clean: String,
    /// Line classification.
    #[serde(default)]
    pub line_type: LineType,
    /// Parsing quality in [0, 1].
    #[serde(default = "default_quality")]
    pub quality_score: f64,
}

fn default_quality() -> f64 {
    1.0
}

/// Amount applied to one invoice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Allocation {
    /// Invoice number.
    pub invoice_no: String,
    /// Centimes applied.
    pub amount: i64,
}

/// A candidate customer with its probability and evidence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    /// Customer id.
    pub customer_key: String,
    /// Customer name.
    pub name: String,
    /// Model probability.
    pub probability: f64,
    /// Free-form evidence dictionary.
    pub evidence: Map<String, Value>,
}

/// Payment match proposal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactPaymentMatch {
    /// Bank line id.
    pub line_id: String,
    /// Matched customer, if any.
    pub customer_key: Option<String>,
    /// Invoice allocations.
    pub allocations: Vec<Allocation>,
    /// Producing method.
    pub method: Option<Method>,
    /// Confidence in [0, 1].
    pub confidence: f64,
    /// Routing band.
    pub band: Band,
    /// Human-readable reasons.
    pub reasons: Vec<String>,
    /// Ranked candidates.
    #[serde(default)]
    pub candidates: Vec<Candidate>,
    /// `proposed | approved | rejected | changed`.
    #[serde(default = "default_match_status")]
    pub status: String,
    /// Approver.
    #[serde(default)]
    pub approved_by: String,
    /// Config version hash at proposal time.
    #[serde(default)]
    pub config_version: String,
    /// `partial`, `grouped`, `ambiguous_combination`, ...
    #[serde(default)]
    pub flags: Vec<String>,
}

fn default_match_status() -> String {
    "proposed".to_string()
}

impl FactPaymentMatch {
    /// Total centimes allocated to invoices.
    pub fn allocated(&self) -> i64 {
        self.allocations.iter().map(|a| a.amount).sum()
    }

    /// JSON object with the derived `allocated` field added (Python `to_dict`).
    pub fn to_dict(&self) -> Value {
        // Serializing plain data structures to a Value cannot fail.
        let mut v = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Value::Object(m) = &mut v {
            m.insert("allocated".into(), self.allocated().into());
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> FactPaymentMatch {
        FactPaymentMatch {
            line_id: "L1".into(),
            customer_key: Some("C0001".into()),
            allocations: vec![
                Allocation {
                    invoice_no: "2024-0001".into(),
                    amount: 1000,
                },
                Allocation {
                    invoice_no: "2024-0002".into(),
                    amount: 250,
                },
            ],
            method: Some(Method::Rule),
            confidence: 0.95,
            band: Band::NotCustomer,
            reasons: vec!["x".into()],
            candidates: vec![],
            status: default_match_status(),
            approved_by: String::new(),
            config_version: "abcd1234".into(),
            flags: vec!["partial".into()],
        }
    }

    #[test]
    fn match_json_shape() {
        let v = sample().to_dict();
        assert_eq!(v["allocated"], 1250);
        assert_eq!(v["band"], "not_customer");
        assert_eq!(v["method"], "rule");
        assert_eq!(v["status"], "proposed");
        assert_eq!(v["allocations"][0]["invoice_no"], "2024-0001");
        let back: FactPaymentMatch = serde_json::from_value(v).unwrap();
        assert_eq!(back, sample());
    }

    #[test]
    fn line_defaults_and_dates() {
        let j = r#"{"line_id":"a","date":"2024-03-05","amount":-500,"label_raw":"FRAIS"}"#;
        let l: FactBankLine = serde_json::from_str(j).unwrap();
        assert_eq!(l.line_type, LineType::Unknown);
        assert_eq!(l.quality_score, 1.0);
        let out = serde_json::to_value(&l).unwrap();
        assert_eq!(out["date"], "2024-03-05");
        assert_eq!(out["line_type"], "unknown");
        assert_eq!(out["quality_score"], 1.0);
    }

    #[test]
    fn customer_row() {
        let c = DimCustomer {
            customer_key: "C1".into(),
            name: "N".into(),
            aliases: vec!["a".into(), "b".into()],
            ..Default::default()
        };
        assert_eq!(c.to_row()["aliases"], "a|b");
        assert_eq!(c.to_row()["ref"], "");
    }
}
