//! Adapts a tokio broadcast receiver to the frozen `EventSubscription` trait.

use async_trait::async_trait;
use cc_contracts::Event;
use cc_core_api::EventSubscription;
use tokio::sync::broadcast::{error::RecvError, Receiver};

pub struct BroadcastSubscription {
    rx: Receiver<Event>,
}

impl BroadcastSubscription {
    pub fn new(rx: Receiver<Event>) -> Self {
        Self { rx }
    }
}

#[async_trait]
impl EventSubscription for BroadcastSubscription {
    async fn next(&mut self) -> Option<Event> {
        loop {
            match self.rx.recv().await {
                Ok(ev) => return Some(ev),
                // A slow subscriber may lag; skip missed events but keep order.
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    }
}
