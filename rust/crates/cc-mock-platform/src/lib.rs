//! Mock Platform (ARCHITECTURE.md, QA Contract Agent).
//!
//! Implements the frozen [`PlatformAdapter`] with in-memory, side-effect-free
//! behavior and records calls so tests can assert the core drives the platform
//! correctly. Advertises both data paths (system proxy + TUN) so either mode is
//! exercisable in Phase 1.

use std::sync::Mutex;

use async_trait::async_trait;
use cc_contracts::CcResult;
use cc_platform_api::{
    NetworkState, PlatformAdapter, PlatformCapabilities, ProxyEndpoint, TunHandle,
};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MockCalls {
    pub set_proxy: Vec<ProxyEndpoint>,
    pub clear_proxy: u32,
    pub open_tun: u32,
    pub close_tun: u32,
    pub protect: Vec<i64>,
}

/// A configurable mock platform host.
pub struct MockPlatform {
    caps: PlatformCapabilities,
    calls: Mutex<MockCalls>,
    tun_seq: Mutex<i64>,
}

impl MockPlatform {
    /// Host advertising both system proxy and TUN (desktop-like).
    pub fn full() -> Self {
        Self {
            caps: PlatformCapabilities {
                system_proxy: true,
                tun: true,
                socket_protect: true,
            },
            calls: Mutex::new(MockCalls::default()),
            tun_seq: Mutex::new(1000),
        }
    }

    /// Host advertising TUN only (mobile-like: VpnService / PacketTunnel).
    pub fn tun_only() -> Self {
        Self {
            caps: PlatformCapabilities {
                system_proxy: false,
                tun: true,
                socket_protect: true,
            },
            calls: Mutex::new(MockCalls::default()),
            tun_seq: Mutex::new(2000),
        }
    }

    pub fn calls(&self) -> MockCalls {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl PlatformAdapter for MockPlatform {
    fn capabilities(&self) -> PlatformCapabilities {
        self.caps
    }

    async fn set_system_proxy(&self, endpoint: &ProxyEndpoint) -> CcResult<()> {
        self.calls.lock().unwrap().set_proxy.push(endpoint.clone());
        Ok(())
    }

    async fn clear_system_proxy(&self) -> CcResult<()> {
        self.calls.lock().unwrap().clear_proxy += 1;
        Ok(())
    }

    async fn open_tun(&self, mtu: u32) -> CcResult<TunHandle> {
        let mut seq = self.tun_seq.lock().unwrap();
        *seq += 1;
        self.calls.lock().unwrap().open_tun += 1;
        Ok(TunHandle {
            raw: *seq,
            mtu,
            name: format!("mock-tun{}", *seq),
        })
    }

    async fn close_tun(&self, _handle: &TunHandle) -> CcResult<()> {
        self.calls.lock().unwrap().close_tun += 1;
        Ok(())
    }

    async fn protect_socket(&self, fd: i64) -> CcResult<()> {
        self.calls.lock().unwrap().protect.push(fd);
        Ok(())
    }

    async fn network_state(&self) -> CcResult<NetworkState> {
        Ok(NetworkState {
            available: true,
            interface: Some("mock0".into()),
            metered: false,
        })
    }
}
