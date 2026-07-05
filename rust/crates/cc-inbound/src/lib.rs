//! Inbound listeners and TUN stack entry (ARCHITECTURE.md §9, Inbound Agent).
//!
//! Frozen surface: an [`Inbound`] produces [`Session`]s that the router
//! resolves. Both a mixed HTTP/SOCKS listener and the TUN stack (fed a
//! platform-provided fd) implement this same trait — one data-path contract.

use async_trait::async_trait;
use cc_contracts::CcResult;

/// A connection request entering the core, awaiting a routing decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub conn_id: u64,
    pub dst_host: String,
    pub dst_port: u16,
    /// Source of the session: "mixed", "tun", "socks", "http".
    pub inbound: String,
}

/// The frozen inbound surface.
#[async_trait]
pub trait Inbound: Send + Sync {
    /// Identifier of this inbound instance.
    fn name(&self) -> &str;

    /// Accept the next session, or `None` once the inbound is closed.
    async fn accept(&mut self) -> CcResult<Option<Session>>;
}

/// How a TUN inbound receives its OS device (opaque handle from platform host).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TunEntry {
    pub raw: i64,
    pub mtu: u32,
}
