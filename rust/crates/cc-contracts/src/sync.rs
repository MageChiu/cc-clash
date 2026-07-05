//! Reserved sync contract (ARCHITECTURE.md §10).
//!
//! Implementation is deferred, but the metadata travels inside every Profile
//! from day one, and the provider trait is frozen. When a real backend lands it
//! implements `SyncProvider`; no schema change is required.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::CcResult;

/// Sync metadata embedded in every Profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SyncMeta {
    /// Monotonic revision, incremented on each local edit.
    pub rev: u64,
    /// Last local modification time (ms since epoch).
    pub updated_at: u64,
    /// Stable id of the device that produced this revision.
    pub device_id: String,
    /// Where this profile revision originated.
    pub origin: SyncOrigin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SyncOrigin {
    Local,
    Remote,
    Merged,
}

impl SyncMeta {
    pub fn new(device_id: &str, now_ms: u64) -> Self {
        Self {
            rev: 0,
            updated_at: now_ms,
            device_id: device_id.to_string(),
            origin: SyncOrigin::Local,
        }
    }

    pub fn bump(&mut self, now_ms: u64) {
        self.rev += 1;
        self.updated_at = now_ms;
        self.origin = SyncOrigin::Local;
    }
}

/// Frozen provider interface. A real provider (cloud/webdav/p2p) implements this.
pub trait SyncProvider: Send + Sync {
    /// Human-readable provider name.
    fn name(&self) -> &str;

    /// Push a profile blob under `profile_id` at revision `rev`.
    fn push(&self, profile_id: &str, rev: u64, blob: &[u8]) -> CcResult<()>;

    /// Pull the latest blob for `profile_id`, if any (returns `(rev, blob)`).
    fn pull(&self, profile_id: &str) -> CcResult<Option<(u64, Vec<u8>)>>;
}

/// The Phase-1 no-op provider. Present so the contract is exercised from day one.
#[derive(Debug, Default, Clone)]
pub struct NoopSyncProvider;

impl SyncProvider for NoopSyncProvider {
    fn name(&self) -> &str {
        "noop"
    }

    fn push(&self, _profile_id: &str, _rev: u64, _blob: &[u8]) -> CcResult<()> {
        Ok(())
    }

    fn pull(&self, _profile_id: &str) -> CcResult<Option<(u64, Vec<u8>)>> {
        Ok(None)
    }
}
