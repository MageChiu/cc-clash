//! END-TO-END PROOF: real bytes flow through the running proxy.
//!
//! This is the test that answers "does it actually proxy traffic?". It:
//!   1. starts a real TCP echo server on an ephemeral port,
//!   2. builds a real `Core` with a mixed inbound bound to port 0,
//!   3. `start()`s it — which really binds the listener and runs the engine,
//!   4. connects a real SOCKS5 client to the proxy and CONNECTs to the echo
//!      server via a `DIRECT` rule,
//!   5. sends bytes and asserts the echo comes back through the proxy.
//!
//! No mocks in the data path — this exercises inbound handshake -> router ->
//! direct outbound -> bidirectional copy.

use std::sync::Arc;

use cc_contracts::profile::{
    DataPathMode, GeneralSettings, InboundConfig, Profile, ProfileMeta, Rule, RuleKind,
};
use cc_contracts::sync::SyncMeta;
use cc_core_api::CoreApi;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Minimal TCP echo server. Returns its bound address.
async fn start_echo_server() -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let (mut sock, _) = match listener.accept().await {
                Ok(v) => v,
                Err(_) => break,
            };
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                loop {
                    match sock.read(&mut buf).await {
                        Ok(0) => break,
                        Ok(n) => {
                            if sock.write_all(&buf[..n]).await.is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
            });
        }
    });
    addr
}

/// A profile with a mixed inbound on port 0 and a default DIRECT rule.
fn direct_profile() -> Profile {
    Profile {
        schema_version: cc_contracts::PROFILE_SCHEMA_VERSION,
        meta: ProfileMeta {
            id: "e2e".into(),
            name: "e2e".into(),
            created_at: 0,
            updated_at: 0,
            source: "test".into(),
        },
        sync: SyncMeta::new("e2e", 0),
        nodes: vec![],
        groups: vec![],
        rules: vec![Rule {
            kind: RuleKind::Match,
            value: String::new(),
            target: "DIRECT".into(),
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

/// Perform a SOCKS5 no-auth CONNECT to `target` through the proxy at `proxy`.
async fn socks5_connect(proxy: std::net::SocketAddr, host: &str, port: u16) -> TcpStream {
    let mut s = TcpStream::connect(proxy).await.unwrap();
    // greeting: VER=5, NMETHODS=1, METHOD=0 (no auth)
    s.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
    let mut resp = [0u8; 2];
    s.read_exact(&mut resp).await.unwrap();
    assert_eq!(resp, [0x05, 0x00], "server must select no-auth");
    // request: VER CMD RSV ATYP(domain) LEN host port
    let mut req = vec![0x05, 0x01, 0x00, 0x03, host.len() as u8];
    req.extend_from_slice(host.as_bytes());
    req.extend_from_slice(&port.to_be_bytes());
    s.write_all(&req).await.unwrap();
    // reply: VER REP RSV ATYP + bound addr(4) + port(2) = 10 bytes for atyp=1
    let mut rep = [0u8; 10];
    s.read_exact(&mut rep).await.unwrap();
    assert_eq!(rep[0], 0x05);
    assert_eq!(rep[1], 0x00, "socks5 CONNECT must succeed");
    s
}

#[tokio::test]
async fn real_bytes_flow_through_the_proxy_via_socks5() {
    let echo = start_echo_server().await;

    let platform = Arc::new(cc_mock_platform::MockPlatform::full());
    let core = cc_core::new_core(platform);
    core.load_profile(direct_profile()).await.expect("load");
    core.start().await.expect("start");

    let proxy = core
        .listen_addr()
        .await
        .expect("engine should be bound after start");

    // Connect through the proxy to the echo server.
    let mut conn = socks5_connect(proxy, "127.0.0.1", echo.port()).await;

    // Send real bytes and verify they come back through the proxy.
    let payload = b"hello through the proxy!";
    conn.write_all(payload).await.unwrap();
    let mut got = vec![0u8; payload.len()];
    conn.read_exact(&mut got).await.unwrap();
    assert_eq!(&got, payload, "echoed bytes must match through the proxy");

    // A second write to prove the tunnel stays open and bidirectional.
    let payload2 = b"second message";
    conn.write_all(payload2).await.unwrap();
    let mut got2 = vec![0u8; payload2.len()];
    conn.read_exact(&mut got2).await.unwrap();
    assert_eq!(&got2, payload2);

    core.stop().await.expect("stop");
}

#[tokio::test]
async fn reject_rule_blocks_the_connection() {
    let echo = start_echo_server().await;

    let mut profile = direct_profile();
    profile.rules = vec![Rule {
        kind: RuleKind::Match,
        value: String::new(),
        target: "REJECT".into(),
    }];

    let platform = Arc::new(cc_mock_platform::MockPlatform::full());
    let core = cc_core::new_core(platform);
    core.load_profile(profile).await.expect("load");
    core.start().await.expect("start");
    let proxy = core.listen_addr().await.expect("bound");

    // SOCKS5 handshake succeeds (inbound accepts), but the relay is rejected by
    // policy, so the tunneled connection yields no echo — the read returns EOF.
    let mut conn = socks5_connect(proxy, "127.0.0.1", echo.port()).await;
    conn.write_all(b"blocked?").await.unwrap();
    let mut buf = [0u8; 8];
    let n = conn.read(&mut buf).await.unwrap_or(0);
    assert_eq!(n, 0, "rejected connection must not echo any bytes");

    core.stop().await.expect("stop");
}
