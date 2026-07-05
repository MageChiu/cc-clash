//! Core API implementation (ARCHITECTURE.md §2, §8, Core Runtime Agent).
//!
//! `Core` wires the event bus, guarded state machine, router, DNS, health and
//! diagnosis together behind the frozen [`CoreApi`]. It drives the runtime
//! state machine and emits `RuntimeState`/`DiagnosisStep` events. Data-path
//! subsystems are held as trait objects so real implementations drop in during
//! Phase 2 without touching this surface.

use std::sync::Arc;

use async_trait::async_trait;
use cc_contracts::event::EventKind;
use cc_contracts::{CcError, CcResult, ErrorDomain, Profile, RuntimeState};
use cc_core_api::{CoreApi, CoreStatus, EventSubscription, GroupSelection};
use cc_diagnosis::{DefaultDiagnosis, DiagnosisPipeline};
use cc_platform_api::PlatformAdapter;
use cc_runtime::{now_ms, EventBus, StateCell};
use tokio::sync::Mutex;

mod subscription;
use subscription::BroadcastSubscription;

/// Concrete core. Constructed with a platform adapter; holds the loaded profile
/// and current selections.
pub struct Core {
    bus: EventBus,
    state: StateCell,
    platform: Arc<dyn PlatformAdapter>,
    diagnosis: Arc<dyn DiagnosisPipeline>,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    profile: Option<Profile>,
    selections: Vec<GroupSelection>,
    diag_counter: u64,
}

impl Core {
    /// Create a core bound to a platform adapter. Uses the default diagnosis
    /// pipeline; swap via [`Core::with_diagnosis`].
    pub fn new(platform: Arc<dyn PlatformAdapter>) -> Self {
        Self {
            bus: EventBus::new(1024),
            state: StateCell::new(),
            platform,
            diagnosis: Arc::new(DefaultDiagnosis),
            inner: Mutex::new(Inner::default()),
        }
    }

    pub fn with_diagnosis(mut self, d: Arc<dyn DiagnosisPipeline>) -> Self {
        self.diagnosis = d;
        self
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
                format!("illegal runtime transition {cur:?} -> {next:?}"),
            ))
        }
    }
}

#[async_trait]
impl CoreApi for Core {
    async fn load_profile(&self, profile: Profile) -> CcResult<()> {
        if profile.schema_version != cc_contracts::PROFILE_SCHEMA_VERSION {
            return Err(CcError::new(
                1002,
                ErrorDomain::Config,
                format!(
                    "unsupported profile schema_version {}",
                    profile.schema_version
                ),
            ));
        }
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
        // Ensure the platform can serve at least one data path (D5).
        let caps = self.platform.capabilities();
        if !caps.system_proxy && !caps.tun {
            return Err(CcError::new(
                8001,
                ErrorDomain::Platform,
                "platform offers no data path",
            ));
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
        let profile = inner
            .profile
            .as_ref()
            .ok_or_else(|| CcError::new(3002, ErrorDomain::Runtime, "no profile loaded"))?;
        let group = profile
            .groups
            .iter()
            .find(|g| g.id == group_id)
            .ok_or_else(|| {
                CcError::new(
                    6001,
                    ErrorDomain::Router,
                    format!("unknown group {group_id}"),
                )
            })?;
        if !group.members.iter().any(|m| m == member) {
            return Err(CcError::new(
                6002,
                ErrorDomain::Router,
                format!("{member} not in group {group_id}"),
            ));
        }
        if let Some(sel) = inner.selections.iter_mut().find(|s| s.group_id == group_id) {
            sel.selected = member.to_string();
        }
        Ok(())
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
        Ok(Box::new(BroadcastSubscription::new(self.bus.subscribe())))
    }

    async fn run_diagnosis(&self) -> CcResult<String> {
        let session_id = {
            let mut inner = self.inner.lock().await;
            inner.diag_counter += 1;
            format!("diag-{}", inner.diag_counter)
        };
        let steps = self.diagnosis.run(&session_id).await?;
        for step in steps {
            self.bus.emit(EventKind::DiagnosisStep(step), now_ms());
        }
        Ok(session_id)
    }
}

/// Convenience constructor returning a shared handle.
pub fn new_core(platform: Arc<dyn PlatformAdapter>) -> Arc<Core> {
    Arc::new(Core::new(platform))
}
