//! System 2 client: a self-hosted reasoning model behind an OpenAI-compatible
//! `/v1/chat/completions` (vLLM or SGLang with a reasoning parser).
//!
//! It is only ever called from the asynchronous `ai_jobs` worker, never on a request path or per
//! row. Output is constrained with `response_format: json_schema` (strict); the reasoning trace
//! (`reasoning_content`, or an inline `<think>…</think>` block) is split off for the audit trail.
//! The static system prompt goes first and byte-identical so the server's prefix cache is reused.

use std::time::Duration;

use matchpay_core::platform::{BreakerConfig, System2Config};
use serde_json::{json, Value};

use crate::breaker::Breaker;
use crate::error::{InferenceError, Result};
use crate::http::{post_json, Endpoint};

const TIER: &str = "System 2";

/// A parsed completion.
#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    /// The structured answer.
    pub output: Value,
    /// The model's reasoning, stored in `ai_jobs.thinking_trace`, never shown as an answer.
    pub thinking: String,
    /// `finish_reason` reported by the server.
    pub finish_reason: String,
}

/// System 2 client.
pub struct System2 {
    cfg: System2Config,
    endpoint: Option<Endpoint>,
    breaker: Breaker,
    calls: std::sync::atomic::AtomicU64,
}

impl System2 {
    /// Build the client.
    pub fn new(cfg: System2Config, breaker: BreakerConfig) -> Self {
        Self {
            endpoint: Endpoint::parse(&cfg.url).ok(),
            breaker: Breaker::new(breaker),
            calls: std::sync::atomic::AtomicU64::new(0),
            cfg,
        }
    }

    /// Whether the tier is configured on.
    pub fn enabled(&self) -> bool {
        self.cfg.enabled
    }

    /// Status for `/api/ai/status`.
    pub fn status(&self) -> Value {
        json!({
            "enabled": self.cfg.enabled, "url": self.cfg.url, "model": self.cfg.model,
            "breaker_open": self.breaker.is_open(),
            "network_calls": self.calls.load(std::sync::atomic::Ordering::Relaxed),
        })
    }

    /// The request body for a constrained completion (exposed for tests and audit).
    pub fn request_body(
        &self,
        system_prefix: &str,
        user: &str,
        schema_name: &str,
        schema: &Value,
    ) -> Value {
        json!({
            "model": self.cfg.model,
            "messages": [
                {"role": "system", "content": system_prefix},
                {"role": "user", "content": user}
            ],
            "max_tokens": self.cfg.max_tokens,
            "temperature": self.cfg.temperature,
            "top_p": self.cfg.top_p,
            "top_k": self.cfg.top_k,
            "response_format": {
                "type": "json_schema",
                "json_schema": {"name": schema_name, "strict": true, "schema": schema}
            }
        })
    }

    /// Ask for a JSON object that satisfies `schema`.
    pub async fn complete_json(
        &self,
        system_prefix: &str,
        user: &str,
        schema_name: &str,
        schema: &Value,
    ) -> Result<Completion> {
        if !self.cfg.enabled {
            return Err(InferenceError::Disabled(TIER));
        }
        let endpoint = self
            .endpoint
            .as_ref()
            .ok_or_else(|| InferenceError::BadUrl(self.cfg.url.clone()))?;
        if !self.breaker.allow() {
            return Err(InferenceError::Unavailable(TIER));
        }
        self.calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let body = self.request_body(system_prefix, user, schema_name, schema);
        let timeout = Duration::from_millis(self.cfg.timeout_ms.max(1));
        let result = post_json(endpoint, "/v1/chat/completions", &body, timeout)
            .await
            .and_then(|reply| parse_completion(&reply));
        self.breaker.record(result.is_ok());
        result
    }
}

/// Extract the structured output and the reasoning trace from a chat-completions reply.
pub fn parse_completion(reply: &Value) -> Result<Completion> {
    let choice = reply
        .pointer("/choices/0")
        .ok_or_else(|| InferenceError::Contract("no choices".into()))?;
    let message = choice
        .get("message")
        .ok_or_else(|| InferenceError::Contract("no message".into()))?;
    let content = message.get("content").and_then(Value::as_str).unwrap_or("");
    let (inline_thinking, answer) = strip_think(content);
    let mut thinking = message
        .get("reasoning_content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if thinking.is_empty() {
        thinking = inline_thinking;
    }
    let output = serde_json::from_str(strip_fences(answer))?;
    Ok(Completion {
        output,
        thinking,
        finish_reason: choice
            .get("finish_reason")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    })
}

/// Split `<think>…</think>answer` into (thinking, answer). Without a closing tag, all is answer.
pub fn strip_think(content: &str) -> (String, &str) {
    match content.find("</think>") {
        Some(end) => {
            let thinking = content[..end].replace("<think>", "");
            (
                thinking.trim().to_string(),
                content[end + "</think>".len()..].trim(),
            )
        }
        None => (String::new(), content.trim()),
    }
}

fn strip_fences(s: &str) -> &str {
    let s = s.trim();
    let s = s
        .strip_prefix("```json")
        .or_else(|| s.strip_prefix("```"))
        .unwrap_or(s);
    s.strip_suffix("```").unwrap_or(s).trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_inline_and_parser_reasoning() {
        let inline = json!({"choices": [{"message": {"content": "<think>weigh 411</think>\n```json\n{\"a\":1}\n```"}, "finish_reason": "stop"}]});
        let c = parse_completion(&inline).unwrap();
        assert_eq!(
            (c.output, c.thinking.as_str(), c.finish_reason.as_str()),
            (json!({"a":1}), "weigh 411", "stop")
        );
        let parsed =
            json!({"choices": [{"message": {"content": "{\"b\":2}", "reasoning_content": "r"}}]});
        let c = parse_completion(&parsed).unwrap();
        assert_eq!((c.output, c.thinking.as_str()), (json!({"b":2}), "r"));
        assert!(parse_completion(&json!({"choices": []})).is_err());
    }

    #[test]
    fn body_carries_schema_and_sampling_defaults() {
        let s2 = System2::new(System2Config::default(), BreakerConfig::default());
        let b = s2.request_body("PREFIX", "u", "R", &json!({"type": "object"}));
        assert_eq!(b["messages"][0]["content"], "PREFIX");
        assert_eq!(b["response_format"]["json_schema"]["strict"], true);
        assert_eq!(
            (b["max_tokens"].as_u64(), b["top_k"].as_u64()),
            (Some(8192), Some(20))
        );
    }
}
