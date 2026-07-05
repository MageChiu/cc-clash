//! iOS Platform Adapter — **TUN-only** host backed by a Network Extension
//! [`NEPacketTunnelProvider`] (Packet Tunnel).
//!
//! iOS has no user-facing system-proxy API and no socket-`protect` primitive,
//! so this adapter advertises `{ system_proxy: false, tun: true,
//! socket_protect: false }`. The single legal data path is the packet tunnel:
//! the Packet Tunnel extension owns a `utun` file descriptor exposed through
//! `NEPacketTunnelFlow` (`self.packetFlow`), and that fd is handed to the Rust
//! core as [`TunHandle::raw`].
//!
//! This is a **Phase-1 structural stub**: no real tunnel is opened here. The
//! Swift extension (`platform/ios/PacketTunnel/PacketTunnelProvider.swift`)
//! captures the fd and passes it across the flutter_rust_bridge boundary; wiring
//! that value into [`open_tun`] is future work (see the `TODO`s below).
//!
//! Platform errors live in the frozen `8000..=8999` (`ErrorDomain::Platform`)
//! range (ARCHITECTURE.md §7).

use async_trait::async_trait;
use cc_contracts::{CcError, CcResult, ErrorDomain};
use cc_platform_api::{
    NetworkState, PlatformAdapter, PlatformCapabilities, ProxyEndpoint, TunHandle,
};

/// System proxy is not available on iOS (no public API).
const ERR_SYSTEM_PROXY_UNSUPPORTED: u32 = 8001;
/// Socket protection is not available on iOS (no `protect()` equivalent).
const ERR_SOCKET_PROTECT_UNSUPPORTED: u32 = 8002;

/// Placeholder fd used until the Packet Tunnel extension supplies the real
/// `utun` descriptor via `NEPacketTunnelFlow`. `-1` is never a valid fd.
const PLACEHOLDER_TUN_FD: i64 = -1;

/// iOS platform host. TUN-only; system proxy and socket protection are
/// structurally unsupported and always error.
///
/// In a real build this is constructed by the Packet Tunnel extension and holds
/// a reference to the live `utun` fd handed over by `NEPacketTunnelProvider`.
#[derive(Debug, Default, Clone)]
pub struct IosPlatform {
    _private: (),
}

impl IosPlatform {
    /// Construct the iOS platform host.
    #[must_use]
    pub fn new() -> Self {
        Self { _private: () }
    }
}

#[async_trait]
impl PlatformAdapter for IosPlatform {
    fn capabilities(&self) -> PlatformCapabilities {
        // Frozen iOS data-path shape: TUN-only via NEPacketTunnelProvider.
        PlatformCapabilities {
            system_proxy: false,
            tun: true,
            socket_protect: false,
        }
    }

    async fn set_system_proxy(&self, _endpoint: &ProxyEndpoint) -> CcResult<()> {
        Err(CcError::new(
            ERR_SYSTEM_PROXY_UNSUPPORTED,
            ErrorDomain::Platform,
            "system proxy is unsupported on ios (no public API); use the packet tunnel",
        ))
    }

    async fn clear_system_proxy(&self) -> CcResult<()> {
        // Nothing was ever set (see `set_system_proxy`), so clearing is a no-op.
        Ok(())
    }

    async fn open_tun(&self, mtu: u32) -> CcResult<TunHandle> {
        // TODO(ios): the real `utun` fd is owned by the Packet Tunnel extension.
        // `NEPacketTunnelProvider.startTunnel` sets up an `NEPacketTunnelNetworkSettings`
        // and exposes packets via `self.packetFlow` (an `NEPacketTunnelFlow`). The
        // underlying descriptor is captured in Swift and passed across the
        // flutter_rust_bridge boundary into this call, then returned as
        // `TunHandle.raw`. Until that plumbing exists we return a placeholder.
        Ok(TunHandle {
            raw: PLACEHOLDER_TUN_FD,
            mtu,
            name: "utun-ios".to_string(),
        })
    }

    async fn close_tun(&self, _handle: &TunHandle) -> CcResult<()> {
        // TODO(ios): real teardown is driven by `NEPacketTunnelProvider.stopTunnel`;
        // the extension owns the fd lifetime, so the core only relinquishes its
        // borrow here.
        Ok(())
    }

    async fn protect_socket(&self, _fd: i64) -> CcResult<()> {
        Err(CcError::new(
            ERR_SOCKET_PROTECT_UNSUPPORTED,
            ErrorDomain::Platform,
            "socket protect is unsupported on ios (no protect() primitive)",
        ))
    }

    async fn network_state(&self) -> CcResult<NetworkState> {
        // TODO(ios): back this with `NWPathMonitor` / the extension's
        // `NEPacketTunnelProvider` reachability. Placeholder assumes an
        // available, non-metered link.
        Ok(NetworkState {
            available: true,
            interface: Some("utun-ios".to_string()),
            metered: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint() -> ProxyEndpoint {
        ProxyEndpoint {
            host: "127.0.0.1".to_string(),
            port: 7890,
            cover_https: true,
        }
    }

    #[test]
    fn capabilities_are_tun_only() {
        let caps = IosPlatform::new().capabilities();
        assert!(!caps.system_proxy);
        assert!(caps.tun);
        assert!(!caps.socket_protect);
    }

    #[tokio::test]
    async fn set_system_proxy_is_unsupported() {
        let err = IosPlatform::new()
            .set_system_proxy(&endpoint())
            .await
            .unwrap_err();
        assert_eq!(err.domain, ErrorDomain::Platform);
        assert_eq!(err.code, ERR_SYSTEM_PROXY_UNSUPPORTED);
        assert!(err.is_consistent());
    }

    #[tokio::test]
    async fn clear_system_proxy_is_noop() {
        assert!(IosPlatform::new().clear_system_proxy().await.is_ok());
    }

    #[tokio::test]
    async fn protect_socket_is_unsupported() {
        let err = IosPlatform::new().protect_socket(3).await.unwrap_err();
        assert_eq!(err.domain, ErrorDomain::Platform);
        assert_eq!(err.code, ERR_SOCKET_PROTECT_UNSUPPORTED);
        assert!(err.is_consistent());
    }

    #[tokio::test]
    async fn open_tun_returns_placeholder_handle() {
        let handle = IosPlatform::new().open_tun(1500).await.unwrap();
        assert_eq!(handle.raw, PLACEHOLDER_TUN_FD);
        assert_eq!(handle.mtu, 1500);
        assert!(IosPlatform::new().close_tun(&handle).await.is_ok());
    }

    #[tokio::test]
    async fn network_state_is_available() {
        let state = IosPlatform::new().network_state().await.unwrap();
        assert!(state.available);
    }
}
