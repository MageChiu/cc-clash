//! Subscription compatibility (ARCHITECTURE.md §3, Subscription Agent).
//!
//! Frozen surface: a [`SubscriptionParser`] turns raw subscription bytes into a
//! schema-valid canonical [`Profile`]. Multiple formats register their own
//! parser; the runtime only ever sees the normalized Profile.

use async_trait::async_trait;
use cc_contracts::{CcResult, Profile};

/// Raw subscription input with its declared/observed format hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawSubscription {
    pub source: String,
    pub bytes: Vec<u8>,
    /// Format hint: "clash", "base64", "sip008", "auto".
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

/// Phase-1 parser that yields a valid empty profile carrying the source. Real
/// clash/base64/sip008 decoding lands in Phase 2 behind this same trait.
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
