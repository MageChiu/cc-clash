//! Node health checking (ARCHITECTURE.md §3, Health & Diagnosis Agent).
//!
//! Frozen surface: a [`HealthChecker`] probes a node and yields a
//! [`cc_contracts::event::NodeHealth`] result that the runtime relays as a
//! `NodeHealth` event.

use async_trait::async_trait;
use cc_contracts::event::NodeHealth;
use cc_contracts::CcResult;

/// The frozen health-check surface.
#[async_trait]
pub trait HealthChecker: Send + Sync {
    /// Probe `node_id` reachable at `server:port`, returning a health result.
    async fn check(&self, node_id: &str, server: &str, port: u16) -> CcResult<NodeHealth>;
}

/// Phase-1 checker: reports reachable with a fixed latency. Real TCP/URL
/// probing lands in Phase 2 behind this same trait.
pub struct StubHealthChecker;

#[async_trait]
impl HealthChecker for StubHealthChecker {
    async fn check(&self, node_id: &str, _server: &str, _port: u16) -> CcResult<NodeHealth> {
        Ok(NodeHealth {
            node_id: node_id.to_string(),
            reachable: true,
            latency_ms: Some(42),
        })
    }
}
