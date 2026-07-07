//! VLESS outbound (Outbound Agent).
//!
//! VLESS is a stateless, encryption-free protocol (confidentiality comes from
//! the TLS transport). The client request that precedes the first payload byte:
//!
//! ```text
//! request = 0x00                         (protocol version)
//!           UUID (16 bytes)
//!           addon_len (1 byte) + addons   (usually 0)
//!           CMD (1 byte, 0x01 = TCP)
//!           port (2 bytes, big-endian)
//!           ATYP (1 byte: 1=IPv4, 2=domain, 3=IPv6)
//!           address
//!           payload...
//! ```
//!
//! Note VLESS ATYP values differ from SOCKS5 (2 = domain here, not 3). The
//! server replies with a short response header before its payload:
//!
//! ```text
//! response = version (1 byte) + addon_len (1 byte) + addons
//! ```
//!
//! which we strip on the read side; everything after is transparent bytes.

use std::pin::Pin;
use std::task::{Context, Poll};

use async_trait::async_trait;
use cc_contracts::{CcError, CcResult, ErrorDomain};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;

use crate::{tls, BoxedStream, Outbound, Target};

const VERSION: u8 = 0x00;
const CMD_TCP: u8 = 0x01;

/// A constructed VLESS outbound.
pub struct VlessOutbound {
    server: String,
    port: u16,
    uuid: [u8; 16],
    /// Whether to wrap the TCP connection in TLS (`security: tls`).
    tls_enabled: bool,
    sni: String,
    skip_verify: bool,
}

impl VlessOutbound {
    pub fn new(
        server: &str,
        port: u16,
        uuid: &str,
        tls_enabled: bool,
        sni: Option<&str>,
        skip_verify: bool,
    ) -> CcResult<Self> {
        Ok(Self {
            server: server.to_string(),
            port,
            uuid: parse_uuid(uuid)?,
            tls_enabled,
            sni: sni.unwrap_or(server).to_string(),
            skip_verify,
        })
    }
}

#[async_trait]
impl Outbound for VlessOutbound {
    fn kind(&self) -> &str {
        "vless"
    }

    async fn dial(&self, target: &Target) -> CcResult<BoxedStream> {
        let addr = format!("{}:{}", self.server, self.port);
        let tcp = TcpStream::connect(&addr).await.map_err(|e| {
            CcError::new(
                5050,
                ErrorDomain::Outbound,
                format!("vless connect to {addr} failed: {e}"),
            )
            .retriable()
        })?;
        let _ = tcp.set_nodelay(true);
        let header = build_request(&self.uuid, &target.host, target.port);
        if self.tls_enabled {
            let tls = tls::connect(tcp, &self.sni, self.skip_verify).await?;
            Ok(Box::new(VlessStream::new(
                Transport::Tls(Box::new(tls)),
                header,
            )))
        } else {
            Ok(Box::new(VlessStream::new(Transport::Plain(tcp), header)))
        }
    }
}

/// Parse a canonical UUID string into 16 bytes.
fn parse_uuid(s: &str) -> CcResult<[u8; 16]> {
    let hex: String = s.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 {
        return Err(CcError::new(
            5051,
            ErrorDomain::Outbound,
            format!("invalid vless uuid: {s}"),
        ));
    }
    let mut out = [0u8; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(|_| {
            CcError::new(
                5051,
                ErrorDomain::Outbound,
                format!("invalid vless uuid: {s}"),
            )
        })?;
    }
    Ok(out)
}

/// Build the VLESS request header (everything before the relayed payload).
fn build_request(uuid: &[u8; 16], host: &str, port: u16) -> Vec<u8> {
    let mut req = Vec::with_capacity(1 + 16 + 1 + 1 + 2 + 1 + host.len() + 2);
    req.push(VERSION);
    req.extend_from_slice(uuid);
    req.push(0); // addon length
    req.push(CMD_TCP);
    req.extend_from_slice(&port.to_be_bytes());
    // VLESS address block (ATYP differs from SOCKS5: 2 == domain).
    if let Ok(v4) = host.parse::<std::net::Ipv4Addr>() {
        req.push(0x01);
        req.extend_from_slice(&v4.octets());
    } else if let Ok(v6) = host.parse::<std::net::Ipv6Addr>() {
        req.push(0x03);
        req.extend_from_slice(&v6.octets());
    } else {
        req.push(0x02);
        req.push(host.len() as u8);
        req.extend_from_slice(host.as_bytes());
    }
    req
}

/// The underlying transport, TLS or plain TCP.
enum Transport {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}

impl AsyncRead for Transport {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Transport::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Transport::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Transport {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Transport::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Transport::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Transport::Plain(s) => Pin::new(s).poll_flush(cx),
            Transport::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Transport::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Transport::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }
}

/// Wraps a transport: prepends the request header on first write, and strips
/// the VLESS response header (version + addon) before yielding payload.
struct VlessStream {
    inner: Transport,
    header: Vec<u8>,
    header_sent: bool,
    resp_parsed: bool,
    resp_buf: Vec<u8>,
}

impl VlessStream {
    fn new(inner: Transport, header: Vec<u8>) -> Self {
        Self {
            inner,
            header,
            header_sent: false,
            resp_parsed: false,
            resp_buf: Vec::new(),
        }
    }
}

impl AsyncRead for VlessStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        // Strip the response header (version + addon_len + addons) before
        // yielding any payload. Bytes read past the header are buffered in
        // `resp_buf` and drained on subsequent reads.
        while !self.resp_parsed {
            let mut tmp = [0u8; 4096];
            let mut rb = ReadBuf::new(&mut tmp);
            match Pin::new(&mut self.inner).poll_read(cx, &mut rb) {
                Poll::Ready(Ok(())) => {
                    let filled = rb.filled();
                    if filled.is_empty() {
                        return Poll::Ready(Ok(())); // EOF before response header
                    }
                    self.resp_buf.extend_from_slice(filled);
                    if self.resp_buf.len() >= 2 {
                        let need = 2 + self.resp_buf[1] as usize;
                        if self.resp_buf.len() >= need {
                            // Keep only the payload that trailed the header.
                            let payload = self.resp_buf.split_off(need);
                            self.resp_buf = payload;
                            self.resp_parsed = true;
                        }
                    }
                }
                Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                Poll::Pending => return Poll::Pending,
            }
        }

        // Drain any payload buffered while parsing the response header.
        if !self.resp_buf.is_empty() {
            let n = self.resp_buf.len().min(buf.remaining());
            buf.put_slice(&self.resp_buf[..n]);
            self.resp_buf.drain(..n);
            return Poll::Ready(Ok(()));
        }

        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for VlessStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        if !self.header_sent {
            let mut framed = std::mem::take(&mut self.header);
            let header_len = framed.len();
            framed.extend_from_slice(buf);
            match Pin::new(&mut self.inner).poll_write(cx, &framed) {
                Poll::Ready(Ok(n)) => {
                    if n < header_len {
                        self.header = framed[n..header_len].to_vec();
                        return Poll::Ready(Ok(0));
                    }
                    self.header_sent = true;
                    Poll::Ready(Ok(n - header_len))
                }
                Poll::Ready(Err(e)) => {
                    self.header = framed[..header_len].to_vec();
                    Poll::Ready(Err(e))
                }
                Poll::Pending => {
                    self.header = framed[..header_len].to_vec();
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
    fn parse_uuid_roundtrip() {
        let u = parse_uuid("b831381d-6324-4d53-ad4f-8cda48b30811").unwrap();
        assert_eq!(u[0], 0xb8);
        assert_eq!(u[15], 0x11);
    }

    #[test]
    fn request_layout_domain() {
        let uuid = parse_uuid("00000000-0000-0000-0000-000000000000").unwrap();
        let req = build_request(&uuid, "example.com", 443);
        assert_eq!(req[0], VERSION);
        assert_eq!(&req[1..17], &uuid);
        assert_eq!(req[17], 0); // addon len
        assert_eq!(req[18], CMD_TCP);
        assert_eq!(&req[19..21], &443u16.to_be_bytes());
        assert_eq!(req[21], 0x02); // domain atyp
        assert_eq!(req[22] as usize, "example.com".len());
    }

    #[test]
    fn request_layout_ipv4() {
        let uuid = parse_uuid("00000000-0000-0000-0000-000000000000").unwrap();
        let req = build_request(&uuid, "1.2.3.4", 80);
        assert_eq!(req[21], 0x01); // ipv4 atyp
        assert_eq!(&req[22..26], &[1, 2, 3, 4]);
    }
}
