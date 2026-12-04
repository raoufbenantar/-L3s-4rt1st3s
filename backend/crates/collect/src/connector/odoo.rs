//! `odoo_jsonrpc`: read-only Odoo access over `/jsonrpc` (`execute_kw` → `search_read`).
//!
//! Only `search_read`, `fields_get` and the `common.version` probe can be sent: the connector has
//! no code path that writes. Records are read incrementally on `(write_date, id)`. The password
//! or API key is taken from the environment variable named in `options.password_env`, so no
//! secret is ever stored in the source registry.

use std::time::Duration;

use async_trait::async_trait;
use matchpay_inference::http::{post_json, Endpoint};
use serde_json::{json, Value};

use super::{
    hint, Connector, Cursor, HealthStatus, ProbeReport, RawRecordEnvelope, SchemaHint, TargetSpec,
};
use crate::error::{CollectError, Result};

const READ_METHODS: [&str; 2] = ["search_read", "fields_get"];

/// Odoo connector. `location` is the base URL (`http://erp:8069`); options:
/// `db`, `uid`, `password_env`, `model` (e.g. `account.payment`), optional `fields`.
#[derive(Debug, Clone)]
pub struct OdooJsonRpc {
    /// Request timeout.
    pub timeout: Duration,
}

impl Default for OdooJsonRpc {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(20),
        }
    }
}

fn opt<'a>(t: &'a TargetSpec, k: &str) -> Result<&'a Value> {
    t.options
        .get(k)
        .ok_or_else(|| CollectError::Connector(format!("options.{k} is required")))
}

impl OdooJsonRpc {
    async fn rpc(
        &self,
        endpoint: &Endpoint,
        service: &str,
        method: &str,
        args: Value,
    ) -> Result<Value> {
        let body = json!({"jsonrpc": "2.0", "method": "call", "id": 1,
            "params": {"service": service, "method": method, "args": args}});
        let reply = post_json(endpoint, "/jsonrpc", &body, self.timeout).await?;
        if let Some(err) = reply.get("error") {
            let msg = err
                .pointer("/data/message")
                .or_else(|| err.get("message"))
                .cloned()
                .unwrap_or(Value::Null);
            return Err(CollectError::Connector(format!("odoo error: {msg}")));
        }
        Ok(reply.get("result").cloned().unwrap_or(Value::Null))
    }

    async fn execute(
        &self,
        target: &TargetSpec,
        method: &str,
        args: Value,
        kwargs: Value,
    ) -> Result<Value> {
        if !READ_METHODS.contains(&method) {
            return Err(CollectError::Connector(format!(
                "'{method}' is not a read method"
            )));
        }
        let endpoint = Endpoint::parse(&target.location)?;
        let env = opt(target, "password_env")?.as_str().unwrap_or("");
        let secret = std::env::var(env).map_err(|_| {
            CollectError::Connector(format!("environment variable '{env}' is not set"))
        })?;
        let args = json!([
            opt(target, "db")?,
            opt(target, "uid")?,
            secret,
            opt(target, "model")?,
            method,
            args,
            kwargs
        ]);
        self.rpc(&endpoint, "object", "execute_kw", args).await
    }
}

/// Split a `write_date|id` cursor.
fn split_cursor(c: Option<&str>) -> (String, i64) {
    match c.and_then(|c| c.split_once('|')) {
        Some((d, id)) => (d.to_string(), id.parse().unwrap_or(0)),
        None => (String::new(), 0),
    }
}

#[async_trait]
impl Connector for OdooJsonRpc {
    fn kind(&self) -> &'static str {
        "odoo_jsonrpc"
    }

    async fn probe(&self, target: &TargetSpec) -> Result<ProbeReport> {
        let endpoint = Endpoint::parse(&target.location)?;
        Ok(
            match self.rpc(&endpoint, "common", "version", json!([])).await {
                Ok(v) => ProbeReport {
                    ok: true,
                    detail: format!(
                        "Odoo {}",
                        v.get("server_version")
                            .and_then(Value::as_str)
                            .unwrap_or("?")
                    ),
                    size: 0,
                },
                Err(e) => ProbeReport {
                    ok: false,
                    detail: e.to_string(),
                    size: 0,
                },
            },
        )
    }

    async fn describe_schema(&self, target: &TargetSpec) -> Result<SchemaHint> {
        let fields = self
            .execute(
                target,
                "fields_get",
                json!([]),
                json!({"attributes": ["string", "type"]}),
            )
            .await?;
        let mut columns: Vec<String> = fields
            .as_object()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        columns.sort();
        let (records, _) = self.poll_batch(target, None, 5).await?;
        let rows: Vec<Vec<String>> = records
            .iter()
            .map(|e| {
                columns
                    .iter()
                    .map(|c| {
                        e.payload_json
                            .get(c)
                            .map(|v| v.to_string())
                            .unwrap_or_default()
                    })
                    .collect()
            })
            .collect();
        Ok(hint(self.kind(), columns, &rows))
    }

    async fn poll_batch(
        &self,
        target: &TargetSpec,
        cursor: Option<Cursor>,
        limit: usize,
    ) -> Result<(Vec<RawRecordEnvelope>, Option<Cursor>)> {
        let (date, id) = split_cursor(cursor.as_deref());
        let domain = if date.is_empty() {
            json!([])
        } else {
            json!([
                "|",
                ["write_date", ">", date],
                "&",
                ["write_date", "=", date],
                ["id", ">", id]
            ])
        };
        let mut kwargs = json!({"limit": limit, "order": "write_date asc, id asc"});
        if let Some(fields) = target.options.get("fields") {
            kwargs["fields"] = fields.clone();
        }
        let model = opt(target, "model")?.as_str().unwrap_or("").to_string();
        let result = self
            .execute(target, "search_read", json!([domain]), kwargs)
            .await?;
        let records = result.as_array().cloned().unwrap_or_default();
        let mut next = cursor;
        let mut out = Vec::new();
        for r in records {
            let rid = r.get("id").and_then(Value::as_i64).unwrap_or(0);
            let wd = r
                .get("write_date")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            next = Some(format!("{wd}|{rid}"));
            out.push(RawRecordEnvelope::new(
                target,
                self.kind(),
                format!("{model}:{rid}@{wd}"),
                r,
            ));
        }
        Ok((out, next))
    }

    async fn health(&self) -> HealthStatus {
        HealthStatus::Healthy
    }
}
