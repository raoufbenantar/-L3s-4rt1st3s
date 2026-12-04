//! Opt-in workstation telemetry: an ingestion gate, not a tracker.
//!
//! An event is admitted only when telemetry is enabled, the host has an active consent record,
//! and the application is on the business allowlist. Window titles and entities are scrubbed,
//! and keystroke content is always discarded, whatever the client sends.

use matchpay_core::platform::TelemetryConfig;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::scrub::scrub;

/// An event as sent by a consented workstation agent.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TelemetryEvent {
    /// Host id.
    pub host_id: String,
    /// Role of the user (never a name).
    pub actor_role: String,
    /// Application (process) name.
    pub app_name: String,
    /// Window title (scrubbed, truncated).
    pub window_title: String,
    /// Action type (`open`, `copy`, `paste`, `save`, `export`, …).
    pub action_type: String,
    /// Activity label.
    pub activity: String,
    /// Business object key, if any.
    pub entity_key: String,
    /// Amount in centimes, if any.
    pub amount_centimes: i64,
    /// Time `YYYY-MM-DDTHH:MM:SS`.
    pub ts: String,
    /// Clicks in the step.
    pub clicks: i64,
    /// Active duration.
    pub duration_ms: i64,
    /// Ignored: keystroke content is never accepted.
    #[serde(skip_serializing)]
    pub keystrokes: Option<Value>,
}

/// Why an event was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rejection {
    /// Telemetry is switched off.
    Disabled,
    /// The host has no active consent record.
    NoConsent,
    /// The application is not a whitelisted business application.
    AppNotAllowed,
    /// Required fields are missing.
    Incomplete,
}

/// Admit or refuse an event; admitted events come back sanitized.
pub fn admit(
    event: &TelemetryEvent,
    consented: bool,
    cfg: &TelemetryConfig,
) -> Result<TelemetryEvent, Rejection> {
    if !cfg.enabled {
        return Err(Rejection::Disabled);
    }
    if !consented {
        return Err(Rejection::NoConsent);
    }
    let app = event.app_name.trim().to_lowercase();
    let app = app.trim_end_matches(".exe");
    if !cfg.app_allowlist.iter().any(|a| a == app) {
        return Err(Rejection::AppNotAllowed);
    }
    if event.host_id.is_empty() || event.ts.len() < 19 || event.action_type.is_empty() {
        return Err(Rejection::Incomplete);
    }
    let title: String = scrub(&event.window_title).0.chars().take(120).collect();
    Ok(TelemetryEvent {
        app_name: app.to_string(),
        window_title: title,
        entity_key: scrub(&event.entity_key).0,
        keystrokes: None,
        ..event.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> TelemetryConfig {
        TelemetryConfig {
            enabled: true,
            ..TelemetryConfig::default()
        }
    }

    fn ev(app: &str) -> TelemetryEvent {
        TelemetryEvent {
            host_id: "pc-07".into(),
            app_name: app.into(),
            window_title: "releve.xlsx - a.benali@example.dz".into(),
            action_type: "paste".into(),
            ts: "2026-11-05T09:14:00".into(),
            keystrokes: Some(serde_json::json!("secret typing")),
            ..TelemetryEvent::default()
        }
    }

    #[test]
    fn consent_allowlist_and_scrubbing() {
        assert_eq!(
            admit(&ev("EXCEL.EXE"), true, &TelemetryConfig::default()),
            Err(Rejection::Disabled)
        );
        assert_eq!(
            admit(&ev("EXCEL.EXE"), false, &cfg()),
            Err(Rejection::NoConsent)
        );
        assert_eq!(
            admit(&ev("chrome"), true, &cfg()),
            Err(Rejection::AppNotAllowed)
        );
        let ok = admit(&ev("EXCEL.EXE"), true, &cfg()).unwrap();
        assert_eq!(ok.app_name, "excel");
        assert_eq!(ok.window_title, "releve.xlsx - <EMAIL>");
        assert!(ok.keystrokes.is_none());
        assert!(!serde_json::to_string(&ok).unwrap().contains("keystrokes"));
    }
}
