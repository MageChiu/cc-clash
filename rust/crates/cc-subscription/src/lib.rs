//! Subscription compatibility (ARCHITECTURE.md §3, Subscription Agent).
//!
//! Real parsing of the two most common airport (机场) subscription formats into
//! the canonical [`Profile`]:
//!   * **Clash YAML** — `proxies`, `proxy-groups`, `rules`.
//!   * **Base64 / SIP002** — a base64 blob of newline-separated `ss://` URIs.
//!
//! The runtime only ever sees the normalized Profile; format quirks stop here.

use async_trait::async_trait;
use base64::Engine;
use cc_contracts::profile::{
    DnsConfig, GeneralSettings, GroupKind, InboundConfig, Node, Profile, ProfileMeta, ProxyGroup,
    Rule, RuleKind,
};
use cc_contracts::sync::SyncMeta;
use cc_contracts::{CcError, CcResult, ErrorDomain, PROFILE_SCHEMA_VERSION};

/// Raw subscription input with its declared/observed format hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawSubscription {
    pub source: String,
    pub bytes: Vec<u8>,
    /// Format hint: "clash", "base64", "auto".
    pub format: String,
}

/// The frozen parser surface.
#[async_trait]
pub trait SubscriptionParser: Send + Sync {
    /// Format keys this parser handles.
    fn formats(&self) -> &[&str];

    /// Parse `raw` into a canonical, schema-valid Profile.
    async fn parse(&self, raw: &RawSubscription, now_ms: u64) -> CcResult<Profile>;
}

/// The production parser: detects the format and normalizes to a Profile.
pub struct DefaultSubscriptionParser;

#[async_trait]
impl SubscriptionParser for DefaultSubscriptionParser {
    fn formats(&self) -> &[&str] {
        &["auto", "clash", "base64"]
    }

    async fn parse(&self, raw: &RawSubscription, now_ms: u64) -> CcResult<Profile> {
        let text = String::from_utf8_lossy(&raw.bytes);
        let fmt = if raw.format == "auto" {
            detect_format(&text)
        } else {
            raw.format.clone()
        };
        let (nodes, groups, rules) = match fmt.as_str() {
            "clash" => parse_clash_yaml(&text)?,
            "base64" => (parse_base64_uris(&text)?, vec![], default_rules()),
            other => {
                return Err(CcError::new(
                    2001,
                    ErrorDomain::Subscription,
                    format!("unknown subscription format: {other}"),
                ))
            }
        };
        Ok(build_profile(&raw.source, nodes, groups, rules, now_ms))
    }
}

/// Heuristic format detection.
fn detect_format(text: &str) -> String {
    let trimmed = text.trim_start();
    if trimmed.starts_with("proxies:")
        || trimmed.contains("\nproxies:")
        || trimmed.contains("proxy-groups:")
    {
        return "clash".into();
    }
    if trimmed.starts_with("ss://")
        || trimmed.starts_with("ssr://")
        || trimmed.starts_with("vmess://")
    {
        return "base64".into(); // a plain URI list; parse_base64_uris also handles un-encoded
    }
    "base64".into()
}

// ---------- Clash YAML ----------

fn parse_clash_yaml(text: &str) -> CcResult<(Vec<Node>, Vec<ProxyGroup>, Vec<Rule>)> {
    let doc: serde_yaml::Value = serde_yaml::from_str(text).map_err(|e| {
        CcError::new(
            2010,
            ErrorDomain::Subscription,
            format!("invalid clash yaml: {e}"),
        )
    })?;

    let mut nodes = Vec::new();
    if let Some(proxies) = doc.get("proxies").and_then(|v| v.as_sequence()) {
        for (i, p) in proxies.iter().enumerate() {
            if let Some(node) = clash_proxy_to_node(p, i) {
                nodes.push(node);
            }
        }
    }

    let mut groups = Vec::new();
    if let Some(gs) = doc.get("proxy-groups").and_then(|v| v.as_sequence()) {
        for g in gs {
            if let Some(group) = clash_group(g) {
                groups.push(group);
            }
        }
    }

    let mut rules = Vec::new();
    if let Some(rs) = doc.get("rules").and_then(|v| v.as_sequence()) {
        for r in rs {
            if let Some(rule) = clash_rule(r.as_str().unwrap_or("")) {
                rules.push(rule);
            }
        }
    }
    if !rules.iter().any(|r| matches!(r.kind, RuleKind::Match)) {
        rules.push(Rule {
            kind: RuleKind::Match,
            value: String::new(),
            target: "DIRECT".into(),
        });
    }

    Ok((nodes, groups, rules))
}

fn clash_proxy_to_node(p: &serde_yaml::Value, idx: usize) -> Option<Node> {
    let name = p.get("name")?.as_str()?.to_string();
    let kind_raw = p.get("type")?.as_str()?;
    let kind = match kind_raw {
        "ss" | "shadowsocks" => "ss",
        "trojan" => "trojan",
        "vmess" => "vmess",
        "vless" => "vless",
        other => other,
    }
    .to_string();
    let server = p.get("server")?.as_str()?.to_string();
    let port = p.get("port").and_then(yaml_u16)?;

    let mut params = serde_json::Map::new();
    // Carry the protocol-specific fields the outbound needs, normalized.
    if let Some(cipher) = p.get("cipher").and_then(|v| v.as_str()) {
        params.insert("cipher".into(), cipher.into());
    }
    if let Some(pw) = p.get("password").and_then(|v| v.as_str()) {
        params.insert("password".into(), pw.into());
    }
    if let Some(uuid) = p.get("uuid").and_then(|v| v.as_str()) {
        params.insert("uuid".into(), uuid.into());
    }
    if let Some(sni) = p.get("sni").and_then(|v| v.as_str()) {
        params.insert("sni".into(), sni.into());
    }
    if let Some(servername) = p.get("servername").and_then(|v| v.as_str()) {
        params.insert("servername".into(), servername.into());
    }
    if let Some(tls) = p.get("tls").and_then(|v| v.as_bool()) {
        params.insert("tls".into(), tls.into());
    }
    if let Some(sec) = p.get("security").and_then(|v| v.as_str()) {
        params.insert("security".into(), sec.into());
    }
    if let Some(net) = p.get("network").and_then(|v| v.as_str()) {
        params.insert("network".into(), net.into());
    }
    if let Some(skip) = p.get("skip-cert-verify").and_then(|v| v.as_bool()) {
        params.insert("skip-cert-verify".into(), skip.into());
    }

    Some(Node {
        id: format!("node-{idx}"),
        name,
        kind,
        server,
        port,
        params,
    })
}

fn clash_group(g: &serde_yaml::Value) -> Option<ProxyGroup> {
    let name = g.get("name")?.as_str()?.to_string();
    let kind = match g.get("type")?.as_str()? {
        "select" => GroupKind::Select,
        "url-test" => GroupKind::UrlTest,
        "fallback" => GroupKind::Fallback,
        "load-balance" => GroupKind::LoadBalance,
        _ => GroupKind::Select,
    };
    let members = g
        .get("proxies")
        .and_then(|v| v.as_sequence())
        .map(|s| {
            s.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    Some(ProxyGroup {
        id: name.clone(),
        name,
        kind,
        members,
        test_url: g.get("url").and_then(|v| v.as_str()).map(String::from),
    })
}

/// Map a Clash rule line "TYPE,value,target[,opts]" to our Rule model.
fn clash_rule(line: &str) -> Option<Rule> {
    let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
    let (kind, value, target) = match parts.as_slice() {
        [ty, target] if ty.eq_ignore_ascii_case("MATCH") => {
            (RuleKind::Match, String::new(), target.to_string())
        }
        [ty, val, target, ..] => {
            let kind = match ty.to_ascii_uppercase().as_str() {
                "DOMAIN" => RuleKind::Domain,
                "DOMAIN-SUFFIX" => RuleKind::DomainSuffix,
                "DOMAIN-KEYWORD" => RuleKind::DomainKeyword,
                "IP-CIDR" | "IP-CIDR6" => RuleKind::IpCidr,
                "GEOIP" => RuleKind::GeoIp,
                "RULE-SET" => RuleKind::RuleSet,
                "MATCH" | "FINAL" => RuleKind::Match,
                _ => return None,
            };
            (kind, val.to_string(), target.to_string())
        }
        _ => return None,
    };
    Some(Rule {
        kind,
        value,
        target,
    })
}

fn yaml_u16(v: &serde_yaml::Value) -> Option<u16> {
    v.as_u64()
        .map(|n| n as u16)
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

// ---------- Base64 / SIP002 ss:// ----------

fn parse_base64_uris(text: &str) -> CcResult<Vec<Node>> {
    // The blob may be base64 (whole list) or already plaintext URIs.
    let decoded = decode_base64_relaxed(text.trim()).unwrap_or_else(|| text.to_string());
    let mut nodes = Vec::new();
    for (i, line) in decoded.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("ss://") {
            if let Some(node) = parse_ss_uri(rest, i) {
                nodes.push(node);
            }
        } else if let Some(rest) = line.strip_prefix("trojan://") {
            if let Some(node) = parse_trojan_uri(rest, i) {
                nodes.push(node);
            }
        }
        // ssr:// / vmess:// URIs are recognized but decoded in later phases.
    }
    if nodes.is_empty() {
        return Err(CcError::new(
            2020,
            ErrorDomain::Subscription,
            "no usable nodes in subscription",
        ));
    }
    Ok(nodes)
}

/// Parse a SIP002 `ss://` URI body (after the scheme).
/// Form: `base64(method:password)@host:port#name`
///   or  `base64(method:password@host:port)#name` (legacy).
fn parse_ss_uri(rest: &str, idx: usize) -> Option<Node> {
    let (body, name) = match rest.split_once('#') {
        Some((b, n)) => (
            b,
            urlencoding::decode(n)
                .map(|c| c.into_owned())
                .unwrap_or_else(|_| n.to_string()),
        ),
        None => (rest, format!("ss-{idx}")),
    };
    // Strip any plugin query (?plugin=...).
    let body = body.split('?').next().unwrap_or(body);

    let (userinfo, hostport) = if let Some((u, hp)) = body.split_once('@') {
        // SIP002: userinfo is base64(method:password).
        let decoded = decode_base64_relaxed(u)?;
        (decoded, hp.to_string())
    } else {
        // Legacy: the whole body is base64(method:password@host:port).
        let decoded = decode_base64_relaxed(body)?;
        let (u, hp) = decoded.split_once('@')?;
        (u.to_string(), hp.to_string())
    };

    let (method, password) = userinfo.split_once(':')?;
    let (host, port_str) = hostport.rsplit_once(':')?;
    let port: u16 = port_str.parse().ok()?;

    let mut params = serde_json::Map::new();
    params.insert("cipher".into(), method.into());
    params.insert("password".into(), password.into());

    Some(Node {
        id: format!("node-{idx}"),
        name,
        kind: "ss".into(),
        server: host.to_string(),
        port,
        params,
    })
}

/// Parse a `trojan://` URI body (after the scheme).
/// Form: `password@host:port?sni=<sni>&allowInsecure=1#name`.
fn parse_trojan_uri(rest: &str, idx: usize) -> Option<Node> {
    let (body, name) = match rest.split_once('#') {
        Some((b, n)) => (
            b,
            urlencoding::decode(n)
                .map(|c| c.into_owned())
                .unwrap_or_else(|_| n.to_string()),
        ),
        None => (rest, format!("trojan-{idx}")),
    };
    let (main, query) = match body.split_once('?') {
        Some((m, q)) => (m, Some(q)),
        None => (body, None),
    };
    let (password, hostport) = main.split_once('@')?;
    let password = urlencoding::decode(password)
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| password.to_string());
    let (host, port_str) = hostport.rsplit_once(':')?;
    let port: u16 = port_str.parse().ok()?;

    let mut params = serde_json::Map::new();
    params.insert("password".into(), password.into());
    if let Some(q) = query {
        for pair in q.split('&') {
            let (k, v) = match pair.split_once('=') {
                Some(kv) => kv,
                None => continue,
            };
            let v = urlencoding::decode(v)
                .map(|c| c.into_owned())
                .unwrap_or_else(|_| v.to_string());
            match k {
                "sni" | "peer" => {
                    params.insert("sni".into(), v.into());
                }
                "allowInsecure" | "skip-cert-verify" => {
                    params.insert("skip-cert-verify".into(), (v == "1" || v == "true").into());
                }
                _ => {}
            }
        }
    }

    Some(Node {
        id: format!("node-{idx}"),
        name,
        kind: "trojan".into(),
        server: host.to_string(),
        port,
        params,
    })
}

/// Decode base64 trying URL-safe and standard, with/without padding.
fn decode_base64_relaxed(s: &str) -> Option<String> {
    let s = s.trim();
    let engines: [base64::engine::GeneralPurpose; 2] = [
        base64::engine::general_purpose::STANDARD_NO_PAD,
        base64::engine::general_purpose::URL_SAFE_NO_PAD,
    ];
    let cleaned: String = s
        .trim_end_matches('=')
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    for eng in engines {
        if let Ok(bytes) = eng.decode(cleaned.as_bytes()) {
            if let Ok(text) = String::from_utf8(bytes) {
                return Some(text);
            }
        }
    }
    None
}

// ---------- Profile assembly ----------

fn default_rules() -> Vec<Rule> {
    vec![Rule {
        kind: RuleKind::Match,
        value: String::new(),
        target: "DIRECT".into(),
    }]
}

fn build_profile(
    source: &str,
    nodes: Vec<Node>,
    mut groups: Vec<ProxyGroup>,
    rules: Vec<Rule>,
    now_ms: u64,
) -> Profile {
    // If the subscription had no groups, offer a default Select over all nodes.
    if groups.is_empty() && !nodes.is_empty() {
        groups.push(ProxyGroup {
            id: "PROXY".into(),
            name: "PROXY".into(),
            kind: GroupKind::Select,
            members: nodes.iter().map(|n| n.id.clone()).collect(),
            test_url: None,
        });
    }
    Profile {
        schema_version: PROFILE_SCHEMA_VERSION,
        meta: ProfileMeta {
            id: source.to_string(),
            name: source.to_string(),
            created_at: now_ms,
            updated_at: now_ms,
            source: format!("subscription:{source}"),
        },
        sync: SyncMeta::new(source, now_ms),
        nodes,
        groups,
        rules,
        dns: DnsConfig::default(),
        inbounds: vec![InboundConfig::Mixed {
            listen: "127.0.0.1".into(),
            port: 7890,
        }],
        settings: GeneralSettings::default(),
    }
}

/// Backwards-compatible passthrough parser used by earlier contract tests.
pub struct PassthroughParser;

#[async_trait]
impl SubscriptionParser for PassthroughParser {
    fn formats(&self) -> &[&str] {
        &["auto", "clash", "base64", "sip008"]
    }

    async fn parse(&self, raw: &RawSubscription, now_ms: u64) -> CcResult<Profile> {
        let mut p = Profile::empty(&raw.source, &raw.source, now_ms);
        p.meta.source = format!("subscription:{}", raw.source);
        Ok(p)
    }
}
