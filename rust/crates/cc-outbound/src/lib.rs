//! Outbound protocol adapters (ARCHITECTURE.md §3, Outbound Agent).
//!
//! Frozen surface: the [`Outbound`] trait and the [`OutboundKind`] registry.
//! Phase 1 ships real `direct`/`reject`; other protocols are registered stubs
//! with the final trait shape.

use async_trait::async_trait;
use cc_contracts::{CcError, CcResult, ErrorDomain};

/// Where an outbound should connect on behalf of a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: u16,
}

/// A duplex byte stream to the target. Kept opaque in Phase 1.
pub trait DuplexStream: Send {}

/// The frozen outbound dialer surface.
#[async_trait]
pub trait Outbound: Send + Sync {
    /// Registry key, e.g. "direct", "reject", "ss".
    fn kind(&self) -> &str;

    /// Dial `target`, returning a duplex stream or a `5xxx` error.
    async fn dial(&self, target: &Target) -> CcResult<Box<dyn DuplexStream>>;
}

/// Built-in outbound kinds recognized by the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutboundKind {
    Direct,
    Reject,
    Shadowsocks,
    Vmess,
    Trojan,
}

impl OutboundKind {
    pub const fn key(self) -> &'static str {
        match self {
            OutboundKind::Direct => "direct",
            OutboundKind::Reject => "reject",
            OutboundKind::Shadowsocks => "ss",
            OutboundKind::Vmess => "vmess",
            OutboundKind::Trojan => "trojan",
        }
    }

    /// All kinds known to the registry (real or stubbed).
    pub const ALL: [OutboundKind; 5] = [
        OutboundKind::Direct,
        OutboundKind::Reject,
        OutboundKind::Shadowsocks,
        OutboundKind::Vmess,
        OutboundKind::Trojan,
    ];
}

/// `reject` outbound: always refuses. Real, final behavior.
pub struct RejectOutbound;

#[async_trait]
impl Outbound for RejectOutbound {
    fn kind(&self) -> &str {
        "reject"
    }
    async fn dial(&self, _t: &Target) -> CcResult<Box<dyn DuplexStream>> {
        Err(CcError::new(
            5001,
            ErrorDomain::Outbound,
            "connection rejected by policy",
        ))
    }
}
