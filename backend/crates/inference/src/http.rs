//! Minimal HTTP/1.1 JSON client for the private LAN (no TLS, no proxy, `Connection: close`).
//!
//! The inference servers are local vLLM/SGLang/System 1 containers, so a dependency-free client
//! keeps the pinned rustc 1.75 toolchain. Responses may use `Content-Length` or chunked encoding.

use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::error::{InferenceError, Result};

/// Largest response body accepted (reasoning traces can be long, but not unbounded).
const MAX_RESPONSE: usize = 16 * 1024 * 1024;

/// A parsed `http://host:port[/base]` endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// Host name or IP.
    pub host: String,
    /// TCP port (default 80).
    pub port: u16,
    /// Path prefix without a trailing slash.
    pub base: String,
}

impl Endpoint {
    /// Parse a plain-HTTP URL. `https://` is refused: terminate TLS at a LAN proxy instead.
    pub fn parse(url: &str) -> Result<Self> {
        let rest = url
            .strip_prefix("http://")
            .ok_or_else(|| InferenceError::BadUrl(url.to_string()))?;
        let (authority, base) = match rest.find('/') {
            Some(i) => (&rest[..i], rest[i..].trim_end_matches('/')),
            None => (rest, ""),
        };
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) => (
                h,
                p.parse::<u16>()
                    .map_err(|_| InferenceError::BadUrl(url.to_string()))?,
            ),
            None => (authority, 80),
        };
        if host.is_empty() {
            return Err(InferenceError::BadUrl(url.to_string()));
        }
        Ok(Self {
            host: host.to_string(),
            port,
            base: base.to_string(),
        })
    }
}

/// POST `body` as JSON to `endpoint.base + path` and parse the JSON answer.
pub async fn post_json(
    endpoint: &Endpoint,
    path: &str,
    body: &Value,
    timeout: Duration,
) -> Result<Value> {
    let payload = serde_json::to_vec(body)?;
    let ms = timeout.as_millis() as u64;
    let raw = tokio::time::timeout(timeout, exchange(endpoint, path, &payload))
        .await
        .map_err(|_| InferenceError::Timeout(ms))??;
    let (status, body) = parse_response(&raw)?;
    if !(200..300).contains(&status) {
        let snippet: String = String::from_utf8_lossy(&body).chars().take(300).collect();
        return Err(InferenceError::Status {
            status,
            body: snippet,
        });
    }
    if body.is_empty() {
        return Ok(Value::Null);
    }
    Ok(serde_json::from_slice(&body)?)
}

async fn exchange(endpoint: &Endpoint, path: &str, payload: &[u8]) -> Result<Vec<u8>> {
    let mut stream = TcpStream::connect((endpoint.host.as_str(), endpoint.port)).await?;
    let head = format!(
        "POST {}{} HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        endpoint.base,
        path,
        endpoint.host,
        endpoint.port,
        payload.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(payload).await?;
    stream.flush().await?;
    let mut raw = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = stream.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        if raw.len() > MAX_RESPONSE {
            return Err(InferenceError::Http("response too large".into()));
        }
    }
    Ok(raw)
}

/// Split a complete HTTP/1.1 response into status and decoded body.
pub fn parse_response(raw: &[u8]) -> Result<(u16, Vec<u8>)> {
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut response = httparse::Response::new(&mut headers);
    let header_len = match response.parse(raw) {
        Ok(httparse::Status::Complete(n)) => n,
        Ok(httparse::Status::Partial) => return Err(InferenceError::Http("truncated head".into())),
        Err(e) => return Err(InferenceError::Http(e.to_string())),
    };
    let status = response
        .code
        .ok_or_else(|| InferenceError::Http("no status".into()))?;
    let mut chunked = false;
    let mut length: Option<usize> = None;
    for h in response.headers.iter() {
        let value = String::from_utf8_lossy(h.value).to_ascii_lowercase();
        if h.name.eq_ignore_ascii_case("transfer-encoding") && value.contains("chunked") {
            chunked = true;
        } else if h.name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().ok();
        }
    }
    let rest = &raw[header_len..];
    let body = if chunked {
        dechunk(rest)?
    } else if let Some(n) = length {
        rest.get(..n)
            .ok_or_else(|| InferenceError::Http("body shorter than Content-Length".into()))?
            .to_vec()
    } else {
        rest.to_vec()
    };
    Ok((status, body))
}

fn dechunk(mut data: &[u8]) -> Result<Vec<u8>> {
    let bad = || InferenceError::Http("bad chunked encoding".into());
    let mut out = Vec::new();
    loop {
        let line_end = data.windows(2).position(|w| w == b"\r\n").ok_or_else(bad)?;
        let size_text = std::str::from_utf8(&data[..line_end]).map_err(|_| bad())?;
        let size_text = size_text.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16).map_err(|_| bad())?;
        data = &data[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        out.extend_from_slice(data.get(..size).ok_or_else(bad)?);
        data = data.get(size + 2..).ok_or_else(bad)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_endpoints() {
        let e = Endpoint::parse("http://10.0.0.5:8001/proxy/").unwrap();
        assert_eq!(
            (e.host.as_str(), e.port, e.base.as_str()),
            ("10.0.0.5", 8001, "/proxy")
        );
        assert_eq!(Endpoint::parse("http://gpu-box").unwrap().port, 80);
        assert!(Endpoint::parse("https://cloud.example").is_err());
        assert!(Endpoint::parse("http://:80").is_err());
    }

    #[test]
    fn decodes_content_length_and_chunked() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}extra";
        assert_eq!(parse_response(plain).unwrap(), (200, b"{}".to_vec()));
        let chunked = b"HTTP/1.1 201 Created\r\nTransfer-Encoding: chunked\r\n\r\n4\r\n{\"a\"\r\n3;x=y\r\n:1}\r\n0\r\n\r\n";
        assert_eq!(
            parse_response(chunked).unwrap(),
            (201, b"{\"a\":1}".to_vec())
        );
        assert!(
            parse_response(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n").is_err()
        );
    }
}
