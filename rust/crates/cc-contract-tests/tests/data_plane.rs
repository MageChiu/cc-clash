//! Contract tests for the data-plane module surfaces (router, dns, outbound,
//! subscription, diagnosis). Each verifies the frozen behavior the runtime and
//! other agents rely on.

use cc_dns::{FakeIpPool, Resolver};
use cc_outbound::{Outbound, RejectOutbound, Target};
use cc_router::{RouteQuery, Router, RuleRouter};
use cc_subscription::{PassthroughParser, RawSubscription, SubscriptionParser};

use cc_contracts::profile::{Rule, RuleKind};

#[test]
fn router_respects_precedence_and_fallback() {
    let rules = vec![
        Rule {
            kind: RuleKind::DomainSuffix,
            value: "google.com".into(),
            target: "PROXY".into(),
        },
        Rule {
            kind: RuleKind::DomainKeyword,
            value: "ads".into(),
            target: "REJECT".into(),
        },
        Rule {
            kind: RuleKind::Match,
            value: String::new(),
            target: "DIRECT".into(),
        },
    ];
    let router = RuleRouter::new(rules);

    assert_eq!(
        router.resolve(&RouteQuery {
            host: "www.google.com",
            port: 443
        }),
        "PROXY"
    );
    assert_eq!(
        router.resolve(&RouteQuery {
            host: "tracker.ads.net",
            port: 80
        }),
        "REJECT"
    );
    // Unmatched falls through to the Match rule.
    assert_eq!(
        router.resolve(&RouteQuery {
            host: "example.org",
            port: 80
        }),
        "DIRECT"
    );
}

#[test]
fn router_defaults_to_direct_without_match_rule() {
    let router = RuleRouter::new(vec![]);
    assert_eq!(
        router.resolve(&RouteQuery {
            host: "anything",
            port: 1
        }),
        "DIRECT"
    );
}

#[test]
fn fake_ip_allocation_is_stable_per_host() {
    let pool = FakeIpPool::new("198.18.0.0".parse().unwrap());
    let a1 = pool.allocate("example.com");
    let a2 = pool.allocate("example.com");
    let b = pool.allocate("other.com");
    assert_eq!(a1, a2, "same host must map to same fake-ip");
    assert_ne!(a1, b, "different hosts must differ");
}

#[tokio::test]
async fn fake_ip_resolver_returns_synthetic_record() {
    let pool = FakeIpPool::new("198.18.0.0".parse().unwrap());
    let ans = pool.resolve("example.com").await.expect("resolve");
    assert!(ans.fake);
    assert_eq!(ans.addrs.len(), 1);
}

#[tokio::test]
async fn reject_outbound_refuses_with_outbound_domain_error() {
    let out = RejectOutbound;
    assert_eq!(out.kind(), "reject");
    let err = match out
        .dial(&Target {
            host: "x".into(),
            port: 1,
        })
        .await
    {
        Ok(_) => panic!("reject outbound must not connect"),
        Err(e) => e,
    };
    assert_eq!(err.domain, cc_contracts::ErrorDomain::Outbound);
    assert!(err.is_consistent());
}

#[tokio::test]
async fn subscription_normalizes_to_valid_profile() {
    let parser = PassthroughParser;
    let raw = RawSubscription {
        source: "https://sub.example/x".into(),
        bytes: vec![],
        format: "auto".into(),
    };
    let profile = parser.parse(&raw, 123).await.expect("parse");
    // Must be a schema-valid profile that round-trips.
    let json = serde_json::to_string(&profile).unwrap();
    let _back: cc_contracts::Profile = serde_json::from_str(&json).unwrap();
    assert!(profile.meta.source.starts_with("subscription:"));
}

#[tokio::test]
async fn diagnosis_pipeline_ends_in_terminal_step() {
    use cc_diagnosis::{DefaultDiagnosis, DiagnosisPipeline};
    let steps = DefaultDiagnosis.run("s1").await.expect("run");
    assert!(!steps.is_empty());
    assert!(steps.last().unwrap().terminal);
    // indices are contiguous starting at 0.
    for (i, s) in steps.iter().enumerate() {
        assert_eq!(s.index as usize, i);
    }
}
