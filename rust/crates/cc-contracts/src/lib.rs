//! Frozen canonical schemas for cc-clash.
//!
//! This crate is the root of the dependency graph. It has no dependency on any
//! other `cc-*` crate. Every type here is part of a frozen contract; changes
//! follow the freeze policy in `docs/ARCHITECTURE.md` §12.

pub mod control;
pub mod error;
pub mod event;
pub mod profile;
pub mod sync;

pub use control::{
    Connection, ConnectionMetadata, ConnectionsSnapshot, DelayHistory, DelayResult, OutboundMode,
    ProxiesResponse, ProxyInfo, RuleInfo, VersionInfo,
};
pub use error::{CcError, CcResult, ErrorDomain};
pub use event::{Event, EventKind, RuntimeState};
pub use profile::{Profile, PROFILE_SCHEMA_VERSION};
pub use sync::{NoopSyncProvider, SyncMeta, SyncProvider};

/// Semantic version of the whole contract surface. Bumped per freeze policy.
pub const CONTRACT_VERSION: &str = env!("CARGO_PKG_VERSION");
