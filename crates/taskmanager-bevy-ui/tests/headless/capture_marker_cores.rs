//! test-intent: behavior
//!
//! The live Performance grid gate must not hold history replay behind a grid
//! that is not mounted. This test body lives under `tests/headless` per the
//! workspace test-layout law; the production module mounts it by path.

use super::*;

#[test]
fn replay_bypasses_the_live_performance_grid_gate() {
    assert!(!should_gate(
        Page::Performance,
        PerformancePresentation::Replay
    ));
    assert!(should_gate(
        Page::Performance,
        PerformancePresentation::Live
    ));
    assert!(!should_gate(Page::System, PerformancePresentation::Live));
}
