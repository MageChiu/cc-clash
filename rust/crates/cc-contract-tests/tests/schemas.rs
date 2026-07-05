//! Schema contract tests: round-trip, error-domain integrity, state machine,
//! and JSON Schema generation. These guard the frozen `cc-contracts` surface.

use cc_contracts::error::{CcError, ErrorDomain};
use cc_contracts::event::{EventKind, LogLevel, RuntimeState};
use cc_contracts::{Event, Profile};

#[test]
fn profile_round_trips_through_json() {
    let p = Profile::empty("id-1", "My Profile", 1_700_000_000_000);
    let json = serde_json::to_string(&p).expect("serialize");
    let back: Profile = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(p, back);
    assert_eq!(back.schema_version, cc_contracts::PROFILE_SCHEMA_VERSION);
    // Sync metadata must be present from day one.
    assert_eq!(back.sync.rev, 0);
}

#[test]
fn event_round_trips_through_json() {
    let ev = Event::new(
        7,
        1_700_000_000_000,
        EventKind::Log {
            level: LogLevel::Info,
            target: "core".into(),
            message: "hello".into(),
        },
    );
    let json = serde_json::to_string(&ev).expect("serialize");
    let back: Event = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(ev, back);
    assert_eq!(back.seq, 7);
}

#[test]
fn error_codes_stay_inside_their_domain() {
    for domain in [
        ErrorDomain::Config,
        ErrorDomain::Subscription,
        ErrorDomain::Runtime,
        ErrorDomain::Inbound,
        ErrorDomain::Outbound,
        ErrorDomain::Router,
        ErrorDomain::Dns,
        ErrorDomain::Platform,
        ErrorDomain::Ffi,
    ] {
        let (start, end) = domain.range();
        assert_eq!(ErrorDomain::for_code(start), Some(domain));
        assert_eq!(ErrorDomain::for_code(end), Some(domain));
        let e = CcError::new(start, domain, "x");
        assert!(e.is_consistent());
    }
}

#[test]
fn error_domain_ranges_do_not_overlap() {
    let ranges: Vec<(u32, u32)> = [
        ErrorDomain::Config,
        ErrorDomain::Subscription,
        ErrorDomain::Runtime,
        ErrorDomain::Inbound,
        ErrorDomain::Outbound,
        ErrorDomain::Router,
        ErrorDomain::Dns,
        ErrorDomain::Platform,
        ErrorDomain::Ffi,
    ]
    .iter()
    .map(|d| d.range())
    .collect();
    for i in 0..ranges.len() {
        for j in (i + 1)..ranges.len() {
            let (a0, a1) = ranges[i];
            let (b0, b1) = ranges[j];
            assert!(
                a1 < b0 || b1 < a0,
                "domain ranges overlap: {:?} vs {:?}",
                ranges[i],
                ranges[j]
            );
        }
    }
}

#[test]
fn runtime_state_machine_rejects_illegal_transitions() {
    // Legal happy path.
    assert!(RuntimeState::Idle.can_transition_to(RuntimeState::Loading));
    assert!(RuntimeState::Loading.can_transition_to(RuntimeState::Ready));
    assert!(RuntimeState::Ready.can_transition_to(RuntimeState::Starting));
    assert!(RuntimeState::Starting.can_transition_to(RuntimeState::Running));
    assert!(RuntimeState::Running.can_transition_to(RuntimeState::Stopping));
    assert!(RuntimeState::Stopping.can_transition_to(RuntimeState::Idle));
    // Illegal jumps.
    assert!(!RuntimeState::Idle.can_transition_to(RuntimeState::Running));
    assert!(!RuntimeState::Running.can_transition_to(RuntimeState::Ready));
    assert!(!RuntimeState::Idle.can_transition_to(RuntimeState::Faulted));
}

#[test]
fn json_schemas_generate_for_frozen_types() {
    // If a frozen type stops being JsonSchema-derivable, this fails to compile
    // or panics — a guard against accidentally breaking the contract export.
    let _ = schemars::schema_for!(Profile);
    let _ = schemars::schema_for!(Event);
    let _ = schemars::schema_for!(CcError);
}
