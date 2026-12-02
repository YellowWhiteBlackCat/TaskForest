//! test-intent: behavior
//! Scene rows without a CORE-04 or CORE-08 cell retain an explicit owner decision.

use super::*;
use taskmanager_ui_contract::SurfaceDecision;

#[test]
fn vertical_nav_and_sidebar_edit_have_typed_accepted_differences() {
    let decisions = scene_decisions();
    assert_eq!(decisions.len(), 2);
    assert_eq!(
        decisions.map(|entry| entry.scene.scene()),
        ["vertical-nav", "sidebar-edit"]
    );
    for entry in decisions {
        match entry.decision {
            SurfaceDecision::AcceptedDifference { route, reason } => {
                assert!(!route.trim().is_empty());
                assert!(!reason.trim().is_empty());
            }
            other => panic!(
                "{} must remain an accepted difference, got {other:?}",
                entry.scene.scene()
            ),
        }
    }
}

#[test]
fn vertical_nav_reason_names_the_delivered_rail() {
    let vertical = scene_decisions()
        .into_iter()
        .find(|entry| entry.scene.scene() == "vertical-nav")
        .expect("vertical-nav decision");
    assert!(
        matches!(
            vertical.decision,
            SurfaceDecision::AcceptedDifference { reason, .. }
                if reason.contains("ten-cell icon-and-label vertical rail")
                    && reason.contains("collapsible icon-only rail")
        ),
        "vertical-nav must describe the fixed terminal rail, not claim that no rail exists"
    );
}
