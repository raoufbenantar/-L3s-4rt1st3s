//! Source classification with the confidence routing contract.
//!
//! Order: exact loader/profile hit (System 0) → cached decision for this schema signature →
//! System 1 (`source_class` choice + `contains_restricted_pii` bool) with the deterministic
//! ontology classifier as fallback. Then `p >= accept` is committed, `escalate <= p < accept`
//! becomes an `ai_jobs` escalation, and anything lower is left for a human in the catalog.

use std::path::Path;

use matchpay_collect::classify::{classify as loader_classify, Kind};
use matchpay_collect::connector::scrub::scrub;
use matchpay_inference::system1::rules_decision;
use matchpay_inference::{DecisionRoute, Inference, Question, Request};
use matchpay_ontology::{classify_columns, concept, SOURCE_CLASSES};
use matchpay_platform::{MappingRow, SourceRow};
use serde_json::{json, Value};

use crate::fingerprint::{ArtifactKind, Fingerprint};
use crate::probe::FileFinding;

/// What the gate asks next for a source.
#[derive(Debug, Clone, PartialEq)]
pub enum FollowUp {
    /// Enqueue a System 2 escalation (`ai_jobs`, type `escalation`).
    Escalate(Value),
    /// Enqueue a parser-profile synthesis (`ai_jobs`, type `profile_synthesis`).
    Synthesize(Value),
}

/// A classified source ready for the registry.
#[derive(Debug, Clone, PartialEq)]
pub struct GateDecision {
    /// Registry row.
    pub row: SourceRow,
    /// Follow-up job, if any.
    pub follow_up: Option<FollowUp>,
    /// Whether a loader can ingest it without a synthesized profile.
    pub ingestible: bool,
}

/// Restricted personal data in the header sample (identity numbers, cards, credentials).
pub fn restricted_pii(fp: &Fingerprint) -> bool {
    let restricted_cols = [
        "nin",
        "cin",
        "date de naissance",
        "date naissance",
        "passeport",
        "passport",
        "salaire",
        "salary",
        "securite sociale",
    ];
    let cols = fp
        .schema
        .columns
        .iter()
        .map(|c| matchpay_ontology::classify::normalize_header(c));
    if cols
        .into_iter()
        .any(|c| restricted_cols.iter().any(|r| c.contains(r)))
    {
        return true;
    }
    fp.schema.sample.iter().any(|v| {
        let s = scrub(&v.to_string()).0;
        ["<NATIONAL_ID>", "<CARD>", "<REDACTED>", "<JWT>"]
            .iter()
            .any(|m| s.contains(m))
    })
}

/// Deterministic class, confidence and field map.
pub fn rules(f: &FileFinding) -> (String, f64, Value) {
    let Some(fp) = &f.fingerprint else {
        let n = matchpay_ontology::classify::normalize_header(&f.name);
        return if n.contains("releve") || n.contains("extrait") || n.contains("bank") {
            ("bank_statement".into(), 0.55, json!({}))
        } else if n.contains("facture") || n.contains("invoice") {
            ("ar_invoices".into(), 0.5, json!({}))
        } else {
            ("noise".into(), 0.5, json!({}))
        };
    };
    if fp.kind == ArtifactKind::Tabular {
        let exact = loader_classify(Path::new(&f.location));
        let class = match exact.kind {
            Kind::BankStatement => Some("bank_statement"),
            Kind::Invoices => Some("ar_invoices"),
            Kind::Customers => Some("customer_master"),
            _ => None,
        };
        if let Some(class) = class.filter(|_| exact.ingestible && exact.confidence >= 0.9) {
            let map = classify_columns(&fp.schema.columns)
                .into_iter()
                .find(|s| s.concept == class)
                .map(|s| json!(s.field_map))
                .unwrap_or_else(|| json!({}));
            return (class.into(), 0.97, map);
        }
    }
    if fp.kind == ArtifactKind::Log {
        let odoo = fp.schema.sample.iter().any(|r| {
            r.get("logger")
                .and_then(Value::as_str)
                .is_some_and(|l| l.starts_with("odoo") || l.starts_with("werkzeug"))
        });
        if odoo {
            return (
                "erp_event_log".into(),
                0.9,
                json!({"ts": "ts", "action": "message"}),
            );
        }
        if fp.schema.columns.iter().any(|c| c == "ts") {
            return (
                "custom_app_log".into(),
                0.75,
                json!({"ts": "ts", "action": "message"}),
            );
        }
    }
    let scores = classify_columns(&fp.schema.columns);
    match scores.first() {
        Some(s) if s.p >= 0.2 => (s.concept.to_string(), s.p, json!(s.field_map)),
        _ => {
            let mapped = fp
                .schema
                .columns
                .iter()
                .filter(|c| matchpay_ontology::field_for(c).is_some())
                .count();
            (
                "noise".into(),
                if mapped == 0 { 0.9 } else { 0.45 },
                json!({}),
            )
        }
    }
}

fn system1_request(f: &FileFinding) -> Request {
    let (cols, sample) = f
        .fingerprint
        .as_ref()
        .map_or((String::new(), String::new()), |fp| {
            (
                fp.schema.columns.join(", "),
                fp.schema
                    .sample
                    .first()
                    .map(|s| scrub(&s.to_string()).0)
                    .unwrap_or_default(),
            )
        });
    Request {
        input: format!(
            "FILE: {} | KIND: {:?} | COLS: {cols} | SAMPLE: {sample}",
            f.name, f.artifact
        ),
        questions: vec![
            Question::choice("source_class", &SOURCE_CLASSES),
            Question::boolean("contains_restricted_pii"),
        ],
    }
}

/// Classify one finding. `cached` looks up a stored decision for a schema signature.
pub async fn classify(
    f: &FileFinding,
    cached: Option<MappingRow>,
    inference: &Inference,
    host_id: &str,
) -> GateDecision {
    let (rule_class, rule_p, rule_map) = rules(f);
    let pii = f.fingerprint.as_ref().is_some_and(restricted_pii);
    let signature = f
        .fingerprint
        .as_ref()
        .map(|fp| fp.schema.signature.clone())
        .unwrap_or_default();
    let exact = rule_p >= 0.97;
    let (class, p, map, decided_by, pii) = if exact {
        (rule_class, rule_p, rule_map, "rules".to_string(), pii)
    } else if let Some(m) =
        cached.filter(|m| !signature.is_empty() && m.schema_signature == signature)
    {
        (
            m.concept,
            m.confidence,
            m.field_map,
            format!("cache:{}", m.decided_by),
            pii,
        )
    } else if f.fingerprint.is_some() {
        let fallback = rules_decision([
            ("source_class".to_string(), json!(rule_class), rule_p),
            ("contains_restricted_pii".to_string(), json!(pii), 1.0),
        ]);
        let d = inference
            .system1
            .decide_or(&system1_request(f), || fallback)
            .await;
        let class = d
            .get("source_class")
            .map(|a| a.label().to_string())
            .unwrap_or(rule_class.clone());
        let p = d.get("source_class").map_or(rule_p, |a| a.confidence);
        let model_pii = d.get("contains_restricted_pii").is_some_and(|a| a.flag());
        let map = if class == rule_class {
            rule_map
        } else {
            f.fingerprint
                .as_ref()
                .and_then(|fp| {
                    classify_columns(&fp.schema.columns)
                        .into_iter()
                        .find(|s| s.concept == class)
                })
                .map(|s| json!(s.field_map))
                .unwrap_or_else(|| json!({}))
        };
        let source = serde_json::to_value(d.source)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        (class, p, map, source, pii || model_pii)
    } else {
        (rule_class, rule_p, rule_map, "rules".to_string(), false)
    };
    let mut route = inference.route(p);
    // Documents cannot be ingested (no OCR): always a human decision, never a job.
    if f.artifact == ArtifactKind::Document {
        route = DecisionRoute::Human;
    }
    let target_table = concept(&class)
        .map(|c| c.canonical_table.to_string())
        .unwrap_or_default();
    let loader_ready = exact && f.artifact == ArtifactKind::Tabular;
    let fp_json = f.fingerprint.as_ref().map(|fp| json!({"columns": fp.schema.columns, "types": fp.schema.types, "sample": fp.schema.sample}));
    let follow_up = match route {
        DecisionRoute::Escalate => Some(FollowUp::Escalate(json!({
            "source_id": f.source_id, "name": f.name, "candidate": class, "p": p, "fingerprint": fp_json,
        }))),
        DecisionRoute::Accept
            if !loader_ready
                && matches!(f.artifact, ArtifactKind::Tabular)
                && matches!(
                    class.as_str(),
                    "bank_statement" | "ar_invoices" | "customer_master"
                ) =>
        {
            Some(FollowUp::Synthesize(json!({
                "source_id": f.source_id, "name": f.name, "location": f.location, "class": class, "field_map": map, "fingerprint": fp_json,
            })))
        }
        _ => None,
    };
    let row = SourceRow {
        source_id: f.source_id.clone(),
        connector_kind: f.artifact.connector().into(),
        location: f.location.clone(),
        host_id: host_id.into(),
        schema_signature: signature,
        source_class: class,
        confidence: (p * 1000.0).round() / 1000.0,
        route: route.as_str().into(),
        decided_by,
        contains_pii: pii,
        target_table,
        field_map: map,
        detail: json!({
            "name": f.name, "folder": f.folder, "size": f.size, "modified": f.modified, "artifact": f.artifact,
            "columns": f.fingerprint.as_ref().map(|fp| fp.schema.columns.clone()),
            "types": f.fingerprint.as_ref().map(|fp| fp.schema.types.clone()),
            "bytes_read": f.fingerprint.as_ref().map(|fp| fp.bytes_read), "error": f.error,
        }),
        ..SourceRow::default()
    };
    GateDecision {
        row,
        follow_up,
        ingestible: loader_ready,
    }
}
