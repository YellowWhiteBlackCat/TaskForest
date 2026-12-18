//! NSH terminal's CORE-04 functional-intent declaration (ADR-066).
//!
//! The NSH terminal consumes the unified `taskmanager-nsh-surface` session
//! and shared components in character cells. Desktop-only modal panels or
//! graphical window capture remain explicitly declared `Unsupported` or
//! `AcceptedDifference` — never silently omitted.

use taskmanager_ui_contract::{
    FrontendFunctionalDeclaration, FrontendShape, FunctionalEntry, ProductIntent, SurfaceDecision,
};

/// Declare the NSH terminal's complete CORE-04 surface decision set.
#[must_use]
pub fn functional_declaration() -> FrontendFunctionalDeclaration {
    FrontendFunctionalDeclaration {
        frontend: FrontendShape::Tui,
        entries: ProductIntent::ALL
            .into_iter()
            .map(|intent| FunctionalEntry {
                intent,
                decision: decision(intent),
            })
            .collect(),
    }
}

const fn decision(intent: ProductIntent) -> SurfaceDecision {
    match intent {
        ProductIntent::AlertRuleToggle => SurfaceDecision::Unsupported {
            reason: "managed alert-rule controls are mounted on the NSH desktop surface; the NSH \
                     terminal surfaces active alert summaries and Alert Event History instead",
        },
        ProductIntent::AlertRuleAuthoring => SurfaceDecision::Unsupported {
            reason: "managed alert-rule authoring is mounted on the NSH desktop surface only",
        },
        ProductIntent::AlertRuleTransfer => SurfaceDecision::Unsupported {
            reason: "alert-rule import and export are mounted on the NSH desktop surface only",
        },
        ProductIntent::ActiveAlerts => SurfaceDecision::AcceptedDifference {
            route: "system.dashboard.active-alerts",
            reason: "the NSH terminal projects active alert counts on the System Dashboard and \
                     links directly to the shared Event Center rather than a floating drawer",
        },
        ProductIntent::AlertEventHistory => SurfaceDecision::Shared {
            route: "dashboard.alert-events",
        },
        ProductIntent::ServiceDetails => SurfaceDecision::Shared {
            route: "services.details-column",
        },
        ProductIntent::ServiceDependencies => SurfaceDecision::Shared {
            route: "services.details.dependencies",
        },
        ProductIntent::ServiceLogs => SurfaceDecision::Shared {
            route: "services.log-panel",
        },
        ProductIntent::ServiceLogExport => SurfaceDecision::Shared {
            route: "services.log-panel.export",
        },
        ProductIntent::ProcessAffinityEditor => SurfaceDecision::Shared {
            route: "processes.affinity-modal",
        },
        ProductIntent::SmartSelfTest => SurfaceDecision::Shared {
            route: "performance.disk.smart-self-test",
        },
        ProductIntent::DiagnosticBundle => SurfaceDecision::Unsupported {
            reason: "the interactive diagnostic bundle preview/write modal is mounted on the NSH \
                     desktop surface; CLI --export-diagnostic-bundle covers terminal exports",
        },
        ProductIntent::CurrentWindowScreenshot => SurfaceDecision::Unsupported {
            reason: "current-window PNG capture is a graphical desktop host capability only",
        },
        ProductIntent::FirstRunSetup => SurfaceDecision::Unsupported {
            reason: "the first-run setup modal is mounted on the NSH desktop surface only",
        },
        ProductIntent::GpuMetricInspection => SurfaceDecision::AcceptedDifference {
            route: "performance.gpu.metric-cycle",
            reason: "the NSH terminal cycles the active GPU metric by keyboard inside the shared \
                     Performance view while NSH desktop renders parallel metric cards",
        },
        ProductIntent::TransientFeedback => SurfaceDecision::AcceptedDifference {
            route: "nsh-status",
            reason: "the NSH terminal projects transient feedback onto the shared single-line NSH \
                     status band in character cells rather than floating desktop overlays",
        },
    }
}

#[cfg(test)]
#[path = "../tests/headless/functional_tests.rs"]
mod tests;
