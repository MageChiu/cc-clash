//! Clash-compatible control-plane domain model (Schema & Contract Agent).
//!
//! These types mirror the shapes exposed by the Clash / Mihomo **External
//! Controller** REST+WS API so that mature third-party dashboards (yacd,
//! metacubexd) can drive our core unchanged, and so our own UI speaks one
//! documented contract. Field names use serde renames to match Clash JSON
//! exactly where dashboards depend on them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Outbound selection mode (Clash `mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OutboundMode {
    /// Route by rules (default).
    #[default]
    Rule,
    /// Send everything through the global selector.
    Global,
    /// Send everything direct.
    Direct,
}

/// One delay measurement for a proxy (Clash `history` element).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DelayHistory {
    /// RFC3339 timestamp of the measurement.
    pub time: String,
    /// Measured delay in milliseconds; 0 means failed/timeout.
    pub delay: u32,
}

/// A proxy or proxy-group as reported by `GET /proxies` (Clash `Proxy`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProxyInfo {
    pub name: String,
    /// Clash type string: "Selector", "URLTest", "Fallback", "Shadowsocks",
    /// "Direct", "Reject", "Trojan", "Vmess", ...
    #[serde(rename = "type")]
    pub proxy_type: String,
    /// For groups: the currently selected member. Empty for plain nodes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub now: String,
    /// For groups: member names. Empty for plain nodes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub all: Vec<String>,
    /// Recent delay measurements (most recent last).
    #[serde(default)]
    pub history: Vec<DelayHistory>,
    /// Whether this entry is a group (Selector/URLTest/Fallback/LoadBalance).
    #[serde(default)]
    pub udp: bool,
}

/// The `GET /proxies` response: a name -> ProxyInfo map (Clash shape).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProxiesResponse {
    pub proxies: std::collections::BTreeMap<String, ProxyInfo>,
}

/// Result of `GET /proxies/:name/delay`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DelayResult {
    /// Delay in ms; absent on failure (Clash returns an error object instead).
    pub delay: u32,
}

/// Per-connection metadata (Clash `Metadata`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectionMetadata {
    /// "tcp" | "udp".
    pub network: String,
    /// Inbound type, e.g. "Mixed", "Socks", "HTTP", "Tun".
    #[serde(rename = "type")]
    pub inbound_type: String,
    #[serde(rename = "sourceIP")]
    pub source_ip: String,
    #[serde(rename = "destinationIP", default)]
    pub destination_ip: String,
    #[serde(rename = "sourcePort")]
    pub source_port: String,
    #[serde(rename = "destinationPort")]
    pub destination_port: String,
    /// Requested host (domain), if any.
    #[serde(default)]
    pub host: String,
}

/// A live connection (Clash `Connection`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Connection {
    pub id: String,
    pub metadata: ConnectionMetadata,
    /// Bytes uploaded (client -> remote) so far.
    pub upload: u64,
    /// Bytes downloaded (remote -> client) so far.
    pub download: u64,
    /// RFC3339 start time.
    pub start: String,
    /// Outbound chain, outermost last (e.g. ["PROXY", "HK-01"]).
    pub chains: Vec<String>,
    /// The matched rule kind, e.g. "DomainSuffix" / "Match".
    pub rule: String,
    /// The matched rule payload (value), if any.
    #[serde(rename = "rulePayload", default)]
    pub rule_payload: String,
}

/// The `GET /connections` response and the `/connections` WS frame (Clash shape).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectionsSnapshot {
    #[serde(rename = "downloadTotal")]
    pub download_total: u64,
    #[serde(rename = "uploadTotal")]
    pub upload_total: u64,
    pub connections: Vec<Connection>,
    /// Live memory usage in bytes (Clash reports this; 0 if unknown).
    #[serde(default)]
    pub memory: u64,
}

/// The `GET /version` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VersionInfo {
    pub version: String,
    /// Whether the core is Mihomo/meta-flavored (enables extra dashboard tabs).
    #[serde(default)]
    pub meta: bool,
}

/// A rule as reported by `GET /rules` (Clash `Rule`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RuleInfo {
    #[serde(rename = "type")]
    pub rule_type: String,
    pub payload: String,
    pub proxy: String,
}
