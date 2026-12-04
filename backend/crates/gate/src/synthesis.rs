//! Zero-code parser profiles for unknown formats.
//!
//! A profile is declarative YAML: never code. It is either synthesized by System 2 (from at most
//! `sample_rows` anonymized rows) or derived deterministically from the ontology field map. In
//! both cases Rust dry-runs it against every sample row and only a profile with **zero** parse
//! errors is offered to the admin.

use std::collections::BTreeMap;

use matchpay_collect::connector::scrub::scrub;
use matchpay_core::money::parse_amount;
use matchpay_ontology::concept;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{GateError, Result};

/// A declarative parser profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileSpec {
    /// Profile name.
    pub name: String,
    /// Source class / ontology concept it produces.
    pub source_class: String,
    /// Text encoding (`utf-8`, `cp1256`, `latin-1`).
    #[serde(default = "utf8")]
    pub encoding: String,
    /// Field delimiter.
    #[serde(default = "comma")]
    pub delimiter: String,
    /// chrono date format of date fields.
    #[serde(default = "iso")]
    pub date_format: String,
    /// Decimal separator of amounts.
    #[serde(default = "dot")]
    pub decimal: String,
    /// Thousands separator of amounts (may be empty).
    #[serde(default)]
    pub thousands: String,
    /// canonical field → source column.
    pub columns: BTreeMap<String, String>,
}

fn utf8() -> String {
    "utf-8".into()
}
fn comma() -> String {
    ",".into()
}
fn iso() -> String {
    "%Y-%m-%d".into()
}
fn dot() -> String {
    ".".into()
}

/// Dry-run outcome.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DryRun {
    /// Rows tried.
    pub rows: usize,
    /// One message per failing row/field.
    pub errors: Vec<String>,
    /// First parsed rows, canonical fields.
    pub preview: Vec<Value>,
}

impl DryRun {
    /// Zero errors on at least one row.
    pub fn passed(&self) -> bool {
        self.rows > 0 && self.errors.is_empty()
    }
}

const DATE_FIELDS: [&str; 4] = ["date", "due_date", "value_date", "ts"];
const AMOUNT_FIELDS: [&str; 5] = ["amount", "residual", "debit", "credit", "unit_cost"];

/// Parse a profile from YAML text (System 2 output), rejecting unknown keys.
pub fn parse_profile(yaml: &str) -> Result<ProfileSpec> {
    serde_yaml::from_str(yaml).map_err(|e| GateError::Profile(e.to_string()))
}

/// Run `spec` over sample rows (`{column: value}` objects).
pub fn dry_run(spec: &ProfileSpec, sample: &[Value]) -> DryRun {
    let mut errors = Vec::new();
    let mut preview = Vec::new();
    let required: Vec<&str> = concept(&spec.source_class)
        .map(|c| c.required.to_vec())
        .unwrap_or_default();
    let debit_credit = spec.columns.contains_key("debit") && spec.columns.contains_key("credit");
    for field in &required {
        if !spec.columns.contains_key(*field) && (*field != "amount" || !debit_credit) {
            errors.push(format!("required field '{field}' is not mapped"));
        }
    }
    for (i, row) in sample.iter().enumerate() {
        let mut out = serde_json::Map::new();
        for (field, column) in &spec.columns {
            let Some(raw) = row.get(column) else {
                errors.push(format!("row {}: column '{column}' missing", i + 1));
                continue;
            };
            let text = match raw {
                Value::String(s) => s.trim().to_string(),
                Value::Null => String::new(),
                v => v.to_string(),
            };
            let value = if DATE_FIELDS.contains(&field.as_str()) {
                let head = text.get(..10).unwrap_or(&text);
                match chrono::NaiveDate::parse_from_str(&text, &spec.date_format)
                    .or_else(|_| chrono::NaiveDate::parse_from_str(head, &spec.date_format))
                {
                    Ok(d) => json!(d.format("%Y-%m-%d").to_string()),
                    Err(_) if text.is_empty() && !required.contains(&field.as_str()) => Value::Null,
                    Err(_) => {
                        errors.push(format!(
                            "row {}: '{text}' is not a date in {}",
                            i + 1,
                            spec.date_format
                        ));
                        continue;
                    }
                }
            } else if AMOUNT_FIELDS.contains(&field.as_str()) {
                if text.is_empty() {
                    if required.contains(&field.as_str()) {
                        errors.push(format!("row {}: empty {field}", i + 1));
                    }
                    Value::Null
                } else {
                    match parse_amount(&text, &spec.decimal, &spec.thousands) {
                        Ok(c) => json!(c),
                        Err(e) => {
                            errors.push(format!("row {}: {e}", i + 1));
                            continue;
                        }
                    }
                }
            } else {
                if text.is_empty() && required.contains(&field.as_str()) {
                    errors.push(format!("row {}: empty {field}", i + 1));
                }
                json!(text)
            };
            out.insert(field.clone(), value);
        }
        if preview.len() < 5 {
            preview.push(Value::Object(out));
        }
    }
    DryRun {
        rows: sample.len(),
        errors,
        preview,
    }
}

/// Mask PII and pseudonymize free-text name columns before rows leave Rust for System 2.
pub fn anonymize(sample: &[Value], name_columns: &[String]) -> Vec<Value> {
    let mut pseudo: BTreeMap<String, String> = BTreeMap::new();
    sample
        .iter()
        .map(|row| {
            let Value::Object(m) = row else {
                return row.clone();
            };
            Value::Object(
                m.iter()
                    .map(|(k, v)| {
                        let s = v
                            .as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| v.to_string());
                        let s = if name_columns.contains(k) && !s.is_empty() {
                            let n = pseudo.len() + 1;
                            pseudo
                                .entry(s)
                                .or_insert_with(|| format!("TIERS_{n}"))
                                .clone()
                        } else {
                            scrub(&s).0
                        };
                        (k.clone(), Value::String(s))
                    })
                    .collect(),
            )
        })
        .collect()
}

/// Deterministic profile from the ontology field map: date format and decimal separator are
/// inferred from the sample values.
pub fn synthesize_rules(
    name: &str,
    class: &str,
    field_map: &Value,
    delimiter: &str,
    sample: &[Value],
) -> ProfileSpec {
    let columns: BTreeMap<String, String> = field_map
        .as_object()
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let values = |fields: &[&str]| -> Vec<String> {
        columns
            .iter()
            .filter(|(f, _)| fields.contains(&f.as_str()))
            .flat_map(|(_, c)| {
                sample
                    .iter()
                    .filter_map(move |r| r.get(c).and_then(Value::as_str).map(str::to_string))
            })
            .filter(|s| !s.trim().is_empty())
            .collect()
    };
    let dates = values(&DATE_FIELDS);
    let date_format = ["%Y-%m-%d", "%d/%m/%Y", "%d-%m-%Y", "%Y/%m/%d", "%d.%m.%Y"]
        .into_iter()
        .find(|f| {
            !dates.is_empty()
                && dates
                    .iter()
                    .all(|d| chrono::NaiveDate::parse_from_str(d.get(..10).unwrap_or(d), f).is_ok())
        })
        .unwrap_or("%Y-%m-%d")
        .to_string();
    let amounts = values(&AMOUNT_FIELDS);
    let comma_decimal = amounts.iter().any(|a| {
        a.rsplit_once(',')
            .is_some_and(|(_, d)| d.len() == 2 && !a.contains('.'))
    });
    let thousands = if comma_decimal && amounts.iter().any(|a| a.contains(' ')) {
        " "
    } else if !comma_decimal && amounts.iter().any(|a| a.contains(',')) {
        ","
    } else {
        ""
    };
    ProfileSpec {
        name: name.into(),
        source_class: class.into(),
        encoding: "utf-8".into(),
        delimiter: delimiter.into(),
        date_format,
        decimal: if comma_decimal {
            ",".into()
        } else {
            ".".into()
        },
        thousands: thousands.into(),
        columns,
    }
}

/// JSON schema System 2 must satisfy for profile synthesis.
pub fn output_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false,
        "required": ["profile_yaml", "notes"],
        "properties": {
            "profile_yaml": {"type": "string", "description": "ProfileSpec YAML: name, source_class, encoding, delimiter, date_format, decimal, thousands, columns{canonical_field: source_column}"},
            "notes": {"type": "string"}
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Value> {
        vec![
            json!({"Date opé": "05/11/2026", "Libellé": "VIR SARL BENALI FA-1", "Montant": "125 000,00"}),
            json!({"Date opé": "06/11/2026", "Libellé": "FRAIS", "Montant": "-450,00"}),
        ]
    }

    #[test]
    fn rule_profile_passes_dry_run() {
        let map = json!({"date": "Date opé", "label": "Libellé", "amount": "Montant"});
        let spec = synthesize_rules("p", "bank_statement", &map, ";", &sample());
        assert_eq!(
            (
                spec.date_format.as_str(),
                spec.decimal.as_str(),
                spec.thousands.as_str()
            ),
            ("%d/%m/%Y", ",", " ")
        );
        let run = dry_run(&spec, &sample());
        assert!(run.passed(), "{:?}", run.errors);
        assert_eq!(run.preview[0]["amount"], json!(12_500_000));
        let yaml = serde_yaml::to_string(&spec).unwrap();
        assert_eq!(parse_profile(&yaml).unwrap(), spec);
    }

    #[test]
    fn wrong_profiles_fail_with_reasons() {
        let mut spec = synthesize_rules(
            "p",
            "bank_statement",
            &json!({"date": "Date opé", "label": "Libellé", "amount": "Montant"}),
            ";",
            &sample(),
        );
        spec.date_format = "%Y-%m-%d".into();
        assert!(!dry_run(&spec, &sample()).passed());
        assert!(
            parse_profile("name: x\nsource_class: y\ncolumns: {}\nexec: rm -rf /").is_err(),
            "unknown keys refused"
        );
        let missing = synthesize_rules(
            "p",
            "bank_statement",
            &json!({"label": "Libellé"}),
            ";",
            &sample(),
        );
        assert!(dry_run(&missing, &sample())
            .errors
            .iter()
            .any(|e| e.contains("'date'")));
    }

    #[test]
    fn anonymization_pseudonymizes_names_and_scrubs() {
        let rows = vec![
            json!({"Nom": "SARL BENALI", "Tel": "0551 23 45 67"}),
            json!({"Nom": "SARL BENALI", "Tel": ""}),
        ];
        let a = anonymize(&rows, &["Nom".into()]);
        assert_eq!(a[0]["Nom"], "TIERS_1");
        assert_eq!(a[1]["Nom"], "TIERS_1");
        assert_eq!(a[0]["Tel"], "<PHONE>");
    }
}
