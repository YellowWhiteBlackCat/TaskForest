//! NSH's CORE-04 functional-intent declaration.
//!
//! NSH is the product reference surface. Every shared product intent is
//! therefore a real reference route here; a missing capability is a parity
//! defect to fix, never a deferred declaration.

use taskmanager_ui_contract::{
    FrontendFunctionalDeclaration, FrontendShape, FunctionalEntry, ProductIntent, SurfaceDecision,
};

/// Declare NSH's complete CORE-04 surface decision set.
#[must_use]
pub fn functional_declaration() -> FrontendFunctionalDeclaration {
    FrontendFunctionalDeclaration {
        frontend: FrontendShape::Nsh,
        entries: ProductIntent::ALL
            .into_iter()
            .map(|intent| FunctionalEntry {
                intent,
                decision: SurfaceDecision::Reference {
                    route: route(intent),
                },
            })
            .collect(),
    }
}

const fn route(intent: ProductIntent) -> &'static str {
    match intent {
        ProductIntent::AlertRuleToggle => "dashboard.alert-rules.toggle",
        ProductIntent::AlertRuleAuthoring => "dashboard.alert-rules.author",
        ProductIntent::AlertRuleTransfer => "dashboard.alert-rules.transfer",
        ProductIntent::ActiveAlerts => "dashboard.active-alerts",
        ProductIntent::AlertEventHistory => "dashboard.alert-events",
        ProductIntent::ServiceDetails => "services.details-column",
        ProductIntent::ServiceDependencies => "services.details.dependencies",
        ProductIntent::ServiceLogs => "services.log-panel",
        ProductIntent::ServiceLogExport => "services.log-panel.export",
        ProductIntent::ProcessAffinityEditor => "processes.affinity-modal",
        ProductIntent::SmartSelfTest => "performance.disk.smart-self-test",
        ProductIntent::DiagnosticBundle => "system.diagnostic-report.export",
        ProductIntent::CurrentWindowScreenshot => "header.window-capture",
        ProductIntent::FirstRunSetup => "first-run.wizard",
        ProductIntent::GpuMetricInspection => "performance.gpu.metric-cycle",
        ProductIntent::TransientFeedback => "footer.activity-line",
    }
}

#[cfg(test)]
#[path = "../tests/headless/functional_tests.rs"]
mod tests;
