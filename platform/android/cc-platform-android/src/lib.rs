//! Android Platform Adapter — **TUN-only** host over `VpnService`.
//!
//! Implements the frozen [`PlatformAdapter`] for Android. Android has no
//! system-proxy capability we can drive programmatically for arbitrary apps, so
//! the data path is TUN-only: a `VpnService` establishes a `ParcelFileDescriptor`
//! whose raw fd is handed to the core's [`open_tun`](PlatformAdapter::open_tun)
//! as [`TunHandle::raw`]. Outbound sockets created by the core are kept out of
//! the VPN routing loop via [`protect_socket`](PlatformAdapter::protect_socket),
//! which maps to `VpnService.protect(int)`.
//!
//! # Phase 1 status
//! Structural stubs only. No JNI calls are wired yet: `open_tun` returns a
//! placeholder handle, `protect_socket`/`network_state` return placeholders, and
//! the system-proxy methods return an `8xxx` "unsupported" [`CcError`]. The real
//! implementation calls back into [`CcVpnService`] (see
//! `../vpnservice/.../CcVpnService.kt`) through the JNI bridge described in
//! `../NOTES.md`.

use async_trait::async_trait;
use cc_contracts::{CcError, CcResult, ErrorDomain};
use cc_platform_api::{
    NetworkState, PlatformAdapter, PlatformCapabilities, ProxyEndpoint, TunHandle,
};

/// Platform error codes for the Android host. All live in the `8xxx`
/// [`ErrorDomain::Platform`] range (ARCHITECTURE.md §7).
pub mod codes {
    /// System-proxy operations are not supported on Android (TUN-only host).
    pub const SYSTEM_PROXY_UNSUPPORTED: u32 = 8100;
    /// The `VpnService` fd could not be acquired from the JNI layer.
    pub const TUN_OPEN_FAILED: u32 = 8101;
    /// `VpnService.protect(fd)` failed at the JNI layer.
    pub const SOCKET_PROTECT_FAILED: u32 = 8102;
}

/// Android platform host. Holds no state in Phase 1; a later phase will carry a
/// handle to the JVM / `VpnService` instance obtained through JNI.
#[derive(Debug, Default, Clone)]
pub struct AndroidPlatform {
    // TODO(jni): store a `GlobalRef` to the running `CcVpnService` (or a JVM
    // pointer + method IDs) so the async methods below can call
    // `establish()`, `protect(fd)`, and query connectivity on-device.
    _private: (),
}

impl AndroidPlatform {
    /// Construct the Android platform host.
    pub fn new() -> Self {
        Self::default()
    }

    fn unsupported_system_proxy() -> CcError {
        CcError::new(
            codes::SYSTEM_PROXY_UNSUPPORTED,
            ErrorDomain::Platform,
            "system proxy is unsupported on Android (TUN-only via VpnService)",
        )
    }
}

#[async_trait]
impl PlatformAdapter for AndroidPlatform {
    fn capabilities(&self) -> PlatformCapabilities {
        // Android is TUN-only: no programmatic system proxy, but VpnService
        // provides the TUN device and socket protection.
        PlatformCapabilities {
            system_proxy: false,
            tun: true,
            socket_protect: true,
        }
    }

    async fn set_system_proxy(&self, _endpoint: &ProxyEndpoint) -> CcResult<()> {
        Err(Self::unsupported_system_proxy())
    }

    async fn clear_system_proxy(&self) -> CcResult<()> {
        Err(Self::unsupported_system_proxy())
    }

    async fn open_tun(&self, mtu: u32) -> CcResult<TunHandle> {
        // TODO(jni): call `CcVpnService.establish()` on-device, which builds the
        // VpnService.Builder, calls `establish()` to get a ParcelFileDescriptor,
        // detaches its fd (`detachFd()`), and returns it here as `raw`. The core
        // then owns the fd until `close_tun`. See CcVpnService.kt.
        Ok(TunHandle {
            raw: -1, // placeholder: no real fd until the VpnService is wired.
            mtu,
            name: "cc-tun0".to_string(),
        })
    }

    async fn close_tun(&self, _handle: &TunHandle) -> CcResult<()> {
        // TODO(jni): close the retained ParcelFileDescriptor / raw fd and tear
        // down the VpnService session (`stopSelf()`), returning fd ownership.
        Ok(())
    }

    async fn protect_socket(&self, _fd: i64) -> CcResult<()> {
        // TODO(jni): call `VpnService.protect((int) fd)` so this outbound socket
        // bypasses the VPN routing loop. Return SOCKET_PROTECT_FAILED on failure.
        Ok(())
    }

    async fn network_state(&self) -> CcResult<NetworkState> {
        // TODO(jni): query ConnectivityManager (active network, VPN transport,
        // metered state) via JNI. Placeholder reports a usable, unmetered link.
        Ok(NetworkState {
            available: true,
            interface: Some("cc-tun0".to_string()),
            metered: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advertises_tun_only_capabilities() {
        let caps = AndroidPlatform::new().capabilities();
        assert!(!caps.system_proxy);
        assert!(caps.tun);
        assert!(caps.socket_protect);
    }

    #[tokio::test]
    async fn system_proxy_is_unsupported_in_platform_domain() {
        let p = AndroidPlatform::new();
        let err = p
            .set_system_proxy(&ProxyEndpoint {
                host: "127.0.0.1".into(),
                port: 7890,
                cover_https: true,
            })
            .await
            .unwrap_err();
        assert_eq!(err.domain, ErrorDomain::Platform);
        assert_eq!(err.code, codes::SYSTEM_PROXY_UNSUPPORTED);
        assert!(err.is_consistent());
        assert!(p.clear_system_proxy().await.is_err());
    }

    #[tokio::test]
    async fn open_tun_returns_placeholder_handle() {
        let p = AndroidPlatform::new();
        let handle = p.open_tun(1500).await.unwrap();
        assert_eq!(handle.mtu, 1500);
        assert_eq!(handle.raw, -1);
        assert!(p.close_tun(&handle).await.is_ok());
        assert!(p.protect_socket(7).await.is_ok());
        assert!(p.network_state().await.unwrap().available);
    }
}
