//! Windows 11 **Platform Adapter** host (Phase 1 structural stub).
//!
//! Implements the frozen [`PlatformAdapter`] surface for Windows, advertising
//! BOTH data paths (frozen decision D5):
//!
//! * **System proxy** via WinInet (`InternetSetOption`) + per-user registry keys.
//! * **TUN** via `wintun.dll` (adapter + session).
//!
//! Every method here is a stub returning `Ok`/placeholder values. Real Win32
//! calls are marked with `TODO` and gated behind `#[cfg(target_os = "windows")]`
//! so the crate stays syntactically complete on any host. Errors raised by the
//! real implementation must use the Platform domain (codes 8000–8999,
//! [`cc_contracts::ErrorDomain::Platform`]).

use async_trait::async_trait;
use cc_contracts::CcResult;
use cc_platform_api::{
    NetworkState, PlatformAdapter, PlatformCapabilities, ProxyEndpoint, TunHandle,
};

/// Windows host implementing the frozen platform adapter.
///
/// Constructed by the Windows app wiring and handed to the core as a
/// `Box<dyn PlatformAdapter>`.
#[derive(Debug, Default, Clone)]
pub struct WindowsPlatform {
    _private: (),
}

impl WindowsPlatform {
    /// Create a Windows platform host.
    pub fn new() -> Self {
        Self { _private: () }
    }
}

/// Static capabilities of the Windows host: system proxy + TUN, no socket
/// protection (Windows has no VpnService-style routing loop to protect from).
const WINDOWS_CAPABILITIES: PlatformCapabilities = PlatformCapabilities {
    system_proxy: true,
    tun: true,
    socket_protect: false,
};

#[async_trait]
impl PlatformAdapter for WindowsPlatform {
    fn capabilities(&self) -> PlatformCapabilities {
        WINDOWS_CAPABILITIES
    }

    async fn set_system_proxy(&self, endpoint: &ProxyEndpoint) -> CcResult<()> {
        // TODO(windows): drive WinInet to install the system proxy.
        //   1. Build proxy string, e.g. "host:port" (or per-scheme
        //      "http=host:port;https=host:port" when `cover_https` is set).
        //   2. Write per-user WinInet registry keys (see native/NOTES.md).
        //   3. Call InternetSetOption(NULL, INTERNET_OPTION_PROXY, ...),
        //      then INTERNET_OPTION_SETTINGS_CHANGED + INTERNET_OPTION_REFRESH.
        //   Map failures to CcError { domain: Platform, code: 8xxx }.
        #[cfg(target_os = "windows")]
        {
            let _ = (endpoint.host.as_str(), endpoint.port, endpoint.cover_https);
            // Real InternetSetOption calls land here.
        }
        let _ = endpoint;
        Ok(())
    }

    async fn clear_system_proxy(&self) -> CcResult<()> {
        // TODO(windows): restore the previous WinInet proxy state:
        //   disable ProxyEnable, clear ProxyServer, then notify via
        //   InternetSetOption(INTERNET_OPTION_SETTINGS_CHANGED / _REFRESH).
        #[cfg(target_os = "windows")]
        {
            // Real InternetSetOption calls land here.
        }
        Ok(())
    }

    async fn open_tun(&self, mtu: u32) -> CcResult<TunHandle> {
        // TODO(windows): create a wintun adapter + session via wintun.dll:
        //   WintunCreateAdapter -> WintunStartSession, then stash the session
        //   HANDLE into TunHandle.raw (as i64). Map failures to 8xxx.
        #[cfg(target_os = "windows")]
        {
            // Real wintun adapter/session creation lands here.
        }
        Ok(TunHandle {
            // Placeholder: 0 == no real wintun session yet.
            raw: 0,
            mtu,
            name: "cc-wintun0".to_string(),
        })
    }

    async fn close_tun(&self, handle: &TunHandle) -> CcResult<()> {
        // TODO(windows): WintunEndSession(handle.raw) then WintunCloseAdapter.
        #[cfg(target_os = "windows")]
        {
            let _ = handle.raw;
            // Real wintun teardown lands here.
        }
        let _ = handle;
        Ok(())
    }

    async fn protect_socket(&self, fd: i64) -> CcResult<()> {
        // No-op on Windows: there is no VpnService-style loop to protect from.
        // This is the intended FINAL behavior, not a stub.
        let _ = fd;
        Ok(())
    }

    async fn network_state(&self) -> CcResult<NetworkState> {
        // TODO(windows): query reachability via the Network List Manager (NLM)
        //   COM API and/or IPHLPAPI GetBestInterface; report the active
        //   interface name and metered flag.
        #[cfg(target_os = "windows")]
        {
            // Real NLM/IPHLPAPI queries land here.
        }
        Ok(NetworkState {
            available: true,
            interface: None,
            metered: false,
        })
    }
}
