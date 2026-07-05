//! macOS Platform Adapter — the OS host binding for cc-clash on macOS.
//!
//! Implements the frozen [`PlatformAdapter`] surface
//! (`rust/crates/cc-platform-api`). macOS advertises BOTH data paths (D5):
//!
//! 1. **System proxy** — set/clear the OS HTTP/HTTPS/SOCKS proxy via
//!    SystemConfiguration (`SCDynamicStore`) or, as a fallback, the
//!    `networksetup(8)` CLI. See [`MacosPlatform::set_system_proxy`].
//! 2. **TUN / VPN** — a Network Extension `NEPacketTunnelProvider` creates a
//!    `utun` device and hands its file descriptor to this crate; the core then
//!    drives packets over that fd. See [`MacosPlatform::open_tun`].
//!
//! # Phase 1 status
//! Every method below is a **structural stub** returning `Ok`/placeholder values
//! so the core can be linked and exercised on macOS without the Xcode/Swift
//! toolchain present. Real syscalls are gated behind `#[cfg(target_os = "macos")]`
//! blocks marked with `TODO`, but the portable stub body always runs so the crate
//! builds and lints on any host. No process is spawned, no fd is opened, and no
//! system setting is mutated yet.
//!
//! Platform error codes live in the `8000..=8999` range
//! (`ErrorDomain::Platform`, ARCHITECTURE.md §7).

use async_trait::async_trait;
use cc_contracts::{CcError, CcResult, ErrorDomain};
use cc_platform_api::{
    NetworkState, PlatformAdapter, PlatformCapabilities, ProxyEndpoint, TunHandle,
};

/// Platform error codes owned by this crate (subset of `8000..=8999`).
///
/// Kept as named constants so log/telemetry consumers get stable identifiers
/// even while the bodies are stubs.
pub mod codes {
    /// Setting the system proxy failed (SCDynamicStore / networksetup).
    pub const SET_PROXY_FAILED: u32 = 8001;
    /// Clearing the system proxy failed.
    pub const CLEAR_PROXY_FAILED: u32 = 8002;
    /// Opening the utun device failed (extension not running / no fd).
    pub const OPEN_TUN_FAILED: u32 = 8010;
    /// Releasing the utun device failed.
    pub const CLOSE_TUN_FAILED: u32 = 8011;
    /// Protecting a socket fd failed.
    pub const PROTECT_SOCKET_FAILED: u32 = 8020;
    /// Reading network reachability failed.
    pub const NETWORK_STATE_FAILED: u32 = 8030;
}

/// Convenience for building a `Platform`-domain [`CcError`]. Used by the
/// Phase-2 real implementations behind the `#[cfg(target_os = "macos")]` blocks.
#[inline]
#[allow(dead_code)]
fn platform_err(code: u32, message: impl Into<String>) -> CcError {
    CcError::new(code, ErrorDomain::Platform, message)
}

/// macOS host implementing the frozen [`PlatformAdapter`].
///
/// Holds the small amount of state the two data paths need. In Phase 1 nothing
/// is populated with real handles; fields document the eventual shape.
#[derive(Debug, Default)]
pub struct MacosPlatform {
    /// The App Group container id shared with the packet-tunnel extension.
    /// Used to exchange config and (in some designs) the utun fd. See NOTES.md.
    app_group: Option<String>,
}

impl MacosPlatform {
    /// Construct a host with default configuration.
    pub fn new() -> Self {
        Self::default()
    }

    /// Construct a host bound to a specific App Group id (see NOTES.md for the
    /// `group.<reverse-dns>.tunnel` convention).
    pub fn with_app_group(app_group: impl Into<String>) -> Self {
        Self {
            app_group: Some(app_group.into()),
        }
    }

    /// The App Group id this host will use to talk to the extension, if set.
    pub fn app_group(&self) -> Option<&str> {
        self.app_group.as_deref()
    }
}

#[async_trait]
impl PlatformAdapter for MacosPlatform {
    fn capabilities(&self) -> PlatformCapabilities {
        // macOS supports system proxy and a NEPacketTunnelProvider TUN.
        // `socket_protect` is an Android-style primitive with no macOS analogue
        // (the packet-tunnel provider excludes its own traffic), so it is false.
        PlatformCapabilities {
            system_proxy: true,
            tun: true,
            socket_protect: false,
        }
    }

    async fn set_system_proxy(&self, endpoint: &ProxyEndpoint) -> CcResult<()> {
        let _ = endpoint;
        #[cfg(target_os = "macos")]
        {
            // TODO(phase-2): open an `SCDynamicStore` session and write the
            // proxy keys for the primary service, e.g.
            //   State:/Network/Global/Proxies -> {
            //     HTTPEnable = 1; HTTPProxy = endpoint.host; HTTPPort = endpoint.port;
            //     HTTPSEnable = endpoint.cover_https; HTTPSProxy/HTTPSPort likewise;
            //     SOCKSEnable when cover_https; ExceptionsList for LAN/localhost;
            //   }
            // Requires admin authorization; fallback path shells out to
            //   `networksetup -setwebproxy <service> <host> <port>` (+ -setsecurewebproxy).
            // Map any failure to platform_err(codes::SET_PROXY_FAILED, ...).
        }
        // Portable stub: pretend the proxy was applied.
        Ok(())
    }

    async fn clear_system_proxy(&self) -> CcResult<()> {
        #[cfg(target_os = "macos")]
        {
            // TODO(phase-2): reset the same SCDynamicStore proxy keys to
            // disabled (HTTPEnable = 0, HTTPSEnable = 0, SOCKSEnable = 0), or
            //   `networksetup -setwebproxystate <service> off` (+ secure/socks).
            // Only clear settings this process installed. Map failures to
            // platform_err(codes::CLEAR_PROXY_FAILED, ...).
        }
        Ok(())
    }

    async fn open_tun(&self, mtu: u32) -> CcResult<TunHandle> {
        #[cfg(target_os = "macos")]
        {
            // TODO(phase-2): the utun device is NOT created here directly.
            // Flow: the app starts the NEPacketTunnelProvider (PacketTunnel/
            // PacketTunnelProvider.swift). Inside `startTunnel` the system hands
            // the extension a utun `NEPacketTunnelFlow`; the extension resolves
            // the underlying fd (via `packetFlow.value(forKey: "socket")` /
            // NWTCPConnection internals or a dup'd descriptor) and passes that
            // i64 fd across to Rust (through the App Group / an XPC hop / the
            // FFI boundary). This method then wraps it in a TunHandle.
            // On failure return platform_err(codes::OPEN_TUN_FAILED, ...).
            let _ = &self.app_group;
        }
        // Portable stub: a placeholder handle with an invalid fd sentinel (-1)
        // so callers can flow through the lifecycle without a real device.
        Ok(TunHandle {
            raw: -1,
            mtu,
            name: "utun-stub".to_string(),
        })
    }

    async fn close_tun(&self, handle: &TunHandle) -> CcResult<()> {
        let _ = handle;
        #[cfg(target_os = "macos")]
        {
            // TODO(phase-2): signal the NEPacketTunnelProvider to stop
            // (`stopTunnel`), which tears down the utun device; drop our copy of
            // the fd. Do NOT `close()` the fd the extension owns unless it was
            // dup'd to us. Map failures to platform_err(codes::CLOSE_TUN_FAILED, ..).
        }
        Ok(())
    }

    async fn protect_socket(&self, fd: i64) -> CcResult<()> {
        let _ = fd;
        // macOS has no `protect()` primitive (see capabilities.socket_protect).
        // The packet-tunnel provider excludes its own control traffic via the
        // system, so this is a deliberate no-op rather than an error.
        Ok(())
    }

    async fn network_state(&self) -> CcResult<NetworkState> {
        #[cfg(target_os = "macos")]
        {
            // TODO(phase-2): query reachability via `SCNetworkReachability` or
            // the `nw_path_monitor` API to fill `available`, the primary
            // `interface` (e.g. "en0"), and `metered` (expensive/constrained
            // path). Map failures to platform_err(codes::NETWORK_STATE_FAILED, ..).
        }
        // Portable stub: assume an unmetered, available default interface.
        Ok(NetworkState {
            available: true,
            interface: Some("en0".to_string()),
            metered: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advertises_both_data_paths() {
        let caps = MacosPlatform::new().capabilities();
        assert!(caps.system_proxy);
        assert!(caps.tun);
        assert!(!caps.socket_protect);
    }

    #[test]
    fn error_codes_are_in_platform_domain() {
        for code in [
            codes::SET_PROXY_FAILED,
            codes::CLEAR_PROXY_FAILED,
            codes::OPEN_TUN_FAILED,
            codes::CLOSE_TUN_FAILED,
            codes::PROTECT_SOCKET_FAILED,
            codes::NETWORK_STATE_FAILED,
        ] {
            assert_eq!(ErrorDomain::for_code(code), Some(ErrorDomain::Platform));
        }
        // Sanity: the helper builds a consistent Platform error.
        assert!(platform_err(codes::OPEN_TUN_FAILED, "x").is_consistent());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn stub_lifecycle_is_ok() {
        let p = MacosPlatform::with_app_group("group.dev.ccclash.app.tunnel");
        assert_eq!(p.app_group(), Some("group.dev.ccclash.app.tunnel"));

        let ep = ProxyEndpoint {
            host: "127.0.0.1".into(),
            port: 7890,
            cover_https: true,
        };
        p.set_system_proxy(&ep).await.unwrap();
        p.clear_system_proxy().await.unwrap();

        let tun = p.open_tun(1500).await.unwrap();
        assert_eq!(tun.raw, -1);
        assert_eq!(tun.mtu, 1500);
        p.close_tun(&tun).await.unwrap();

        p.protect_socket(3).await.unwrap();
        assert!(p.network_state().await.unwrap().available);
    }
}
