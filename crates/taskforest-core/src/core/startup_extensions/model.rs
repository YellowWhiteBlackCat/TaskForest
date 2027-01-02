//! Model types for extended startup rows: source kinds, exact identity,
//! bounded schedule descriptions, enablement, invalidation evidence, owner
//! metadata, typed availability, and the platform support matrix.

use serde::{Deserialize, Serialize};

use crate::core::dangerous_actions::ActionPlatformSupport;
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::failure::FailureKind;
use crate::core::startup::{StartupEntryId, StartupEntryLocator, StartupScope};

/// Hard ceiling on rows retained in one extended startup source snapshot or
/// combined inventory.
pub const MAX_STARTUP_EXTENSION_ROWS: usize = 256;
/// Maximum characters retained for one stable startup extension id.
pub const MAX_STARTUP_EXTENSION_ID_CHARS: usize = 256;
/// Maximum characters retained for one locator (path, unit, task key).
pub const MAX_STARTUP_EXTENSION_LOCATOR_CHARS: usize = 4096;
/// Maximum characters retained for one display name or owner text field.
pub const MAX_STARTUP_EXTENSION_TEXT_CHARS: usize = 256;
/// Maximum characters retained for one schedule expression or summary.
pub const MAX_STARTUP_EXTENSION_SCHEDULE_CHARS: usize = 128;
/// Maximum characters retained for one backup reference.
pub const MAX_STARTUP_EXTENSION_BACKUP_REF_CHARS: usize = 256;

/// Trim and bound arbitrary fixture text to a character ceiling without
/// splitting a UTF-8 scalar. The text is descriptive only and is never
/// executed.
#[must_use]
pub fn bounded_startup_extension_text(value: &str, max_chars: usize) -> String {
    let trimmed = value.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_owned()
    } else {
        trimmed.chars().take(max_chars).collect()
    }
}

/// Extended startup source kind (beyond the baseline [`crate::core::startup::StartupSource`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupExtensionKind {
    CronJob,
    SystemdTimer,
    LaunchdAgent,
    LaunchdDaemon,
    WindowsScheduledTask,
    XdgAutostart,
    Unknown,
}

impl StartupExtensionKind {
    /// Stable machine token used by sorting, confirmation bindings, and audit.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::CronJob => "cron_job",
            Self::SystemdTimer => "systemd_timer",
            Self::LaunchdAgent => "launchd_agent",
            Self::LaunchdDaemon => "launchd_daemon",
            Self::WindowsScheduledTask => "windows_scheduled_task",
            Self::XdgAutostart => "xdg_autostart",
            Self::Unknown => "unknown",
        }
    }
}

/// Operating-system axis for the extended startup support matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupExtensionPlatform {
    Linux,
    Windows,
    MacOs,
}

impl StartupExtensionPlatform {
    /// Stable machine token.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::MacOs => "mac_os",
        }
    }
}

/// Typed availability of an extended startup source.
///
/// `Available` is the only state that may carry rows. The remaining states
/// keep missing observation, denied access, unsupported platform, and an
/// external blocker distinct; none folds into an observed empty list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupExtensionAvailability {
    Available,
    MissingObservation,
    PermissionDenied,
    Unsupported,
    ExternalBlocked,
}

impl StartupExtensionAvailability {
    /// Stable machine token.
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

    /// Whether this availability state carries observed rows.
    #[must_use]
    pub const fn is_available(self) -> bool {
        matches!(self, Self::Available)
    }

    /// Fold a core failure kind through the single diagnostic-evidence owner
    /// so every diagnostic chain maps failures to the same five states.
    #[must_use]
    pub const fn from_failure_kind(failure: FailureKind) -> Self {
        match DiagnosticEvidenceState::from_failure_kind(failure) {
            DiagnosticEvidenceState::Observed => Self::Available,
            DiagnosticEvidenceState::MissingObservation => Self::MissingObservation,
            DiagnosticEvidenceState::PermissionDenied => Self::PermissionDenied,
            DiagnosticEvidenceState::Unsupported => Self::Unsupported,
            DiagnosticEvidenceState::ExternalBlocked => Self::ExternalBlocked,
        }
    }
}

/// Action vocabulary for extended startup entries. Closed typed enum: no
/// command line, script, or arbitrary operation exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupExtensionActionKind {
    Enable,
    Disable,
    Delete,
}

impl StartupExtensionActionKind {
    /// Stable machine token used by confirmation bindings and audit.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::Enable => "enable",
            Self::Disable => "disable",
            Self::Delete => "delete",
        }
    }

    /// Whether this action is irreversible deletion.
    #[must_use]
    pub const fn is_delete(self) -> bool {
        matches!(self, Self::Delete)
    }
}

/// Platform support matrix for observing one extended startup source kind.
///
/// Cross-platform and unknown kinds stay typed `Unsupported` instead of being
/// fabricated as available.
#[must_use]
pub const fn startup_extension_platform_support(
    platform: StartupExtensionPlatform,
    kind: StartupExtensionKind,
) -> ActionPlatformSupport {
    use ActionPlatformSupport::{Supported, Unsupported};
    match kind {
        StartupExtensionKind::CronJob
        | StartupExtensionKind::SystemdTimer
        | StartupExtensionKind::XdgAutostart => match platform {
            StartupExtensionPlatform::Linux => Supported,
            StartupExtensionPlatform::Windows | StartupExtensionPlatform::MacOs => Unsupported,
        },
        StartupExtensionKind::LaunchdAgent | StartupExtensionKind::LaunchdDaemon => {
            match platform {
                StartupExtensionPlatform::MacOs => Supported,
                StartupExtensionPlatform::Linux | StartupExtensionPlatform::Windows => Unsupported,
            }
        }
        StartupExtensionKind::WindowsScheduledTask => match platform {
            StartupExtensionPlatform::Windows => Supported,
            StartupExtensionPlatform::Linux | StartupExtensionPlatform::MacOs => Unsupported,
        },
        StartupExtensionKind::Unknown => Unsupported,
    }
}

/// Typed availability of an extended startup kind on a platform.
#[must_use]
pub const fn startup_extension_platform_availability(
    platform: StartupExtensionPlatform,
    kind: StartupExtensionKind,
) -> StartupExtensionAvailability {
    match startup_extension_platform_support(platform, kind) {
        ActionPlatformSupport::Supported => StartupExtensionAvailability::Available,
        ActionPlatformSupport::Unsupported => StartupExtensionAvailability::Unsupported,
    }
}

/// Platform support matrix for enable/disable/delete plans of one source kind.
///
/// Linux systemd timer deletion stays `Unsupported` to match the service-unit
/// deletion boundary in ADR-070; enable/disable plans remain available.
#[must_use]
pub const fn startup_extension_action_platform_support(
    platform: StartupExtensionPlatform,
    kind: StartupExtensionKind,
    action: StartupExtensionActionKind,
) -> ActionPlatformSupport {
    use ActionPlatformSupport::{Supported, Unsupported};
    match startup_extension_platform_support(platform, kind) {
        Unsupported => Unsupported,
        Supported => match action {
            StartupExtensionActionKind::Enable | StartupExtensionActionKind::Disable => Supported,
            StartupExtensionActionKind::Delete => match (platform, kind) {
                (StartupExtensionPlatform::Linux, StartupExtensionKind::SystemdTimer) => {
                    Unsupported
                }
                _ => Supported,
            },
        },
    }
}

/// Bounded typed schedule description. Contains no command and is never
/// executed by core or the fixture parsers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "schedule", rename_all = "snake_case")]
pub enum StartupSchedule {
    Cron {
        expression: String,
    },
    SystemdTimer {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next_elapse: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        activates_unit: Option<String>,
    },
    Launchd {
        #[serde(default)]
        run_at_load: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start_interval_seconds: Option<u64>,
    },
    WindowsScheduledTask {
        trigger: String,
    },
    LoginAutostart,
    Unknown,
}

impl StartupSchedule {
    /// Bounded cron expression / nickname description.
    #[must_use]
    pub fn cron(expression: &str) -> Self {
        Self::Cron {
            expression: bounded_startup_extension_text(
                expression,
                MAX_STARTUP_EXTENSION_SCHEDULE_CHARS,
            ),
        }
    }

    /// Bounded systemd timer schedule summary.
    #[must_use]
    pub fn systemd_timer(next_elapse: Option<&str>, activates_unit: Option<&str>) -> Self {
        let next_elapse = next_elapse
            .map(|value| {
                bounded_startup_extension_text(value, MAX_STARTUP_EXTENSION_SCHEDULE_CHARS)
            })
            .filter(|value| !value.is_empty());
        let activates_unit = activates_unit
            .map(|value| bounded_startup_extension_text(value, MAX_STARTUP_EXTENSION_TEXT_CHARS))
            .filter(|value| !value.is_empty());
        Self::SystemdTimer {
            next_elapse,
            activates_unit,
        }
    }

    /// Typed launchd schedule description.
    #[must_use]
    pub const fn launchd(run_at_load: bool, start_interval_seconds: Option<u64>) -> Self {
        Self::Launchd {
            run_at_load,
            start_interval_seconds,
        }
    }

    /// Bounded Windows Task Scheduler trigger summary.
    #[must_use]
    pub fn windows_scheduled_task(trigger: &str) -> Self {
        Self::WindowsScheduledTask {
            trigger: bounded_startup_extension_text(trigger, MAX_STARTUP_EXTENSION_SCHEDULE_CHARS),
        }
    }
}

/// Enabled/disabled state observed for an extended startup entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupEnabledState {
    Enabled,
    Disabled,
    #[default]
    Unknown,
}

impl StartupEnabledState {
    /// Stable machine token.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::Disabled => "disabled",
            Self::Unknown => "unknown",
        }
    }

    /// Whether the entry is explicitly enabled.
    #[must_use]
    pub const fn is_enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }

    /// Whether the entry is explicitly disabled.
    #[must_use]
    pub const fn is_disabled(self) -> bool {
        matches!(self, Self::Disabled)
    }
}

/// Why a startup target is marked invalid. This is evidence about a missing
/// target, not an enable/disable state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupInvalidationReason {
    TargetPathMissing,
    ExecutableMissing,
    BackingUnitMissing,
}

impl StartupInvalidationReason {
    /// Stable machine token.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::TargetPathMissing => "target_path_missing",
            Self::ExecutableMissing => "executable_missing",
            Self::BackingUnitMissing => "backing_unit_missing",
        }
    }
}

/// Invalidation marker carrying the missing target evidence. A row may be
/// enabled or disabled independently of this marker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupInvalidation {
    pub reason: StartupInvalidationReason,
    pub missing_target: String,
}

impl StartupInvalidation {
    /// The declared target path is absent from the observed existence set.
    #[must_use]
    pub fn target_path_missing(path: &str) -> Self {
        Self {
            reason: StartupInvalidationReason::TargetPathMissing,
            missing_target: bounded_startup_extension_text(
                path,
                MAX_STARTUP_EXTENSION_LOCATOR_CHARS,
            ),
        }
    }

    /// The executable referenced by the entry is absent from the observed
    /// existence set.
    #[must_use]
    pub fn executable_missing(executable: &str) -> Self {
        Self {
            reason: StartupInvalidationReason::ExecutableMissing,
            missing_target: bounded_startup_extension_text(
                executable,
                MAX_STARTUP_EXTENSION_LOCATOR_CHARS,
            ),
        }
    }

    /// The unit activated by a timer/task is absent from the observed
    /// existence set.
    #[must_use]
    pub fn backing_unit_missing(unit: &str) -> Self {
        Self {
            reason: StartupInvalidationReason::BackingUnitMissing,
            missing_target: bounded_startup_extension_text(unit, MAX_STARTUP_EXTENSION_TEXT_CHARS),
        }
    }
}

/// Owner/user and owning package/app metadata where known. Unknown fields stay
/// absent rather than fabricated.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupExtensionOwner {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application: Option<String>,
}

impl StartupExtensionOwner {
    /// Build bounded owner metadata from optional parts; empty parts stay
    /// absent.
    #[must_use]
    pub fn from_parts(
        user: Option<&str>,
        package: Option<&str>,
        application: Option<&str>,
    ) -> Self {
        Self {
            user: bounded_optional(user),
            package: bounded_optional(package),
            application: bounded_optional(application),
        }
    }
}

fn bounded_optional(value: Option<&str>) -> Option<String> {
    value
        .map(|value| bounded_startup_extension_text(value, MAX_STARTUP_EXTENSION_TEXT_CHARS))
        .filter(|value| !value.is_empty())
}

/// Stable machine token for a startup scope, shared by identities and
/// confirmation bindings.
#[must_use]
pub const fn startup_scope_token(scope: StartupScope) -> &'static str {
    match scope {
        StartupScope::User => "user",
        StartupScope::System => "system",
        StartupScope::Session => "session",
        StartupScope::Unknown => "unknown",
    }
}

/// Exact identity of one extended startup entry: source kind, provider-issued
/// stable id, scope, and native locator. All four fields are part of identity.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StartupExtensionIdentity {
    pub kind: StartupExtensionKind,
    pub id: StartupEntryId,
    pub scope: StartupScope,
    pub locator: StartupEntryLocator,
}

impl StartupExtensionIdentity {
    /// Build an exact identity from owner-layer primitives.
    #[must_use]
    pub fn new(
        kind: StartupExtensionKind,
        id: impl Into<String>,
        scope: StartupScope,
        locator: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            id: StartupEntryId::new(id),
            scope,
            locator: StartupEntryLocator::new(locator),
        }
    }

    /// Canonical stable key, used for deterministic ordering and rendering
    /// checks. Never parsed to derive an OS target.
    #[must_use]
    pub fn stable_key(&self) -> String {
        format!(
            "{}:{}:{}:{}",
            self.kind.stable_token(),
            startup_scope_token(self.scope),
            self.id.as_str(),
            self.locator.as_str()
        )
    }
}

/// One observed extended startup row. Invalidity is independent from the
/// enabled/disabled state: an enabled row may carry a missing-target marker
/// and a disabled row may be valid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupExtensionRow {
    pub identity: StartupExtensionIdentity,
    pub name: String,
    pub schedule: StartupSchedule,
    pub enabled: StartupEnabledState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invalidation: Option<StartupInvalidation>,
    #[serde(default)]
    pub owner: StartupExtensionOwner,
}

impl StartupExtensionRow {
    /// Build a bounded row with default owner and no invalidation marker.
    #[must_use]
    pub fn new(
        identity: StartupExtensionIdentity,
        name: &str,
        schedule: StartupSchedule,
        enabled: StartupEnabledState,
    ) -> Self {
        Self {
            identity,
            name: bounded_startup_extension_text(name, MAX_STARTUP_EXTENSION_TEXT_CHARS),
            schedule,
            enabled,
            invalidation: None,
            owner: StartupExtensionOwner::default(),
        }
    }

    /// Attach bounded owner/package metadata.
    #[must_use]
    pub fn with_owner(mut self, owner: StartupExtensionOwner) -> Self {
        self.owner = owner;
        self
    }

    /// Attach a missing-target invalidation marker.
    #[must_use]
    pub fn with_invalidation(mut self, invalidation: StartupInvalidation) -> Self {
        self.invalidation = Some(invalidation);
        self
    }

    /// Whether the row carries a missing-target marker.
    #[must_use]
    pub const fn is_invalidated(&self) -> bool {
        self.invalidation.is_some()
    }

    /// Whether the row is explicitly enabled.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled.is_enabled()
    }

    /// Whether the row is explicitly disabled.
    #[must_use]
    pub const fn is_disabled(&self) -> bool {
        self.enabled.is_disabled()
    }
}
