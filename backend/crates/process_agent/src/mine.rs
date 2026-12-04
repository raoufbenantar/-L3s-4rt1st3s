//! Deterministic trace reconstruction and clustering (System 0).
//!
//! Events of one actor role are stitched into a trace while the gap stays within the window and
//! the business keys agree (entity, amount or a shared related object). Traces with the same
//! activity sequence form a cluster with its frequency, duration statistics, exception and
//! rework rates, and flow efficiency. Recorded time and effective business date are kept apart.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDateTime;
use matchpay_platform::ProcessEvent;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// One reconstructed trace.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Trace {
    /// Actor role.
    pub actor_role: String,
    /// Event ids in order.
    pub events: Vec<String>,
    /// Activity sequence.
    pub activities: Vec<String>,
    /// Applications used, in order of first use.
    pub apps: Vec<String>,
    /// Start.
    pub start: String,
    /// End.
    pub end: String,
    /// Elapsed seconds.
    pub span_s: i64,
    /// Active seconds (sum of event durations).
    pub active_s: i64,
    /// Clicks.
    pub clicks: i64,
    /// Repeated edit / undo detected.
    pub rework: bool,
    /// Error / reject / cancel detected.
    pub exception: bool,
    /// Related object types.
    pub object_types: BTreeSet<String>,
    /// Carries money.
    pub money: bool,
}

/// A cluster of traces sharing a variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cluster {
    /// Stable id (hash of the variant).
    pub cluster_id: String,
    /// Readable name.
    pub name: String,
    /// Activity sequence.
    pub variant: Vec<String>,
    /// Applications involved.
    pub apps: Vec<String>,
    /// Roles involved.
    pub actor_roles: Vec<String>,
    /// Traces.
    pub runs: usize,
    /// Frequency normalized to 30 days.
    pub runs_per_month: f64,
    /// Median elapsed seconds.
    pub median_duration_s: f64,
    /// Variance of elapsed seconds.
    pub duration_variance: f64,
    /// Mean clicks per run.
    pub mean_clicks: f64,
    /// Share of runs with an exception.
    pub exception_rate: f64,
    /// Share of runs with rework.
    pub rework_rate: f64,
    /// Active / elapsed time.
    pub flow_efficiency: f64,
    /// Object types touched.
    pub object_types: Vec<String>,
    /// Any run carries money.
    pub money: bool,
    /// First run.
    pub first: String,
    /// Last run.
    pub last: String,
}

fn parse(ts: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(ts.get(..19)?, "%Y-%m-%dT%H:%M:%S").ok()
}

fn keys(e: &ProcessEvent) -> BTreeSet<String> {
    let mut k: BTreeSet<String> = e.objects.iter().map(|o| o.0.clone()).collect();
    if !e.entity_key.is_empty() {
        k.insert(e.entity_key.clone());
    }
    if e.amount_centimes != 0 {
        k.insert(format!("amt:{}", e.amount_centimes));
    }
    k
}

/// Stitch events (any order) into traces.
pub fn reconstruct(events: &[ProcessEvent], window_minutes: i64) -> Vec<Trace> {
    let mut by_actor: BTreeMap<&str, Vec<&ProcessEvent>> = BTreeMap::new();
    for e in events {
        by_actor.entry(e.actor_role.as_str()).or_default().push(e);
    }
    let window = window_minutes.max(1) * 60;
    let mut traces = Vec::new();
    for (actor, mut evs) in by_actor {
        evs.sort_by(|a, b| a.ts.cmp(&b.ts).then(a.event_id.cmp(&b.event_id)));
        let mut current: Vec<&ProcessEvent> = Vec::new();
        let mut current_keys: BTreeSet<String> = BTreeSet::new();
        let mut last: Option<NaiveDateTime> = None;
        for e in evs {
            let Some(t) = parse(&e.ts) else { continue };
            let k = keys(e);
            let gap_ok = last.is_some_and(|l| (t - l).num_seconds() <= window);
            let keys_ok = k.is_empty() || current_keys.is_empty() || !k.is_disjoint(&current_keys);
            if (!gap_ok || !keys_ok) && !current.is_empty() {
                traces.push(build(actor, &current));
                current.clear();
                current_keys.clear();
            }
            current.push(e);
            current_keys.extend(k);
            last = Some(t);
        }
        if !current.is_empty() {
            traces.push(build(actor, &current));
        }
    }
    traces
}

fn build(actor: &str, evs: &[&ProcessEvent]) -> Trace {
    let start = evs.first().map(|e| e.ts.clone()).unwrap_or_default();
    let end = evs.last().map(|e| e.ts.clone()).unwrap_or_default();
    let span = match (parse(&start), parse(&end)) {
        (Some(a), Some(b)) => (b - a).num_seconds().max(0),
        _ => 0,
    };
    let mut apps: Vec<String> = Vec::new();
    for e in evs {
        if !apps.contains(&e.app_name) {
            apps.push(e.app_name.clone());
        }
    }
    let saved_before = |i: usize| evs[..i].iter().any(|e| e.action_type == "save");
    let rework = evs
        .iter()
        .enumerate()
        .any(|(i, e)| e.action_type == "undo" || (e.action_type == "edit" && saved_before(i)))
        || evs
            .windows(2)
            .any(|w| w[0].activity == w[1].activity && w[0].action_type == "edit");
    Trace {
        actor_role: actor.into(),
        events: evs.iter().map(|e| e.event_id.clone()).collect(),
        activities: evs.iter().map(|e| e.activity.clone()).collect(),
        apps,
        start,
        end,
        span_s: span,
        active_s: evs.iter().map(|e| e.duration_ms).sum::<i64>() / 1000,
        clicks: evs.iter().map(|e| e.clicks.max(0)).sum(),
        rework,
        exception: evs
            .iter()
            .any(|e| matches!(e.action_type.as_str(), "error" | "reject")),
        object_types: evs
            .iter()
            .flat_map(|e| e.objects.iter().map(|o| o.1.clone()))
            .collect(),
        money: evs.iter().any(|e| e.amount_centimes != 0)
            || evs.iter().any(|e| {
                e.objects
                    .iter()
                    .any(|o| o.1 == "invoice" || o.1 == "payment")
            }),
    }
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// Group traces by variant, best-documented first.
pub fn cluster(traces: &[Trace]) -> Vec<Cluster> {
    let mut groups: BTreeMap<Vec<String>, Vec<&Trace>> = BTreeMap::new();
    for t in traces {
        groups.entry(t.activities.clone()).or_default().push(t);
    }
    let mut out: Vec<Cluster> = groups
        .into_iter()
        .map(|(variant, ts)| {
            let n = ts.len() as f64;
            let durations: Vec<f64> = ts.iter().map(|t| t.span_s as f64).collect();
            let mean = durations.iter().sum::<f64>() / n;
            let variance = durations.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / n;
            let first = ts.iter().map(|t| t.start.clone()).min().unwrap_or_default();
            let last = ts.iter().map(|t| t.end.clone()).max().unwrap_or_default();
            let days = match (parse(&first), parse(&last)) {
                (Some(a), Some(b)) => ((b - a).num_seconds() as f64 / 86_400.0).max(7.0),
                _ => 30.0,
            };
            let span: i64 = ts.iter().map(|t| t.span_s).sum();
            let active: i64 = ts.iter().map(|t| t.active_s).sum();
            let mut apps: Vec<String> = Vec::new();
            let mut roles: Vec<String> = Vec::new();
            for t in &ts {
                for a in &t.apps {
                    if !apps.contains(a) {
                        apps.push(a.clone());
                    }
                }
                if !roles.contains(&t.actor_role) {
                    roles.push(t.actor_role.clone());
                }
            }
            let name = format!(
                "{} → {}",
                variant.first().map_or("", String::as_str),
                variant.last().map_or("", String::as_str)
            );
            Cluster {
                cluster_id: format!(
                    "cl-{}",
                    &hex::encode(Sha256::digest(variant.join("\u{1f}")))[..12]
                ),
                name,
                apps,
                actor_roles: roles,
                runs: ts.len(),
                runs_per_month: (n * 30.0 / days * 10.0).round() / 10.0,
                median_duration_s: median(durations),
                duration_variance: (variance * 10.0).round() / 10.0,
                mean_clicks: (ts.iter().map(|t| t.clicks as f64).sum::<f64>() / n * 10.0).round()
                    / 10.0,
                exception_rate: ts.iter().filter(|t| t.exception).count() as f64 / n,
                rework_rate: ts.iter().filter(|t| t.rework).count() as f64 / n,
                flow_efficiency: if span > 0 {
                    (active as f64 / span as f64).min(1.0)
                } else {
                    1.0
                },
                object_types: ts
                    .iter()
                    .flat_map(|t| t.object_types.iter().cloned())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
                money: ts.iter().any(|t| t.money),
                first,
                last,
                variant,
            }
        })
        .collect();
    out.sort_by(|a, b| b.runs.cmp(&a.runs).then(a.cluster_id.cmp(&b.cluster_id)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(id: &str, actor: &str, ts: &str, act: &str, kind: &str, entity: &str) -> ProcessEvent {
        ProcessEvent {
            event_id: id.into(),
            actor_role: actor.into(),
            ts: ts.into(),
            activity: act.into(),
            action_type: kind.into(),
            entity_key: entity.into(),
            clicks: 2,
            app_name: "odoo".into(),
            duration_ms: 30_000,
            ..ProcessEvent::default()
        }
    }

    #[test]
    fn window_and_keys_split_traces() {
        let evs = vec![
            ev(
                "1",
                "comptable",
                "2026-11-02T09:00:00",
                "export",
                "export",
                "",
            ),
            ev(
                "2",
                "comptable",
                "2026-11-02T09:05:00",
                "paste",
                "paste",
                "2026-0001",
            ),
            ev(
                "3",
                "comptable",
                "2026-11-02T09:10:00",
                "save",
                "save",
                "2026-0001",
            ),
            ev(
                "4",
                "comptable",
                "2026-11-02T09:12:00",
                "save",
                "save",
                "2026-0099",
            ),
            ev(
                "5",
                "comptable",
                "2026-11-02T11:00:00",
                "export",
                "export",
                "",
            ),
            ev(
                "6",
                "caissier",
                "2026-11-02T09:01:00",
                "save",
                "save",
                "2026-0001",
            ),
        ];
        let t = reconstruct(&evs, 15);
        let comptable: Vec<&Trace> = t.iter().filter(|t| t.actor_role == "comptable").collect();
        assert_eq!(comptable.len(), 3, "key change and 2-hour gap both split");
        assert_eq!(comptable[0].activities, ["export", "paste", "save"]);
        assert_eq!(comptable[0].span_s, 600);
        let c = cluster(&t);
        assert_eq!(c.iter().map(|c| c.runs).sum::<usize>(), t.len());
    }
}
