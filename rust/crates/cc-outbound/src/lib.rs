//! Outbound protocol adapters (ARCHITECTURE.md §3, Outbound Agent).
//!
//! Surface: the [`Outbound`] trait and the [`OutboundKind`] registry. `dial`
//! returns a real duplex byte stream ([`ProxyStream`]) so the engine can splice
//! client traffic through it. Ships real `direct` and `reject`; `ss`/`vmess`/
//! `trojan` are registered and land protocol-by-protocol behind this surface.

use async_trait::async_trait;
use cc_contracts::{CcError, CcResult, ErrorDomain};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;

pub mod shadowsocks;
pub mod tls;
pub mod trojan;
pub mod vless;

/// Where an outbound should connect on behalf of a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: u16,
}

impl Target {
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
        }
    }
}

/// A real duplex byte stream to the target. Any `AsyncRead + AsyncWrite` type
/// (a raw `TcpStream`, or an encrypted Shadowsocks stream, etc.) qualifies.
pub trait ProxyStream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> ProxyStream for T {}

/// A boxed outbound stream returned by [`Outbound::dial`].
pub type BoxedStream = Box<dyn ProxyStream>;

/// The outbound dialer surface.
#[async_trait]
pub trait Outbound: Send + Sync {
    /// Registry key, e.g. "direct", "reject", "ss".
    fn kind(&self) -> &str;

    /// Dial `target`, returning a connected duplex stream or a `5xxx` error.
    async fn dial(&self, target: &Target) -> CcResult<BoxedStream>;
}

/// Built-in outbound kinds recognized by the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutboundKind {
    Direct,
    Reject,
    Shadowsocks,
    Vmess,
    Vless,
    Trojan,
}

impl OutboundKind {
    pub const fn key(self) -> &'static str {
        match self {
            OutboundKind::Direct => "direct",
            OutboundKind::Reject => "reject",
            OutboundKind::Shadowsocks => "ss",
            OutboundKind::Vmess => "vmess",
            OutboundKind::Vless => "vless",
            OutboundKind::Trojan => "trojan",
        }
    }

    /// All kinds known to the registry (real or pending).
    pub const ALL: [OutboundKind; 6] = [
        OutboundKind::Direct,
        OutboundKind::Reject,
        OutboundKind::Shadowsocks,
        OutboundKind::Vmess,
        OutboundKind::Vless,
        OutboundKind::Trojan,
    ];
}

/// `direct` outbound: opens a real TCP connection to the target. Final behavior.
pub struct DirectOutbound;

#[async_trait]
impl Outbound for DirectOutbound {
    fn kind(&self) -> &str {
        "direct"
    }

    async fn dial(&self, target: &Target) -> CcResult<BoxedStream> {
        let addr = format!("{}:{}", target.host, target.port);
        let stream = TcpStream::connect(&addr).await.map_err(|e| {
            CcError::new(
                5002,
                ErrorDomain::Outbound,
                format!("direct connect to {addr} failed: {e}"),
            )
            .retriable()
        })?;
        let _ = stream.set_nodelay(true);
        Ok(Box::new(stream))
    }
}

/// `reject` outbound: always refuses. Final behavior.
pub struct RejectOutbound;

#[async_trait]
impl Outbound for RejectOutbound {
    fn kind(&self) -> &str {
        "reject"
    }

    async fn dial(&self, _t: &Target) -> CcResult<BoxedStream> {
        Err(CcError::new(
            5001,
            ErrorDomain::Outbound,
            "connection rejected by policy",
        ))
    }
}
