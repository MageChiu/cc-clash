//! Frozen **Platform Adapter API** — what the core asks the OS host to do.
//!
//! Implemented per OS in `platform/{windows,macos,android,ios}` and by
//! `cc-mock-platform`. Expresses BOTH data-path modes on every platform (D5):
//! system proxy and TUN/VPN. This surface must not change when a platform is
//! added (ARCHITECTURE.md §2, §4, §12).

use async_trait::async_trait;
use cc_contracts::CcResult;

/// Endpoint the OS system-proxy setting should point at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyEndpoint {
    pub host: String,
    pub port: u16,
    /// If true, also route HTTPS/SOCKS through the same endpoint.
    pub cover_https: bool,
}

/// A TUN device handle owned by the platform host and lent to the core.
///
/// On Unix this wraps a raw fd; on Windows a wintun session handle. The core
/// treats it opaquely and returns ownership on stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunHandle {
    /// Opaque OS handle: fd on Unix, HANDLE value on Windows.
    pub raw: i64,
    pub mtu: u32,
    pub name: String,
}

/// Current network reachability, surfaced to the core for health/failover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkState {
    pub available: bool,
    pub interface: Option<String>,
    /// True on metered/cellular links.
    pub metered: bool,
}

/// Capabilities a platform host may or may not support. Lets the core pick a
/// legal data path without per-platform branches in the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformCapabilities {
    pub system_proxy: bool,
    pub tun: bool,
    /// Sockets can be protected from the VPN loop (Android `protect`).
    pub socket_protect: bool,
}

/// The frozen platform adapter surface.
#[async_trait]
pub trait PlatformAdapter: Send + Sync {
    /// Static capabilities of this host.
    fn capabilities(&self) -> PlatformCapabilities;

    /// Point the OS system proxy at `endpoint`.
    async fn set_system_proxy(&self, endpoint: &ProxyEndpoint) -> CcResult<()>;

    /// Clear any system proxy previously set by us.
    async fn clear_system_proxy(&self) -> CcResult<()>;

    /// Acquire a TUN device (opens VpnService / PacketTunnel as needed).
    async fn open_tun(&self, mtu: u32) -> CcResult<TunHandle>;

    /// Release a TUN device.
    async fn close_tun(&self, handle: &TunHandle) -> CcResult<()>;

    /// Protect a socket fd from the VPN routing loop (no-op where unsupported).
    async fn protect_socket(&self, fd: i64) -> CcResult<()>;

    /// Current network state.
    async fn network_state(&self) -> CcResult<NetworkState>;
}
