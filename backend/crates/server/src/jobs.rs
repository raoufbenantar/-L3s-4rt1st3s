//! The asynchronous `ai_jobs` worker. System 2 never runs on a request path: handlers enqueue,
//! this worker claims one job at a time, calls the model (or the deterministic fallback),
//! validates the output in Rust, writes the result, and publishes status changes to the SSE
//! stream (`pending → running → validated → ready`, or `failed` / `needs_human`).

use std::sync::Arc;

use matchpay_gate::synthesis::{self, dry_run, parse_profile, synthesize_rules};
use matchpay_inference::Inference;
use matchpay_ontology::{classify_columns, concept, SOURCE_CLASSES};
use matchpay_platform::{Job, JobOutcome, MappingRow, PlatformRepository, ReportRow};
use matchpay_process_agent::Finding;
use serde_json::{json, Value};

use crate::workspace::AppState;

/// Outcome of a handler: `(status, output, thinking, validation_ok, error, decided_by)`.
type Outcome = (&'static str, Value, String, bool, String, &'static str);

/// Claim and process one pending job; false when the queue is empty.
pub async fn run_next(state: &Arc<AppState>) -> bool {
    let job = match state.workspace().store.claim_job() {
        Ok(Some(j)) => j,
        _ => return false,
    };
    let ent = &state.enterprise;
    ent.publish(json!({"job_id": job.job_id, "job_type": job.job_type, "status": "running"}));
    let outcome = match job.job_type.as_str() {
        "escalation" => escalation(state, &job).await,
        "profile_synthesis" => profile(state, &job).await,
        "process_report" => process_report(state, &job).await,
        other => (
            "failed",
            Value::Null,
            String::new(),
            false,
            format!("unknown job type '{other}'"),
            "rules",
        ),
    };
    let (status, output, thinking, ok, error, by) = outcome;
    if ok {
        ent.publish(json!({"job_id": job.job_id, "job_type": job.job_type, "status": "validated"}));
    }
    {
        let ws = state.workspace();
        let _ = ws.store.finish_job(
            &job.job_id,
            &JobOutcome {
                status,
                output: &output,
                thinking: &thinking,
                validation_ok: ok,
                error: &error,
                decided_by: by,
            },
        );
        let _ = ws.store.audit(
            "ai_jobs",
            &format!("job:{status}"),
            &job.job_id,
            &json!({
                "job_type": job.job_type, "decided_by": by, "validation_ok": ok, "error": error,
                "thinking_chars": thinking.len(),
            }),
        );
    }
    ent.publish(
        json!({"job_id": job.job_id, "job_type": job.job_type, "status": status, "error": error}),
    );
    true
}

fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn columns(fp: &Value) -> Vec<String> {
    fp.get("columns")
        .and_then(|c| serde_json::from_value(c.clone()).ok())
        .unwrap_or_default()
}

/// System 2 resolves a mid-confidence classification; unresolved → human review.
async fn escalation(state: &Arc<AppState>, job: &Job) -> Outcome {
    let input = &job.input;
    let source_id = str_of(input, "source_id").to_string();
    let fp = input.get("fingerprint").cloned().unwrap_or(Value::Null);
    let cols = columns(&fp);
    let inf: &Inference = &state.enterprise.inference;
    let mut classes: Vec<&str> = SOURCE_CLASSES.to_vec();
    for c in matchpay_ontology::CONCEPTS.iter() {
        if !classes.contains(&c.id) {
            classes.push(c.id);
        }
    }
    let schema = json!({"type": "object", "additionalProperties": false,
        "required": ["source_class", "confidence", "field_map", "reason"],
        "properties": {"source_class": {"enum": classes}, "confidence": {"type": "number", "minimum": 0, "maximum": 1},
            "field_map": {"type": "object", "additionalProperties": {"type": "string"}}, "reason": {"type": "string"}}});
    let prefix = matchpay_ontology::prompt::system_prefix(
        &matchpay_automations::bank_match::pipeline::MODULES,
    );
    let user = json!({"task": "Classify this source into one canonical concept and map its columns.", "source": input}).to_string();
    match inf
        .system2
        .complete_json(&prefix, &user, "SourceClassification", &schema)
        .await
    {
        Ok(c) => {
            let class = str_of(&c.output, "source_class").to_string();
            let p = c
                .output
                .get("confidence")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let map = c
                .output
                .get("field_map")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let unknown_cols: Vec<String> = map
                .as_object()
                .map(|m| {
                    m.values()
                        .filter_map(Value::as_str)
                        .filter(|v| !cols.iter().any(|c| c == v))
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let known = class == "noise" || concept(&class).is_some();
            if !known || !unknown_cols.is_empty() {
                let err = format!(
                    "rejected: class known={known}, columns not in header={unknown_cols:?}"
                );
                mark_human(state, &source_id);
                return ("needs_human", c.output, c.thinking, false, err, "system2");
            }
            let table = concept(&class)
                .map(|c| c.canonical_table.to_string())
                .unwrap_or_default();
            let ws = state.workspace();
            let _ = ws
                .store
                .remap_source(&source_id, &class, &table, &map, "system2");
            if let Ok(Some(src)) = ws.store.source(&source_id) {
                let _ = ws.store.put_mapping(&MappingRow {
                    schema_signature: src.schema_signature,
                    target_table: table.clone(),
                    concept: class.clone(),
                    field_map: map.clone(),
                    confidence: p,
                    decided_by: "system2".into(),
                    created_at: String::new(),
                });
                let _ = ws.store.route_envelopes(&source_id, "mapped", &table, p);
            }
            (
                "ready",
                json!({"source_class": class, "target_table": table, "field_map": map, "confidence": p}),
                c.thinking,
                true,
                String::new(),
                "system2",
            )
        }
        Err(e) => {
            mark_human(state, &source_id);
            (
                "needs_human",
                Value::Null,
                String::new(),
                false,
                e.to_string(),
                "rules",
            )
        }
    }
}

fn mark_human(state: &Arc<AppState>, source_id: &str) {
    let ws = state.workspace();
    if let Ok(Some(mut s)) = ws.store.source(source_id) {
        if s.decided_by != "admin" {
            s.route = "human".into();
            let _ = ws.store.upsert_source(&s);
        }
    }
}

/// Parser profile synthesis with the mandatory zero-error dry run.
async fn profile(state: &Arc<AppState>, job: &Job) -> Outcome {
    let input = &job.input;
    let (source_id, class, location) = (
        str_of(input, "source_id"),
        str_of(input, "class"),
        str_of(input, "location"),
    );
    let cfg = &state.enterprise.cfg;
    // Up to `sample_rows` rows, read now for validation only; nothing is staged.
    let sample = {
        let target = matchpay_gate::supervisor::target_for(
            source_id,
            "tabular_fs",
            location,
            "",
            Value::Null,
        );
        let conn = matchpay_collect::connector::tabular::TabularFs {
            sample_rows: cfg.gate.sample_rows,
        };
        match matchpay_collect::Connector::describe_schema(&conn, &target).await {
            Ok(h) => h,
            Err(e) => {
                return (
                    "failed",
                    Value::Null,
                    String::new(),
                    false,
                    e.to_string(),
                    "rules",
                )
            }
        }
    };
    let delimiter = std::fs::read(location)
        .ok()
        .map(|b| {
            matchpay_collect::connector::tabular::sniff_delimiter(
                String::from_utf8_lossy(&b[..b.len().min(2048)])
                    .lines()
                    .next()
                    .unwrap_or(""),
            )
        })
        .map_or(",".to_string(), |d| (d as char).to_string());
    let field_map = input
        .get("field_map")
        .cloned()
        .filter(|m| m.as_object().is_some_and(|o| !o.is_empty()))
        .unwrap_or_else(|| {
            classify_columns(&sample.columns)
                .into_iter()
                .find(|s| s.concept == class)
                .map(|s| json!(s.field_map))
                .unwrap_or_else(|| json!({}))
        });
    let name = format!("profile_{}", source_id.trim_start_matches("src-"));
    let inf = &state.enterprise.inference;
    let mut thinking = String::new();
    let mut decided_by = "rules";
    let mut spec = None;
    let mut last_error = String::new();
    if inf.system2.enabled() {
        let names: Vec<String> = field_map
            .get("name")
            .and_then(Value::as_str)
            .map(|s| vec![s.to_string()])
            .unwrap_or_default();
        let anon = synthesis::anonymize(&sample.sample, &names);
        for _ in 0..2 {
            let user = json!({"task": "Write a ProfileSpec YAML for this file.", "name": name, "source_class": class,
                "columns": sample.columns, "types": sample.types, "delimiter_guess": delimiter, "rows": anon,
                "previous_error": last_error}).to_string();
            let prefix = matchpay_ontology::prompt::system_prefix(
                &matchpay_automations::bank_match::pipeline::MODULES,
            );
            match inf
                .system2
                .complete_json(
                    &prefix,
                    &user,
                    "ProfileSynthesis",
                    &synthesis::output_schema(),
                )
                .await
            {
                Ok(c) => {
                    thinking = c.thinking;
                    match parse_profile(str_of(&c.output, "profile_yaml")) {
                        Ok(s) => {
                            let run = dry_run(&s, &sample.sample);
                            if run.passed() {
                                decided_by = "system2";
                                spec = Some((s, run));
                                break;
                            }
                            last_error = run.errors.join("; ");
                        }
                        Err(e) => last_error = e.to_string(),
                    }
                }
                Err(e) => {
                    last_error = e.to_string();
                    break;
                }
            }
        }
    }
    let (spec, run) = match spec {
        Some(x) => x,
        None => {
            let s = synthesize_rules(&name, class, &field_map, &delimiter, &sample.sample);
            let run = dry_run(&s, &sample.sample);
            (s, run)
        }
    };
    if !run.passed() {
        let err = format!("dry run failed: {}", run.errors.join("; "));
        return (
            "failed",
            json!({"profile": spec, "dry_run": run}),
            thinking,
            false,
            err,
            decided_by,
        );
    }
    let dir = &cfg.paths.generated_profiles;
    let yaml = serde_yaml::to_string(&spec).unwrap_or_default();
    let path = dir.join(format!("{name}.yaml"));
    if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&path, &yaml)) {
        return (
            "failed",
            Value::Null,
            thinking,
            false,
            e.to_string(),
            decided_by,
        );
    }
    let ws = state.workspace();
    if let Ok(Some(mut s)) = ws.store.source(source_id) {
        if let Value::Object(d) = &mut s.detail {
            d.insert("profile_path".into(), json!(path.display().to_string()));
            d.insert("profile_ready".into(), json!(true));
        }
        let _ = ws.store.upsert_source(&s);
    }
    (
        "ready",
        json!({"profile": spec, "dry_run": run, "path": path.display().to_string()}),
        thinking,
        true,
        last_error,
        decided_by,
    )
}

/// Format A/B synthesis for one mined cluster.
async fn process_report(state: &Arc<AppState>, job: &Job) -> Outcome {
    let finding: Finding = match serde_json::from_value(job.input.clone()) {
        Ok(f) => f,
        Err(e) => {
            return (
                "failed",
                Value::Null,
                String::new(),
                false,
                e.to_string(),
                "rules",
            )
        }
    };
    let out =
        matchpay_process_agent::synthesize(&finding, &state.enterprise.inference, &state.root)
            .await;
    let row = ReportRow {
        report_id: matchpay_platform::enterprise::new_id("rep"),
        format: out.report.format().into(),
        process_name: out.report.process_name().into(),
        cluster_id: finding.cluster.cluster_id.clone(),
        waste_hours_mo: out.report.hours(),
        payload: json!({"report": out.report, "cluster": finding.cluster, "friction": finding.friction,
            "validation": out.validation, "decided_by": out.decided_by, "attempts": out.attempts}),
        status: "proposed".into(),
        created_at: String::new(),
        activated_by: String::new(),
        activated_at: String::new(),
        shadow_until: String::new(),
        pipeline_path: String::new(),
    };
    if let Err(e) = state.workspace().store.save_report(&row) {
        return (
            "failed",
            Value::Null,
            out.thinking,
            false,
            e.to_string(),
            "rules",
        );
    }
    let by = if out.decided_by == "system2" {
        "system2"
    } else {
        "rules"
    };
    let ok = out.validation.is_empty();
    (
        "ready",
        json!({"report_id": row.report_id, "format": row.format, "validation": out.validation}),
        out.thinking,
        ok,
        String::new(),
        by,
    )
}
