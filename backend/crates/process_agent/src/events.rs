//! From staged envelopes to OCEL 2.0 process events.
//!
//! ERP rows, journal rows, log lines and telemetry are normalized into one timeline. Actors are
//! pseudonymized to a role label; invoice references found in a label become related objects, so
//! one payment that closes three invoices stays ONE event linked to three objects (no
//! convergence inflation).

use matchpay_core::normalize::extract_invoice_refs;
use matchpay_platform::{EnvelopeRow, ProcessEvent};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Action type from an activity label.
pub fn action_type(activity: &str) -> &'static str {
    let a = activity.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|w| a.contains(w));
    if has(&["error", "exception", "traceback", "erreur", "echec"]) {
        "error"
    } else if has(&["reject", "rejet", "refus", "cancel", "annul"]) {
        "reject"
    } else if has(&["undo", "revert", "annuler la"]) {
        "undo"
    } else if has(&["approve", "valid", "approuv"]) {
        "approve"
    } else if has(&["export", "download", "telecharg"]) {
        "export"
    } else if has(&["import", "upload"]) {
        "import"
    } else if has(&["paste", "coller"]) {
        "paste"
    } else if has(&["copy", "copier", "vlookup", "recherchev"]) {
        "copy"
    } else if has(&["write", "edit", "update", "modif"]) {
        "edit"
    } else if has(&["post", "save", "create", "enregistr", "saisie", "encaiss"]) {
        "save"
    } else if has(&["open", "ouvr", "read", "view"]) {
        "open"
    } else {
        "other"
    }
}

/// Role pseudonym of a raw user identifier (`role_map` wins when provided).
pub fn actor_role(user: &str, role_map: &Value) -> String {
    if let Some(r) = role_map.get(user).and_then(Value::as_str) {
        return r.to_string();
    }
    if user.is_empty() {
        return "inconnu".into();
    }
    format!(
        "utilisateur_{}",
        &hex::encode(Sha256::digest(user.as_bytes()))[..6]
    )
}

fn field<'a>(payload: &'a Value, map: &Value, canonical: &str) -> Option<&'a Value> {
    map.get(canonical)
        .and_then(Value::as_str)
        .and_then(|col| payload.get(col))
        .or_else(|| payload.get(canonical))
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a
            .get(1)
            .or_else(|| a.first())
            .map(|x| {
                x.as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| x.to_string())
            })
            .unwrap_or_default(),
        Some(Value::Null) | None => String::new(),
        Some(v) => v.to_string(),
    }
}

/// Normalize a timestamp to `YYYY-MM-DDTHH:MM:SS`.
pub fn norm_ts(raw: &str) -> Option<String> {
    let s = raw.trim().replace(' ', "T");
    let head = s.get(..19)?;
    chrono::NaiveDateTime::parse_from_str(head, "%Y-%m-%dT%H:%M:%S")
        .ok()
        .map(|d| d.format("%Y-%m-%dT%H:%M:%S").to_string())
}

/// Convert one envelope; `None` when it has no usable timestamp.
pub fn from_envelope(
    env: &EnvelopeRow,
    field_map: &Value,
    app: &str,
    role_map: &Value,
) -> Option<ProcessEvent> {
    let p = &env.payload;
    let ts = norm_ts(&text(
        field(p, field_map, "ts")
            .or_else(|| p.get("write_date"))
            .or_else(|| p.get("create_date")),
    ))?;
    let activity = p
        .get("template")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| text(field(p, field_map, "action")));
    let message = text(p.get("message").or_else(|| field(p, field_map, "label")));
    let entity = text(field(p, field_map, "entity"));
    let amount = field(p, field_map, "amount")
        .and_then(|v| {
            v.as_f64().or_else(|| {
                v.as_str()
                    .and_then(|s| s.replace(' ', "").replace(',', ".").parse().ok())
            })
        })
        .map_or(0, |da| (da * 100.0).round() as i64);
    let mut objects: Vec<(String, String, String)> =
        extract_invoice_refs(&format!("{message} {entity}"))
            .into_iter()
            .map(|r| (r, "invoice".to_string(), "refers_to".to_string()))
            .collect();
    if !entity.is_empty() && !objects.iter().any(|(o, _, _)| *o == entity) {
        objects.push((entity.clone(), "document".into(), "acts_on".into()));
    }
    let activity = if activity.is_empty() {
        message.clone()
    } else {
        activity
    };
    Some(ProcessEvent {
        event_id: format!("ev-{}", &env.content_hash[..16.min(env.content_hash.len())]),
        host_id: env.host_id.clone(),
        actor_role: actor_role(&text(field(p, field_map, "user")), role_map),
        app_name: app.into(),
        action_type: action_type(&activity).into(),
        activity: activity.chars().take(160).collect(),
        entity_key: objects.first().map(|o| o.0.clone()).unwrap_or_default(),
        amount_centimes: amount,
        ts,
        effective_date: text(p.get("date"))
            .get(..10)
            .map(str::to_string)
            .unwrap_or_default(),
        clicks: p.get("clicks").and_then(Value::as_i64).unwrap_or(1),
        duration_ms: p.get("duration_ms").and_then(Value::as_i64).unwrap_or(0),
        template_id: p.get("template_id").and_then(Value::as_i64).unwrap_or(0),
        source_envelope_id: env.envelope_id.clone(),
        objects,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn converts_rows_with_pseudonyms_and_objects() {
        let env = EnvelopeRow {
            envelope_id: "e1".into(),
            source_id: "s".into(),
            host_id: "srv".into(),
            connector_kind: "sqlite_journal".into(),
            observed_at: String::new(),
            content_hash: "abcdef0123456789abcdef".into(),
            cursor_ref: "j:1".into(),
            payload: json!({"horodatage": "2026-11-05 09:26:00", "utilisateur": "a.benali", "operation": "saisie paiement", "libelle": "VIR BENALI FA-2026-0012 FA-2026-0013", "montant": "1500,50"}),
            routing_status: "mapped".into(),
            target_table: "process_events".into(),
            confidence: 0.9,
        };
        let map = json!({"ts": "horodatage", "user": "utilisateur", "action": "operation", "label": "libelle", "amount": "montant"});
        let e = from_envelope(&env, &map, "caisse", &json!({})).unwrap();
        assert_eq!(e.ts, "2026-11-05T09:26:00");
        assert!(e.actor_role.starts_with("utilisateur_") && !e.actor_role.contains("benali"));
        assert_eq!(
            (e.action_type.as_str(), e.amount_centimes),
            ("save", 150_050)
        );
        assert_eq!(e.objects.len(), 2, "one event, two invoices");
        assert_eq!(actor_role("x", &json!({"x": "comptable"})), "comptable");
    }
}
