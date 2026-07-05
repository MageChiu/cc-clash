//! Runs the mock core, the real core, and the mock platform through the shared
//! contract suites. Adding a new Core/Platform impl means adding one test here.

use std::sync::Arc;

use cc_contract_tests::{core_conformance, platform_conformance};

#[tokio::test]
async fn mock_core_is_conformant() {
    let core = cc_mock_core::MockCore::handle();
    core_conformance(core).await;
}

#[tokio::test]
async fn real_core_over_mock_platform_is_conformant() {
    let platform = Arc::new(cc_mock_platform::MockPlatform::full());
    let core = cc_core::new_core(platform);
    core_conformance(core).await;
}

#[tokio::test]
async fn mock_platform_full_is_conformant() {
    let platform = Arc::new(cc_mock_platform::MockPlatform::full());
    platform_conformance(platform).await;
}

#[tokio::test]
async fn mock_platform_tun_only_is_conformant() {
    let platform = Arc::new(cc_mock_platform::MockPlatform::tun_only());
    platform_conformance(platform).await;
}
