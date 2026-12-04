//! Business Modular Processing Agent: mine recurring workflows (System 0 + System 1), queue
//! Format A/B synthesis (System 2 via `ai_jobs`), list reports, run shadow comparisons, and
//! activate a Format A pipeline only through shadow → live with an admin at every step.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use matchpay_automations::bank_match::model::MatchModel;
use matchpay_platform::enterprise::days_ago;
use matchpay_platform::PlatformRepository;
use matchpay_process_agent::shadow::{compare, verdict, Verdict};
use matchpay_process_agent::validate;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult, ServerError};
use crate::workspace::AppState;

pub(super) fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/processes/reports", get(reports))
        .route("/processes/mine", post(mine))
        .route("/processes/evaluate-shadow", post(evaluate_shadow))
        .route("/processes/:id/activate", post(activate))
}

#[derive(Debug, Deserialize)]
struct UserInput {
    #[serde(default = "admin")]
    user: String,
}

fn admin() -> String {
    "admin".into()
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

async fn reports(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let ws = state.workspace();
    let mut out = Vec::new();
    for r in ws.store.reports()? {
        let summary = ws.store.shadow_summary(&r.report_id)?;
        let elapsed = !r.shadow_until.is_empty() && now() >= r.shadow_until;
        out.push(json!({"report": r, "shadow": summary, "verdict": verdict(&summary, elapsed)}));
    }
    Ok(Json(
        json!({"reports": out, "events": ws.store.count("process_events")?}),
    ))
}

/// Mine the rolling window and queue one synthesis job per recurring, non-normal cluster.
async fn mine(
    State(state): State<Arc<AppState>>,
    Json(input): Json<UserInput>,
) -> ApiResult<Json<Value>> {
    let ent = &state.enterprise;
    let events = state
        .workspace()
        .store
        .events_since(&days_ago(ent.cfg.process_agent.lookback_days))?;
    let findings =
        matchpay_process_agent::analyze(&events, &ent.cfg.process_agent, &ent.inference).await;
    let mut jobs = Vec::new();
    {
        let ws = state.workspace();
        for f in findings
            .iter()
            .filter(|f| f.friction.friction_class != "normal")
        {
            let id = ws
                .store
                .enqueue_job("process_report", &serde_json::to_value(f)?)?;
            jobs.push(json!({"job_id": id, "cluster": f.cluster.name}));
        }
        ws.store.audit(
            &input.user,
            "agent:mine",
            "process_events",
            &json!({
                "events": events.len(), "clusters": findings.len(), "jobs": jobs.len(),
            }),
        )?;
    }
    for j in &jobs {
        ent.publish(
            json!({"job_id": j["job_id"], "job_type": "process_report", "status": "pending"}),
        );
    }
    ent.jobs_notify.notify_one();
    Ok(Json(
        json!({"events": events.len(), "findings": findings, "jobs": jobs}),
    ))
}

/// Compare every shadow/live pipeline with the humans' current decisions.
async fn evaluate_shadow(
    State(state): State<Arc<AppState>>,
    Json(input): Json<UserInput>,
) -> ApiResult<Json<Value>> {
    let ws = state.workspace();
    if ws.lines.is_empty() {
        return Err(ServerError::BadRequest("import and run a statement first".into()).into());
    }
    let model = match &ws.model {
        Some(m) => m.clone(),
        None => MatchModel::load(&state.root.join("models/bank_match.json"))?,
    };
    let customers: Vec<_> = ws
        .customer_order
        .iter()
        .filter_map(|k| ws.customers.get(k).cloned())
        .collect();
    let decided = ws.ordered_matches();
    let mut results = Vec::new();
    for r in ws
        .store
        .reports()?
        .into_iter()
        .filter(|r| r.status == "shadow" || r.status == "live")
    {
        let yaml = std::fs::read_to_string(&r.pipeline_path).unwrap_or_default();
        let run = validate::run_pipeline(
            &state.root,
            &yaml,
            &ws.lines,
            &customers,
            &ws.invoices,
            &model,
            &ws.config,
            &ws.config_version,
        );
        let (cmp, violations, detail) = match run {
            Ok(run) => (
                compare(&run.matches, &decided),
                run.violations.len() as i64,
                json!({"ledger_ok": run.ledger_ok}),
            ),
            Err(e) => (
                matchpay_process_agent::shadow::Comparison {
                    compared: 0,
                    divergences: 0,
                },
                1,
                json!({"error": e.to_string()}),
            ),
        };
        ws.store.record_shadow(
            &r.report_id,
            cmp.compared,
            cmp.divergences,
            violations,
            &detail,
        )?;
        let summary = ws.store.shadow_summary(&r.report_id)?;
        let v = verdict(&summary, now() >= r.shadow_until);
        if v == Verdict::Pause {
            ws.store.set_report_state(
                &r.report_id,
                "paused",
                "system",
                &r.shadow_until,
                &r.pipeline_path,
            )?;
            ws.store.audit("system", "agent:pause", &r.report_id, &json!({"divergences": summary.divergences, "violations": summary.invariant_violations}))?;
        }
        results.push(json!({"report_id": r.report_id, "compared": cmp.compared, "divergences": cmp.divergences, "verdict": v}));
    }
    ws.store.audit(
        &input.user,
        "agent:shadow",
        "reports",
        &json!({"evaluated": results.len()}),
    )?;
    Ok(Json(json!({"results": results})))
}

#[derive(Debug, Deserialize)]
struct ActivateInput {
    /// `shadow`, `live`, `pause`, `reject`, `accept` (Format B queue adopted).
    action: String,
    #[serde(default = "admin")]
    user: String,
}

fn conflict(msg: impl Into<String>) -> ApiError {
    ApiError::new(StatusCode::CONFLICT, Value::String(msg.into()))
}

async fn activate(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(input): Json<ActivateInput>,
) -> ApiResult<Json<Value>> {
    let ent = &state.enterprise;
    let report = state
        .workspace()
        .store
        .report(&id)?
        .ok_or_else(|| ServerError::NotFound("unknown report".into()))?;
    let body = report.payload.get("report").cloned().unwrap_or(Value::Null);
    let (status, shadow_until, path) = match input.action.as_str() {
        "shadow" => {
            if report.format != "fully_automatable" {
                return Err(conflict("only Format A pipelines run in shadow mode"));
            }
            let yaml = body
                .get("generated_yaml_pipeline")
                .and_then(Value::as_str)
                .unwrap_or("");
            let dry = validate::dry_run(&state.root, yaml);
            if !dry.passed {
                return Err(conflict(format!("dry run failed: {}", dry.error)));
            }
            let name = validate::parse(yaml)
                .map_err(|e| conflict(e.to_string()))?
                .name;
            let dir = &ent.cfg.paths.generated_processes;
            std::fs::create_dir_all(dir)?;
            let path = dir.join(format!("{name}.yaml"));
            std::fs::write(&path, yaml)?;
            let until = (chrono::Local::now()
                + chrono::Duration::days(ent.cfg.process_agent.shadow_days))
            .format("%Y-%m-%dT%H:%M:%S")
            .to_string();
            ("shadow", until, path.display().to_string())
        }
        "live" => {
            if report.status != "shadow" {
                return Err(conflict("a pipeline goes live only from shadow mode"));
            }
            let summary = state.workspace().store.shadow_summary(&id)?;
            match verdict(&summary, now() >= report.shadow_until) {
                Verdict::EligibleForLive => (
                    "live",
                    report.shadow_until.clone(),
                    report.pipeline_path.clone(),
                ),
                v => {
                    return Err(conflict(format!(
                    "not eligible ({v:?}): shadow until {}, {} runs, {} divergences, {} violations",
                    report.shadow_until,
                    summary.runs,
                    summary.divergences,
                    summary.invariant_violations
                )))
                }
            }
        }
        "pause" | "reject" => (
            if input.action == "pause" {
                "paused"
            } else {
                "rejected"
            },
            report.shadow_until.clone(),
            report.pipeline_path.clone(),
        ),
        "accept" if report.format == "hitl_optimizable" => {
            ("accepted", String::new(), String::new())
        }
        other => return Err(ServerError::BadRequest(format!("unknown action '{other}'")).into()),
    };
    let ws = state.workspace();
    ws.store
        .set_report_state(&id, status, &input.user, &shadow_until, &path)?;
    ws.store.audit(
        &input.user,
        &format!("agent:{}", input.action),
        &id,
        &json!({"status": status, "shadow_until": shadow_until, "pipeline_path": path}),
    )?;
    Ok(Json(json!({"report": ws.store.report(&id)?})))
}
