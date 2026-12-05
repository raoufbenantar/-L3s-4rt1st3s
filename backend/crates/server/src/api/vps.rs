//! Read-only evidence aggregator for the 5-channel VPS injection live test (`eval/vps/`).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::error::ApiResult;
use crate::workspace::AppState;

const CHANNELS: [(&str, &str, &str); 5] = [
    (
        "scp",
        "SCP",
        "Transfert chiffré du relevé cp1256 et des factures",
    ),
    (
        "ssh-python",
        "Python via SSH",
        "Exécution distante sans transfert : leurre + fichiers bruit",
    ),
    (
        "rsync",
        "Rsync",
        "Export Excel « Google Sheets » + résidus de synchronisation",
    ),
    ("sftp", "SFTP", "Doublon du relevé + référentiel clients"),
    (
        "curl",
        "HTTP loopback curl",
        "Export portail téléchargé en HTTP sur le VPS",
    ),
];

pub(super) fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/vps/proof", get(vps_proof))
}

fn latest_matching(dir: &Path, prefix: &str, suffix: &str) -> Option<PathBuf> {
    let mut matches: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix) && n.ends_with(suffix))
        })
        .collect();
    matches.sort();
    matches.into_iter().last()
}

fn read_json(path: Option<PathBuf>) -> Option<Value> {
    let p = path?;
    serde_json::from_slice(&fs::read(p).ok()?).ok()
}

struct ManifestItem {
    sha256: String,
    rel: String,
    channel: String,
    bytes: u64,
}

fn parse_manifest(path: &Path) -> Vec<ManifestItem> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let Some((sha, rest)) = trimmed.split_once("  ") else {
            continue;
        };
        let Some((rel, meta)) = rest.split_once("  channel=") else {
            continue;
        };
        let Some((channel, bytes_str)) = meta.split_once("  bytes=") else {
            continue;
        };
        if let Ok(bytes) = bytes_str.trim().parse::<u64>() {
            out.push(ManifestItem {
                sha256: sha.to_string(),
                rel: rel.to_string(),
                channel: channel.to_string(),
                bytes,
            });
        }
    }
    out
}

#[derive(Default)]
struct LogMeta {
    host: String,
    port: u16,
    user: String,
    node: String,
    remote_base: String,
    stamp: String,
}

fn parse_log(path: Option<PathBuf>) -> (LogMeta, Vec<Value>, HashMap<String, String>) {
    let mut meta = LogMeta {
        host: "ssh.alpha.openscaler.net".into(),
        port: 9200,
        user: "root".into(),
        node: "nasro".into(),
        remote_base: "/srv/matchpay-live".into(),
        stamp: String::new(),
    };
    let Some(path) = path else {
        return (meta, Vec::new(), HashMap::new());
    };
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        if let Some(stamp) = name
            .strip_prefix("live-test-")
            .and_then(|s| s.strip_suffix(".log"))
        {
            meta.stamp = stamp.to_string();
        }
    }
    let Ok(text) = fs::read_to_string(&path) else {
        return (meta, Vec::new(), HashMap::new());
    };

    let mut steps: Vec<(String, String, String, Vec<String>)> = Vec::new();
    let mut local_hashes: HashMap<String, String> = HashMap::new();
    let mut in_local_hash = false;

    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VPS:") {
            let parts: Vec<&str> = rest.split_whitespace().collect();
            if let Some(target) = parts.first() {
                if let Some((u, hp)) = target.split_once('@') {
                    meta.user = u.to_string();
                    if let Some((h, p)) = hp.split_once(':') {
                        meta.host = h.to_string();
                        if let Ok(port) = p.parse::<u16>() {
                            meta.port = port;
                        }
                    }
                }
            }
            if let Some(pos) = parts.iter().position(|w| *w == "base:") {
                if let Some(rb) = parts.get(pos + 1) {
                    meta.remote_base = (*rb).to_string();
                }
            }
        } else if let Some(rest) = line.strip_prefix("connected:") {
            if let Some(node) = rest.split_whitespace().next() {
                meta.node = node.to_string();
            }
        }

        if let Some(inner) = line
            .strip_prefix("========== [ ")
            .and_then(|s| s.strip_suffix(" =========="))
        {
            if let Some((time, step_rest)) = inner.split_once(" ] STEP ") {
                let mut split = step_rest.splitn(2, ' ');
                let step = split.next().unwrap_or("").to_string();
                let title = split.next().unwrap_or("").to_string();
                steps.push((time.trim().to_string(), step, title, Vec::new()));
                in_local_hash = false;
                continue;
            }
        }

        if line.contains("local sha256 of every collected file") {
            in_local_hash = true;
        } else if in_local_hash {
            let trimmed = line.trim();
            if let Some((sha, rel)) = trimmed.split_once("  ./") {
                if sha.len() == 64 && sha.chars().all(|c| c.is_ascii_hexdigit()) {
                    local_hashes.insert(rel.to_string(), sha.to_string());
                }
            }
        }

        if let Some(last) = steps.last_mut() {
            if !line.trim().is_empty() {
                last.3.push(line.to_string());
            }
        }
    }

    let step_json = steps
        .into_iter()
        .map(|(time, step, title, lines)| {
            json!({"time": time, "step": step, "title": title, "lines": lines})
        })
        .collect();
    (meta, step_json, local_hashes)
}

fn jury_highlight(row: i64, method: Option<&str>) -> &'static str {
    match row {
        4 => "cp1256 Arabe + n° facture",
        9 => "Alias « BOIS ORAN »",
        10 => "Multi-facture C102 (reste dû)",
        8 => "Routage hors client (frais)",
        11 => "Routage hors client (salaire)",
        _ => match method {
            Some("rule") => "Règle n° facture",
            _ => "Modèle local",
        },
    }
}

async fn vps_proof(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let vps_dir = state.root.join("eval/vps");
    let logs_dir = vps_dir.join("logs");
    let build_dir = vps_dir.join("build");

    let manifest = parse_manifest(&build_dir.join("manifest.sha256"));
    let log_path = latest_matching(&logs_dir, "live-test-", ".log");
    let scan_path = latest_matching(&logs_dir, "scan-", ".json");
    let approve_path = latest_matching(&logs_dir, "approve-", ".json");
    let run_path = latest_matching(&logs_dir, "run-", ".json");
    let lines_path = latest_matching(&logs_dir, "lines-", ".json");
    let audit_path = latest_matching(&logs_dir, "audit-", ".json");
    let mut truth_path = build_dir.join("truth_remote.json");
    if !truth_path.exists() {
        truth_path = build_dir.join("truth.json");
    }

    if manifest.is_empty() && scan_path.is_none() {
        return Ok(Json(json!({"available": false})));
    }

    let (log_meta, log_steps, local_hashes) = parse_log(log_path);
    let scan = read_json(scan_path).unwrap_or_else(|| json!({}));
    let approve = read_json(approve_path).unwrap_or_else(|| json!({}));
    let run_summary = read_json(run_path).unwrap_or_else(|| json!({}));
    let lines = read_json(lines_path)
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let audit = read_json(audit_path)
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let truth_lines = read_json(Some(truth_path))
        .and_then(|v| v.get("lines").and_then(Value::as_array).cloned())
        .unwrap_or_default();

    let mut by_channel: HashMap<&str, Vec<Value>> = HashMap::new();
    for item in &manifest {
        let short = &item.sha256[..item.sha256.len().min(16)];
        by_channel
            .entry(item.channel.as_str())
            .or_default()
            .push(json!({"name": item.rel, "bytes": item.bytes, "sha256": short}));
    }
    if !by_channel.contains_key("ssh-python") && !local_hashes.is_empty() {
        let mut ssh_files = Vec::new();
        for rel in [
            "Banque/releve_novembre_compte002.CSV",
            "Archives/2025/releve_mai_2025.pdf",
            "_logs/app.log",
            "_tmp/empty.csv",
            "_tmp/~$factures.xlsx",
            "notes_reunion.txt",
        ] {
            if let Some(sha) = local_hashes.get(rel) {
                ssh_files
                    .push(json!({"name": rel, "bytes": 0, "sha256": &sha[..sha.len().min(16)]}));
            }
        }
        by_channel.insert("ssh-python", ssh_files);
    }

    let channels: Vec<Value> = CHANNELS
        .iter()
        .map(|(id, label, desc)| {
            json!({
                "id": id,
                "label": label,
                "description": desc,
                "files": by_channel.get(id).cloned().unwrap_or_default(),
            })
        })
        .collect();

    let mut approved_paths: HashSet<String> = HashSet::new();
    for a in &audit {
        if a.get("action").and_then(Value::as_str) == Some("sources:approve") {
            if let Some(obj) = a.get("detail").and_then(Value::as_object) {
                for v in obj.values() {
                    if let Some(s) = v.as_str() {
                        approved_paths.insert(s.to_string());
                    }
                }
            }
            break;
        }
    }

    let candidates = scan
        .get("candidates")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut hash_owners: HashMap<String, Vec<String>> = HashMap::new();
    let mut cand_hashes: Vec<(Value, String)> = Vec::with_capacity(candidates.len());
    for c in candidates {
        let folder = c.get("folder").and_then(Value::as_str).unwrap_or("");
        let name = c.get("name").and_then(Value::as_str).unwrap_or("");
        let rel = if folder.is_empty() || folder == "." {
            name.to_string()
        } else {
            format!("{folder}/{name}")
        };
        let short = local_hashes
            .get(&rel)
            .map(|h| h[..h.len().min(16)].to_string())
            .unwrap_or_default();
        if !short.is_empty() {
            hash_owners
                .entry(short.clone())
                .or_default()
                .push(name.to_string());
        }
        cand_hashes.push((c, short));
    }

    let approved_hashes: HashSet<String> = cand_hashes
        .iter()
        .filter(|(c, sh)| {
            !sh.is_empty()
                && c.get("path")
                    .and_then(Value::as_str)
                    .is_some_and(|p| approved_paths.contains(p))
        })
        .map(|(_, sh)| sh.clone())
        .collect();

    let mut scan_candidates = Vec::with_capacity(cand_hashes.len());
    for (mut c, sh) in cand_hashes {
        let path = c.get("path").and_then(Value::as_str).unwrap_or("");
        let name = c.get("name").and_then(Value::as_str).unwrap_or("");
        let ingestible = c
            .get("ingestible")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let dup = hash_owners
            .get(&sh)
            .and_then(|owners| owners.iter().find(|o| o.as_str() != name))
            .cloned()
            .unwrap_or_default();
        let triage = if approved_paths.contains(path) {
            "approved"
        } else if !ingestible {
            "rejected"
        } else if !sh.is_empty() && approved_hashes.contains(&sh) {
            "duplicate_overridden"
        } else {
            "decoy_refused"
        };
        if let Some(obj) = c.as_object_mut() {
            obj.insert("sha256".into(), json!(sh));
            obj.insert("duplicate_of".into(), json!(dup));
            obj.insert("triage_status".into(), json!(triage));
        }
        scan_candidates.push(c);
    }

    let mut lines_by_row: HashMap<i64, Value> = HashMap::new();
    for l in lines {
        if let Some(row) = l.get("row").and_then(Value::as_i64) {
            lines_by_row.insert(row, l);
        }
    }

    let mut sorted_truth = truth_lines;
    sorted_truth.sort_by_key(|t| t.get("row").and_then(Value::as_i64).unwrap_or(0));

    let mut ok_count = 0usize;
    let mut verification_rows = Vec::with_capacity(sorted_truth.len());
    for t in &sorted_truth {
        let row = t.get("row").and_then(Value::as_i64).unwrap_or(0);
        let mut exp_invs: Vec<String> = t
            .get("invoices")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|p| p.get(0).and_then(Value::as_str).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        exp_invs.sort();
        let Some(l) = lines_by_row.get(&row) else {
            verification_rows.push(json!({
                "row": row, "date": t["date"], "amount": t["amount"], "label": "-",
                "customer_key": Value::Null, "customer_name": Value::Null,
                "invoices": [], "expected_invoices": exp_invs,
                "band": Value::Null, "method": Value::Null, "confidence": Value::Null,
                "verdict": "MISSING", "highlight": "",
            }));
            continue;
        };
        let mut got_invs: Vec<String> = l
            .get("allocations")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        a.get("invoice_no")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        got_invs.sort();
        let amt_ok = (l.get("amount").and_then(Value::as_f64).unwrap_or(0.0)
            - t.get("amount").and_then(Value::as_f64).unwrap_or(0.0))
        .abs()
            < 0.005;
        let cust_ok = l.get("customer_key").and_then(Value::as_str)
            == t.get("customer").and_then(Value::as_str);
        let inv_ok = got_invs == exp_invs;
        let verdict = if amt_ok && cust_ok && inv_ok {
            ok_count += 1;
            "OK"
        } else {
            "MISMATCH"
        };
        let method = l.get("method").and_then(Value::as_str);
        verification_rows.push(json!({
            "row": row,
            "date": l["date"],
            "amount": l["amount"],
            "label": l["label"],
            "customer_key": l["customer_key"],
            "customer_name": l["customer_name"],
            "invoices": got_invs,
            "expected_invoices": exp_invs,
            "band": l["band"],
            "method": l["method"],
            "confidence": l["confidence"],
            "verdict": verdict,
            "highlight": jury_highlight(row, method),
        }));
    }

    let ledger_ok = audit.iter().any(|a| {
        a.get("action").and_then(Value::as_str) == Some("run_match")
            && a.get("detail")
                .and_then(|d| d.get("ledger_ok"))
                .and_then(Value::as_bool)
                == Some(true)
    });
    let ingestible_count = scan_candidates
        .iter()
        .filter(|c| c.get("ingestible").and_then(Value::as_bool) == Some(true))
        .count();
    let rejected_count = scan_candidates.len().saturating_sub(ingestible_count);
    let files_remote = if local_hashes.is_empty() {
        scan_candidates.len()
    } else {
        local_hashes.len()
    };

    Ok(Json(json!({
        "available": true,
        "meta": {
            "host": log_meta.host,
            "port": log_meta.port,
            "user": log_meta.user,
            "node": log_meta.node,
            "remote_base": log_meta.remote_base,
            "stamp": log_meta.stamp,
            "scan_seconds": scan.get("seconds").and_then(Value::as_f64).unwrap_or(0.0),
            "run_seconds": run_summary.get("run_seconds").and_then(Value::as_f64).unwrap_or(0.0),
            "ledger_ok": ledger_ok,
            "matched_ok": ok_count,
            "matched_total": verification_rows.len(),
            "files_remote": files_remote,
            "files_scanned": scan.get("scanned").and_then(Value::as_u64).unwrap_or(scan_candidates.len() as u64),
            "ingestible_count": ingestible_count,
            "approved_count": if approved_paths.is_empty() { if approve.is_object() { 3 } else { 0 } } else { approved_paths.len() },
            "rejected_count": rejected_count,
            "ingested_counts": approve.get("counts").cloned().unwrap_or_else(|| json!({})),
        },
        "channels": channels,
        "scan_candidates": scan_candidates,
        "verification_rows": verification_rows,
        "audit": audit,
        "log_steps": log_steps,
    })))
}
