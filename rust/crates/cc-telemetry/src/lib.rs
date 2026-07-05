//! Telemetry sink (ARCHITECTURE.md §3, Health & Diagnosis Agent).
//!
//! Frozen surface: [`Telemetry`] is where subsystems push logs and traffic
//! counters; it produces [`cc_contracts::Event`]s. The concrete transport into
//! the event stream is owned by the runtime.

use std::sync::atomic::{AtomicU64, Ordering};

use cc_contracts::event::{EventKind, LogLevel, TrafficStat};
use cc_contracts::Event;

/// The frozen telemetry surface.
pub trait Telemetry: Send + Sync {
    fn log(&self, level: LogLevel, target: &str, message: &str);
    fn traffic(&self, stat: TrafficStat);
}

/// A monotonic event-sequence source, shared by the runtime so every event in
/// the single stream gets a strictly-increasing `seq` (Event schema invariant).
#[derive(Debug, Default)]
pub struct SeqSource(AtomicU64);

impl SeqSource {
    pub fn new() -> Self {
        Self(AtomicU64::new(0))
    }
    /// Next sequence number, starting at 1.
    pub fn next(&self) -> u64 {
        self.0.fetch_add(1, Ordering::SeqCst) + 1
    }
}

/// Build an event with the given sequence/time/kind. Helper for emitters.
pub fn make_event(seq: u64, ts_ms: u64, kind: EventKind) -> Event {
    Event::new(seq, ts_ms, kind)
}
