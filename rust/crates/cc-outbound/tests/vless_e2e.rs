//! END-TO-END PROOF: a real VLESS client request/response over plain TCP.
//!
//! Runs a server that speaks the VLESS server side (validate version + UUID,
//! parse the VLESS address block, emit the 2-byte response header, then echo)
//! and drives it with the real `VlessOutbound` (TLS disabled so the framing is
//! tested directly). Proves: version byte, UUID, addon length, CMD, port, ATYP
//! and address framing are correct, and that the client strips the response
//! header before yielding payload.

use cc_outbound::vless::VlessOutbound;
use cc_outbound::{Outbound, Target};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const UUID: &str = "b831381d-6324-4d53-ad4f-8cda48b30811";

fn uuid_bytes() -> [u8; 16] {
    let hex: String = UUID.chars().filter(|c| *c != '-').collect();
    let mut out = [0u8; 16];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap();
    }
    out
}

/// Start a plain-TCP server speaking the VLESS server side; echoes payload.
async fn start_vless_server() -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let uuid = uuid_bytes();

    tokio::spawn(async move {
        loop {
            let (mut sock, _) = match listener.accept().await {
                Ok(v) => v,
                Err(_) => break,
            };
            let uuid = uuid;
            tokio::spawn(async move {
                // version(1) + uuid(16) + addon_len(1)
                let ver = sock.read_u8().await.unwrap();
                assert_eq!(ver, 0x00, "vless version");
                let mut got_uuid = [0u8; 16];
                sock.read_exact(&mut got_uuid).await.unwrap();
                assert_eq!(got_uuid, uuid, "vless uuid mismatch");
                let addon_len = sock.read_u8().await.unwrap();
                if addon_len > 0 {
                    let mut skip = vec![0u8; addon_len as usize];
                    sock.read_exact(&mut skip).await.unwrap();
                }
                // cmd(1) + port(2) + atyp(1) + addr
                let cmd = sock.read_u8().await.unwrap();
                assert_eq!(cmd, 0x01, "vless CMD TCP");
                let _port = sock.read_u16().await.unwrap();
                let atyp = sock.read_u8().await.unwrap();
                match atyp {
                    0x01 => {
                        let mut a = [0u8; 4];
                        sock.read_exact(&mut a).await.unwrap();
                    }
                    0x02 => {
                        let len = sock.read_u8().await.unwrap();
                        let mut d = vec![0u8; len as usize];
                        sock.read_exact(&mut d).await.unwrap();
                    }
                    0x03 => {
                        let mut a = [0u8; 16];
                        sock.read_exact(&mut a).await.unwrap();
                    }
                    _ => return,
                }

                // Emit the VLESS response header: version + addon_len(0).
                sock.write_all(&[0x00, 0x00]).await.unwrap();

                // Echo payload.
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

#[tokio::test]
async fn vless_request_and_relay_over_tcp() {
    let addr = start_vless_server().await;

    let outbound = VlessOutbound::new(
        &addr.ip().to_string(),
        addr.port(),
        UUID,
        false, // TLS disabled: test the framing directly
        None,
        false,
    )
    .unwrap();

    let mut stream = outbound
        .dial(&Target::new("example.com", 443))
        .await
        .expect("vless dial should succeed");

    let payload = b"hello vless tunnel";
    stream.write_all(payload).await.unwrap();
    stream.flush().await.unwrap();

    let mut got = vec![0u8; payload.len()];
    stream.read_exact(&mut got).await.unwrap();
    assert_eq!(
        &got, payload,
        "payload must round-trip (response header stripped)"
    );

    // Second exchange proves the stream stays transparent after the header.
    let payload2 = b"again";
    stream.write_all(payload2).await.unwrap();
    stream.flush().await.unwrap();
    let mut got2 = vec![0u8; payload2.len()];
    stream.read_exact(&mut got2).await.unwrap();
    assert_eq!(&got2, payload2);
}

#[tokio::test]
async fn vless_rejects_bad_uuid() {
    let err = VlessOutbound::new("127.0.0.1", 443, "not-a-uuid", false, None, false);
    assert!(
        err.is_err(),
        "malformed uuid must be rejected at construction"
    );
}
