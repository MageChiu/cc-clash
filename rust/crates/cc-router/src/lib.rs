//! Rule engine (ARCHITECTURE.md §3, Router Agent).
//!
//! Frozen surface: [`Router`] resolves a [`RouteQuery`] to a target string
//! (node id, group id, or built-in "DIRECT"/"REJECT") using ordered rules with
//! a mandatory `Match` fallback. Phase 1 ships real domain/suffix/keyword +
//! default matching; ip/geo/ruleset carry the final shape.

use cc_contracts::profile::{Rule, RuleKind};

/// The lookup a session presents to the router.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteQuery<'a> {
    pub host: &'a str,
    pub port: u16,
}

/// The frozen routing surface.
pub trait Router: Send + Sync {
    /// Resolve `query` to a target. Never fails: an unmatched query falls
    /// through to the `Match` rule (guaranteed present in a valid Profile).
    fn resolve(&self, query: &RouteQuery<'_>) -> String;
}

/// Reference router over an ordered rule list.
pub struct RuleRouter {
    rules: Vec<Rule>,
    fallback: String,
}

impl RuleRouter {
    /// Build from profile rules. The trailing `Match` rule sets the fallback.
    pub fn new(rules: Vec<Rule>) -> Self {
        let fallback = rules
            .iter()
            .rev()
            .find(|r| matches!(r.kind, RuleKind::Match))
            .map(|r| r.target.clone())
            .unwrap_or_else(|| "DIRECT".to_string());
        Self { rules, fallback }
    }

    fn matches(rule: &Rule, host: &str) -> bool {
        match rule.kind {
            RuleKind::Domain => host == rule.value,
            RuleKind::DomainSuffix => host.ends_with(&rule.value),
            RuleKind::DomainKeyword => host.contains(&rule.value),
            // ip/geo/ruleset: final shape present, matching lands in Phase 2.
            RuleKind::IpCidr | RuleKind::GeoIp | RuleKind::RuleSet => false,
            RuleKind::Match => true,
        }
    }
}

impl Router for RuleRouter {
    fn resolve(&self, query: &RouteQuery<'_>) -> String {
        for rule in &self.rules {
            if matches!(rule.kind, RuleKind::Match) {
                continue;
            }
            if Self::matches(rule, query.host) {
                return rule.target.clone();
            }
        }
        self.fallback.clone()
    }
}
