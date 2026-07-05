//! Frozen error taxonomy (ARCHITECTURE.md §7).
//!
//! Domains map to stable numeric ranges and are never reused or renumbered.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Stable error domains. The discriminant base is the `1xxx..9xxx` range start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorDomain {
    /// 1xxx — config / profile parsing & validation.
    Config,
    /// 2xxx — subscription fetch / parse / normalize.
    Subscription,
    /// 3xxx — runtime / core lifecycle.
    Runtime,
    /// 4xxx — inbound listeners / TUN stack.
    Inbound,
    /// 5xxx — outbound protocol adapters.
    Outbound,
    /// 6xxx — router / rule engine.
    Router,
    /// 7xxx — DNS resolution.
    Dns,
    /// 8xxx — platform adapters.
    Platform,
    /// 9xxx — FFI / bridge boundary.
    Ffi,
}

impl ErrorDomain {
    /// Inclusive numeric range `[start, end]` reserved for this domain.
    pub const fn range(self) -> (u32, u32) {
        match self {
            ErrorDomain::Config => (1000, 1999),
            ErrorDomain::Subscription => (2000, 2999),
            ErrorDomain::Runtime => (3000, 3999),
            ErrorDomain::Inbound => (4000, 4999),
            ErrorDomain::Outbound => (5000, 5999),
            ErrorDomain::Router => (6000, 6999),
            ErrorDomain::Dns => (7000, 7999),
            ErrorDomain::Platform => (8000, 8999),
            ErrorDomain::Ffi => (9000, 9999),
        }
    }

    /// The domain that owns a given code, if any.
    pub const fn for_code(code: u32) -> Option<ErrorDomain> {
        match code {
            1000..=1999 => Some(ErrorDomain::Config),
            2000..=2999 => Some(ErrorDomain::Subscription),
            3000..=3999 => Some(ErrorDomain::Runtime),
            4000..=4999 => Some(ErrorDomain::Inbound),
            5000..=5999 => Some(ErrorDomain::Outbound),
            6000..=6999 => Some(ErrorDomain::Router),
            7000..=7999 => Some(ErrorDomain::Dns),
            8000..=8999 => Some(ErrorDomain::Platform),
            9000..=9999 => Some(ErrorDomain::Ffi),
            _ => None,
        }
    }
}

/// The canonical error carried across every layer and the FFI boundary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CcError {
    /// Stable numeric code within the owning domain's range.
    pub code: u32,
    /// Owning domain (must contain `code`).
    pub domain: ErrorDomain,
    /// Human-readable message. Not stable; for display/log only.
    pub message: String,
    /// Whether retrying the same operation may succeed.
    pub retriable: bool,
    /// Optional lower-level cause, already mapped into the taxonomy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<Box<CcError>>,
}

impl CcError {
    pub fn new(code: u32, domain: ErrorDomain, message: impl Into<String>) -> Self {
        debug_assert_eq!(
            ErrorDomain::for_code(code),
            Some(domain),
            "error code {code} is outside domain {domain:?} range"
        );
        Self {
            code,
            domain,
            message: message.into(),
            retriable: false,
            cause: None,
        }
    }

    pub fn retriable(mut self) -> Self {
        self.retriable = true;
        self
    }

    pub fn with_cause(mut self, cause: CcError) -> Self {
        self.cause = Some(Box::new(cause));
        self
    }

    /// True when `code` falls within `domain`'s reserved range.
    pub fn is_consistent(&self) -> bool {
        ErrorDomain::for_code(self.code) == Some(self.domain)
    }
}

impl std::fmt::Display for CcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{:?}:{}] {}", self.domain, self.code, self.message)
    }
}

impl std::error::Error for CcError {}

/// Result alias used throughout the workspace.
pub type CcResult<T> = Result<T, CcError>;
