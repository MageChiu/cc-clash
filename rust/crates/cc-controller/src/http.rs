//! Minimal HTTP/1.1 request parsing and response encoding for the controller.
//!
//! Deliberately tiny: enough to serve the Clash External Controller REST API
//! with JSON bodies. Not a general-purpose HTTP server.

use serde::Serialize;

/// A parsed HTTP request.
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    /// Try to parse a complete request from `buf`. Returns `None` if more bytes
    /// are needed (headers incomplete or body shorter than Content-Length).
    pub fn try_parse(buf: &[u8]) -> Option<Request> {
        let headers_end = find(buf, b"\r\n\r\n")? + 4;
        let head = std::str::from_utf8(&buf[..headers_end]).ok()?;
        let mut lines = head.split("\r\n");
        let request_line = lines.next()?;
        let mut parts = request_line.split_whitespace();
        let method = parts.next()?.to_string();
        let raw_target = parts.next()?.to_string();

        let mut content_length = 0usize;
        for line in lines {
            if line.is_empty() {
                continue;
            }
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("content-length") {
                    content_length = v.trim().parse().unwrap_or(0);
                }
            }
        }

        // Wait until the full body is present.
        if buf.len() < headers_end + content_length {
            return None;
        }
        let body = buf[headers_end..headers_end + content_length].to_vec();

        let (path, query) = split_target(&raw_target);
        Some(Request {
            method,
            path,
            query,
            body,
        })
    }

    /// Look up a query-string parameter.
    pub fn query(&self, key: &str) -> Option<String> {
        self.query
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    }

    /// Extract a top-level string field from a JSON body.
    pub fn json_field(&self, key: &str) -> Option<String> {
        let v: serde_json::Value = serde_json::from_slice(&self.body).ok()?;
        v.get(key).and_then(|x| x.as_str()).map(String::from)
    }
}

fn split_target(target: &str) -> (String, Vec<(String, String)>) {
    match target.split_once('?') {
        Some((path, qs)) => {
            let query = qs
                .split('&')
                .filter_map(|kv| kv.split_once('='))
                .map(|(k, v)| (k.to_string(), percent_decode(v)))
                .collect();
            (path.to_string(), query)
        }
        None => (target.to_string(), vec![]),
    }
}

fn percent_decode(s: &str) -> String {
    let s = s.replace('+', " ");
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// An HTTP response to encode onto the wire.
pub struct Response {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
}

impl Response {
    pub fn json<T: Serialize>(status: u16, value: &T) -> Response {
        let body = serde_json::to_vec(value).unwrap_or_default();
        Response {
            status,
            content_type: "application/json",
            body,
        }
    }

    pub fn text(status: u16, msg: &str) -> Response {
        Response {
            status,
            content_type: "text/plain",
            body: msg.as_bytes().to_vec(),
        }
    }

    pub fn empty(status: u16) -> Response {
        Response {
            status,
            content_type: "application/json",
            body: Vec::new(),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let reason = reason(self.status);
        let mut out = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET,POST,PUT,PATCH,DELETE,OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type,Authorization\r\nConnection: close\r\n\r\n",
            self.status,
            reason,
            self.content_type,
            self.body.len()
        )
        .into_bytes();
        out.extend_from_slice(&self.body);
        out
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        413 => "Payload Too Large",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    }
}
