//! FFI boundary (ARCHITECTURE.md §2, D3, Flutter App Shell Agent).
//!
//! This is the FROZEN set of functions crossing into Dart. It wraps the Core
//! API and nothing else — no internal type ever leaks. `flutter_rust_bridge`
//! (frbv2) generates the Dart bindings from these `pub` functions; the codegen
//! step runs in the Flutter toolchain (see `apps/flutter`), which is not
//! installed in this environment, so bindings are not generated here.
//!
//! Wire format across the boundary is JSON strings for the schema types, so the
//! Dart mirror types stay in lockstep with `cc-contracts` and the surface is
//! codegen-agnostic. Events are delivered via a polled `next_event` call that
//! frb exposes as a Dart `Stream`.

use std::sync::Arc;
use std::sync::OnceLock;

use cc_contracts::{CcError, ErrorDomain, Event, Profile};
use cc_core_api::{CoreApi, EventSubscription};
use tokio::runtime::Runtime;
use tokio::sync::Mutex;

/// Selects which core implementation the app is bound to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreKind {
    /// Real core over the mock platform (Phase 1 desktop-safe default).
    Real,
    /// Mock core (UI development / tests).
    Mock,
}

struct Bridge {
    rt: Runtime,
    core: Arc<dyn CoreApi>,
    sub: Mutex<Option<Box<dyn EventSubscription>>>,
}

static BRIDGE: OnceLock<Bridge> = OnceLock::new();

fn ffi_err(msg: impl Into<String>) -> String {
    let e = CcError::new(9001, ErrorDomain::Ffi, msg);
    serde_json::to_string(&e).unwrap_or_else(|_| "{\"code\":9001}".into())
}

fn bridge() -> Result<&'static Bridge, String> {
    BRIDGE
        .get()
        .ok_or_else(|| ffi_err("bridge not initialized; call cc_init first"))
}

/// Initialize the bridge with a core implementation. Idempotent per process.
pub fn cc_init(kind: CoreKind) -> Result<(), String> {
    if BRIDGE.get().is_some() {
        return Ok(());
    }
    let rt = Runtime::new().map_err(|e| ffi_err(format!("runtime: {e}")))?;
    let core: Arc<dyn CoreApi> = match kind {
        CoreKind::Mock => cc_mock_core::MockCore::handle(),
        CoreKind::Real => {
            let platform = Arc::new(cc_mock_platform::MockPlatform::full());
            cc_core::new_core(platform)
        }
    };
    let _ = BRIDGE.set(Bridge {
        rt,
        core,
        sub: Mutex::new(None),
    });
    Ok(())
}

/// Load a profile from its JSON representation.
pub fn cc_load_profile(profile_json: String) -> Result<(), String> {
    let b = bridge()?;
    let profile: Profile =
        serde_json::from_str(&profile_json).map_err(|e| ffi_err(format!("bad profile: {e}")))?;
    b.rt.block_on(async { b.core.load_profile(profile).await })
        .map_err(err_json)
}

pub fn cc_start() -> Result<(), String> {
    let b = bridge()?;
    b.rt.block_on(async { b.core.start().await })
        .map_err(err_json)
}

pub fn cc_stop() -> Result<(), String> {
    let b = bridge()?;
    b.rt.block_on(async { b.core.stop().await })
        .map_err(err_json)
}

pub fn cc_select(group_id: String, member: String) -> Result<(), String> {
    let b = bridge()?;
    b.rt.block_on(async { b.core.select(&group_id, &member).await })
        .map_err(err_json)
}

/// Returns the status snapshot as JSON.
pub fn cc_status() -> Result<String, String> {
    let b = bridge()?;
    let st =
        b.rt.block_on(async { b.core.status().await })
            .map_err(err_json)?;
    // CoreStatus is not Serialize (it is a control type); project to a stable json.
    let v = serde_json::json!({
        "state": format!("{:?}", st.state).to_lowercase(),
        "profile_id": st.profile_id,
        "selections": st.selections.iter().map(|s| serde_json::json!({
            "group_id": s.group_id, "selected": s.selected
        })).collect::<Vec<_>>(),
        "last_seq": st.last_seq,
    });
    Ok(v.to_string())
}

/// Start (or restart) the event subscription used by `cc_next_event`.
pub fn cc_subscribe() -> Result<(), String> {
    let b = bridge()?;
    let sub =
        b.rt.block_on(async { b.core.subscribe().await })
            .map_err(err_json)?;
    *b.rt.block_on(b.sub.lock()) = Some(sub);
    Ok(())
}

/// Await and return the next event as JSON, or `null` when the stream closes.
/// frb exposes this as a Dart `Stream<String>`.
pub fn cc_next_event() -> Result<Option<String>, String> {
    let b = bridge()?;
    b.rt.block_on(async {
        let mut guard = b.sub.lock().await;
        let sub = guard
            .as_mut()
            .ok_or_else(|| ffi_err("not subscribed; call cc_subscribe"))?;
        match sub.next().await {
            Some(ev) => Ok(Some(event_json(&ev))),
            None => Ok(None),
        }
    })
}

/// Trigger diagnosis; returns the session id.
pub fn cc_run_diagnosis() -> Result<String, String> {
    let b = bridge()?;
    b.rt.block_on(async { b.core.run_diagnosis().await })
        .map_err(err_json)
}

fn err_json(e: CcError) -> String {
    serde_json::to_string(&e).unwrap_or_else(|_| ffi_err("serialize error"))
}

fn event_json(ev: &Event) -> String {
    serde_json::to_string(ev).unwrap_or_else(|_| "{}".into())
}
