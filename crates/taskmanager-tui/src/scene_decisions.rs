//! Scene-level accepted differences owned by the TUI surface.
//!
//! CORE-04 owns cross-frontend product intents and CORE-08 owns component
//! capabilities. A few of the 59 scene rows do not map one-to-one to either
//! registry, so their terminal-shape decision is declared here instead of
//! remaining as audit prose.

use taskmanager_ui_contract::SurfaceDecision;

/// A cross-frontend scene whose TUI presentation is deliberately different.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TuiSceneDifference {
    /// A fixed icon-and-label terminal rail replaces the desktop collapsible
    /// icon-only rail.
    VerticalNav,
    /// A bounded modal device editor replaces inline sidebar editing.
    SidebarEdit,
}

impl TuiSceneDifference {
    /// Stable scene token used by the parity audit.
    #[must_use]
    pub const fn scene(self) -> &'static str {
        match self {
            Self::VerticalNav => "vertical-nav",
            Self::SidebarEdit => "sidebar-edit",
        }
    }

    /// The TUI owner decision for this scene.
    #[must_use]
    pub const fn decision(self) -> SurfaceDecision {
        match self {
            Self::VerticalNav => SurfaceDecision::AcceptedDifference {
                route: "applications.navigation.rail",
                reason: "TUI provides a fixed ten-cell icon-and-label vertical rail toggled \
                         with F7; it does not reproduce the desktop collapsible icon-only \
                         rail",
            },
            Self::SidebarEdit => SurfaceDecision::AcceptedDifference {
                route: "performance.sidebar.editor",
                reason: "TUI edits the same visible performance-device set through a bounded \
                         modal editor instead of inline sidebar controls",
            },
        }
    }
}

/// One scene-to-owner-decision pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneDecisionEntry {
    pub scene: TuiSceneDifference,
    pub decision: SurfaceDecision,
}

/// Return the TUI's complete scene-level accepted-difference declaration.
#[must_use]
pub fn scene_decisions() -> [SceneDecisionEntry; 2] {
    TuiSceneDifference::ALL.map(|scene| SceneDecisionEntry {
        scene,
        decision: scene.decision(),
    })
}

impl TuiSceneDifference {
    const ALL: [Self; 2] = [Self::VerticalNav, Self::SidebarEdit];
}

#[cfg(test)]
#[path = "../tests/gui/scene_decisions_tests.rs"]
mod tests;
