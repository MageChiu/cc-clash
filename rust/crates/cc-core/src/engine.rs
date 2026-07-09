//! The real data-path engine (Core Runtime Agent).
//!
//! On start it binds the mixed inbound listener and runs an accept loop. For
//! each client connection it performs the inbound handshake, decides the target
//! (honoring the outbound mode: Rule / Global / Direct), resolves it to a
//! concrete outbound, dials it, registers a live connection, and splices bytes
//! bidirectionally with live byte counting. Connections can be listed and
//! killed via the shared [`ConnTracker`]. `stop` aborts everything.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};

use cc_contracts::event::{EventKind, TrafficStat};
use cc_contracts::profile::{InboundConfig, Node, Profile, ProxyGroup};
use cc_contracts::{CcError, CcResult, ConnectionMetadata, ErrorDomain, OutboundMode};
use cc_inbound::{handshake, MixedListener};
use cc_outbound::{DirectOutbound, Outbound, RejectOutbound, Target};
use cc_router::{RouteQuery, Router, RuleRouter};
use cc_runtime::{now_ms, EventBus};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::task::JoinHandle;

use crate::state::{ConnEntry, ConnTracker, ModeCell};

/// A running data-path engine. Dropping / aborting stops all traffic.
pub struct Engine {
    accept_task: JoinHandle<()>,
    local_addr: SocketAddr,
    tracker: Arc<ConnTracker>,
}

impl Engine {
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn tracker(&self) -> Arc<ConnTracker> {
        self.tracker.clone()
    }

    pub fn stop(self) {
        self.tracker.close_all();
        self.accept_task.abort();
    }

    /// Bind the inbound and start serving traffic for `profile`.
    pub async fn start(
        profile: &Profile,
        selections: &[(String, String)],
        mode: Arc<ModeCell>,
        bus: EventBus,
    ) -> CcResult<Engine> {
        let listen = pick_listen_addr(profile)?;
        let listener = MixedListener::bind(&listen).await?;
        let local_addr = listener.local_addr();

        let router: Arc<dyn Router> = Arc::new(RuleRouter::new(profile.rules.clone()));
        let resolver = Arc::new(OutboundResolver::from_profile(profile, selections));
        let tracker = Arc::new(ConnTracker::default());
        let conn_seq = Arc::new(AtomicU64::new(0));
        // Global-mode target: the first group if any, else DIRECT.
        let global_target = profile
            .groups
            .first()
            .map(|g| g.id.clone())
            .unwrap_or_else(|| "DIRECT".into());

        let accept_ctx = AcceptCtx {
            router,
            resolver,
            tracker: tracker.clone(),
            mode,
            global_target,
            bus: bus.clone(),
            conn_seq,
        };

        let accept_task = tokio::spawn(async move {
            loop {
                let (stream, peer) = match listener.accept().await {
                    Ok(v) => v,
                    Err(_) => break,
                };
                let ctx = accept_ctx.clone();
                let conn_id = ctx.conn_seq.fetch_add(1, Ordering::SeqCst) + 1;
                tokio::spawn(async move {
                    if let Err(e) = handle_conn(stream, peer, conn_id, &ctx).await {
                        ctx.bus.emit(EventKind::Error(e), now_ms());
                    }
                });
            }
        });

        Ok(Engine {
            accept_task,
            local_addr,
            tracker,
        })
    }
}

#[derive(Clone)]
struct AcceptCtx {
    router: Arc<dyn Router>,
    resolver: Arc<OutboundResolver>,
    tracker: Arc<ConnTracker>,
    mode: Arc<ModeCell>,
    global_target: String,
    bus: EventBus,
    conn_seq: Arc<AtomicU64>,
}

async fn handle_conn(
    client: tokio::net::TcpStream,
    peer: SocketAddr,
    conn_id: u64,
    ctx: &AcceptCtx,
) -> CcResult<()> {
    let accepted = handshake(client).await?;
    let session = accepted.session;

    // Mode decides the target before rule matching (Clash Rule/Global/Direct).
    let (target, rule_kind, rule_payload) = match ctx.mode.get() {
        OutboundMode::Direct => ("DIRECT".to_string(), "Match".to_string(), String::new()),
        OutboundMode::Global => (
            ctx.global_target.clone(),
            "Global".to_string(),
            String::new(),
        ),
        OutboundMode::Rule => {
            let t = ctx.router.resolve(&RouteQuery {
                host: &session.dst_host,
                port: session.dst_port,
            });
            (t, "Match".to_string(), String::new())
        }
    };

    let (outbound, chains) = ctx.resolver.resolve_with_chain(&target, 0)?;
    let mut upstream = outbound
        .dial(&Target::new(session.dst_host.clone(), session.dst_port))
        .await?;

    // Register the live connection with shared byte counters.
    let up_ctr = Arc::new(AtomicU64::new(0));
    let down_ctr = Arc::new(AtomicU64::new(0));
    let metadata = ConnectionMetadata {
        network: "tcp".into(),
        inbound_type: session.inbound.clone(),
        source_ip: peer.ip().to_string(),
        destination_ip: String::new(),
        source_port: peer.port().to_string(),
        destination_port: session.dst_port.to_string(),
        host: session.dst_host.clone(),
    };

    ctx.bus.emit(
        EventKind::ConnectionOpened {
            conn_id,
            host: format!("{}:{}", session.dst_host, session.dst_port),
            outbound: chains.last().cloned().unwrap_or_default(),
            rule: target.clone(),
        },
        now_ms(),
    );

    // Wrap the client stream so reads/writes update the live counters. In a
    // relay, client->upstream is "upload", upstream->client is "download".
    let mut counting_client =
        CountingStream::new(accepted.stream, up_ctr.clone(), down_ctr.clone());

    if !accepted.prefix.is_empty() {
        upstream.write_all(&accepted.prefix).await.map_err(|e| {
            CcError::new(
                5003,
                ErrorDomain::Outbound,
                format!("write prefix failed: {e}"),
            )
        })?;
        up_ctr.fetch_add(accepted.prefix.len() as u64, Ordering::SeqCst);
    }

    // Spawn the relay in a task so we hold an AbortHandle for kill.
    let relay = tokio::spawn(async move {
        let _ = tokio::io::copy_bidirectional(&mut counting_client, &mut upstream).await;
    });

    ctx.tracker.register(
        conn_id,
        ConnEntry {
            metadata,
            chains,
            rule: rule_kind,
            rule_payload,
            start: rfc3339_now(),
            upload: up_ctr.clone(),
            download: down_ctr.clone(),
            abort: relay.abort_handle(),
        },
    );

    // Await relay completion (or kill).
    let _ = relay.await;

    let up = up_ctr.load(Ordering::SeqCst);
    let down = down_ctr.load(Ordering::SeqCst);
    ctx.tracker.finish(conn_id);

    let snap = ctx.tracker.snapshot();
    ctx.bus.emit(
        EventKind::ConnectionClosed {
            conn_id,
            up_bytes: up,
            down_bytes: down,
        },
        now_ms(),
    );
    ctx.bus.emit(
        EventKind::TrafficStat(TrafficStat {
            up_bytes: snap.upload_total,
            down_bytes: snap.download_total,
            up_bps: 0,
            down_bps: 0,
            active_connections: snap.connections.len() as u32,
        }),
        now_ms(),
    );
    Ok(())
}

/// RFC3339-ish timestamp (UTC, second precision) without pulling in chrono.
fn rfc3339_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Minimal formatting: epoch seconds is acceptable to dashboards that parse
    // Date(); we emit a real RFC3339 via a tiny conversion.
    format_epoch_rfc3339(secs)
}

fn format_epoch_rfc3339(secs: u64) -> String {
    // Days since epoch -> Y/M/D (proleptic Gregorian). Compact civil-from-days.
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// A stream wrapper that counts bytes read (download) and written (upload).
struct CountingStream<S> {
    inner: S,
    upload: Arc<AtomicU64>,
    download: Arc<AtomicU64>,
}

impl<S> CountingStream<S> {
    fn new(inner: S, upload: Arc<AtomicU64>, download: Arc<AtomicU64>) -> Self {
        Self {
            inner,
            upload,
            download,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for CountingStream<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let r = Pin::new(&mut self.inner).poll_read(cx, buf);
        if let Poll::Ready(Ok(())) = &r {
            let n = buf.filled().len() - before;
            // Bytes read from the client = upload toward the remote.
            self.upload.fetch_add(n as u64, Ordering::SeqCst);
        }
        r
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for CountingStream<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        let r = Pin::new(&mut self.inner).poll_write(cx, buf);
        if let Poll::Ready(Ok(n)) = &r {
            // Bytes written to the client = download from the remote.
            self.download.fetch_add(*n as u64, Ordering::SeqCst);
        }
        r
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// Choose the TCP address the mixed inbound binds to, from the profile.
fn pick_listen_addr(profile: &Profile) -> CcResult<String> {
    for ib in &profile.inbounds {
        match ib {
            InboundConfig::Mixed { listen, port }
            | InboundConfig::Http { listen, port }
            | InboundConfig::Socks { listen, port } => {
                return Ok(format!("{listen}:{port}"));
            }
            InboundConfig::Tun { .. } => continue,
        }
    }
    Err(CcError::new(
        4000,
        ErrorDomain::Inbound,
        "no mixed/http/socks inbound in profile",
    ))
}

/// Resolves a router target (built-in / node id / group id) to a concrete
/// outbound dialer, honoring current group selections. Returns the resolution
/// chain (outermost group first, concrete node last) for connection metadata.
pub(crate) struct OutboundResolver {
    nodes: HashMap<String, Node>,
    groups: HashMap<String, ProxyGroup>,
    selections: HashMap<String, String>,
}

impl OutboundResolver {
    fn from_profile(profile: &Profile, selections: &[(String, String)]) -> Self {
        Self {
            nodes: profile
                .nodes
                .iter()
                .map(|n| (n.id.clone(), n.clone()))
                .collect(),
            groups: profile
                .groups
                .iter()
                .map(|g| (g.id.clone(), g.clone()))
                .collect(),
            selections: selections.iter().cloned().collect(),
        }
    }

    fn resolve_with_chain(
        &self,
        target: &str,
        depth: u8,
    ) -> CcResult<(Box<dyn Outbound>, Vec<String>)> {
        let mut chain = Vec::new();
        let ob = self.resolve_inner(target, depth, &mut chain)?;
        Ok((ob, chain))
    }

    fn resolve_inner(
        &self,
        target: &str,
        depth: u8,
        chain: &mut Vec<String>,
    ) -> CcResult<Box<dyn Outbound>> {
        if depth > 16 {
            return Err(CcError::new(
                6003,
                ErrorDomain::Router,
                "outbound resolution cycle",
            ));
        }
        match target {
            "DIRECT" | "direct" => {
                chain.push("DIRECT".into());
                Ok(Box::new(DirectOutbound))
            }
            "REJECT" | "reject" => {
                chain.push("REJECT".into());
                Ok(Box::new(RejectOutbound))
            }
            other => {
                if let Some(node) = self.nodes.get(other) {
                    chain.push(node.name.clone());
                    self.build_node(node)
                } else if let Some(group) = self.groups.get(other) {
                    chain.push(group.name.clone());
                    let sel = self
                        .selections
                        .get(other)
                        .cloned()
                        .or_else(|| group.members.first().cloned())
                        .ok_or_else(|| {
                            CcError::new(
                                6004,
                                ErrorDomain::Router,
                                format!("group {other} has no members"),
                            )
                        })?;
                    self.resolve_inner(&sel, depth + 1, chain)
                } else {
                    Err(CcError::new(
                        6005,
                        ErrorDomain::Router,
                        format!("unknown route target: {other}"),
                    ))
                }
            }
        }
    }

    fn build_node(&self, node: &Node) -> CcResult<Box<dyn Outbound>> {
        match node.kind.as_str() {
            "direct" => Ok(Box::new(DirectOutbound)),
            "reject" => Ok(Box::new(RejectOutbound)),
            "ss" => {
                let method = node
                    .params
                    .get("cipher")
                    .or_else(|| node.params.get("method"))
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        CcError::new(
                            5010,
                            ErrorDomain::Outbound,
                            format!("ss node {} missing cipher", node.id),
                        )
                    })?;
                let password = node
                    .params
                    .get("password")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        CcError::new(
                            5011,
                            ErrorDomain::Outbound,
                            format!("ss node {} missing password", node.id),
                        )
                    })?;
                let ss = cc_outbound::shadowsocks::ShadowsocksOutbound::new(
                    &node.server,
                    node.port,
                    method,
                    password,
                )?;
                Ok(Box::new(ss))
            }
            "trojan" => Ok(Box::new(build_trojan(node)?)),
            "vless" => Ok(Box::new(build_vless(node)?)),
            other => Err(CcError::new(
                5000,
                ErrorDomain::Outbound,
                format!(
                    "outbound kind '{other}' not yet implemented for node {}",
                    node.id
                ),
            )),
        }
    }
}

/// Build a Trojan outbound from a node's params (`password`, optional `sni`,
/// `skip-cert-verify`). Shared by the engine resolver and the delay tester.
pub(crate) fn build_trojan(node: &Node) -> CcResult<cc_outbound::trojan::TrojanOutbound> {
    let password = node
        .params
        .get("password")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            CcError::new(
                5031,
                ErrorDomain::Outbound,
                format!("trojan node {} missing password", node.id),
            )
        })?;
    let sni = node
        .params
        .get("sni")
        .or_else(|| node.params.get("servername"))
        .and_then(|v| v.as_str());
    let skip_verify = node
        .params
        .get("skip-cert-verify")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    Ok(cc_outbound::trojan::TrojanOutbound::new(
        &node.server,
        node.port,
        password,
        sni,
        skip_verify,
    ))
}

/// Build a VLESS outbound from a node's params (`uuid`, `tls`, optional `sni`,
/// `skip-cert-verify`). Shared by the engine resolver and the delay tester.
pub(crate) fn build_vless(node: &Node) -> CcResult<cc_outbound::vless::VlessOutbound> {
    let uuid = node
        .params
        .get("uuid")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            CcError::new(
                5052,
                ErrorDomain::Outbound,
                format!("vless node {} missing uuid", node.id),
            )
        })?;
    // TLS is on when `security: tls`/`reality`, `tls: true`, or a servername is
    // present. Airports usually set `tls: true` in Clash configs.
    let tls_enabled = node
        .params
        .get("tls")
        .and_then(|v| v.as_bool())
        .unwrap_or_else(|| {
            node.params
                .get("security")
                .and_then(|v| v.as_str())
                .map(|s| s == "tls" || s == "reality")
                .unwrap_or(false)
        });
    let sni = node
        .params
        .get("sni")
        .or_else(|| node.params.get("servername"))
        .and_then(|v| v.as_str());
    let skip_verify = node
        .params
        .get("skip-cert-verify")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    cc_outbound::vless::VlessOutbound::new(
        &node.server,
        node.port,
        uuid,
        tls_enabled,
        sni,
        skip_verify,
    )
}
