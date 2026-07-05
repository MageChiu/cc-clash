//! Reusable contract-test suites (ARCHITECTURE.md §10, QA Contract Agent).
//!
//! These functions validate ANY implementation of a frozen API against the
//! contract. Concrete impls (mock + real) are run through them from `tests/`.
//! Keeping the assertions here means every implementer shares one definition of
//! "conformant".

use std::sync::Arc;

use cc_contracts::event::EventKind;
use cc_contracts::RuntimeState;
use cc_core_api::CoreApi;
use cc_platform_api::PlatformAdapter;

/// Run the full Core API conformance suite against `core`.
///
/// Verifies: state-machine lifecycle, event `seq` monotonicity, start-without-
/// profile rejection, and diagnosis emitting an ordered, terminal-terminated
/// step sequence.
pub async fn core_conformance(core: Arc<dyn CoreApi>) {
    // 1. start before load must fail (Runtime domain error).
    let err = core
        .start()
        .await
        .expect_err("start without profile must fail");
    assert_eq!(err.domain, cc_contracts::ErrorDomain::Runtime);
    assert!(err.is_consistent(), "error code/domain mismatch");

    // 2. subscribe, then drive the lifecycle.
    let mut sub = core.subscribe().await.expect("subscribe");
    let profile = cc_contracts::Profile::empty("t", "test", 1);
    core.load_profile(profile).await.expect("load");
    core.start().await.expect("start");
    core.stop().await.expect("stop");

    // 3. collect the runtime-state events and assert order + monotonic seq.
    let expected = [
        RuntimeState::Loading,
        RuntimeState::Ready,
        RuntimeState::Starting,
        RuntimeState::Running,
        RuntimeState::Stopping,
        RuntimeState::Idle,
    ];
    let mut seen = Vec::new();
    let mut last_seq = 0u64;
    while seen.len() < expected.len() {
        let ev = sub.next().await.expect("event stream closed early");
        assert!(
            ev.seq > last_seq,
            "seq must strictly increase: {} !> {}",
            ev.seq,
            last_seq
        );
        last_seq = ev.seq;
        if let EventKind::RuntimeState(s) = ev.kind {
            seen.push(s);
        }
    }
    assert_eq!(seen, expected, "runtime state sequence mismatch");

    // 4. status reflects Idle after stop.
    let st = core.status().await.expect("status");
    assert_eq!(st.state, RuntimeState::Idle);

    // 5. diagnosis emits an ordered sequence ending in a terminal step.
    let mut dsub = core.subscribe().await.expect("subscribe");
    let session = core.run_diagnosis().await.expect("diagnosis");
    let mut idx = 0u32;
    loop {
        let ev = dsub.next().await.expect("diag stream closed early");
        if let EventKind::DiagnosisStep(step) = ev.kind {
            assert_eq!(step.session_id, session);
            assert_eq!(
                step.index, idx,
                "diagnosis steps must be contiguous & ordered"
            );
            idx += 1;
            if step.terminal {
                break;
            }
        }
    }
    assert!(idx >= 1, "diagnosis produced no steps");
}

/// Run the Platform Adapter conformance suite against `platform`.
///
/// Verifies capability honesty (at least one data path), proxy set/clear, and
/// TUN open/close round-trips.
pub async fn platform_conformance(platform: Arc<dyn PlatformAdapter>) {
    let caps = platform.capabilities();
    assert!(
        caps.system_proxy || caps.tun,
        "platform must offer at least one data path"
    );

    if caps.system_proxy {
        let ep = cc_platform_api::ProxyEndpoint {
            host: "127.0.0.1".into(),
            port: 7890,
            cover_https: true,
        };
        platform.set_system_proxy(&ep).await.expect("set proxy");
        platform.clear_system_proxy().await.expect("clear proxy");
    }
    if caps.tun {
        let tun = platform.open_tun(1500).await.expect("open tun");
        assert_eq!(tun.mtu, 1500);
        platform.close_tun(&tun).await.expect("close tun");
    }
    let ns = platform.network_state().await.expect("network state");
    let _ = ns.available;
}
