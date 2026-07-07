//! URL-based delay measurement (Health & Diagnosis Agent).
//!
//! Dials a node's outbound, issues a minimal HTTP GET to the test URL (default
//! `http://www.gstatic.com/generate_204`), and measures milliseconds to the
//! first response byte. This backs `GET /proxies/:name/delay` and url-test /
//! fallback group selection.

use std::time::{Duration, Instant};

use cc_contracts::profile::Node;
use cc_contracts::{CcError, CcResult, ErrorDomain};
use cc_outbound::{DirectOutbound, Outbound, Target};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::timeout;

/// Build an outbound dialer for a node (mirrors the engine's resolver, kept
/// small here to avoid a dependency cycle).
pub fn build_outbound(node: &Node) -> CcResult<Box<dyn Outbound>> {
    match node.kind.as_str() {
        "direct" => Ok(Box::new(DirectOutbound)),
        "ss" => {
            let method = node
                .params
                .get("cipher")
                .or_else(|| node.params.get("method"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    CcError::new(5010, ErrorDomain::Outbound, "ss node missing cipher")
                })?;
            let password = node
                .params
                .get("password")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    CcError::new(5011, ErrorDomain::Outbound, "ss node missing password")
                })?;
            Ok(Box::new(
                cc_outbound::shadowsocks::ShadowsocksOutbound::new(
                    &node.server,
                    node.port,
                    method,
                    password,
                )?,
            ))
        }
        "trojan" => Ok(Box::new(crate::engine::build_trojan(node)?)),
        "vless" => Ok(Box::new(crate::engine::build_vless(node)?)),
        other => Err(CcError::new(
            5000,
            ErrorDomain::Outbound,
            format!("delay test: outbound kind '{other}' not supported"),
        )),
    }
}

/// Measure delay in ms to `test_url` through `outbound`. Returns the elapsed
/// milliseconds on an HTTP response, or an error on timeout/failure.
pub async fn measure(
    outbound: Box<dyn Outbound>,
    test_url: &str,
    timeout_ms: u32,
) -> CcResult<u32> {
    let (host, port, path) = parse_http_url(test_url)?;
    let dur = Duration::from_millis(timeout_ms as u64);
    let started = Instant::now();

    let result = timeout(dur, async {
        let mut stream = outbound.dial(&Target::new(host.clone(), port)).await?;
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: cc-clash\r\nConnection: close\r\nAccept: */*\r\n\r\n"
        );
        stream
            .write_all(req.as_bytes())
            .await
            .map_err(|e| CcError::new(5020, ErrorDomain::Outbound, format!("delay write: {e}")))?;
        let mut buf = [0u8; 64];
        let n = stream
            .read(&mut buf)
            .await
            .map_err(|e| CcError::new(5021, ErrorDomain::Outbound, format!("delay read: {e}")))?;
        if n == 0 {
            return Err(CcError::new(5022, ErrorDomain::Outbound, "delay: empty response"));
        }
        // Expect an HTTP status line.
        if !buf.starts_with(b"HTTP/") {
            return Err(CcError::new(5023, ErrorDomain::Outbound, "delay: not an http response"));
        }
        Ok::<(), CcError>(())
    })
    .await;

    match result {
        Ok(Ok(())) => Ok(started.elapsed().as_millis() as u32),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(CcError::new(5024, ErrorDomain::Outbound, "delay: timeout").retriable()),
    }
}

fn parse_http_url(url: &str) -> CcResult<(String, u16, String)> {
    let rest = url.strip_prefix("http://").ok_or_else(|| {
        CcError::new(
            5025,
            ErrorDomain::Outbound,
            "delay test url must be http://",
        )
    })?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().unwrap_or(80)),
        None => (authority.to_string(), 80),
    };
    Ok((host, port, path.to_string()))
}
