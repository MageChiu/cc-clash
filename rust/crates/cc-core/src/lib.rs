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
use cc_contracts::profile::GroupKind;
use cc_contracts::{
    CcError, CcResult, ConnectionsSnapshot, DelayHistory, ErrorDomain, OutboundMode, Profile,
    ProxiesResponse, ProxyInfo, RuleInfo, RuntimeState, VersionInfo,
};
use cc_core_api::{CoreApi, CoreStatus, EventSubscription, GroupSelection};
use cc_diagnosis::{DefaultDiagnosis, DiagnosisPipeline};
use cc_platform_api::PlatformAdapter;
use cc_runtime::{now_ms, EventBus, StateCell};
use tokio::sync::Mutex;

mod delay;
mod engine;
mod state;
mod subscription;
use engine::Engine;
use state::ModeCell;
use subscription::BroadcastSubscription;

/// Concrete core. Constructed with a platform adapter; holds the loaded profile
/// and current selections.
pub struct Core {
    bus: EventBus,
    state: StateCell,
    platform: Arc<dyn PlatformAdapter>,
    diagnosis: Arc<dyn DiagnosisPipeline>,
    mode: Arc<ModeCell>,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    profile: Option<Profile>,
    selections: Vec<GroupSelection>,
    diag_counter: u64,
    /// The running data-path engine, present only while `Running`.
    engine: Option<Engine>,
    /// Delay history per proxy/group name (most recent last).
    delays: std::collections::HashMap<String, Vec<DelayHistory>>,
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
            mode: Arc::new(ModeCell::default()),
            inner: Mutex::new(Inner::default()),
        }
    }

    pub fn with_diagnosis(mut self, d: Arc<dyn DiagnosisPipeline>) -> Self {
        self.diagnosis = d;
        self
    }

    /// The address the mixed inbound is actually bound to, if running. Useful
    /// when the profile binds to port 0 (ephemeral) in tests.
    pub async fn listen_addr(&self) -> Option<std::net::SocketAddr> {
        self.inner
            .lock()
            .await
            .engine
            .as_ref()
            .map(|e| e.local_addr())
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

        // Build and start the real data-path engine under the profile.
        let start_result = {
            let inner = self.inner.lock().await;
            let profile = match inner.profile.as_ref() {
                Some(p) => p,
                None => {
                    drop(inner);
                    self.state.fault().await;
                    self.bus
                        .emit(EventKind::RuntimeState(RuntimeState::Faulted), now_ms());
                    return Err(CcError::new(
                        3002,
                        ErrorDomain::Runtime,
                        "no profile loaded",
                    ));
                }
            };
            let selections: Vec<(String, String)> = inner
                .selections
                .iter()
                .map(|s| (s.group_id.clone(), s.selected.clone()))
                .collect();
            Engine::start(profile, &selections, self.mode.clone(), self.bus.clone()).await
        };

        match start_result {
            Ok(engine) => {
                self.inner.lock().await.engine = Some(engine);
                self.set_state(RuntimeState::Running).await
            }
            Err(e) => {
                self.state.fault().await;
                self.bus
                    .emit(EventKind::RuntimeState(RuntimeState::Faulted), now_ms());
                self.bus.emit(EventKind::Error(e.clone()), now_ms());
                Err(e)
            }
        }
    }

    async fn stop(&self) -> CcResult<()> {
        self.set_state(RuntimeState::Stopping).await?;
        if let Some(engine) = self.inner.lock().await.engine.take() {
            engine.stop();
        }
        self.set_state(RuntimeState::Idle).await
    }

    async fn select(&self, group_id: &str, member: &str) -> CcResult<()> {
        let mut inner = self.inner.lock().await;
        let profile = inner
            .profile
            .as_ref()
            .ok_or_else(|| CcError::new(3002, ErrorDomain::Runtime, "no profile loaded"))?;
        // Accept group by id or display name (dashboards use names).
        let group = profile
            .groups
            .iter()
            .find(|g| g.id == group_id || g.name == group_id)
            .ok_or_else(|| {
                CcError::new(
                    6001,
                    ErrorDomain::Router,
                    format!("unknown group {group_id}"),
                )
            })?;
        let group_id = group.id.clone();
        // Resolve the requested member (by id or name) to a canonical member id.
        let member_id = group
            .members
            .iter()
            .find(|m| {
                **m == member
                    || profile
                        .nodes
                        .iter()
                        .any(|n| &n.id == *m && n.name == member)
                    || profile
                        .groups
                        .iter()
                        .any(|g| &g.id == *m && g.name == member)
            })
            .cloned()
            .ok_or_else(|| {
                CcError::new(
                    6002,
                    ErrorDomain::Router,
                    format!("{member} not in group {group_id}"),
                )
            })?;
        if let Some(sel) = inner.selections.iter_mut().find(|s| s.group_id == group_id) {
            sel.selected = member_id;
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

    // ---- Clash External Controller surface ----

    async fn proxies(&self) -> CcResult<ProxiesResponse> {
        use std::collections::BTreeMap;
        let inner = self.inner.lock().await;
        let mut proxies: BTreeMap<String, ProxyInfo> = BTreeMap::new();

        // Built-in outbounds always present (Clash convention).
        for builtin in ["DIRECT", "REJECT"] {
            proxies.insert(
                builtin.into(),
                ProxyInfo {
                    name: builtin.into(),
                    proxy_type: if builtin == "DIRECT" {
                        "Direct".into()
                    } else {
                        "Reject".into()
                    },
                    now: String::new(),
                    all: vec![],
                    history: vec![],
                    udp: false,
                },
            );
        }

        if let Some(profile) = inner.profile.as_ref() {
            // Nodes.
            for node in &profile.nodes {
                proxies.insert(
                    node.name.clone(),
                    ProxyInfo {
                        name: node.name.clone(),
                        proxy_type: clash_node_type(&node.kind),
                        now: String::new(),
                        all: vec![],
                        history: inner.delays.get(&node.name).cloned().unwrap_or_default(),
                        udp: false,
                    },
                );
            }
            // Groups.
            for group in &profile.groups {
                let now = inner
                    .selections
                    .iter()
                    .find(|s| s.group_id == group.id)
                    .map(|s| s.selected.clone())
                    .or_else(|| group.members.first().cloned())
                    .unwrap_or_default();
                proxies.insert(
                    group.name.clone(),
                    ProxyInfo {
                        name: group.name.clone(),
                        proxy_type: clash_group_type(group.kind),
                        now: node_name_for(profile, &now),
                        all: group
                            .members
                            .iter()
                            .map(|m| node_name_for(profile, m))
                            .collect(),
                        history: inner.delays.get(&group.name).cloned().unwrap_or_default(),
                        udp: false,
                    },
                );
            }
        }
        Ok(ProxiesResponse { proxies })
    }

    async fn test_delay(&self, name: &str, test_url: &str, timeout_ms: u32) -> CcResult<u32> {
        // Resolve name -> node, build its outbound, measure, record history.
        let node = {
            let inner = self.inner.lock().await;
            let profile = inner
                .profile
                .as_ref()
                .ok_or_else(|| CcError::new(3002, ErrorDomain::Runtime, "no profile loaded"))?;
            profile
                .nodes
                .iter()
                .find(|n| n.name == name || n.id == name)
                .cloned()
                .ok_or_else(|| {
                    CcError::new(6006, ErrorDomain::Router, format!("no such proxy: {name}"))
                })?
        };
        let outbound = delay::build_outbound(&node)?;
        let result = delay::measure(outbound, test_url, timeout_ms).await;
        let delay_ms = result.as_ref().copied().unwrap_or(0);
        {
            let mut inner = self.inner.lock().await;
            inner
                .delays
                .entry(node.name.clone())
                .or_default()
                .push(DelayHistory {
                    time: iso_now(),
                    delay: delay_ms,
                });
        }
        result
    }

    async fn connections(&self) -> CcResult<ConnectionsSnapshot> {
        let inner = self.inner.lock().await;
        match inner.engine.as_ref() {
            Some(e) => Ok(e.tracker().snapshot()),
            None => Ok(ConnectionsSnapshot {
                download_total: 0,
                upload_total: 0,
                connections: vec![],
                memory: 0,
            }),
        }
    }

    async fn close_connection(&self, id: &str) -> CcResult<()> {
        let inner = self.inner.lock().await;
        if let Some(e) = inner.engine.as_ref() {
            e.tracker().close(id);
        }
        Ok(())
    }

    async fn close_all_connections(&self) -> CcResult<()> {
        let inner = self.inner.lock().await;
        if let Some(e) = inner.engine.as_ref() {
            e.tracker().close_all();
        }
        Ok(())
    }

    async fn get_mode(&self) -> CcResult<OutboundMode> {
        Ok(self.mode.get())
    }

    async fn set_mode(&self, mode: OutboundMode) -> CcResult<()> {
        self.mode.set(mode);
        Ok(())
    }

    async fn rules(&self) -> CcResult<Vec<RuleInfo>> {
        let inner = self.inner.lock().await;
        let rules = inner
            .profile
            .as_ref()
            .map(|p| {
                p.rules
                    .iter()
                    .map(|r| RuleInfo {
                        rule_type: format!("{:?}", r.kind),
                        payload: r.value.clone(),
                        proxy: r.target.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(rules)
    }

    async fn version(&self) -> CcResult<VersionInfo> {
        Ok(VersionInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            meta: true,
        })
    }
}

/// Map our node kind to the Clash proxy type string dashboards expect.
fn clash_node_type(kind: &str) -> String {
    match kind {
        "ss" => "Shadowsocks",
        "trojan" => "Trojan",
        "vmess" => "Vmess",
        "vless" => "Vless",
        "direct" => "Direct",
        "reject" => "Reject",
        other => other,
    }
    .to_string()
}

fn clash_group_type(kind: GroupKind) -> String {
    match kind {
        GroupKind::Select => "Selector",
        GroupKind::UrlTest => "URLTest",
        GroupKind::Fallback => "Fallback",
        GroupKind::LoadBalance => "LoadBalance",
    }
    .to_string()
}

/// Map an internal node/group id to its display name (Clash uses names).
fn node_name_for(profile: &Profile, id: &str) -> String {
    if id == "DIRECT" || id == "REJECT" {
        return id.to_string();
    }
    if let Some(n) = profile.nodes.iter().find(|n| n.id == id) {
        return n.name.clone();
    }
    if let Some(g) = profile.groups.iter().find(|g| g.id == id) {
        return g.name.clone();
    }
    id.to_string()
}

fn iso_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Reuse the engine's formatter shape via a light inline (kept simple).
    format!("{secs}")
}

/// Convenience constructor returning a shared handle.
pub fn new_core(platform: Arc<dyn PlatformAdapter>) -> Arc<Core> {
    Arc::new(Core::new(platform))
}
