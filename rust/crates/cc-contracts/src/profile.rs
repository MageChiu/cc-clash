//! Frozen Profile schema (ARCHITECTURE.md §5).
//!
//! The single canonical config. Subscriptions normalize INTO this; the runtime
//! only ever reads this.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::sync::SyncMeta;

/// Current profile schema version. Bumped on any breaking schema change.
pub const PROFILE_SCHEMA_VERSION: u32 = 1;

/// Data path mode. Selected per-profile, expressible on every platform (D5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DataPathMode {
    /// Local mixed listener + OS system proxy (desktop).
    #[default]
    SystemProxy,
    /// IP-layer TUN / VPN using an fd from the platform host.
    Tun,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProfileMeta {
    pub id: String,
    pub name: String,
    pub created_at: u64,
    pub updated_at: u64,
    /// Origin, e.g. `subscription:<url>` or `local`.
    pub source: String,
}

/// A single proxy node. Protocol-specific fields live in `params`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Node {
    pub id: String,
    pub name: String,
    /// Outbound kind key, matched against the Outbound registry (e.g. "ss", "vmess").
    pub kind: String,
    pub server: String,
    pub port: u16,
    /// Protocol-specific parameters, kept open for forward compatibility.
    #[serde(default)]
    pub params: serde_json::Map<String, serde_json::Value>,
}

/// Proxy group selection strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum GroupKind {
    Select,
    UrlTest,
    Fallback,
    LoadBalance,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProxyGroup {
    pub id: String,
    pub name: String,
    pub kind: GroupKind,
    /// Member node ids or nested group ids.
    pub members: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_url: Option<String>,
}

/// Rule matcher type. `target` names a node id, group id, or built-in outbound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RuleKind {
    Domain,
    DomainSuffix,
    DomainKeyword,
    IpCidr,
    GeoIp,
    RuleSet,
    Match,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Rule {
    pub kind: RuleKind,
    /// Matcher payload; empty for `Match` (default rule).
    #[serde(default)]
    pub value: String,
    /// Resolution target: node id, group id, or built-in ("DIRECT"/"REJECT").
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DnsMode {
    Normal,
    FakeIp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DnsConfig {
    pub enabled: bool,
    pub mode: DnsMode,
    #[serde(default)]
    pub servers: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fake_ip_range: Option<String>,
}

impl Default for DnsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: DnsMode::FakeIp,
            servers: vec![],
            fake_ip_range: Some("198.18.0.0/16".into()),
        }
    }
}

/// A single inbound listener config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum InboundConfig {
    /// Combined HTTP + SOCKS listener.
    Mixed {
        listen: String,
        port: u16,
    },
    Http {
        listen: String,
        port: u16,
    },
    Socks {
        listen: String,
        port: u16,
    },
    /// TUN stack; the fd is supplied at runtime by the platform host.
    Tun {
        mtu: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GeneralSettings {
    pub mode: DataPathMode,
    /// Whether to route LAN traffic directly.
    #[serde(default = "default_true")]
    pub allow_lan: bool,
    /// Log verbosity floor.
    #[serde(default)]
    pub log_level: String,
}

fn default_true() -> bool {
    true
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            mode: DataPathMode::default(),
            allow_lan: false,
            log_level: "info".into(),
        }
    }
}

/// The canonical profile. Frozen top-level keys (ARCHITECTURE.md §5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Profile {
    pub schema_version: u32,
    pub meta: ProfileMeta,
    /// Reserved sync metadata; present from day one (D9).
    pub sync: SyncMeta,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub groups: Vec<ProxyGroup>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub dns: DnsConfig,
    #[serde(default)]
    pub inbounds: Vec<InboundConfig>,
    #[serde(default)]
    pub settings: GeneralSettings,
}

impl Profile {
    /// A minimal valid profile with a single mixed inbound and a default rule.
    pub fn empty(id: impl Into<String>, name: impl Into<String>, now_ms: u64) -> Self {
        let id = id.into();
        Profile {
            schema_version: PROFILE_SCHEMA_VERSION,
            meta: ProfileMeta {
                id: id.clone(),
                name: name.into(),
                created_at: now_ms,
                updated_at: now_ms,
                source: "local".into(),
            },
            sync: SyncMeta::new(&id, now_ms),
            nodes: vec![],
            groups: vec![],
            rules: vec![Rule {
                kind: RuleKind::Match,
                value: String::new(),
                target: "DIRECT".into(),
            }],
            dns: DnsConfig::default(),
            inbounds: vec![InboundConfig::Mixed {
                listen: "127.0.0.1".into(),
                port: 7890,
            }],
            settings: GeneralSettings::default(),
        }
    }
}
