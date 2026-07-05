//! Mock Core (ARCHITECTURE.md, QA Contract Agent).
//!
//! A self-contained [`CoreApi`] implementation with no data-plane or platform
//! dependencies. It drives the full runtime state machine and emits a realistic
//! `RuntimeState` / `DiagnosisStep` event stream, so the Flutter UI and the
//! contract tests can run against it before the real core exists.

use std::sync::Arc;

use async_trait::async_trait;
use cc_contracts::event::{DiagnosisStep, EventKind};
use cc_contracts::{CcError, CcResult, ErrorDomain, Event, Profile, RuntimeState};
use cc_core_api::{CoreApi, CoreStatus, EventSubscription, GroupSelection};
use cc_runtime::{now_ms, EventBus, StateCell};
use tokio::sync::broadcast::{error::RecvError, Receiver};
use tokio::sync::Mutex;

pub struct MockCore {
    bus: EventBus,
    state: StateCell,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    profile: Option<Profile>,
    selections: Vec<GroupSelection>,
    diag_counter: u64,
}

impl MockCore {
    pub fn new() -> Self {
        Self {
            bus: EventBus::new(1024),
            state: StateCell::new(),
            inner: Mutex::new(Inner::default()),
        }
    }

    pub fn handle() -> Arc<dyn CoreApi> {
        Arc::new(Self::new())
    }

    async fn set_state(&self, next: RuntimeState) -> CcResult<()> {
        if self.state.transition(next).await {
            self.bus.emit(EventKind::RuntimeState(next), now_ms());
            Ok(())
        } else {
            let cur = self.state.get().await;
            Err(CcError::new(
                3001,
                ErrorDomain::Runtime,
                format!("illegal transition {cur:?} -> {next:?}"),
            ))
        }
    }
}

impl Default for MockCore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl CoreApi for MockCore {
    async fn load_profile(&self, profile: Profile) -> CcResult<()> {
        self.set_state(RuntimeState::Loading).await?;
        {
            let mut inner = self.inner.lock().await;
            inner.selections = profile
                .groups
                .iter()
                .map(|g| GroupSelection {
                    group_id: g.id.clone(),
                    selected: g.members.first().cloned().unwrap_or_default(),
                })
                .collect();
            inner.profile = Some(profile);
        }
        self.set_state(RuntimeState::Ready).await
    }

    async fn start(&self) -> CcResult<()> {
        {
            let inner = self.inner.lock().await;
            if inner.profile.is_none() {
                return Err(CcError::new(
                    3002,
                    ErrorDomain::Runtime,
                    "no profile loaded",
                ));
            }
        }
        self.set_state(RuntimeState::Starting).await?;
        self.set_state(RuntimeState::Running).await
    }

    async fn stop(&self) -> CcResult<()> {
        self.set_state(RuntimeState::Stopping).await?;
        self.set_state(RuntimeState::Idle).await
    }

    async fn select(&self, group_id: &str, member: &str) -> CcResult<()> {
        let mut inner = self.inner.lock().await;
        if inner.profile.is_none() {
            return Err(CcError::new(
                3002,
                ErrorDomain::Runtime,
                "no profile loaded",
            ));
        }
        match inner.selections.iter_mut().find(|s| s.group_id == group_id) {
            Some(sel) => {
                sel.selected = member.to_string();
                Ok(())
            }
            None => Err(CcError::new(
                6001,
                ErrorDomain::Router,
                format!("unknown group {group_id}"),
            )),
        }
    }

    async fn status(&self) -> CcResult<CoreStatus> {
        let inner = self.inner.lock().await;
        Ok(CoreStatus {
            state: self.state.get().await,
            profile_id: inner.profile.as_ref().map(|p| p.meta.id.clone()),
            selections: inner.selections.clone(),
            last_seq: self.bus.last_seq(),
        })
    }

    async fn subscribe(&self) -> CcResult<Box<dyn EventSubscription>> {
        Ok(Box::new(Sub {
            rx: self.bus.subscribe(),
        }))
    }

    async fn run_diagnosis(&self) -> CcResult<String> {
        let session_id = {
            let mut inner = self.inner.lock().await;
            inner.diag_counter += 1;
            format!("mock-diag-{}", inner.diag_counter)
        };
        let names = ["profile_loaded", "inbound_listening", "outbound_dials"];
        for (i, name) in names.iter().enumerate() {
            self.bus.emit(
                EventKind::DiagnosisStep(DiagnosisStep {
                    session_id: session_id.clone(),
                    index: i as u32,
                    name: (*name).to_string(),
                    ok: true,
                    detail: None,
                    terminal: false,
                }),
                now_ms(),
            );
        }
        self.bus.emit(
            EventKind::DiagnosisStep(DiagnosisStep {
                session_id: session_id.clone(),
                index: names.len() as u32,
                name: "verdict".to_string(),
                ok: true,
                detail: Some("mock ok".into()),
                terminal: true,
            }),
            now_ms(),
        );
        Ok(session_id)
    }
}

struct Sub {
    rx: Receiver<Event>,
}

#[async_trait]
impl EventSubscription for Sub {
    async fn next(&mut self) -> Option<Event> {
        loop {
            match self.rx.recv().await {
                Ok(ev) => return Some(ev),
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    }
}
