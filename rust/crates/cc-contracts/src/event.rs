//! Frozen event schema (ARCHITECTURE.md §6).
//!
//! One append-only, monotonically-sequenced, typed stream. Every subsystem
//! emits; UI, telemetry and diagnosis consume.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::CcError;

/// Runtime lifecycle states (ARCHITECTURE.md §8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeState {
    Idle,
    Loading,
    Ready,
    Starting,
    Running,
    Stopping,
    Faulted,
}

impl RuntimeState {
    /// Whether `self -> next` is a legal transition in the state machine.
    pub fn can_transition_to(self, next: RuntimeState) -> bool {
        use RuntimeState::*;
        matches!(
            (self, next),
            (Idle, Loading)
                | (Loading, Ready)
                | (Loading, Faulted)
                | (Ready, Starting)
                | (Ready, Idle)
                | (Starting, Running)
                | (Starting, Faulted)
                | (Running, Stopping)
                | (Running, Faulted)
                | (Stopping, Idle)
                | (Faulted, Idle)
        )
    }
}

/// A traffic counter snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TrafficStat {
    pub up_bytes: u64,
    pub down_bytes: u64,
    pub up_bps: u64,
    pub down_bps: u64,
    pub active_connections: u32,
}

/// Health result for a node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NodeHealth {
    pub node_id: String,
    pub reachable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u32>,
}

/// Log severity for `Log` events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

/// One step in a diagnosis pipeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiagnosisStep {
    pub session_id: String,
    pub index: u32,
    pub name: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// True on the terminal step of a session; carries the overall verdict.
    pub terminal: bool,
}

/// Typed event payloads. `EventKind` is frozen; new variants are additive only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", content = "payload", rename_all = "snake_case")]
pub enum EventKind {
    RuntimeState(RuntimeState),
    NodeHealth(NodeHealth),
    TrafficStat(TrafficStat),
    Log {
        level: LogLevel,
        target: String,
        message: String,
    },
    ConnectionOpened {
        conn_id: u64,
        host: String,
        outbound: String,
        rule: String,
    },
    ConnectionClosed {
        conn_id: u64,
        up_bytes: u64,
        down_bytes: u64,
    },
    DiagnosisStep(DiagnosisStep),
    PlatformNetworkChange {
        available: bool,
        interface: Option<String>,
    },
    Error(CcError),
}

/// Frozen event envelope. `seq` is strictly increasing per stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Event {
    pub seq: u64,
    pub ts_ms: u64,
    #[serde(flatten)]
    pub kind: EventKind,
}

impl Event {
    pub fn new(seq: u64, ts_ms: u64, kind: EventKind) -> Self {
        Self { seq, ts_ms, kind }
    }
}
