//! Shared, live runtime state (Core Runtime Agent).
//!
//! Held by `Core` and handed to the `Engine` so control-plane queries
//! (`connections`, `close_connection`, `set_mode`) observe and affect the
//! running data path. This is what makes the Clash External Controller surface
//! reflect reality rather than a snapshot taken at start.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use cc_contracts::{Connection, ConnectionMetadata, ConnectionsSnapshot, OutboundMode};
use tokio::task::AbortHandle;

/// Atomic outbound mode, settable while the engine runs.
#[derive(Debug)]
pub struct ModeCell(AtomicU8);

impl ModeCell {
    pub fn new(mode: OutboundMode) -> Self {
        Self(AtomicU8::new(Self::encode(mode)))
    }

    fn encode(m: OutboundMode) -> u8 {
        match m {
            OutboundMode::Rule => 0,
            OutboundMode::Global => 1,
            OutboundMode::Direct => 2,
        }
    }

    pub fn get(&self) -> OutboundMode {
        match self.0.load(Ordering::SeqCst) {
            1 => OutboundMode::Global,
            2 => OutboundMode::Direct,
            _ => OutboundMode::Rule,
        }
    }

    pub fn set(&self, m: OutboundMode) {
        self.0.store(Self::encode(m), Ordering::SeqCst);
    }
}

impl Default for ModeCell {
    fn default() -> Self {
        Self::new(OutboundMode::Rule)
    }
}

/// One tracked live connection.
pub struct ConnEntry {
    pub metadata: ConnectionMetadata,
    pub chains: Vec<String>,
    pub rule: String,
    pub rule_payload: String,
    pub start: String,
    pub upload: Arc<AtomicU64>,
    pub download: Arc<AtomicU64>,
    pub abort: AbortHandle,
}

/// Live connection table + cumulative byte totals.
#[derive(Default)]
pub struct ConnTracker {
    conns: Mutex<HashMap<u64, ConnEntry>>,
    download_total: AtomicU64,
    upload_total: AtomicU64,
}

impl ConnTracker {
    pub fn register(&self, id: u64, entry: ConnEntry) {
        self.conns.lock().unwrap().insert(id, entry);
    }

    /// Remove a finished connection, folding its bytes into the cumulative
    /// totals so `downloadTotal`/`uploadTotal` keep growing like Clash.
    pub fn finish(&self, id: u64) {
        if let Some(e) = self.conns.lock().unwrap().remove(&id) {
            self.upload_total
                .fetch_add(e.upload.load(Ordering::SeqCst), Ordering::SeqCst);
            self.download_total
                .fetch_add(e.download.load(Ordering::SeqCst), Ordering::SeqCst);
        }
    }

    /// Abort and drop one connection by id. Returns true if it existed.
    pub fn close(&self, id: &str) -> bool {
        let numeric = id.parse::<u64>().ok();
        let mut conns = self.conns.lock().unwrap();
        let key = numeric.filter(|k| conns.contains_key(k));
        if let Some(k) = key {
            if let Some(e) = conns.remove(&k) {
                e.abort.abort();
                return true;
            }
        }
        false
    }

    /// Abort and drop every live connection.
    pub fn close_all(&self) {
        let mut conns = self.conns.lock().unwrap();
        for (_, e) in conns.drain() {
            e.abort.abort();
        }
    }

    /// Build the Clash-shaped snapshot of live connections + totals.
    pub fn snapshot(&self) -> ConnectionsSnapshot {
        let conns = self.conns.lock().unwrap();
        let mut live_up = 0u64;
        let mut live_down = 0u64;
        let connections = conns
            .iter()
            .map(|(id, e)| {
                let up = e.upload.load(Ordering::SeqCst);
                let down = e.download.load(Ordering::SeqCst);
                live_up += up;
                live_down += down;
                Connection {
                    id: id.to_string(),
                    metadata: e.metadata.clone(),
                    upload: up,
                    download: down,
                    start: e.start.clone(),
                    chains: e.chains.clone(),
                    rule: e.rule.clone(),
                    rule_payload: e.rule_payload.clone(),
                }
            })
            .collect();
        ConnectionsSnapshot {
            // Totals = finished (accumulated) + currently live.
            download_total: self.download_total.load(Ordering::SeqCst) + live_down,
            upload_total: self.upload_total.load(Ordering::SeqCst) + live_up,
            connections,
            memory: 0,
        }
    }
}
