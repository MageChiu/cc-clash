//! Controller integration test: drive the real Core over the Clash-compatible
//! HTTP API exactly as yacd/metacubexd would.

use std::sync::Arc;

use cc_contracts::profile::{
    DataPathMode, GeneralSettings, GroupKind, InboundConfig, Node, Profile, ProfileMeta,
    ProxyGroup, Rule, RuleKind,
};
use cc_contracts::sync::SyncMeta;
use cc_controller::Controller;
use cc_core_api::CoreApi;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn profile_with_group() -> Profile {
    let mut params = serde_json::Map::new();
    params.insert("cipher".into(), "aes-256-gcm".into());
    params.insert("password".into(), "pw".into());
    Profile {
        schema_version: cc_contracts::PROFILE_SCHEMA_VERSION,
        meta: ProfileMeta {
            id: "ctl".into(),
            name: "ctl".into(),
            created_at: 0,
            updated_at: 0,
            source: "test".into(),
        },
        sync: SyncMeta::new("ctl", 0),
        nodes: vec![
            Node {
                id: "n1".into(),
                name: "HK".into(),
                kind: "ss".into(),
                server: "127.0.0.1".into(),
                port: 1,
                params: params.clone(),
            },
            Node {
                id: "n2".into(),
                name: "US".into(),
                kind: "ss".into(),
                server: "127.0.0.1".into(),
                port: 2,
                params,
            },
        ],
        groups: vec![ProxyGroup {
            id: "PROXY".into(),
            name: "PROXY".into(),
            kind: GroupKind::Select,
            members: vec!["n1".into(), "n2".into()],
            test_url: None,
        }],
        rules: vec![Rule {
            kind: RuleKind::Match,
            value: String::new(),
            target: "PROXY".into(),
        }],
        dns: Default::default(),
        inbounds: vec![InboundConfig::Mixed {
            listen: "127.0.0.1".into(),
            port: 0,
        }],
        settings: GeneralSettings {
            mode: DataPathMode::SystemProxy,
            allow_lan: false,
            log_level: "info".into(),
        },
    }
}

/// Fire a raw HTTP request and return (status_line, body).
async fn http(
    addr: std::net::SocketAddr,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> (String, String) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let body = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut resp = Vec::new();
    s.read_to_end(&mut resp).await.unwrap();
    let text = String::from_utf8_lossy(&resp).to_string();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head.lines().next().unwrap_or("").to_string();
    (status, body.to_string())
}

#[tokio::test]
async fn controller_serves_clash_compatible_api() {
    let platform = Arc::new(cc_mock_platform::MockPlatform::full());
    let core = cc_core::new_core(platform);
    core.load_profile(profile_with_group()).await.unwrap();
    core.start().await.unwrap();

    let controller = Controller::serve("127.0.0.1:0", core.clone())
        .await
        .unwrap();
    let addr = controller.local_addr();

    // GET /version -> {"version":..,"meta":true}
    let (status, body) = http(addr, "GET", "/version", None).await;
    assert!(status.contains("200"), "version status: {status}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["meta"], serde_json::json!(true));

    // GET /proxies -> contains DIRECT, PROXY group with members
    let (status, body) = http(addr, "GET", "/proxies", None).await;
    assert!(status.contains("200"));
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let proxies = &v["proxies"];
    assert!(proxies.get("DIRECT").is_some());
    let group = &proxies["PROXY"];
    assert_eq!(group["type"], serde_json::json!("Selector"));
    assert_eq!(group["all"], serde_json::json!(["HK", "US"]));

    // PATCH /configs {"mode":"global"} then GET /configs echoes it back.
    let (status, _) = http(addr, "PATCH", "/configs", Some(r#"{"mode":"global"}"#)).await;
    assert!(status.contains("204"), "patch status: {status}");
    let (_, body) = http(addr, "GET", "/configs", None).await;
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["mode"], serde_json::json!("global"));
    assert_eq!(
        core.get_mode().await.unwrap(),
        cc_contracts::OutboundMode::Global
    );

    // PUT /proxies/PROXY {"name":"US"} selects the member.
    let (status, _) = http(addr, "PUT", "/proxies/PROXY", Some(r#"{"name":"US"}"#)).await;
    assert!(status.contains("204"), "select status: {status}");
    let (_, body) = http(addr, "GET", "/proxies/PROXY", None).await;
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["now"], serde_json::json!("US"));

    // GET /connections -> valid snapshot shape.
    let (status, body) = http(addr, "GET", "/connections", None).await;
    assert!(status.contains("200"));
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(v.get("connections").is_some());
    assert!(v.get("downloadTotal").is_some());
    assert!(v.get("uploadTotal").is_some());

    // GET /rules -> our single MATCH rule.
    let (status, body) = http(addr, "GET", "/rules", None).await;
    assert!(status.contains("200"));
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(v["rules"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["proxy"] == serde_json::json!("PROXY")));

    controller.stop();
    core.stop().await.unwrap();
}
