//! Clash-compatible External Controller (Release/App Shell Agents).
//!
//! A minimal HTTP/1.1 server that wraps any [`CoreApi`] and exposes the subset
//! of the Clash / Mihomo External Controller REST API that dashboards
//! (yacd, metacubexd) and ClashX-style clients rely on:
//!
//! * `GET  /version`
//! * `GET  /configs`                 — current mode
//! * `PATCH /configs`                — `{"mode":"rule|global|direct"}`
//! * `GET  /proxies`                 — all proxies/groups
//! * `GET  /proxies/:name`           — one proxy/group
//! * `PUT  /proxies/:name`           — `{"name":"<member>"}` select
//! * `GET  /proxies/:name/delay`     — `?url=&timeout=` latency test
//! * `GET  /rules`
//! * `GET  /connections`             — live connections + totals
//! * `DELETE /connections`           — close all
//! * `DELETE /connections/:id`       — close one
//!
//! This is the "double channel": mobile drives the core over FFI, while desktop
//! and third-party dashboards drive the *same* [`CoreApi`] over this HTTP API.
//!
//! The server is intentionally dependency-light (hand-rolled HTTP/1.1 over
//! tokio) to keep the control surface auditable. WebSocket streaming
//! (`/traffic`, `/logs`, `/connections`) is the next slice; the REST surface
//! already covers node selection, delay testing, mode switching and connection
//! management.

use std::sync::Arc;

use cc_contracts::OutboundMode;
use cc_core_api::CoreApi;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

mod http;
use http::{Request, Response};

/// A running controller. Drop / `stop` to shut it down.
pub struct Controller {
    task: tokio::task::JoinHandle<()>,
    local_addr: std::net::SocketAddr,
}

impl Controller {
    pub fn local_addr(&self) -> std::net::SocketAddr {
        self.local_addr
    }

    pub fn stop(self) {
        self.task.abort();
    }

    /// Bind `addr` (e.g. "127.0.0.1:9090") and serve the API backed by `core`.
    pub async fn serve(addr: &str, core: Arc<dyn CoreApi>) -> std::io::Result<Controller> {
        let listener = TcpListener::bind(addr).await?;
        let local_addr = listener.local_addr()?;
        let task = tokio::spawn(async move {
            loop {
                let (stream, _) = match listener.accept().await {
                    Ok(v) => v,
                    Err(_) => break,
                };
                let core = core.clone();
                tokio::spawn(async move {
                    let _ = handle(stream, core).await;
                });
            }
        });
        Ok(Controller { task, local_addr })
    }
}

async fn handle(mut stream: TcpStream, core: Arc<dyn CoreApi>) -> std::io::Result<()> {
    // Read one request (headers + optional body). Keep-alive is not required by
    // dashboards for these short calls; we close after each response.
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        if let Some(req) = Request::try_parse(&buf) {
            let resp = route(&req, &core).await;
            let bytes = resp.encode();
            stream.write_all(&bytes).await?;
            return Ok(());
        }
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.len() > 1024 * 1024 {
            let bytes = Response::text(413, "payload too large").encode();
            stream.write_all(&bytes).await?;
            return Ok(());
        }
    }
}

async fn route(req: &Request, core: &Arc<dyn CoreApi>) -> Response {
    let segs: Vec<&str> = req
        .path
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    match (req.method.as_str(), segs.as_slice()) {
        ("GET", ["version"]) => match core.version().await {
            Ok(v) => Response::json(200, &v),
            Err(e) => err_response(e),
        },
        ("GET", ["configs"]) => match core.get_mode().await {
            Ok(mode) => Response::json(200, &serde_json::json!({ "mode": mode_str(mode) })),
            Err(e) => err_response(e),
        },
        ("PATCH", ["configs"]) => {
            let mode = req.json_field("mode").and_then(|s| parse_mode(&s));
            match mode {
                Some(m) => match core.set_mode(m).await {
                    Ok(()) => Response::empty(204),
                    Err(e) => err_response(e),
                },
                None => Response::json(400, &serde_json::json!({ "message": "invalid mode" })),
            }
        }
        ("GET", ["proxies"]) => match core.proxies().await {
            // Clash returns {"proxies": {...}} — our ProxiesResponse matches.
            Ok(p) => Response::json(200, &p),
            Err(e) => err_response(e),
        },
        ("GET", ["proxies", name]) => match core.proxies().await {
            Ok(p) => match p.proxies.get(&decode(name)) {
                Some(info) => Response::json(200, info),
                None => Response::json(404, &serde_json::json!({ "message": "not found" })),
            },
            Err(e) => err_response(e),
        },
        ("PUT", ["proxies", name]) => {
            let member = req.json_field("name").unwrap_or_default();
            match core.select(&decode(name), &member).await {
                Ok(()) => Response::empty(204),
                Err(e) => err_response(e),
            }
        }
        ("GET", ["proxies", name, "delay"]) => {
            let url = req
                .query("url")
                .unwrap_or_else(|| "http://www.gstatic.com/generate_204".to_string());
            let timeout = req
                .query("timeout")
                .and_then(|t| t.parse().ok())
                .unwrap_or(5000);
            match core.test_delay(&decode(name), &url, timeout).await {
                Ok(delay) => Response::json(200, &serde_json::json!({ "delay": delay })),
                Err(e) => Response::json(
                    // Clash returns an error object dashboards treat as timeout.
                    503,
                    &serde_json::json!({ "message": e.message }),
                ),
            }
        }
        ("GET", ["rules"]) => match core.rules().await {
            Ok(rules) => Response::json(200, &serde_json::json!({ "rules": rules })),
            Err(e) => err_response(e),
        },
        ("GET", ["connections"]) => match core.connections().await {
            Ok(snap) => Response::json(200, &snap),
            Err(e) => err_response(e),
        },
        ("DELETE", ["connections"]) => match core.close_all_connections().await {
            Ok(()) => Response::empty(204),
            Err(e) => err_response(e),
        },
        ("DELETE", ["connections", id]) => match core.close_connection(&decode(id)).await {
            Ok(()) => Response::empty(204),
            Err(e) => err_response(e),
        },
        _ => Response::json(404, &serde_json::json!({ "message": "not found" })),
    }
}

fn err_response(e: cc_contracts::CcError) -> Response {
    Response::json(
        500,
        &serde_json::json!({ "message": e.message, "code": e.code }),
    )
}

fn mode_str(m: OutboundMode) -> &'static str {
    match m {
        OutboundMode::Rule => "rule",
        OutboundMode::Global => "global",
        OutboundMode::Direct => "direct",
    }
}

fn parse_mode(s: &str) -> Option<OutboundMode> {
    match s.to_ascii_lowercase().as_str() {
        "rule" => Some(OutboundMode::Rule),
        "global" => Some(OutboundMode::Global),
        "direct" => Some(OutboundMode::Direct),
        _ => None,
    }
}

/// Minimal percent-decode for path segments (dashboards encode proxy names).
fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
