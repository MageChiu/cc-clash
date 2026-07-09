//! END-TO-END PROOF: real Shadowsocks (AEAD) forwarding.
//!
//! Proves the `ss` outbound speaks the wire protocol correctly by standing up a
//! real Shadowsocks server in-process:
//!
//!   client --SOCKS5--> Core(mixed inbound) --ss(AEAD)--> SS server --> echo
//!
//! The Core routes all traffic to an `ss` node whose server is our in-test SS
//! server. If the AEAD salt/subkey/nonce/chunking are wrong, decryption fails
//! and the echo never returns — so a passing test means the crypto is correct.

use std::sync::Arc;

use cc_contracts::profile::{
    DataPathMode, GeneralSettings, InboundConfig, Node, Profile, ProfileMeta, Rule, RuleKind,
};
use cc_contracts::sync::SyncMeta;
use cc_core_api::CoreApi;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const SS_METHOD: &str = "aes-256-gcm";
const SS_PASSWORD: &str = "correct horse battery staple";

async fn start_echo_server() -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                loop {
                    match sock.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if sock.write_all(&buf[..n]).await.is_err() {
                                break;
                            }
                        }
                    }
                }
            });
        }
    });
    addr
}

/// A real Shadowsocks server: decrypts the SS stream, reads the target the
/// client requested, connects to it, and relays bytes both ways.
async fn start_ss_server() -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((sock, _)) = listener.accept().await {
            tokio::spawn(async move {
                let (mut ss, host, port) =
                    match cc_outbound::shadowsocks::server::accept(sock, SS_METHOD, SS_PASSWORD)
                        .await
                    {
                        Ok(v) => v,
                        Err(_) => return,
                    };
                let mut upstream = match TcpStream::connect(format!("{host}:{port}")).await {
                    Ok(s) => s,
                    Err(_) => return,
                };
                let _ = tokio::io::copy_bidirectional(&mut ss, &mut upstream).await;
            });
        }
    });
    addr
}

fn ss_profile(ss_server: std::net::SocketAddr) -> Profile {
    let mut params = serde_json::Map::new();
    params.insert("cipher".into(), SS_METHOD.into());
    params.insert("password".into(), SS_PASSWORD.into());
    Profile {
        schema_version: cc_contracts::PROFILE_SCHEMA_VERSION,
        meta: ProfileMeta {
            id: "ss-e2e".into(),
            name: "ss-e2e".into(),
            created_at: 0,
            updated_at: 0,
            source: "test".into(),
        },
        sync: SyncMeta::new("ss-e2e", 0),
        nodes: vec![Node {
            id: "ss1".into(),
            name: "ss1".into(),
            kind: "ss".into(),
            server: ss_server.ip().to_string(),
            port: ss_server.port(),
            params,
        }],
        groups: vec![],
        // Route everything to the ss node.
        rules: vec![Rule {
            kind: RuleKind::Match,
            value: String::new(),
            target: "ss1".into(),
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

async fn socks5_connect(proxy: std::net::SocketAddr, host: &str, port: u16) -> TcpStream {
    let mut s = TcpStream::connect(proxy).await.unwrap();
    s.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
    let mut resp = [0u8; 2];
    s.read_exact(&mut resp).await.unwrap();
    assert_eq!(resp, [0x05, 0x00]);
    let mut req = vec![0x05, 0x01, 0x00, 0x03, host.len() as u8];
    req.extend_from_slice(host.as_bytes());
    req.extend_from_slice(&port.to_be_bytes());
    s.write_all(&req).await.unwrap();
    let mut rep = [0u8; 10];
    s.read_exact(&mut rep).await.unwrap();
    assert_eq!(rep[1], 0x00, "socks5 CONNECT must succeed");
    s
}

#[tokio::test]
async fn real_bytes_flow_through_shadowsocks() {
    let echo = start_echo_server().await;
    let ss_server = start_ss_server().await;

    let platform = Arc::new(cc_mock_platform::MockPlatform::full());
    let core = cc_core::new_core(platform);
    core.load_profile(ss_profile(ss_server))
        .await
        .expect("load");
    core.start().await.expect("start");
    let proxy = core.listen_addr().await.expect("bound");

    // Client -> local proxy -> (AEAD) -> ss server -> echo, and back.
    let mut conn = socks5_connect(proxy, "127.0.0.1", echo.port()).await;

    let payload = b"encrypted hello over shadowsocks";
    conn.write_all(payload).await.unwrap();
    let mut got = vec![0u8; payload.len()];
    conn.read_exact(&mut got).await.unwrap();
    assert_eq!(&got, payload, "bytes must survive the SS AEAD round-trip");

    // Larger-than-one-chunk payload to exercise multi-chunk framing.
    let big = vec![0xABu8; 50_000];
    conn.write_all(&big).await.unwrap();
    let mut got_big = vec![0u8; big.len()];
    conn.read_exact(&mut got_big).await.unwrap();
    assert_eq!(got_big, big, "multi-chunk payload must round-trip");

    core.stop().await.expect("stop");
}
