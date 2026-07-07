//! Frozen **Core API** — the control plane the UI drives over FFI.
//!
//! Any core implementation (real `cc-core`, `cc-mock-core`) implements
//! [`CoreApi`]. The FFI layer wraps this and nothing else. This surface must
//! not change when platforms or features are added (ARCHITECTURE.md §2, §12).

use std::sync::Arc;

use async_trait::async_trait;
use cc_contracts::{
    CcResult, ConnectionsSnapshot, Event, OutboundMode, Profile, ProxiesResponse, RuleInfo,
    RuntimeState, VersionInfo,
};

/// A snapshot of core state, cheap to poll from the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreStatus {
    pub state: RuntimeState,
    /// Loaded profile id, if any.
    pub profile_id: Option<String>,
    /// Currently selected outbound per group id.
    pub selections: Vec<GroupSelection>,
    /// Last observed event sequence number.
    pub last_seq: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupSelection {
    pub group_id: String,
    pub selected: String,
}

/// Subscriber handle for the append-only event stream. Implementations deliver
/// events in strictly increasing `seq` order. Dropping unsubscribes.
#[async_trait]
pub trait EventSubscription: Send + Sync {
    /// Await the next event, or `None` once the stream is closed.
    async fn next(&mut self) -> Option<Event>;
}

/// The frozen control-plane API.
#[async_trait]
pub trait CoreApi: Send + Sync {
    /// Validate and load a profile. Moves state `Idle/Ready -> Loading -> Ready`.
    async fn load_profile(&self, profile: Profile) -> CcResult<()>;

    /// Start the runtime with the loaded profile. `Ready -> Starting -> Running`.
    async fn start(&self) -> CcResult<()>;

    /// Stop the runtime. `Running -> Stopping -> Idle`.
    async fn stop(&self) -> CcResult<()>;

    /// Select an outbound (node id or nested group id) for a `Select` group.
    async fn select(&self, group_id: &str, member: &str) -> CcResult<()>;

    /// Current status snapshot.
    async fn status(&self) -> CcResult<CoreStatus>;

    /// Subscribe to the event stream. Multiple subscribers are allowed; each
    /// sees the same ordered stream from the moment of subscription.
    async fn subscribe(&self) -> CcResult<Box<dyn EventSubscription>>;

    /// Trigger a diagnosis run, returning its session id. Steps arrive as
    /// `DiagnosisStep` events.
    async fn run_diagnosis(&self) -> CcResult<String>;

    // ---- Clash External Controller surface (default impls for mocks) ----

    /// All proxies and groups with their current selection and delay history
    /// (Clash `GET /proxies`).
    async fn proxies(&self) -> CcResult<ProxiesResponse> {
        Ok(ProxiesResponse {
            proxies: Default::default(),
        })
    }

    /// Measure the delay of a single proxy/group via `test_url` (Clash
    /// `GET /proxies/:name/delay`). Returns milliseconds; 0 on timeout/failure.
    async fn test_delay(&self, _name: &str, _test_url: &str, _timeout_ms: u32) -> CcResult<u32> {
        Ok(0)
    }

    /// Snapshot of live connections + cumulative totals (Clash `GET /connections`).
    async fn connections(&self) -> CcResult<ConnectionsSnapshot> {
        Ok(ConnectionsSnapshot {
            download_total: 0,
            upload_total: 0,
            connections: vec![],
            memory: 0,
        })
    }

    /// Close one live connection by id (Clash `DELETE /connections/:id`).
    async fn close_connection(&self, _id: &str) -> CcResult<()> {
        Ok(())
    }

    /// Close all live connections (Clash `DELETE /connections`).
    async fn close_all_connections(&self) -> CcResult<()> {
        Ok(())
    }

    /// Get the current outbound mode.
    async fn get_mode(&self) -> CcResult<OutboundMode> {
        Ok(OutboundMode::Rule)
    }

    /// Set the outbound mode (Clash `PATCH /configs {"mode": ...}`).
    async fn set_mode(&self, _mode: OutboundMode) -> CcResult<()> {
        Ok(())
    }

    /// The active ruleset (Clash `GET /rules`).
    async fn rules(&self) -> CcResult<Vec<RuleInfo>> {
        Ok(vec![])
    }

    /// Core version (Clash `GET /version`).
    async fn version(&self) -> CcResult<VersionInfo> {
        Ok(VersionInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            meta: true,
        })
    }
}

/// Shared, cloneable handle type used by the FFI and hosts.
pub type CoreHandle = Arc<dyn CoreApi>;
