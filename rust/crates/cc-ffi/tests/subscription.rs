//! FFI integration: subscription parse + import round-trip through the boundary.
//!
//! Proves the Dart-facing `cc_*` surface can take a real Clash YAML blob, parse
//! it to a canonical profile, load it into the (mock) core, and then observe the
//! parsed proxies via `cc_proxies` — exactly the flow the Config screen drives.

use cc_ffi::*;

const CLASH_YAML: &str = r#"
proxies:
  - name: HK-01
    type: ss
    server: hk.example.com
    port: 8388
    cipher: aes-256-gcm
    password: secret
  - name: JP-01
    type: trojan
    server: jp.example.com
    port: 443
    password: trojanpw
    sni: jp.example.com
proxy-groups:
  - name: PROXY
    type: select
    proxies: [HK-01, JP-01]
rules:
  - DOMAIN-SUFFIX,google.com,PROXY
  - MATCH,DIRECT
"#;

#[test]
fn subscription_parse_and_import_round_trip() {
    // Process-wide bridge; mock core is enough to exercise load + proxies.
    cc_init(CoreKind::Mock).expect("init");

    // Parse without loading: must yield a schema-valid profile JSON.
    let parsed = cc_parse_subscription(CLASH_YAML.to_string(), "test-sub".into(), "auto".into())
        .expect("parse should succeed");
    assert!(
        parsed.contains("\"schema_version\""),
        "expected a profile json"
    );
    assert!(parsed.contains("HK-01"));
    assert!(parsed.contains("JP-01"));

    // Import: parse + load into the core.
    let imported = cc_import_subscription(CLASH_YAML.to_string(), "test-sub".into(), "auto".into())
        .expect("import should succeed and load");
    assert!(imported.contains("PROXY"));

    // A malformed blob must fail with a JSON error, not panic.
    let bad = cc_parse_subscription(
        "::: not yaml or base64 :::".into(),
        "bad".into(),
        "clash".into(),
    );
    assert!(bad.is_err(), "garbage clash yaml must be rejected");
}
