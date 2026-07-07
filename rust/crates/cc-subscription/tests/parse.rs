//! Real subscription parsing tests with representative fixtures.

use cc_subscription::{DefaultSubscriptionParser, RawSubscription, SubscriptionParser};

fn raw(bytes: &[u8]) -> RawSubscription {
    RawSubscription {
        source: "https://sub.example/x".into(),
        bytes: bytes.to_vec(),
        format: "auto".into(),
    }
}

#[tokio::test]
async fn parses_clash_yaml_into_nodes_groups_rules() {
    let yaml = r#"
port: 7890
proxies:
  - name: "HK-01"
    type: ss
    server: hk.example.com
    port: 8388
    cipher: aes-256-gcm
    password: pass1
  - name: "US-01"
    type: ss
    server: us.example.com
    port: 8389
    cipher: chacha20-ietf-poly1305
    password: pass2
proxy-groups:
  - name: PROXY
    type: select
    proxies:
      - HK-01
      - US-01
rules:
  - DOMAIN-SUFFIX,google.com,PROXY
  - DOMAIN-KEYWORD,ads,REJECT
  - MATCH,DIRECT
"#;
    let p = DefaultSubscriptionParser
        .parse(&raw(yaml.as_bytes()), 1)
        .await
        .expect("parse clash");

    assert_eq!(p.nodes.len(), 2);
    assert_eq!(p.nodes[0].name, "HK-01");
    assert_eq!(p.nodes[0].kind, "ss");
    assert_eq!(p.nodes[0].server, "hk.example.com");
    assert_eq!(p.nodes[0].port, 8388);
    assert_eq!(p.nodes[0].params.get("cipher").unwrap(), "aes-256-gcm");
    assert_eq!(p.nodes[0].params.get("password").unwrap(), "pass1");

    assert_eq!(p.groups.len(), 1);
    assert_eq!(p.groups[0].name, "PROXY");
    assert_eq!(p.groups[0].members, vec!["HK-01", "US-01"]);

    // 3 rules incl. the MATCH fallback.
    assert_eq!(p.rules.len(), 3);
    assert_eq!(p.rules[0].target, "PROXY");
    assert!(p
        .rules
        .iter()
        .any(|r| matches!(r.kind, cc_contracts::profile::RuleKind::Match)));

    // Round-trips as a schema-valid profile.
    let json = serde_json::to_string(&p).unwrap();
    let _back: cc_contracts::Profile = serde_json::from_str(&json).unwrap();
}

#[tokio::test]
async fn parses_base64_sip002_ss_uris() {
    // Two SIP002 ss:// URIs: base64(method:password)@host:port#name
    use base64::Engine;
    let b64 = |s: &str| base64::engine::general_purpose::STANDARD_NO_PAD.encode(s);
    let line1 = format!("ss://{}@hk.example.com:8388#HK", b64("aes-256-gcm:pass1"));
    let line2 = format!(
        "ss://{}@us.example.com:8389#US",
        b64("chacha20-ietf-poly1305:pass2")
    );
    let list = format!("{line1}\n{line2}");
    // The whole list is itself base64-encoded (typical airport format).
    let blob = base64::engine::general_purpose::STANDARD_NO_PAD.encode(list);

    let p = DefaultSubscriptionParser
        .parse(&raw(blob.as_bytes()), 1)
        .await
        .expect("parse base64");

    assert_eq!(p.nodes.len(), 2);
    assert_eq!(p.nodes[0].kind, "ss");
    assert_eq!(p.nodes[0].server, "hk.example.com");
    assert_eq!(p.nodes[0].port, 8388);
    assert_eq!(p.nodes[0].params.get("cipher").unwrap(), "aes-256-gcm");
    assert_eq!(p.nodes[0].name, "HK");
    assert_eq!(p.nodes[1].server, "us.example.com");

    // A default PROXY group is synthesized when the sub has none.
    assert_eq!(p.groups.len(), 1);
    assert_eq!(p.groups[0].members.len(), 2);
}

#[tokio::test]
async fn rejects_empty_subscription() {
    let err = DefaultSubscriptionParser
        .parse(&raw(b"not-valid-anything"), 1)
        .await
        .unwrap_err();
    assert_eq!(err.domain, cc_contracts::ErrorDomain::Subscription);
}
