//! END-TO-END PROOF: a real Trojan client handshake over real TLS.
//!
//! This spins up a self-signed TLS server (rustls + rcgen), makes it speak the
//! server side of the Trojan protocol (validate the SHA224 token, parse the
//! SOCKS5 target address, then echo), and drives it with the real
//! `TrojanOutbound`. It proves: TLS handshake succeeds, the auth token is
//! `hex(SHA224(password))`, the request framing (CRLF/CMD/addr/CRLF) is correct,
//! and bytes relay bidirectionally after the header.

use std::sync::Arc;

use cc_outbound::trojan::TrojanOutbound;
use cc_outbound::{Outbound, Target};
use sha2::{Digest, Sha224};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::TlsAcceptor;

const PASSWORD: &str = "correct horse battery staple";

fn expected_token() -> Vec<u8> {
    let digest = Sha224::digest(PASSWORD.as_bytes());
    let mut hex = Vec::with_capacity(56);
    for byte in digest.iter() {
        hex.extend_from_slice(format!("{byte:02x}").as_bytes());
    }
    hex
}

/// Start a TLS server that speaks the Trojan server side and echoes payload.
/// Returns (addr, sni) — the SNI the client must present.
async fn start_trojan_tls_server() -> (std::net::SocketAddr, String) {
    let sni = "trojan.test".to_string();
    let cert = rcgen::generate_simple_self_signed(vec![sni.clone()]).unwrap();
    let cert_der = CertificateDer::from(cert.cert.der().to_vec());
    let key_der = PrivateKeyDer::try_from(cert.key_pair.serialize_der()).unwrap();

    let config = ServerConfig::builder_with_provider(Arc::new(
        tokio_rustls::rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(vec![cert_der], key_der)
    .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(config));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let token = expected_token();

    tokio::spawn(async move {
        loop {
            let (tcp, _) = match listener.accept().await {
                Ok(v) => v,
                Err(_) => break,
            };
            let acceptor = acceptor.clone();
            let token = token.clone();
            tokio::spawn(async move {
                let mut tls = match acceptor.accept(tcp).await {
                    Ok(s) => s,
                    Err(_) => return,
                };

                // Read the Trojan request header: token(56) CRLF CMD addr CRLF.
                let mut got_token = [0u8; 56];
                if tls.read_exact(&mut got_token).await.is_err() {
                    return;
                }
                assert_eq!(&got_token[..], &token[..], "trojan auth token mismatch");

                let mut crlf = [0u8; 2];
                tls.read_exact(&mut crlf).await.unwrap();
                assert_eq!(crlf, [0x0D, 0x0A]);

                let cmd = tls.read_u8().await.unwrap();
                assert_eq!(cmd, 0x01, "expected CONNECT");

                // Parse SOCKS5 address (atyp + addr + port).
                let atyp = tls.read_u8().await.unwrap();
                let _host = match atyp {
                    0x01 => {
                        let mut a = [0u8; 4];
                        tls.read_exact(&mut a).await.unwrap();
                        std::net::Ipv4Addr::from(a).to_string()
                    }
                    0x03 => {
                        let len = tls.read_u8().await.unwrap();
                        let mut d = vec![0u8; len as usize];
                        tls.read_exact(&mut d).await.unwrap();
                        String::from_utf8(d).unwrap()
                    }
                    0x04 => {
                        let mut a = [0u8; 16];
                        tls.read_exact(&mut a).await.unwrap();
                        std::net::Ipv6Addr::from(a).to_string()
                    }
                    _ => return,
                };
                let _port = tls.read_u16().await.unwrap();

                let mut crlf2 = [0u8; 2];
                tls.read_exact(&mut crlf2).await.unwrap();
                assert_eq!(crlf2, [0x0D, 0x0A]);

                // Echo any payload that follows.
                let mut buf = [0u8; 4096];
                loop {
                    match tls.read(&mut buf).await {
                        Ok(0) => break,
                        Ok(n) => {
                            if tls.write_all(&buf[..n]).await.is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
            });
        }
    });

    (addr, sni)
}

#[tokio::test]
async fn trojan_handshake_and_relay_over_real_tls() {
    let (addr, sni) = start_trojan_tls_server().await;

    // skip_verify=true because the server uses a self-signed cert.
    let outbound = TrojanOutbound::new(
        &addr.ip().to_string(),
        addr.port(),
        PASSWORD,
        Some(&sni),
        true,
    );

    let mut stream = outbound
        .dial(&Target::new("example.com", 443))
        .await
        .expect("trojan dial should succeed over TLS");

    // The request header is flushed lazily on the first write. Send payload.
    let payload = b"hello trojan tunnel";
    stream.write_all(payload).await.unwrap();
    stream.flush().await.unwrap();

    let mut got = vec![0u8; payload.len()];
    stream.read_exact(&mut got).await.unwrap();
    assert_eq!(
        &got, payload,
        "payload must round-trip through the trojan tunnel"
    );

    // A second exchange proves the tunnel stays open after the header.
    let payload2 = b"second";
    stream.write_all(payload2).await.unwrap();
    stream.flush().await.unwrap();
    let mut got2 = vec![0u8; payload2.len()];
    stream.read_exact(&mut got2).await.unwrap();
    assert_eq!(&got2, payload2);
}

#[tokio::test]
async fn trojan_rejects_wrong_sni() {
    let (addr, _sni) = start_trojan_tls_server().await;
    // Present a bogus SNI while still verifying: the handshake must fail.
    let outbound = TrojanOutbound::new(
        &addr.ip().to_string(),
        addr.port(),
        PASSWORD,
        Some("wrong.example"),
        false, // verify certificate -> self-signed cert is rejected
    );
    let result = outbound.dial(&Target::new("example.com", 443)).await;
    assert!(
        result.is_err(),
        "verifying TLS must reject the self-signed cert"
    );
}
