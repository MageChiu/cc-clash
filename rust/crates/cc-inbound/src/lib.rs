//! Inbound listeners and TUN stack entry (ARCHITECTURE.md §9, Inbound Agent).
//!
//! The real data path: [`MixedListener`] binds a TCP socket and speaks both
//! SOCKS5 (no-auth CONNECT) and HTTP (CONNECT tunneling + absolute-URI forward
//! proxying). [`handshake`] detects the protocol, negotiates it, and yields an
//! [`AcceptedConn`] carrying the parsed [`Session`], the client stream, and any
//! request bytes that must be replayed to the outbound. The engine then routes
//! the session, dials an outbound, and splices the two streams.

use std::net::SocketAddr;

use async_trait::async_trait;
use cc_contracts::{CcError, CcResult, ErrorDomain};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A connection request entering the core, awaiting a routing decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub dst_host: String,
    pub dst_port: u16,
    /// Source protocol: "socks5", "http-connect", "http".
    pub inbound: String,
}

/// A fully negotiated client connection ready to be relayed.
pub struct AcceptedConn {
    pub session: Session,
    /// The client-side TCP stream, post-handshake.
    pub stream: TcpStream,
    /// Bytes already read from the client that must be written to the outbound
    /// before relaying begins (non-empty only for plain HTTP forward proxying).
    pub prefix: Vec<u8>,
}

/// The mixed HTTP + SOCKS5 listener.
pub struct MixedListener {
    listener: TcpListener,
    local: SocketAddr,
}

impl MixedListener {
    /// Bind the listener. `addr` like "127.0.0.1:7890".
    pub async fn bind(addr: &str) -> CcResult<Self> {
        let listener = TcpListener::bind(addr).await.map_err(|e| {
            CcError::new(
                4001,
                ErrorDomain::Inbound,
                format!("bind {addr} failed: {e}"),
            )
        })?;
        let local = listener.local_addr().map_err(|e| {
            CcError::new(
                4002,
                ErrorDomain::Inbound,
                format!("local_addr failed: {e}"),
            )
        })?;
        Ok(Self { listener, local })
    }

    /// The actual bound address (useful when binding to port 0).
    pub fn local_addr(&self) -> SocketAddr {
        self.local
    }

    /// Accept the next raw client connection.
    pub async fn accept(&self) -> CcResult<(TcpStream, SocketAddr)> {
        self.listener
            .accept()
            .await
            .map_err(|e| CcError::new(4003, ErrorDomain::Inbound, format!("accept failed: {e}")))
    }
}

/// Detect the protocol on `stream` and negotiate it, returning the session and
/// the stream ready to relay.
pub async fn handshake(mut stream: TcpStream) -> CcResult<AcceptedConn> {
    let mut first = [0u8; 1];
    let n = stream
        .read(&mut first)
        .await
        .map_err(|e| CcError::new(4010, ErrorDomain::Inbound, format!("read failed: {e}")))?;
    if n == 0 {
        return Err(CcError::new(
            4011,
            ErrorDomain::Inbound,
            "client closed before handshake",
        ));
    }
    if first[0] == 0x05 {
        socks5_handshake(stream).await
    } else {
        http_handshake(stream, first[0]).await
    }
}

/// SOCKS5 no-auth CONNECT (RFC 1928).
async fn socks5_handshake(mut stream: TcpStream) -> CcResult<AcceptedConn> {
    // We already consumed VER (0x05). Read NMETHODS + methods.
    let nmethods = stream.read_u8().await.map_err(inbound_io)?;
    let mut methods = vec![0u8; nmethods as usize];
    stream.read_exact(&mut methods).await.map_err(inbound_io)?;
    // Reply: no authentication required.
    stream.write_all(&[0x05, 0x00]).await.map_err(inbound_io)?;

    // Request: VER CMD RSV ATYP DST.ADDR DST.PORT
    let mut head = [0u8; 4];
    stream.read_exact(&mut head).await.map_err(inbound_io)?;
    if head[0] != 0x05 {
        return Err(CcError::new(
            4020,
            ErrorDomain::Inbound,
            "bad socks5 version in request",
        ));
    }
    if head[1] != 0x01 {
        // Only CONNECT is supported; reply command-not-supported.
        let _ = stream
            .write_all(&[0x05, 0x07, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
            .await;
        return Err(CcError::new(
            4021,
            ErrorDomain::Inbound,
            "only CONNECT is supported",
        ));
    }
    let atyp = head[3];
    let host = match atyp {
        0x01 => {
            let mut a = [0u8; 4];
            stream.read_exact(&mut a).await.map_err(inbound_io)?;
            std::net::Ipv4Addr::from(a).to_string()
        }
        0x03 => {
            let len = stream.read_u8().await.map_err(inbound_io)?;
            let mut d = vec![0u8; len as usize];
            stream.read_exact(&mut d).await.map_err(inbound_io)?;
            String::from_utf8(d)
                .map_err(|_| CcError::new(4022, ErrorDomain::Inbound, "invalid domain in socks5"))?
        }
        0x04 => {
            let mut a = [0u8; 16];
            stream.read_exact(&mut a).await.map_err(inbound_io)?;
            std::net::Ipv6Addr::from(a).to_string()
        }
        _ => {
            let _ = stream
                .write_all(&[0x05, 0x08, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                .await;
            return Err(CcError::new(
                4023,
                ErrorDomain::Inbound,
                "unknown socks5 atyp",
            ));
        }
    };
    let port = stream.read_u16().await.map_err(inbound_io)?;

    // Success reply with a zero bind address.
    stream
        .write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
        .await
        .map_err(inbound_io)?;

    Ok(AcceptedConn {
        session: Session {
            dst_host: host,
            dst_port: port,
            inbound: "socks5".into(),
        },
        stream,
        prefix: Vec::new(),
    })
}

/// HTTP proxy: CONNECT tunneling, or absolute-URI forward proxying.
async fn http_handshake(mut stream: TcpStream, first_byte: u8) -> CcResult<AcceptedConn> {
    // Read the full header block: first_byte + everything up to CRLFCRLF.
    let mut buf = vec![first_byte];
    let mut tmp = [0u8; 1024];
    loop {
        if find_headers_end(&buf).is_some() {
            break;
        }
        if buf.len() > 64 * 1024 {
            return Err(CcError::new(
                4030,
                ErrorDomain::Inbound,
                "http header too large",
            ));
        }
        let n = stream.read(&mut tmp).await.map_err(inbound_io)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let headers_end = find_headers_end(&buf)
        .ok_or_else(|| CcError::new(4031, ErrorDomain::Inbound, "incomplete http request"))?;
    let head_str = String::from_utf8_lossy(&buf[..headers_end]).to_string();
    let mut lines = head_str.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| CcError::new(4032, ErrorDomain::Inbound, "empty http request line"))?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let uri = parts.next().unwrap_or("");
    let version = parts.next().unwrap_or("HTTP/1.1");

    if method.eq_ignore_ascii_case("CONNECT") {
        // uri is authority-form "host:port".
        let (host, port) = split_host_port(uri, 443)?;
        stream
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await
            .map_err(inbound_io)?;
        return Ok(AcceptedConn {
            session: Session {
                dst_host: host,
                dst_port: port,
                inbound: "http-connect".into(),
            },
            stream,
            prefix: Vec::new(),
        });
    }

    // Forward proxying: uri is absolute-form "http://host[:port]/path".
    let (host, port, path) = parse_absolute_uri(uri)?;
    // Rebuild an origin-form request for the target server.
    let mut prefix = format!("{method} {path} {version}\r\n").into_bytes();
    // Re-append all headers except the request line.
    for line in lines {
        if line.is_empty() {
            continue;
        }
        // Drop proxy-hop headers.
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("proxy-connection:") {
            continue;
        }
        prefix.extend_from_slice(line.as_bytes());
        prefix.extend_from_slice(b"\r\n");
    }
    prefix.extend_from_slice(b"\r\n");
    // Any body bytes already read after the header block must be replayed too.
    if headers_end < buf.len() {
        prefix.extend_from_slice(&buf[headers_end..]);
    }

    Ok(AcceptedConn {
        session: Session {
            dst_host: host,
            dst_port: port,
            inbound: "http".into(),
        },
        stream,
        prefix,
    })
}

fn find_headers_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4)
}

fn split_host_port(s: &str, default_port: u16) -> CcResult<(String, u16)> {
    if let Some(idx) = s.rfind(':') {
        // Guard against IPv6 without brackets by checking the tail is numeric.
        if let Ok(port) = s[idx + 1..].parse::<u16>() {
            return Ok((
                s[..idx].trim_matches(|c| c == '[' || c == ']').to_string(),
                port,
            ));
        }
    }
    Ok((s.to_string(), default_port))
}

fn parse_absolute_uri(uri: &str) -> CcResult<(String, u16, String)> {
    let rest = uri
        .strip_prefix("http://")
        .or_else(|| uri.strip_prefix("https://"))
        .ok_or_else(|| {
            CcError::new(
                4033,
                ErrorDomain::Inbound,
                format!("unsupported http uri: {uri}"),
            )
        })?;
    let default_port = if uri.starts_with("https://") { 443 } else { 80 };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = split_host_port(authority, default_port)?;
    Ok((host, port, path.to_string()))
}

fn inbound_io(e: std::io::Error) -> CcError {
    CcError::new(4012, ErrorDomain::Inbound, format!("inbound io error: {e}"))
}

// --- Legacy trait retained for the abstract inbound contract (TUN etc.) ---

/// The abstract inbound surface (used by the TUN stack entry).
#[async_trait]
pub trait Inbound: Send + Sync {
    fn name(&self) -> &str;
    async fn accept(&mut self) -> CcResult<Option<Session>>;
}

/// How a TUN inbound receives its OS device (opaque handle from platform host).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TunEntry {
    pub raw: i64,
    pub mtu: u32,
}
