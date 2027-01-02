//! Shared 0.9 operations-settings vocabulary for NSH and TUI (UIFRAME-159).
//!
//! One registry owns every ops setting's stable identifier, category, risk
//! level, default-off value, consent requirement, local/remote scope, source
//! task, scene token, existing `FeatureId` reference, consent token and risk
//! version. Rows expose stable i18n key tokens only; localized copy lives with
//! the application i18n owner.

use taskforest_core::core::FailureKind;

use crate::feature_coverage::FeatureId;

/// Number of registered 0.9 operations settings.
pub const OPS_SETTING_COUNT: usize = 10;

/// Current contract revision of the registered ops risk model.
pub const OPS_RISK_VERSION: u32 = 1;

/// Product category of one operations setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OpsSettingCategory {
    Exporter,
    ScheduledReports,
    AlertRouting,
    HistoryRetention,
    RemoteHosts,
    McpService,
    LocalWebDashboard,
    ResidentMonitoring,
    ProcessAutomation,
    ResourceBudget,
}

impl OpsSettingCategory {
    /// Every category in canonical order.
    pub const ALL: [Self; OPS_SETTING_COUNT] = [
        Self::Exporter,
        Self::ScheduledReports,
        Self::AlertRouting,
        Self::HistoryRetention,
        Self::RemoteHosts,
        Self::McpService,
        Self::LocalWebDashboard,
        Self::ResidentMonitoring,
        Self::ProcessAutomation,
        Self::ResourceBudget,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Exporter => "exporter",
            Self::ScheduledReports => "scheduled_reports",
            Self::AlertRouting => "alert_routing",
            Self::HistoryRetention => "history_retention",
            Self::RemoteHosts => "remote_hosts",
            Self::McpService => "mcp_service",
            Self::LocalWebDashboard => "local_web_dashboard",
            Self::ResidentMonitoring => "resident_monitoring",
            Self::ProcessAutomation => "process_automation",
            Self::ResourceBudget => "resource_budget",
        }
    }

    /// Stable locale-catalog key token owned by the application i18n owner.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Exporter => "ops.category.exporter",
            Self::ScheduledReports => "ops.category.scheduled_reports",
            Self::AlertRouting => "ops.category.alert_routing",
            Self::HistoryRetention => "ops.category.history_retention",
            Self::RemoteHosts => "ops.category.remote_hosts",
            Self::McpService => "ops.category.mcp_service",
            Self::LocalWebDashboard => "ops.category.local_web_dashboard",
            Self::ResidentMonitoring => "ops.category.resident_monitoring",
            Self::ProcessAutomation => "ops.category.process_automation",
            Self::ResourceBudget => "ops.category.resource_budget",
        }
    }
}

/// Stable identifier of one 0.9 operations setting switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OpsSettingId {
    Exporter,
    ScheduledSnapshots,
    AlertRouting,
    HistoryRetention,
    RemoteHosts,
    McpService,
    LocalWebDashboard,
    ResidentMonitoring,
    ProcessAutomation,
    ResourceBudget,
}

impl OpsSettingId {
    /// Every setting in canonical display order.
    pub const ALL: [Self; OPS_SETTING_COUNT] = [
        Self::Exporter,
        Self::ScheduledSnapshots,
        Self::AlertRouting,
        Self::HistoryRetention,
        Self::RemoteHosts,
        Self::McpService,
        Self::LocalWebDashboard,
        Self::ResidentMonitoring,
        Self::ProcessAutomation,
        Self::ResourceBudget,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Exporter => "exporter",
            Self::ScheduledSnapshots => "scheduled_snapshots",
            Self::AlertRouting => "alert_routing",
            Self::HistoryRetention => "history_retention",
            Self::RemoteHosts => "remote_hosts",
            Self::McpService => "mcp_service",
            Self::LocalWebDashboard => "local_web_dashboard",
            Self::ResidentMonitoring => "resident_monitoring",
            Self::ProcessAutomation => "process_automation",
            Self::ResourceBudget => "resource_budget",
        }
    }

    /// Stable locale-catalog key token owned by the application i18n owner.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Exporter => "ops.setting.exporter",
            Self::ScheduledSnapshots => "ops.setting.scheduled_snapshots",
            Self::AlertRouting => "ops.setting.alert_routing",
            Self::HistoryRetention => "ops.setting.history_retention",
            Self::RemoteHosts => "ops.setting.remote_hosts",
            Self::McpService => "ops.setting.mcp_service",
            Self::LocalWebDashboard => "ops.setting.local_web_dashboard",
            Self::ResidentMonitoring => "ops.setting.resident_monitoring",
            Self::ProcessAutomation => "ops.setting.process_automation",
            Self::ResourceBudget => "ops.setting.resource_budget",
        }
    }

    /// Product category owning this setting.
    #[must_use]
    pub const fn category(self) -> OpsSettingCategory {
        match self {
            Self::Exporter => OpsSettingCategory::Exporter,
            Self::ScheduledSnapshots => OpsSettingCategory::ScheduledReports,
            Self::AlertRouting => OpsSettingCategory::AlertRouting,
            Self::HistoryRetention => OpsSettingCategory::HistoryRetention,
            Self::RemoteHosts => OpsSettingCategory::RemoteHosts,
            Self::McpService => OpsSettingCategory::McpService,
            Self::LocalWebDashboard => OpsSettingCategory::LocalWebDashboard,
            Self::ResidentMonitoring => OpsSettingCategory::ResidentMonitoring,
            Self::ProcessAutomation => OpsSettingCategory::ProcessAutomation,
            Self::ResourceBudget => OpsSettingCategory::ResourceBudget,
        }
    }

    /// Roadmap task that owns this setting.
    #[must_use]
    pub const fn source_task(self) -> &'static str {
        match self {
            Self::Exporter => "OPS-0901",
            Self::ScheduledSnapshots => "OPS-0902",
            Self::AlertRouting => "OPS-0903",
            Self::HistoryRetention => "OPS-0904",
            Self::RemoteHosts => "OPS-0906/0907",
            Self::McpService => "OPS-0910",
            Self::LocalWebDashboard => "OPS-0917",
            Self::ResidentMonitoring => "OPS-0912",
            Self::ProcessAutomation => "DIAG-0906",
            Self::ResourceBudget => "DIAG-0907",
        }
    }

    /// Stable scene token for this setting's ops-settings panel.
    #[must_use]
    pub const fn scene_token(self) -> &'static str {
        match self {
            Self::Exporter => "ops.settings.panel.exporter",
            Self::ScheduledSnapshots => "ops.settings.panel.scheduled-snapshots",
            Self::AlertRouting => "ops.settings.panel.alert-routing",
            Self::HistoryRetention => "ops.settings.panel.history-retention",
            Self::RemoteHosts => "ops.settings.panel.remote-hosts",
            Self::McpService => "ops.settings.panel.mcp-service",
            Self::LocalWebDashboard => "ops.settings.panel.local-web-dashboard",
            Self::ResidentMonitoring => "ops.settings.panel.resident-monitoring",
            Self::ProcessAutomation => "ops.settings.panel.process-automation",
            Self::ResourceBudget => "ops.settings.panel.resource-budget",
        }
    }

    /// Consent binding token for this setting's current risk model.
    #[must_use]
    pub const fn consent_token(self) -> &'static str {
        match self {
            Self::Exporter => "ops.consent.exporter.v1",
            Self::ScheduledSnapshots => "ops.consent.scheduled-snapshots.v1",
            Self::AlertRouting => "ops.consent.alert-routing.v1",
            Self::HistoryRetention => "ops.consent.history-retention.v1",
            Self::RemoteHosts => "ops.consent.remote-hosts.v1",
            Self::McpService => "ops.consent.mcp-service.v1",
            Self::LocalWebDashboard => "ops.consent.local-web-dashboard.v1",
            Self::ResidentMonitoring => "ops.consent.resident-monitoring.v1",
            Self::ProcessAutomation => "ops.consent.process-automation.v1",
            Self::ResourceBudget => "ops.consent.resource-budget.v1",
        }
    }
}

/// Risk level of enabling one operations setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OpsRiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

impl OpsRiskLevel {
    /// Every risk level in ascending order.
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Critical];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Low => "ops.risk.low",
            Self::Medium => "ops.risk.medium",
            Self::High => "ops.risk.high",
            Self::Critical => "ops.risk.critical",
        }
    }

    /// High and critical risk require an explicit risk acknowledgement.
    #[must_use]
    pub const fn requires_explicit_acknowledgement(self) -> bool {
        matches!(self, Self::High | Self::Critical)
    }
}

/// Consent gate requirement kind carried by one setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ConsentRequirement {
    None,
    Single,
    ExplicitRiskAcknowledgement,
    TwoStep,
}

impl ConsentRequirement {
    /// Every requirement kind in ascending order.
    pub const ALL: [Self; 4] = [
        Self::None,
        Self::Single,
        Self::ExplicitRiskAcknowledgement,
        Self::TwoStep,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Single => "single",
            Self::ExplicitRiskAcknowledgement => "explicit_risk_acknowledgement",
            Self::TwoStep => "two_step",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::None => "ops.consent.requirement.none",
            Self::Single => "ops.consent.requirement.single",
            Self::ExplicitRiskAcknowledgement => {
                "ops.consent.requirement.explicit_risk_acknowledgement"
            }
            Self::TwoStep => "ops.consent.requirement.two_step",
        }
    }

    /// Whether enabling requires a matching consent grant.
    #[must_use]
    pub const fn requires_consent(self) -> bool {
        !matches!(self, Self::None)
    }

    /// Whether enabling requires an explicit risk acknowledgement.
    #[must_use]
    pub const fn requires_risk_acknowledgement(self) -> bool {
        matches!(self, Self::ExplicitRiskAcknowledgement | Self::TwoStep)
    }

    /// Whether enabling requires the second confirmation step.
    #[must_use]
    pub const fn requires_second_confirmation(self) -> bool {
        matches!(self, Self::TwoStep)
    }
}

/// Local-versus-remote scope of one setting or host row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OpsScope {
    Local,
    Remote,
}

impl OpsScope {
    /// Every scope in canonical order.
    pub const ALL: [Self; 2] = [Self::Local, Self::Remote];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Remote => "remote",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Local => "ops.scope.local",
            Self::Remote => "ops.scope.remote",
        }
    }
}

/// Default-off switch value vocabulary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OpsToggleValue {
    #[default]
    Disabled,
    Enabled,
}

impl OpsToggleValue {
    /// Every toggle value in canonical order.
    pub const ALL: [Self; 2] = [Self::Disabled, Self::Enabled];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Enabled => "enabled",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Disabled => "ops.toggle.disabled",
            Self::Enabled => "ops.toggle.enabled",
        }
    }

    /// Whether this value enables the switch.
    #[must_use]
    pub const fn is_enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }
}

/// Capability availability state of one setting row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OpsCapabilityAvailability {
    Available,
    MissingObservation,
    PermissionDenied,
    Unsupported,
    ExternalBlocked,
}

impl OpsCapabilityAvailability {
    /// Every availability state in canonical order.
    pub const ALL: [Self; 5] = [
        Self::Available,
        Self::MissingObservation,
        Self::PermissionDenied,
        Self::Unsupported,
        Self::ExternalBlocked,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::MissingObservation => "missing_observation",
            Self::PermissionDenied => "permission_denied",
            Self::Unsupported => "unsupported",
            Self::ExternalBlocked => "external_blocked",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Available => "ops.availability.available",
            Self::MissingObservation => "ops.availability.missing_observation",
            Self::PermissionDenied => "ops.availability.permission_denied",
            Self::Unsupported => "ops.availability.unsupported",
            Self::ExternalBlocked => "ops.availability.external_blocked",
        }
    }

    /// Whether the capability is available to the current surface.
    #[must_use]
    pub const fn is_available(self) -> bool {
        matches!(self, Self::Available)
    }

    /// Fold a core failure kind into an honest availability state.
    #[must_use]
    pub const fn from_failure_kind(kind: FailureKind) -> Self {
        match kind {
            FailureKind::Unsupported => Self::Unsupported,
            FailureKind::PermissionDenied | FailureKind::RequiresEscalation => {
                Self::PermissionDenied
            }
            FailureKind::MissingDependency
            | FailureKind::TimedOut
            | FailureKind::TemporarilyUnavailable
            | FailureKind::ProviderFault
            | FailureKind::Rejected => Self::ExternalBlocked,
            FailureKind::IdentityChanged => Self::MissingObservation,
        }
    }
}

/// Typed status projection state of one operations setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpsStatusState {
    Disabled,
    Enabled,
    Starting,
    Degraded,
    Stopped,
    Failed { reason: FailureKind },
    PendingConsent,
}

impl OpsStatusState {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Enabled => "enabled",
            Self::Starting => "starting",
            Self::Degraded => "degraded",
            Self::Stopped => "stopped",
            Self::Failed { .. } => "failed",
            Self::PendingConsent => "pending_consent",
        }
    }

    /// Stable locale-catalog key token for the projected value/state.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Disabled => "ops.status.disabled",
            Self::Enabled => "ops.status.enabled",
            Self::Starting => "ops.status.starting",
            Self::Degraded => "ops.status.degraded",
            Self::Stopped => "ops.status.stopped",
            Self::Failed { .. } => "ops.status.failed",
            Self::PendingConsent => "ops.status.pending_consent",
        }
    }

    /// Typed failure reason when the status is `Failed`.
    #[must_use]
    pub const fn failure_reason(self) -> Option<FailureKind> {
        match self {
            Self::Failed { reason } => Some(reason),
            _ => None,
        }
    }

    /// Whether the setting is currently enabled.
    #[must_use]
    pub const fn is_enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }

    /// Whether the setting is in a failed state.
    #[must_use]
    pub const fn is_failed(self) -> bool {
        matches!(self, Self::Failed { .. })
    }
}

/// Whether one setting row has an audit receipt reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AuditReceiptPresence {
    Absent,
    Present,
}

impl AuditReceiptPresence {
    /// Every presence state in canonical order.
    pub const ALL: [Self; 2] = [Self::Absent, Self::Present];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Present => "present",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Absent => "ops.audit_receipt.absent",
            Self::Present => "ops.audit_receipt.present",
        }
    }

    /// Whether an audit receipt reference is present.
    #[must_use]
    pub const fn is_present(self) -> bool {
        matches!(self, Self::Present)
    }
}

/// Secret-redaction marker carried by a projection row.
///
/// Rows never carry token, credential or path values; this marker only states
/// whether sensitive fields were redacted before projection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SecretRedactionMarker {
    None,
    Redacted,
}

impl SecretRedactionMarker {
    /// Every marker in canonical order.
    pub const ALL: [Self; 2] = [Self::None, Self::Redacted];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Redacted => "redacted",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::None => "ops.redaction.none",
            Self::Redacted => "ops.redaction.redacted",
        }
    }

    /// Whether sensitive fields were redacted.
    #[must_use]
    pub const fn is_redacted(self) -> bool {
        matches!(self, Self::Redacted)
    }
}

/// Static contract row of one 0.9 operations setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpsSettingSpec {
    pub id: OpsSettingId,
    pub category: OpsSettingCategory,
    pub risk: OpsRiskLevel,
    pub default_value: OpsToggleValue,
    pub consent_requirement: ConsentRequirement,
    pub scope: OpsScope,
    pub source_task: &'static str,
    pub scene_token: &'static str,
    pub feature: Option<FeatureId>,
    pub consent_token: &'static str,
    pub risk_version: u32,
}

const fn spec(
    id: OpsSettingId,
    risk: OpsRiskLevel,
    consent_requirement: ConsentRequirement,
    scope: OpsScope,
    feature: Option<FeatureId>,
) -> OpsSettingSpec {
    OpsSettingSpec {
        id,
        category: id.category(),
        risk,
        default_value: OpsToggleValue::Disabled,
        consent_requirement,
        scope,
        source_task: id.source_task(),
        scene_token: id.scene_token(),
        feature,
        consent_token: id.consent_token(),
        risk_version: OPS_RISK_VERSION,
    }
}

/// The one registry of every 0.9 operations setting, in canonical order.
///
/// Every setting defaults off, requires at least explicit consent and carries
/// an existing `FeatureId` where one is suitable.
pub const OPS_SETTINGS: [OpsSettingSpec; OPS_SETTING_COUNT] = [
    spec(
        OpsSettingId::Exporter,
        OpsRiskLevel::Medium,
        ConsentRequirement::Single,
        OpsScope::Local,
        Some(FeatureId::MultiFormatExport),
    ),
    spec(
        OpsSettingId::ScheduledSnapshots,
        OpsRiskLevel::Medium,
        ConsentRequirement::Single,
        OpsScope::Local,
        Some(FeatureId::SystemSnapshotDiff),
    ),
    spec(
        OpsSettingId::AlertRouting,
        OpsRiskLevel::High,
        ConsentRequirement::ExplicitRiskAcknowledgement,
        OpsScope::Local,
        Some(FeatureId::PressureNativeAlertIntegration),
    ),
    spec(
        OpsSettingId::HistoryRetention,
        OpsRiskLevel::Low,
        ConsentRequirement::Single,
        OpsScope::Local,
        Some(FeatureId::MultiResolutionRingBuffer),
    ),
    spec(
        OpsSettingId::RemoteHosts,
        OpsRiskLevel::High,
        ConsentRequirement::ExplicitRiskAcknowledgement,
        OpsScope::Remote,
        None,
    ),
    spec(
        OpsSettingId::McpService,
        OpsRiskLevel::High,
        ConsentRequirement::ExplicitRiskAcknowledgement,
        OpsScope::Local,
        Some(FeatureId::LocalReadOnlyMcpServer),
    ),
    spec(
        OpsSettingId::LocalWebDashboard,
        OpsRiskLevel::Critical,
        ConsentRequirement::TwoStep,
        OpsScope::Local,
        Some(FeatureId::LocalReadOnlyWebDashboard),
    ),
    spec(
        OpsSettingId::ResidentMonitoring,
        OpsRiskLevel::Low,
        ConsentRequirement::Single,
        OpsScope::Local,
        Some(FeatureId::ResidentMonitorSurface),
    ),
    spec(
        OpsSettingId::ProcessAutomation,
        OpsRiskLevel::Critical,
        ConsentRequirement::TwoStep,
        OpsScope::Local,
        Some(FeatureId::ProcessAutomationPolicy),
    ),
    spec(
        OpsSettingId::ResourceBudget,
        OpsRiskLevel::High,
        ConsentRequirement::ExplicitRiskAcknowledgement,
        OpsScope::Local,
        Some(FeatureId::ProcessCgroupResourceLimiting),
    ),
];

/// Look up one setting's static contract row.
#[must_use]
pub const fn ops_setting_spec(id: OpsSettingId) -> OpsSettingSpec {
    match id {
        OpsSettingId::Exporter => OPS_SETTINGS[0],
        OpsSettingId::ScheduledSnapshots => OPS_SETTINGS[1],
        OpsSettingId::AlertRouting => OPS_SETTINGS[2],
        OpsSettingId::HistoryRetention => OPS_SETTINGS[3],
        OpsSettingId::RemoteHosts => OPS_SETTINGS[4],
        OpsSettingId::McpService => OPS_SETTINGS[5],
        OpsSettingId::LocalWebDashboard => OPS_SETTINGS[6],
        OpsSettingId::ResidentMonitoring => OPS_SETTINGS[7],
        OpsSettingId::ProcessAutomation => OPS_SETTINGS[8],
        OpsSettingId::ResourceBudget => OPS_SETTINGS[9],
    }
}
