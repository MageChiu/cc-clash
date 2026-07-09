//! Trojan outbound (Outbound Agent).
//!
//! Trojan tunnels traffic inside a normal TLS connection and authenticates with
//! `hex(SHA224(password))`. The request that precedes the first payload byte is:
//!
//! ```text
//! request = hex(SHA224(password))        (56 lowercase hex bytes)
//!           CRLF
//!           CMD (1 byte, 0x01 = CONNECT)
//!           SOCKS5 address (ATYP + addr + 2-byte big-endian port)
//!           CRLF
//!           payload...
//! ```
//!
//! After the request header the stream is a transparent duplex relay, so the
//! TLS record layer provides the confidentiality — there is no additional
//! framing to strip on the read side.

use std::pin::Pin;
use std::task::{Context, Poll};

use async_trait::async_trait;
use cc_contracts::{CcError, CcResult, ErrorDomain};
use sha2::{Digest, Sha224};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;

use crate::{tls, BoxedStream, Outbound, Target};

const CRLF: [u8; 2] = [0x0D, 0x0A];
const CMD_CONNECT: u8 = 0x01;

/// A constructed Trojan outbound.
pub struct TrojanOutbound {
    server: String,
    port: u16,
    /// SNI to present in the TLS ClientHello (defaults to `server`).
    sni: String,
    skip_verify: bool,
    /// Precomputed lowercase hex of SHA224(password).
    password_hex: [u8; 56],
}

impl TrojanOutbound {
    pub fn new(
        server: &str,
        port: u16,
        password: &str,
        sni: Option<&str>,
        skip_verify: bool,
    ) -> Self {
        Self {
            server: server.to_string(),
            port,
            sni: sni.unwrap_or(server).to_string(),
            skip_verify,
            password_hex: sha224_hex(password.as_bytes()),
        }
    }
}

#[async_trait]
impl Outbound for TrojanOutbound {
    fn kind(&self) -> &str {
        "trojan"
    }

    async fn dial(&self, target: &Target) -> CcResult<BoxedStream> {
        let addr = format!("{}:{}", self.server, self.port);
        let tcp = TcpStream::connect(&addr).await.map_err(|e| {
            CcError::new(
                5030,
                ErrorDomain::Outbound,
                format!("trojan connect to {addr} failed: {e}"),
            )
            .retriable()
        })?;
        let _ = tcp.set_nodelay(true);
        let tls = tls::connect(tcp, &self.sni, self.skip_verify).await?;
        let header = build_request(&self.password_hex, &target.host, target.port);
        Ok(Box::new(TrojanStream::new(tls, header)))
    }
}

/// Lowercase hex of SHA224(input), Trojan's authentication token.
fn sha224_hex(input: &[u8]) -> [u8; 56] {
    let digest = Sha224::digest(input);
    let mut out = [0u8; 56];
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for (i, byte) in digest.iter().enumerate() {
        out[i * 2] = HEX[(byte >> 4) as usize];
        out[i * 2 + 1] = HEX[(byte & 0x0f) as usize];
    }
    out
}

/// Build the Trojan request header (everything before the relayed payload).
fn build_request(password_hex: &[u8; 56], host: &str, port: u16) -> Vec<u8> {
    let mut req = Vec::with_capacity(56 + 2 + 1 + host.len() + 4 + 2);
    req.extend_from_slice(password_hex);
    req.extend_from_slice(&CRLF);
    req.push(CMD_CONNECT);
    encode_socks_addr_into(&mut req, host, port);
    req.extend_from_slice(&CRLF);
    req
}

/// SOCKS5 address block: ATYP + addr + big-endian port.
fn encode_socks_addr_into(out: &mut Vec<u8>, host: &str, port: u16) {
    if let Ok(v4) = host.parse::<std::net::Ipv4Addr>() {
        out.push(0x01);
        out.extend_from_slice(&v4.octets());
    } else if let Ok(v6) = host.parse::<std::net::Ipv6Addr>() {
        out.push(0x04);
        out.extend_from_slice(&v6.octets());
    } else {
        out.push(0x03);
        out.push(host.len() as u8);
        out.extend_from_slice(host.as_bytes());
    }
    out.extend_from_slice(&port.to_be_bytes());
}

/// Wraps a TLS stream and prepends the Trojan request header on first write.
/// Reads pass through untouched (TLS provides confidentiality).
struct TrojanStream {
    inner: TlsStream<TcpStream>,
    header: Vec<u8>,
    header_sent: bool,
}

impl TrojanStream {
    fn new(inner: TlsStream<TcpStream>, header: Vec<u8>) -> Self {
        Self {
            inner,
            header,
            header_sent: false,
        }
    }
}

impl AsyncRead for TrojanStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for TrojanStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        // On the first write, prepend the request header so it shares the first
        // TLS record with the initial payload (matches reference clients).
        if !self.header_sent {
            let mut framed = std::mem::take(&mut self.header);
            framed.extend_from_slice(buf);
            match Pin::new(&mut self.inner).poll_write(cx, &framed) {
                Poll::Ready(Ok(n)) => {
                    let header_len = framed.len() - buf.len();
                    if n < header_len {
                        // Partial header write: restore what wasn't sent and
                        // report zero payload consumed.
                        self.header = framed[n..header_len].to_vec();
                        return Poll::Ready(Ok(0));
                    }
                    self.header_sent = true;
                    Poll::Ready(Ok(n - header_len))
                }
                Poll::Ready(Err(e)) => {
                    self.header = framed[..framed.len() - buf.len()].to_vec();
                    Poll::Ready(Err(e))
                }
                Poll::Pending => {
                    self.header = framed[..framed.len() - buf.len()].to_vec();
                    Poll::Pending
                }
            }
        } else {
            Pin::new(&mut self.inner).poll_write(cx, buf)
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha224_hex_matches_known_vector() {
        // SHA224("") = d14a028c2a3a2bc9476102bb288234c415a2b01f828ea62ac5b3e42f
        let hex = sha224_hex(b"");
        assert_eq!(
            std::str::from_utf8(&hex).unwrap(),
            "d14a028c2a3a2bc9476102bb288234c415a2b01f828ea62ac5b3e42f"
        );
    }

    #[test]
    fn request_layout_is_correct() {
        let pw = sha224_hex(b"secret");
        let req = build_request(&pw, "example.com", 443);
        assert_eq!(&req[..56], &pw);
        assert_eq!(&req[56..58], &CRLF);
        assert_eq!(req[58], CMD_CONNECT);
        assert_eq!(req[59], 0x03); // domain atyp
        assert_eq!(req[60] as usize, "example.com".len());
        // trailing CRLF
        assert_eq!(&req[req.len() - 2..], &CRLF);
    }
}
