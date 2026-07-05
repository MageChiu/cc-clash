//! Engine primitives (ARCHITECTURE.md §3, §6, §8, Core Runtime Agent).
//!
//! Provides the single append-only event bus with strict `seq` ordering, and a
//! guarded runtime state cell enforcing the state machine. Higher-level
//! orchestration lives in `cc-core`.

use std::sync::Arc;

use cc_contracts::event::EventKind;
use cc_contracts::{Event, RuntimeState};
use cc_telemetry::SeqSource;
use tokio::sync::{broadcast, Mutex};

/// The single event stream. Publishers call [`EventBus::emit`]; subscribers get
/// a receiver preserving global `seq` order.
#[derive(Clone)]
pub struct EventBus {
    seq: Arc<SeqSource>,
    tx: broadcast::Sender<Event>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (tx, _rx) = broadcast::channel(capacity);
        Self {
            seq: Arc::new(SeqSource::new()),
            tx,
        }
    }

    /// Emit an event kind; stamps it with the next `seq` and `ts_ms`.
    pub fn emit(&self, kind: EventKind, ts_ms: u64) -> u64 {
        let seq = self.seq.next();
        // Ignore send errors: no subscribers is a valid state.
        let _ = self.tx.send(Event::new(seq, ts_ms, kind));
        seq
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.tx.subscribe()
    }

    pub fn last_seq(&self) -> u64 {
        // SeqSource hands out next-1; peek by allocating nothing is not exposed,
        // so callers track their own last observed seq. This returns current.
        self.seq.next().saturating_sub(1)
    }
}

/// Guarded state cell that only permits legal transitions (§8). Illegal
/// transitions are rejected so no subsystem can invent a state.
pub struct StateCell {
    inner: Mutex<RuntimeState>,
}

impl StateCell {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(RuntimeState::Idle),
        }
    }

    pub async fn get(&self) -> RuntimeState {
        *self.inner.lock().await
    }

    /// Attempt a transition. Returns `true` if applied, `false` if illegal.
    pub async fn transition(&self, next: RuntimeState) -> bool {
        let mut g = self.inner.lock().await;
        if g.can_transition_to(next) {
            *g = next;
            true
        } else {
            false
        }
    }

    /// Force into `Faulted` (always legal from any non-terminal state).
    pub async fn fault(&self) {
        let mut g = self.inner.lock().await;
        *g = RuntimeState::Faulted;
    }
}

impl Default for StateCell {
    fn default() -> Self {
        Self::new()
    }
}

/// Current wall-clock in ms since epoch (helper for event stamping).
pub fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
