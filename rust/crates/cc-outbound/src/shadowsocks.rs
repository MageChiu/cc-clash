//! Shadowsocks AEAD outbound (Outbound Agent).
//!
//! Implements the real Shadowsocks AEAD-2022-era TCP protocol for the two most
//! common ciphers: `aes-256-gcm` and `chacha20-ietf-poly1305`. The wire format
//! (per the Shadowsocks spec):
//!
//! ```text
//! TCP stream = [salt] [len_chunk] [payload_chunk] [len_chunk] [payload_chunk] ...
//!   salt          : random, cipher.salt_size bytes
//!   len_chunk     : AEAD(2-byte big-endian payload length)  + 16-byte tag
//!   payload_chunk : AEAD(payload, <= 0x3FFF bytes)          + 16-byte tag
//! ```
//!
//! The session subkey is `HKDF-SHA1(master_key, salt, "ss-subkey")`. The nonce
//! is a 12-byte little-endian counter, incremented after each AEAD operation,
//! independently per direction. The first plaintext bytes are the target
//! address in SOCKS5 address form.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit};
use async_trait::async_trait;
use cc_contracts::{CcError, CcResult, ErrorDomain};
use chacha20poly1305::ChaCha20Poly1305;
use rand::RngCore;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;

use crate::{BoxedStream, Outbound, Target};

const MAX_PAYLOAD: usize = 0x3FFF;
const TAG_LEN: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    Aes256Gcm,
    ChaCha20Poly1305,
}

impl Method {
    fn parse(s: &str) -> CcResult<Method> {
        match s {
            "aes-256-gcm" => Ok(Method::Aes256Gcm),
            "chacha20-ietf-poly1305" | "chacha20-poly1305" => Ok(Method::ChaCha20Poly1305),
            other => Err(CcError::new(
                5012,
                ErrorDomain::Outbound,
                format!("unsupported shadowsocks cipher: {other}"),
            )),
        }
    }

    /// Key size == salt size for these ciphers.
    fn key_size(self) -> usize {
        32
    }
}

/// A constructed Shadowsocks outbound (holds the derived master key).
pub struct ShadowsocksOutbound {
    server: String,
    port: u16,
    method: Method,
    master_key: Vec<u8>,
}

impl ShadowsocksOutbound {
    pub fn new(server: &str, port: u16, method: &str, password: &str) -> CcResult<Self> {
        let method = Method::parse(method)?;
        let master_key = evp_bytes_to_key(password.as_bytes(), method.key_size());
        Ok(Self {
            server: server.to_string(),
            port,
            method,
            master_key,
        })
    }
}

#[async_trait]
impl Outbound for ShadowsocksOutbound {
    fn kind(&self) -> &str {
        "ss"
    }

    async fn dial(&self, target: &Target) -> CcResult<BoxedStream> {
        let addr = format!("{}:{}", self.server, self.port);
        let tcp = TcpStream::connect(&addr).await.map_err(|e| {
            CcError::new(
                5013,
                ErrorDomain::Outbound,
                format!("ss connect to {addr} failed: {e}"),
            )
            .retriable()
        })?;
        let _ = tcp.set_nodelay(true);
        let header = encode_socks_addr(&target.host, target.port);
        let stream = SsStream::new(tcp, self.method, &self.master_key, header);
        Ok(Box::new(stream))
    }
}

/// A unified AEAD cipher over the two supported algorithms.
enum AeadCipher {
    Aes(Box<Aes256Gcm>),
    Cha(Box<ChaCha20Poly1305>),
}

impl AeadCipher {
    fn new(method: Method, subkey: &[u8]) -> AeadCipher {
        match method {
            Method::Aes256Gcm => {
                AeadCipher::Aes(Box::new(Aes256Gcm::new_from_slice(subkey).unwrap()))
            }
            Method::ChaCha20Poly1305 => {
                AeadCipher::Cha(Box::new(ChaCha20Poly1305::new_from_slice(subkey).unwrap()))
            }
        }
    }

    fn seal(&self, nonce: &[u8; 12], plaintext: &[u8]) -> Vec<u8> {
        let n = nonce.into();
        match self {
            AeadCipher::Aes(c) => c.encrypt(n, plaintext).expect("aead seal"),
            AeadCipher::Cha(c) => c.encrypt(n, plaintext).expect("aead seal"),
        }
    }

    fn open(&self, nonce: &[u8; 12], ciphertext: &[u8]) -> io::Result<Vec<u8>> {
        let n = nonce.into();
        let r = match self {
            AeadCipher::Aes(c) => c.decrypt(n, ciphertext),
            AeadCipher::Cha(c) => c.decrypt(n, ciphertext),
        };
        r.map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "shadowsocks AEAD auth failed"))
    }
}

fn incr_nonce(nonce: &mut [u8; 12]) {
    for b in nonce.iter_mut() {
        let (v, carry) = b.overflowing_add(1);
        *b = v;
        if !carry {
            break;
        }
    }
}

/// EVP_BytesToKey (MD5, 1 iteration, no salt) — Shadowsocks master-key KDF.
fn evp_bytes_to_key(password: &[u8], key_len: usize) -> Vec<u8> {
    use md5::{Digest, Md5};
    let mut key = Vec::with_capacity(key_len);
    let mut prev: Vec<u8> = Vec::new();
    while key.len() < key_len {
        let mut h = Md5::new();
        h.update(&prev);
        h.update(password);
        let digest = h.finalize();
        prev = digest.to_vec();
        key.extend_from_slice(&digest);
    }
    key.truncate(key_len);
    key
}

/// HKDF-SHA1 session subkey derivation.
fn hkdf_subkey(master: &[u8], salt: &[u8], out_len: usize) -> Vec<u8> {
    use hkdf::Hkdf;
    use sha1::Sha1;
    let hk = Hkdf::<Sha1>::new(Some(salt), master);
    let mut okm = vec![0u8; out_len];
    hk.expand(b"ss-subkey", &mut okm).expect("hkdf expand");
    okm
}

/// Encode a host:port as a SOCKS5 address block (used as the SS payload header).
fn encode_socks_addr(host: &str, port: u16) -> Vec<u8> {
    let mut out = Vec::new();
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
    out
}

enum ReadState {
    Salt,
    Len,
    Payload(usize),
}

/// The encrypted Shadowsocks stream wrapping a TCP connection.
pub struct SsStream {
    inner: TcpStream,
    method: Method,
    master_key: Vec<u8>,

    // Encryption (write) side.
    enc: Option<AeadCipher>,
    enc_nonce: [u8; 12],
    out_buf: Vec<u8>, // encrypted bytes queued for the socket
    header: Vec<u8>,  // target address, sent before the first client bytes
    salt_written: bool,

    // Decryption (read) side.
    dec: Option<AeadCipher>,
    dec_nonce: [u8; 12],
    in_buf: Vec<u8>, // raw encrypted bytes read from the socket
    read_state: ReadState,
    plain: Vec<u8>, // decrypted plaintext ready for the caller
    plain_pos: usize,
}

impl SsStream {
    fn new(inner: TcpStream, method: Method, master_key: &[u8], header: Vec<u8>) -> Self {
        SsStream {
            inner,
            method,
            master_key: master_key.to_vec(),
            enc: None,
            enc_nonce: [0u8; 12],
            out_buf: Vec::new(),
            header,
            salt_written: false,
            dec: None,
            dec_nonce: [0u8; 12],
            in_buf: Vec::new(),
            read_state: ReadState::Salt,
            plain: Vec::new(),
            plain_pos: 0,
        }
    }

    fn salt_size(&self) -> usize {
        self.method.key_size()
    }

    /// Encrypt one plaintext chunk (<= MAX_PAYLOAD) into `out_buf`.
    fn seal_chunk(&mut self, plaintext: &[u8]) {
        let enc = self.enc.as_ref().expect("enc initialized");
        let len = plaintext.len() as u16;
        let len_ct = enc.seal(&self.enc_nonce, &len.to_be_bytes());
        incr_nonce(&mut self.enc_nonce);
        let pay_ct = enc.seal(&self.enc_nonce, plaintext);
        incr_nonce(&mut self.enc_nonce);
        self.out_buf.extend_from_slice(&len_ct);
        self.out_buf.extend_from_slice(&pay_ct);
    }

    /// Flush queued encrypted bytes to the socket. Returns Ready(Ok(())) when
    /// `out_buf` is fully drained.
    fn flush_out(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        while !self.out_buf.is_empty() {
            match Pin::new(&mut self.inner).poll_write(cx, &self.out_buf) {
                Poll::Ready(Ok(0)) => {
                    return Poll::Ready(Err(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "ss write zero",
                    )))
                }
                Poll::Ready(Ok(n)) => {
                    self.out_buf.drain(..n);
                }
                Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                Poll::Pending => return Poll::Pending,
            }
        }
        Poll::Ready(Ok(()))
    }

    /// Read from the socket until `in_buf` has at least `need` bytes.
    fn fill(&mut self, cx: &mut Context<'_>, need: usize) -> Poll<io::Result<bool>> {
        while self.in_buf.len() < need {
            let mut tmp = [0u8; 8192];
            let mut rb = ReadBuf::new(&mut tmp);
            match Pin::new(&mut self.inner).poll_read(cx, &mut rb) {
                Poll::Ready(Ok(())) => {
                    let filled = rb.filled();
                    if filled.is_empty() {
                        return Poll::Ready(Ok(false)); // EOF
                    }
                    self.in_buf.extend_from_slice(filled);
                }
                Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                Poll::Pending => return Poll::Pending,
            }
        }
        Poll::Ready(Ok(true))
    }
}

impl AsyncWrite for SsStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        // Drain anything already queued first.
        if let Poll::Ready(Err(e)) = self.flush_out(cx) {
            return Poll::Ready(Err(e));
        }

        // On first write, generate salt, init enc cipher, queue salt + address.
        if !self.salt_written {
            let salt_size = self.salt_size();
            let mut salt = vec![0u8; salt_size];
            rand::thread_rng().fill_bytes(&mut salt);
            let subkey = hkdf_subkey(&self.master_key, &salt, self.method.key_size());
            self.enc = Some(AeadCipher::new(self.method, &subkey));
            self.out_buf.extend_from_slice(&salt);
            self.salt_written = true;
            // Address header goes as the first payload chunk (client role only;
            // a server stream has an empty header and skips it).
            let header = std::mem::take(&mut self.header);
            if !header.is_empty() {
                self.seal_chunk(&header);
            }
        }

        // Encrypt up to MAX_PAYLOAD of the caller's buffer.
        let take = buf.len().min(MAX_PAYLOAD);
        if take > 0 {
            let chunk = buf[..take].to_vec();
            self.seal_chunk(&chunk);
        }

        // Best-effort flush; report the bytes we accepted regardless.
        match self.flush_out(cx) {
            Poll::Ready(Err(e)) => Poll::Ready(Err(e)),
            _ => Poll::Ready(Ok(take)),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.flush_out(cx) {
            Poll::Ready(Ok(())) => Pin::new(&mut self.inner).poll_flush(cx),
            other => other,
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.flush_out(cx) {
            Poll::Ready(Ok(())) => Pin::new(&mut self.inner).poll_shutdown(cx),
            other => other,
        }
    }
}

impl AsyncRead for SsStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        // Serve buffered plaintext first.
        if self.plain_pos < self.plain.len() {
            let n = (self.plain.len() - self.plain_pos).min(buf.remaining());
            let start = self.plain_pos;
            let slice = self.plain[start..start + n].to_vec();
            buf.put_slice(&slice);
            self.plain_pos += n;
            return Poll::Ready(Ok(()));
        }
        self.plain.clear();
        self.plain_pos = 0;

        loop {
            match self.read_state {
                ReadState::Salt => {
                    let salt_size = self.salt_size();
                    match self.fill(cx, salt_size) {
                        Poll::Ready(Ok(true)) => {}
                        Poll::Ready(Ok(false)) => return Poll::Ready(Ok(())), // clean EOF
                        Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                        Poll::Pending => return Poll::Pending,
                    }
                    let salt: Vec<u8> = self.in_buf.drain(..salt_size).collect();
                    let subkey = hkdf_subkey(&self.master_key, &salt, self.method.key_size());
                    self.dec = Some(AeadCipher::new(self.method, &subkey));
                    self.read_state = ReadState::Len;
                }
                ReadState::Len => {
                    let need = 2 + TAG_LEN;
                    match self.fill(cx, need) {
                        Poll::Ready(Ok(true)) => {}
                        Poll::Ready(Ok(false)) => return Poll::Ready(Ok(())),
                        Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                        Poll::Pending => return Poll::Pending,
                    }
                    let ct: Vec<u8> = self.in_buf.drain(..need).collect();
                    let dec = self.dec.as_ref().unwrap();
                    let len_bytes = dec.open(&self.dec_nonce, &ct)?;
                    incr_nonce(&mut self.dec_nonce);
                    let len = u16::from_be_bytes([len_bytes[0], len_bytes[1]]) as usize;
                    if len == 0 || len > MAX_PAYLOAD {
                        return Poll::Ready(Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "ss bad chunk len",
                        )));
                    }
                    self.read_state = ReadState::Payload(len);
                }
                ReadState::Payload(len) => {
                    let need = len + TAG_LEN;
                    match self.fill(cx, need) {
                        Poll::Ready(Ok(true)) => {}
                        Poll::Ready(Ok(false)) => return Poll::Ready(Ok(())),
                        Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                        Poll::Pending => return Poll::Pending,
                    }
                    let ct: Vec<u8> = self.in_buf.drain(..need).collect();
                    let dec = self.dec.as_ref().unwrap();
                    let plaintext = dec.open(&self.dec_nonce, &ct)?;
                    incr_nonce(&mut self.dec_nonce);
                    self.read_state = ReadState::Len;
                    self.plain = plaintext;
                    self.plain_pos = 0;
                    let n = self.plain.len().min(buf.remaining());
                    let slice = self.plain[..n].to_vec();
                    buf.put_slice(&slice);
                    self.plain_pos = n;
                    return Poll::Ready(Ok(()));
                }
            }
        }
    }
}

/// Server-side helpers for tests and, later, a real inbound. Builds a
/// server-role [`SsStream`] over an accepted socket and reads the target
/// address the client encoded, so callers can relay to it.
pub mod server {
    use super::*;
    use tokio::io::AsyncReadExt;

    /// Wrap an accepted socket as a server-role SS stream, then read and return
    /// the target `(host, port)` the client requested. The returned stream is
    /// positioned right after the address header, ready to relay payload bytes.
    pub async fn accept(
        socket: TcpStream,
        method: &str,
        password: &str,
    ) -> CcResult<(SsStream, String, u16)> {
        let method = Method::parse(method)?;
        let master = evp_bytes_to_key(password.as_bytes(), method.key_size());
        // Server role: no address header to send.
        let mut stream = SsStream::new(socket, method, &master, Vec::new());

        // Read the SOCKS5 address header from the decrypted plaintext.
        let atyp = stream.read_u8().await.map_err(|e| {
            CcError::new(
                5014,
                ErrorDomain::Outbound,
                format!("ss server read atyp: {e}"),
            )
        })?;
        let host = match atyp {
            0x01 => {
                let mut a = [0u8; 4];
                stream.read_exact(&mut a).await.map_err(ss_io)?;
                std::net::Ipv4Addr::from(a).to_string()
            }
            0x03 => {
                let len = stream.read_u8().await.map_err(ss_io)?;
                let mut d = vec![0u8; len as usize];
                stream.read_exact(&mut d).await.map_err(ss_io)?;
                String::from_utf8(d).map_err(|_| {
                    CcError::new(5015, ErrorDomain::Outbound, "ss server bad domain")
                })?
            }
            0x04 => {
                let mut a = [0u8; 16];
                stream.read_exact(&mut a).await.map_err(ss_io)?;
                std::net::Ipv6Addr::from(a).to_string()
            }
            other => {
                return Err(CcError::new(
                    5016,
                    ErrorDomain::Outbound,
                    format!("ss server bad atyp {other}"),
                ))
            }
        };
        let port = stream.read_u16().await.map_err(ss_io)?;
        Ok((stream, host, port))
    }

    fn ss_io(e: std::io::Error) -> CcError {
        CcError::new(5017, ErrorDomain::Outbound, format!("ss server io: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evp_key_is_deterministic_and_sized() {
        let k1 = evp_bytes_to_key(b"hunter2", 32);
        let k2 = evp_bytes_to_key(b"hunter2", 32);
        assert_eq!(k1, k2);
        assert_eq!(k1.len(), 32);
        assert_ne!(k1, evp_bytes_to_key(b"other", 32));
    }

    #[test]
    fn socks_addr_encodes_domain_and_port() {
        let a = encode_socks_addr("example.com", 443);
        assert_eq!(a[0], 0x03);
        assert_eq!(a[1] as usize, "example.com".len());
        assert_eq!(&a[a.len() - 2..], &443u16.to_be_bytes());
    }

    #[test]
    fn aead_roundtrip_with_nonce_increment() {
        let key = evp_bytes_to_key(b"pw", 32);
        let sub = hkdf_subkey(&key, &[7u8; 32], 32);
        let c = AeadCipher::new(Method::Aes256Gcm, &sub);
        let mut n = [0u8; 12];
        let ct = c.seal_nonce(&n, b"hello");
        // decrypt with same nonce
        let pt = c.open(&n, &ct).unwrap();
        assert_eq!(pt, b"hello");
        incr_nonce(&mut n);
        assert_eq!(n[0], 1);
    }

    impl AeadCipher {
        fn seal_nonce(&self, nonce: &[u8; 12], pt: &[u8]) -> Vec<u8> {
            self.seal(nonce, pt)
        }
    }
}
