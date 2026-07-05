//! Connectivity diagnosis pipeline (ARCHITECTURE.md §3, Health & Diagnosis Agent).
//!
//! Frozen surface: a [`DiagnosisPipeline`] runs an ordered sequence of checks
//! and returns the [`DiagnosisStep`]s. The last step is `terminal` and carries
//! the overall verdict. The runtime relays each step as a `DiagnosisStep` event
//! and the UX Diagnosis Agent renders them.

use async_trait::async_trait;
use cc_contracts::event::DiagnosisStep;
use cc_contracts::CcResult;

/// The frozen diagnosis surface.
#[async_trait]
pub trait DiagnosisPipeline: Send + Sync {
    /// Run diagnosis for `session_id`, returning steps in emission order. The
    /// final element must have `terminal == true`.
    async fn run(&self, session_id: &str) -> CcResult<Vec<DiagnosisStep>>;
}

/// Phase-1 pipeline with the final, ordered step set. Individual probes are
/// stubbed as passing; real checks land in Phase 2 behind this same trait.
pub struct DefaultDiagnosis;

impl DefaultDiagnosis {
    /// The frozen, ordered check names.
    pub const STEPS: [&'static str; 5] = [
        "profile_loaded",
        "inbound_listening",
        "dns_resolves",
        "outbound_dials",
        "route_reaches_internet",
    ];
}

#[async_trait]
impl DiagnosisPipeline for DefaultDiagnosis {
    async fn run(&self, session_id: &str) -> CcResult<Vec<DiagnosisStep>> {
        let mut steps = Vec::with_capacity(Self::STEPS.len() + 1);
        for (i, name) in Self::STEPS.iter().enumerate() {
            steps.push(DiagnosisStep {
                session_id: session_id.to_string(),
                index: i as u32,
                name: (*name).to_string(),
                ok: true,
                detail: None,
                terminal: false,
            });
        }
        steps.push(DiagnosisStep {
            session_id: session_id.to_string(),
            index: Self::STEPS.len() as u32,
            name: "verdict".to_string(),
            ok: true,
            detail: Some("all checks passed".to_string()),
            terminal: true,
        });
        Ok(steps)
    }
}
