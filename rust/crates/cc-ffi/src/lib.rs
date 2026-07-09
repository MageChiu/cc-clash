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

use cc_contracts::{CcError, ErrorDomain, Event, OutboundMode, Profile};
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

// ---- Subscription import (Subscription Compatibility Agent) ----

/// Parse raw subscription `content` (Clash YAML / Base64 / SIP002) into a
/// canonical [`Profile`] JSON, WITHOUT loading it. `source` is the origin label
/// (e.g. a URL), `format` is "auto" | "clash" | "base64". Lets the UI preview /
/// validate a subscription and surface precise parse errors before committing.
pub fn cc_parse_subscription(
    content: String,
    source: String,
    format: String,
) -> Result<String, String> {
    let profile = parse_subscription(&content, &source, &format)?;
    serde_json::to_string(&profile).map_err(|e| ffi_err(format!("serialize profile: {e}")))
}

/// Parse raw subscription `content` and load the resulting profile into the
/// core (equivalent to `cc_parse_subscription` followed by `cc_load_profile`).
/// Returns the canonical profile JSON on success.
pub fn cc_import_subscription(
    content: String,
    source: String,
    format: String,
) -> Result<String, String> {
    let profile = parse_subscription(&content, &source, &format)?;
    let json = serde_json::to_string(&profile).map_err(|e| ffi_err(format!("serialize: {e}")))?;
    let b = bridge()?;
    b.rt.block_on(async { b.core.load_profile(profile).await })
        .map_err(err_json)?;
    Ok(json)
}

/// Shared subscription parsing used by parse/import. Not exported.
fn parse_subscription(content: &str, source: &str, format: &str) -> Result<Profile, String> {
    use cc_subscription::{DefaultSubscriptionParser, RawSubscription, SubscriptionParser};
    let raw = RawSubscription {
        source: source.to_string(),
        bytes: content.as_bytes().to_vec(),
        format: if format.is_empty() {
            "auto".into()
        } else {
            format.to_string()
        },
    };
    let now = now_ms();
    let b = bridge()?;
    b.rt.block_on(async { DefaultSubscriptionParser.parse(&raw, now).await })
        .map_err(err_json)
}

/// Milliseconds since the Unix epoch (subscription timestamps).
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ---- Clash External Controller surface (JSON strings across the boundary) ----

/// All proxies and groups as JSON (Clash `GET /proxies` shape:
/// `{"proxies": {name: ProxyInfo, ...}}`).
pub fn cc_proxies() -> Result<String, String> {
    let b = bridge()?;
    let resp =
        b.rt.block_on(async { b.core.proxies().await })
            .map_err(err_json)?;
    serde_json::to_string(&resp).map_err(|e| ffi_err(format!("serialize proxies: {e}")))
}

/// Measure a single proxy/group delay. Returns the delay in ms as a JSON number
/// string; on failure returns a JSON error object.
pub fn cc_test_delay(name: String, test_url: String, timeout_ms: u32) -> Result<String, String> {
    let b = bridge()?;
    let delay =
        b.rt.block_on(async { b.core.test_delay(&name, &test_url, timeout_ms).await })
            .map_err(err_json)?;
    Ok(serde_json::json!({ "delay": delay }).to_string())
}

/// Live connections + cumulative totals as JSON (Clash `GET /connections`).
pub fn cc_connections() -> Result<String, String> {
    let b = bridge()?;
    let snap =
        b.rt.block_on(async { b.core.connections().await })
            .map_err(err_json)?;
    serde_json::to_string(&snap).map_err(|e| ffi_err(format!("serialize connections: {e}")))
}

/// Close one live connection by id (Clash `DELETE /connections/:id`).
pub fn cc_close_connection(id: String) -> Result<(), String> {
    let b = bridge()?;
    b.rt.block_on(async { b.core.close_connection(&id).await })
        .map_err(err_json)
}

/// Close all live connections (Clash `DELETE /connections`).
pub fn cc_close_all_connections() -> Result<(), String> {
    let b = bridge()?;
    b.rt.block_on(async { b.core.close_all_connections().await })
        .map_err(err_json)
}

/// Get the current outbound mode as `"rule"|"global"|"direct"`.
pub fn cc_get_mode() -> Result<String, String> {
    let b = bridge()?;
    let mode =
        b.rt.block_on(async { b.core.get_mode().await })
            .map_err(err_json)?;
    Ok(serde_json::json!({ "mode": mode_str(mode) }).to_string())
}

/// Set the outbound mode from `"rule"|"global"|"direct"`.
pub fn cc_set_mode(mode: String) -> Result<(), String> {
    let b = bridge()?;
    let parsed = parse_mode(&mode)
        .ok_or_else(|| ffi_err(format!("invalid mode: {mode} (want rule|global|direct)")))?;
    b.rt.block_on(async { b.core.set_mode(parsed).await })
        .map_err(err_json)
}

/// The active ruleset as JSON (Clash `GET /rules` shape: `{"rules": [...]}`).
pub fn cc_rules() -> Result<String, String> {
    let b = bridge()?;
    let rules =
        b.rt.block_on(async { b.core.rules().await })
            .map_err(err_json)?;
    Ok(serde_json::json!({ "rules": rules }).to_string())
}

/// Core version as JSON (Clash `GET /version`).
pub fn cc_version() -> Result<String, String> {
    let b = bridge()?;
    let v =
        b.rt.block_on(async { b.core.version().await })
            .map_err(err_json)?;
    serde_json::to_string(&v).map_err(|e| ffi_err(format!("serialize version: {e}")))
}

fn mode_str(m: OutboundMode) -> &'static str {
    match m {
        OutboundMode::Rule => "rule",
        OutboundMode::Global => "global",
        OutboundMode::Direct => "direct",
    }
}

fn parse_mode(s: &str) -> Option<OutboundMode> {
    match s.to_ascii_lowercase().as_str() {
        "rule" => Some(OutboundMode::Rule),
        "global" => Some(OutboundMode::Global),
        "direct" => Some(OutboundMode::Direct),
        _ => None,
    }
}

fn err_json(e: CcError) -> String {
    serde_json::to_string(&e).unwrap_or_else(|_| ffi_err("serialize error"))
}

fn event_json(ev: &Event) -> String {
    serde_json::to_string(ev).unwrap_or_else(|_| "{}".into())
}
