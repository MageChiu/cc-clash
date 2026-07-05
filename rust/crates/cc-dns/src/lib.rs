//! DNS resolution (ARCHITECTURE.md §3, DNS Agent).
//!
//! Frozen surface: [`Resolver`] resolves a host to records, and the fake-ip
//! pool maps hosts to stable synthetic IPs. Phase 1 ships a deterministic
//! fake-ip allocator; DoH/DoT upstreams carry the final config shape.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::Mutex;

use async_trait::async_trait;
use cc_contracts::CcResult;

/// A resolved answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsAnswer {
    pub host: String,
    pub addrs: Vec<std::net::IpAddr>,
    /// True when addrs are synthetic fake-ips.
    pub fake: bool,
}

/// The frozen resolver surface.
#[async_trait]
pub trait Resolver: Send + Sync {
    async fn resolve(&self, host: &str) -> CcResult<DnsAnswer>;
}

/// Deterministic fake-ip pool over a /16. Allocation is stable per host for the
/// lifetime of the pool (contract-tested invariant).
pub struct FakeIpPool {
    base: Ipv4Addr,
    map: Mutex<HashMap<String, Ipv4Addr>>,
    next: Mutex<u32>,
}

impl FakeIpPool {
    /// Create a pool over `base/16` (host part starts at `.0.4`).
    pub fn new(base: Ipv4Addr) -> Self {
        Self {
            base,
            map: Mutex::new(HashMap::new()),
            next: Mutex::new(4),
        }
    }

    /// Return the stable fake-ip for `host`, allocating on first use.
    pub fn allocate(&self, host: &str) -> Ipv4Addr {
        let mut map = self.map.lock().unwrap();
        if let Some(ip) = map.get(host) {
            return *ip;
        }
        let mut next = self.next.lock().unwrap();
        let octets = self.base.octets();
        let ip = Ipv4Addr::new(
            octets[0],
            octets[1],
            (*next >> 8) as u8,
            (*next & 0xff) as u8,
        );
        *next += 1;
        map.insert(host.to_string(), ip);
        ip
    }
}

#[async_trait]
impl Resolver for FakeIpPool {
    async fn resolve(&self, host: &str) -> CcResult<DnsAnswer> {
        let ip = self.allocate(host);
        Ok(DnsAnswer {
            host: host.to_string(),
            addrs: vec![ip.into()],
            fake: true,
        })
    }
}
