//! Shared vocabulary for the 0.9.0 competitive-parity workbench (UIFRAME-161).
//!
//! The 0.9.0 capability cluster spans process deep inspection, file/socket
//! investigation, diagnostics, long-range history, policy rules, resident
//! surfaces and local read-only integrations. This module owns the
//! platform-neutral capability, domain, evidence-kind and platform-posture
//! vocabulary so those capabilities never grow a second frontend-local model.
//!
//! Runtime observations always use [`taskforest_core::core::DiagnosticEvidenceState`]
//! (observed plus missing observation, permission denied, unsupported and
//! externally blocked). The [`ParityPlatformPosture`] values here are the
//! *planned platform contract* for each capability, not a claim that a runtime
//! provider has delivered the fact on any host. Localized labels live in
//! `crate::i18n`; the `FeatureId` / scene / column registry lives in
//! `taskmanager-ui-contract`.

use serde::Serialize;
use taskforest_contract::PlatformAxis;
use taskforest_core::core::DiagnosticSourceIdentity;
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;

/// The stable capability vocabulary shared by NSH, TUI and platform/application
/// projections in the 0.9.0 competitive-parity cluster.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParityCapability {
    ProcessDeepInspection,
    OnDemandDiagnostics,
    FileOccupationAudit,
    PortConnectionBrowser,
    ResourceLeakHeuristic,
    ProcessAutomationPolicy,
    ProcessResourceBudget,
    AcceleratorAttribution,
    OptionalHardwareSensors,
    MacosEnergySensors,
    MacosFileSocketInventory,
    StartupInventoryExtension,
    SystemEntryIntegration,
    LongRangeHistoryPlayback,
    LocalReadOnlyMcp,
    StructuredExport,
    ResidentMonitor,
    CustomDashboard,
    BatchAndCompoundQuery,
    ServiceStartupDangerActions,
    ContainerSandboxInventory,
    LocalReadOnlyWeb,
}

impl ParityCapability {
    /// Every capability, in canonical order.
    pub const ALL: [Self; 22] = [
        Self::ProcessDeepInspection,
        Self::OnDemandDiagnostics,
        Self::FileOccupationAudit,
        Self::PortConnectionBrowser,
        Self::ResourceLeakHeuristic,
        Self::ProcessAutomationPolicy,
        Self::ProcessResourceBudget,
        Self::AcceleratorAttribution,
        Self::OptionalHardwareSensors,
        Self::MacosEnergySensors,
        Self::MacosFileSocketInventory,
        Self::StartupInventoryExtension,
        Self::SystemEntryIntegration,
        Self::LongRangeHistoryPlayback,
        Self::LocalReadOnlyMcp,
        Self::StructuredExport,
        Self::ResidentMonitor,
        Self::CustomDashboard,
        Self::BatchAndCompoundQuery,
        Self::ServiceStartupDangerActions,
        Self::ContainerSandboxInventory,
        Self::LocalReadOnlyWeb,
    ];

    /// Stable machine-readable token used by exports, audit and parity gates.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::ProcessDeepInspection => "process_deep_inspection",
            Self::OnDemandDiagnostics => "on_demand_diagnostics",
            Self::FileOccupationAudit => "file_occupation_audit",
            Self::PortConnectionBrowser => "port_connection_browser",
            Self::ResourceLeakHeuristic => "resource_leak_heuristic",
            Self::ProcessAutomationPolicy => "process_automation_policy",
            Self::ProcessResourceBudget => "process_resource_budget",
            Self::AcceleratorAttribution => "accelerator_attribution",
            Self::OptionalHardwareSensors => "optional_hardware_sensors",
            Self::MacosEnergySensors => "macos_energy_sensors",
            Self::MacosFileSocketInventory => "macos_file_socket_inventory",
            Self::StartupInventoryExtension => "startup_inventory_extension",
            Self::SystemEntryIntegration => "system_entry_integration",
            Self::LongRangeHistoryPlayback => "long_range_history_playback",
            Self::LocalReadOnlyMcp => "local_read_only_mcp",
            Self::StructuredExport => "structured_export",
            Self::ResidentMonitor => "resident_monitor",
            Self::CustomDashboard => "custom_dashboard",
            Self::BatchAndCompoundQuery => "batch_and_compound_query",
            Self::ServiceStartupDangerActions => "service_startup_danger_actions",
            Self::ContainerSandboxInventory => "container_sandbox_inventory",
            Self::LocalReadOnlyWeb => "local_read_only_web",
        }
    }

    /// Locale-catalog key owned by the application i18n owner.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::ProcessDeepInspection => "parity.capability.process_deep_inspection",
            Self::OnDemandDiagnostics => "parity.capability.on_demand_diagnostics",
            Self::FileOccupationAudit => "parity.capability.file_occupation_audit",
            Self::PortConnectionBrowser => "parity.capability.port_connection_browser",
            Self::ResourceLeakHeuristic => "parity.capability.resource_leak_heuristic",
            Self::ProcessAutomationPolicy => "parity.capability.process_automation_policy",
            Self::ProcessResourceBudget => "parity.capability.process_resource_budget",
            Self::AcceleratorAttribution => "parity.capability.accelerator_attribution",
            Self::OptionalHardwareSensors => "parity.capability.optional_hardware_sensors",
            Self::MacosEnergySensors => "parity.capability.macos_energy_sensors",
            Self::MacosFileSocketInventory => "parity.capability.macos_file_socket_inventory",
            Self::StartupInventoryExtension => "parity.capability.startup_inventory_extension",
            Self::SystemEntryIntegration => "parity.capability.system_entry_integration",
            Self::LongRangeHistoryPlayback => "parity.capability.long_range_history_playback",
            Self::LocalReadOnlyMcp => "parity.capability.local_read_only_mcp",
            Self::StructuredExport => "parity.capability.structured_export",
            Self::ResidentMonitor => "parity.capability.resident_monitor",
            Self::CustomDashboard => "parity.capability.custom_dashboard",
            Self::BatchAndCompoundQuery => "parity.capability.batch_and_compound_query",
            Self::ServiceStartupDangerActions => "parity.capability.service_startup_danger_actions",
            Self::ContainerSandboxInventory => "parity.capability.container_sandbox_inventory",
            Self::LocalReadOnlyWeb => "parity.capability.local_read_only_web",
        }
    }

    /// The product domain this capability belongs to.
    #[must_use]
    pub const fn domain(self) -> ParityDomain {
        match self {
            Self::ProcessDeepInspection
            | Self::AcceleratorAttribution
            | Self::BatchAndCompoundQuery => ParityDomain::ProcessInspection,
            Self::FileOccupationAudit
            | Self::PortConnectionBrowser
            | Self::MacosFileSocketInventory => ParityDomain::FilesNetwork,
            Self::OnDemandDiagnostics
            | Self::ResourceLeakHeuristic
            | Self::OptionalHardwareSensors
            | Self::MacosEnergySensors
            | Self::ContainerSandboxInventory => ParityDomain::Diagnostics,
            Self::LongRangeHistoryPlayback | Self::StructuredExport => ParityDomain::History,
            Self::ProcessAutomationPolicy
            | Self::ProcessResourceBudget
            | Self::StartupInventoryExtension
            | Self::ServiceStartupDangerActions => ParityDomain::Policy,
            Self::ResidentMonitor | Self::CustomDashboard => ParityDomain::Surfaces,
            Self::SystemEntryIntegration | Self::LocalReadOnlyMcp | Self::LocalReadOnlyWeb => {
                ParityDomain::Integration
            }
        }
    }

    /// Planned platform posture for this capability on `axis`.
    ///
    /// This is a static contract statement, not runtime delivery evidence:
    /// `Native` means the platform provider is expected to supply the fact,
    /// `Projection` means the capability is a shared projection over existing
    /// telemetry with no OS source step of its own, `Partial` states the
    /// bounded platform scope, `Unsupported` names a permanent platform
    /// limitation in this scope, and `ExternalBlocked` names an external
    /// hardware/ADR/host prerequisite. Runtime failures still carry
    /// [`taskforest_core::core::DiagnosticEvidenceState`].
    #[must_use]
    pub const fn platform_posture(self, axis: PlatformAxis) -> ParityPlatformPosture {
        use ParityPlatformPosture::{ExternalBlocked, Native, Partial, Projection, Unsupported};
        match self {
            Self::ProcessDeepInspection => match axis {
                PlatformAxis::Linux | PlatformAxis::Windows => Native,
                PlatformAxis::Macos => {
                    Partial("partial thread/VMA facts; full handle/socket depth pending")
                }
            },
            Self::OnDemandDiagnostics => match axis {
                PlatformAxis::Linux => {
                    Partial("core dump and bounded stack sampling depend on permissions/tools")
                }
                PlatformAxis::Windows | PlatformAxis::Macos => Native,
            },
            Self::FileOccupationAudit => match axis {
                PlatformAxis::Linux | PlatformAxis::Windows => Native,
                PlatformAxis::Macos => Partial("open-file reverse lookup depends on PLAT-0904"),
            },
            Self::PortConnectionBrowser => match axis {
                PlatformAxis::Linux | PlatformAxis::Windows => Native,
                PlatformAxis::Macos => Partial("socket attribution depends on PLAT-0904"),
            },
            Self::ResourceLeakHeuristic => Projection,
            Self::ProcessAutomationPolicy => match axis {
                PlatformAxis::Linux | PlatformAxis::Windows => Native,
                PlatformAxis::Macos => Partial(
                    "CPU affinity and efficiency actions remain typed Unsupported where \
                     unavailable",
                ),
            },
            Self::ProcessResourceBudget => match axis {
                PlatformAxis::Linux | PlatformAxis::Windows => Native,
                PlatformAxis::Macos => {
                    Unsupported("macOS has no per-process hard quota primitive in the 0.9 scope")
                }
            },
            Self::AcceleratorAttribution => match axis {
                PlatformAxis::Linux => Partial("DRM accel/NPU visibility is driver-dependent"),
                PlatformAxis::Windows => Native,
                PlatformAxis::Macos => {
                    Partial("ANE attribution requires helper or powermetrics permission")
                }
            },
            Self::OptionalHardwareSensors => match axis {
                PlatformAxis::Linux => Native,
                PlatformAxis::Windows => ExternalBlocked(
                    "signed optional-sensor ADR, driver boundary and hardware receipt",
                ),
                PlatformAxis::Macos => Partial("IOKit/powermetrics reads depend on permissions"),
            },
            Self::MacosEnergySensors => match axis {
                PlatformAxis::Linux => Partial("RAPL/battery subset only"),
                PlatformAxis::Windows => Partial("power/battery/GPU subset only"),
                PlatformAxis::Macos => Native,
            },
            Self::MacosFileSocketInventory => match axis {
                PlatformAxis::Linux | PlatformAxis::Windows => Native,
                PlatformAxis::Macos => {
                    Partial("macOS system processes stay typed partial/permission denied")
                }
            },
            Self::StartupInventoryExtension => Native,
            Self::SystemEntryIntegration => match axis {
                PlatformAxis::Linux => {
                    Partial("desktop entry or hotkey only; no task-manager replacement")
                }
                PlatformAxis::Windows => Native,
                PlatformAxis::Macos => Partial(
                    "global hotkey depends on accessibility permission; no task-manager \
                     replacement",
                ),
            },
            Self::LongRangeHistoryPlayback
            | Self::LocalReadOnlyMcp
            | Self::StructuredExport
            | Self::CustomDashboard
            | Self::LocalReadOnlyWeb => Projection,
            Self::ResidentMonitor => match axis {
                PlatformAxis::Linux => Partial("tray/Wayland availability is host-dependent"),
                PlatformAxis::Windows | PlatformAxis::Macos => Native,
            },
            Self::BatchAndCompoundQuery => match axis {
                PlatformAxis::Linux | PlatformAxis::Windows => Native,
                PlatformAxis::Macos => {
                    Partial("hard affinity is not exposed on macOS; cells stay typed Unsupported")
                }
            },
            Self::ServiceStartupDangerActions => match axis {
                PlatformAxis::Linux | PlatformAxis::Windows => Native,
                PlatformAxis::Macos => Partial(
                    "launchd/BTM mutations depend on permissions; unsupported cells stay typed",
                ),
            },
            Self::ContainerSandboxInventory => match axis {
                PlatformAxis::Linux => {
                    Partial("cgroup/runtime access depends on daemon/permissions")
                }
                PlatformAxis::Windows => {
                    Partial("container runtime availability is external/typed")
                }
                PlatformAxis::Macos => {
                    Unsupported("no container runtime integration is planned in the 0.9 scope")
                }
            },
        }
    }
}

/// The product domain a parity capability belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParityDomain {
    ProcessInspection,
    FilesNetwork,
    Diagnostics,
    History,
    Policy,
    Surfaces,
    Integration,
}

impl ParityDomain {
    /// Every domain, in canonical order.
    pub const ALL: [Self; 7] = [
        Self::ProcessInspection,
        Self::FilesNetwork,
        Self::Diagnostics,
        Self::History,
        Self::Policy,
        Self::Surfaces,
        Self::Integration,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::ProcessInspection => "process_inspection",
            Self::FilesNetwork => "files_network",
            Self::Diagnostics => "diagnostics",
            Self::History => "history",
            Self::Policy => "policy",
            Self::Surfaces => "surfaces",
            Self::Integration => "integration",
        }
    }

    /// Locale-catalog key owned by the application i18n owner.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::ProcessInspection => "parity.domain.process_inspection",
            Self::FilesNetwork => "parity.domain.files_network",
            Self::Diagnostics => "parity.domain.diagnostics",
            Self::History => "parity.domain.history",
            Self::Policy => "parity.domain.policy",
            Self::Surfaces => "parity.domain.surfaces",
            Self::Integration => "parity.domain.integration",
        }
    }
}

/// The evidence shape a parity capability presents in shared projections.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParityEvidenceKind {
    ProcessFacts,
    FileSocketQuery,
    DiagnosticReport,
    Timeline,
    PolicyLedger,
    ExportDocument,
    SurfaceProjection,
    ProtocolTool,
}

impl ParityEvidenceKind {
    /// Every evidence kind, in canonical order.
    pub const ALL: [Self; 8] = [
        Self::ProcessFacts,
        Self::FileSocketQuery,
        Self::DiagnosticReport,
        Self::Timeline,
        Self::PolicyLedger,
        Self::ExportDocument,
        Self::SurfaceProjection,
        Self::ProtocolTool,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::ProcessFacts => "process_facts",
            Self::FileSocketQuery => "file_socket_query",
            Self::DiagnosticReport => "diagnostic_report",
            Self::Timeline => "timeline",
            Self::PolicyLedger => "policy_ledger",
            Self::ExportDocument => "export_document",
            Self::SurfaceProjection => "surface_projection",
            Self::ProtocolTool => "protocol_tool",
        }
    }

    /// Locale-catalog key owned by the application i18n owner.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::ProcessFacts => "parity.evidence.process_facts",
            Self::FileSocketQuery => "parity.evidence.file_socket_query",
            Self::DiagnosticReport => "parity.evidence.diagnostic_report",
            Self::Timeline => "parity.evidence.timeline",
            Self::PolicyLedger => "parity.evidence.policy_ledger",
            Self::ExportDocument => "parity.evidence.export_document",
            Self::SurfaceProjection => "parity.evidence.surface_projection",
            Self::ProtocolTool => "parity.evidence.protocol_tool",
        }
    }
}

/// Planned platform posture declared per `(capability, platform)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParityPlatformPosture {
    /// The platform provider is expected to supply the underlying fact.
    Native,
    /// The capability is a shared projection/transport over existing telemetry.
    Projection,
    /// The platform is expected to supply only the stated bounded scope.
    Partial(&'static str),
    /// Permanently unavailable on this platform within the 0.9 scope.
    Unsupported(&'static str),
    /// Blocked on an external hardware, ADR or host prerequisite.
    ExternalBlocked(&'static str),
}

impl ParityPlatformPosture {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Projection => "projection",
            Self::Partial(_) => "partial",
            Self::Unsupported(_) => "unsupported",
            Self::ExternalBlocked(_) => "external_blocked",
        }
    }

    /// The typed reason carried by non-simple postures.
    #[must_use]
    pub const fn note(self) -> Option<&'static str> {
        match self {
            Self::Native | Self::Projection => None,
            Self::Partial(reason) | Self::Unsupported(reason) | Self::ExternalBlocked(reason) => {
                Some(reason)
            }
        }
    }

    /// Locale-catalog key owned by the application i18n owner.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Native => "parity.posture.native",
            Self::Projection => "parity.posture.projection",
            Self::Partial(_) => "parity.posture.partial",
            Self::Unsupported(_) => "parity.posture.unsupported",
            Self::ExternalBlocked(_) => "parity.posture.external_blocked",
        }
    }
}

/// One typed observation of a parity capability.
///
/// An unavailable projection keeps only its capability and typed unavailable
/// state: source and detail are dropped so a missing, denied, unsupported or
/// externally blocked capability can never carry fabricated rows or zeros.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParityCapabilityProjection {
    pub capability: ParityCapability,
    pub state: DiagnosticEvidenceState,
    pub source: Option<DiagnosticSourceIdentity>,
    pub detail: Option<String>,
}

impl ParityCapabilityProjection {
    /// An observed projection with its source identity.
    #[must_use]
    pub fn observed(capability: ParityCapability, source: DiagnosticSourceIdentity) -> Self {
        Self {
            capability,
            state: DiagnosticEvidenceState::Observed,
            source: Some(source),
            detail: None,
        }
    }

    /// An honest unavailable projection; no source or detail is attached.
    #[must_use]
    pub fn unavailable(capability: ParityCapability, state: DiagnosticEvidenceState) -> Self {
        let state = if state.is_observed() {
            DiagnosticEvidenceState::MissingObservation
        } else {
            state
        };
        Self {
            capability,
            state,
            source: None,
            detail: None,
        }
    }

    /// Attach detail only to an observed projection; unavailable states keep
    /// their detail empty rather than fabricating a result.
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        if self.state.is_observed() {
            self.detail = Some(detail.into());
        }
        self
    }

    /// Whether this projection carries a real observation.
    #[must_use]
    pub const fn is_observed(&self) -> bool {
        self.state.is_observed()
    }
}

#[cfg(test)]
#[path = "../tests/headless/application_parity_workbench_tests.rs"]
mod tests;
