//! Pure alert-routing model: dedupe keys, alert facts, silence schedules,
//! bounded validation errors and the severity serialization boundary.
//!
//! This module never reads a clock or performs I/O. Every time decision uses
//! the caller-supplied `u64` millisecond timestamp, and weekday evaluation
//! applies only the explicit policy timezone offset.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::core::alerts::{AlertInstanceId, AlertMetric, AlertRuleId, AlertSeverity};

/// Hard ceilings that keep routing state, history and audit bounded.
pub const MAX_ROUTING_ROUTES: usize = 64;
pub const MAX_SILENCE_WINDOWS: usize = 32;
pub const MAX_ESCALATION_STEPS: usize = 8;
pub const MAX_ROUTING_AUDIT_ENTRIES: usize = 128;
pub const MAX_ROUTING_HISTORY_ENTRIES: usize = 256;
pub const MAX_DEDUPE_ENTRIES: usize = 256;
pub const MAX_OPEN_INCIDENTS: usize = 256;
pub const MAX_ROUTING_ID_CHARS: usize = 128;
pub const MAX_PAYLOAD_LABEL_CHARS: usize = 256;
pub const MAX_DELIVERY_ATTEMPTS: u8 = 4;
pub const MAX_TIMEZONE_OFFSET_MINUTES: i16 = 14 * 60;
pub const MINUTES_PER_DAY: u16 = 1_440;

/// The parent alert engine owns [`AlertSeverity`] and intentionally keeps its
/// domain-only representation. Routing policies are serializable, so this
/// module adapts the shared severity to the same `snake_case` wire spelling
/// used by alert-rule transfer and alert-event exports.
pub(super) mod severity_wire {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::core::alerts::AlertSeverity;

    #[derive(Debug, Clone, Copy, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum SeverityWire {
        Info,
        Warning,
        Critical,
    }

    impl From<AlertSeverity> for SeverityWire {
        fn from(severity: AlertSeverity) -> Self {
            match severity {
                AlertSeverity::Info => Self::Info,
                AlertSeverity::Warning => Self::Warning,
                AlertSeverity::Critical => Self::Critical,
            }
        }
    }

    impl From<SeverityWire> for AlertSeverity {
        fn from(severity: SeverityWire) -> Self {
            match severity {
                SeverityWire::Info => Self::Info,
                SeverityWire::Warning => Self::Warning,
                SeverityWire::Critical => Self::Critical,
            }
        }
    }

    pub fn serialize<S>(severity: &AlertSeverity, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        SeverityWire::from(*severity).serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<AlertSeverity, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(SeverityWire::deserialize(deserializer)?.into())
    }
}

/// Stable identifier shape for routes, windows and opaque adapter references.
///
/// References are identifiers, never raw URLs or credential-bearing strings.
pub(super) fn is_valid_identifier(value: &str, max_chars: usize) -> bool {
    !value.is_empty()
        && value.chars().count() <= max_chars
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ':'))
}

/// Typed reason a routing policy or fact was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlertRoutingValidationError {
    TooManyRoutes {
        count: usize,
    },
    EmptyOrInvalidRouteId {
        route_id: String,
    },
    DuplicateRouteId {
        route_id: String,
    },
    InvalidRouteTargetReference {
        route_id: String,
    },
    TooManySilenceWindows {
        count: usize,
    },
    EmptyOrInvalidSilenceWindowId {
        window_id: String,
    },
    DuplicateSilenceWindowId {
        window_id: String,
    },
    EmptyAbsoluteWindow {
        window_id: String,
    },
    EmptyWeekdays {
        window_id: String,
    },
    DuplicateWeekday {
        window_id: String,
    },
    MinuteOutOfRange {
        window_id: String,
        minute: u16,
    },
    EmptyWeeklyWindow {
        window_id: String,
    },
    TimezoneOffsetOutOfRange {
        window_id: String,
        offset_minutes: i16,
    },
    ZeroDedupeWindow,
    EmptyEscalationSteps,
    InvalidMaxEscalations {
        max_escalations: u8,
    },
    TooManyEscalationSteps {
        count: usize,
    },
    ZeroEscalationDelay {
        step: usize,
    },
    NonIncreasingEscalationDelay {
        step: usize,
    },
    EmptyEscalationRoutes {
        step: usize,
    },
    UnknownEscalationRoute {
        step: usize,
        route_id: String,
    },
    DuplicateEscalationRoute {
        step: usize,
        route_id: String,
    },
    InvalidRetryAttempts {
        max_attempts: u8,
    },
    InvalidExplicitDedupeKey,
    EmptyRuleId,
}

impl fmt::Display for AlertRoutingValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyRoutes { count } => write!(
                formatter,
                "routing policy has {count} routes; maximum is {MAX_ROUTING_ROUTES}"
            ),
            Self::EmptyOrInvalidRouteId { route_id } => {
                write!(formatter, "route id '{route_id}' is empty or invalid")
            }
            Self::DuplicateRouteId { route_id } => {
                write!(formatter, "duplicate route id '{route_id}'")
            }
            Self::InvalidRouteTargetReference { route_id } => {
                write!(
                    formatter,
                    "route '{route_id}' has an invalid target reference"
                )
            }
            Self::TooManySilenceWindows { count } => write!(
                formatter,
                "routing policy has {count} silence windows; maximum is {MAX_SILENCE_WINDOWS}"
            ),
            Self::EmptyOrInvalidSilenceWindowId { window_id } => {
                write!(
                    formatter,
                    "silence window id '{window_id}' is empty or invalid"
                )
            }
            Self::DuplicateSilenceWindowId { window_id } => {
                write!(formatter, "duplicate silence window id '{window_id}'")
            }
            Self::EmptyAbsoluteWindow { window_id } => {
                write!(formatter, "absolute silence window '{window_id}' is empty")
            }
            Self::EmptyWeekdays { window_id } => {
                write!(
                    formatter,
                    "weekly silence window '{window_id}' has no weekdays"
                )
            }
            Self::DuplicateWeekday { window_id } => {
                write!(
                    formatter,
                    "weekly silence window '{window_id}' repeats a weekday"
                )
            }
            Self::MinuteOutOfRange { window_id, minute } => {
                write!(
                    formatter,
                    "silence window '{window_id}' minute {minute} is out of range"
                )
            }
            Self::EmptyWeeklyWindow { window_id } => {
                write!(formatter, "weekly silence window '{window_id}' is empty")
            }
            Self::TimezoneOffsetOutOfRange {
                window_id,
                offset_minutes,
            } => write!(
                formatter,
                "silence window '{window_id}' offset {offset_minutes} is out of range"
            ),
            Self::ZeroDedupeWindow => {
                formatter.write_str("dedupe suppression window must be non-zero")
            }
            Self::EmptyEscalationSteps => formatter.write_str("escalation policy has no steps"),
            Self::InvalidMaxEscalations { max_escalations } => {
                write!(formatter, "escalation bound {max_escalations} is invalid")
            }
            Self::TooManyEscalationSteps { count } => write!(
                formatter,
                "escalation policy has {count} steps; maximum is {MAX_ESCALATION_STEPS}"
            ),
            Self::ZeroEscalationDelay { step } => {
                write!(formatter, "escalation step {step} has a zero delay")
            }
            Self::NonIncreasingEscalationDelay { step } => {
                write!(formatter, "escalation step {step} delay is not increasing")
            }
            Self::EmptyEscalationRoutes { step } => {
                write!(formatter, "escalation step {step} has no routes")
            }
            Self::UnknownEscalationRoute { step, route_id } => {
                write!(
                    formatter,
                    "escalation step {step} references unknown route '{route_id}'"
                )
            }
            Self::DuplicateEscalationRoute { step, route_id } => {
                write!(
                    formatter,
                    "escalation step {step} repeats route '{route_id}'"
                )
            }
            Self::InvalidRetryAttempts { max_attempts } => write!(
                formatter,
                "delivery retry attempts {max_attempts} must be 1..={MAX_DELIVERY_ATTEMPTS}"
            ),
            Self::InvalidExplicitDedupeKey => formatter
                .write_str("explicit dedupe key must be non-empty, bounded and control-free"),
            Self::EmptyRuleId => formatter.write_str("routing fact rule id must not be empty"),
        }
    }
}

impl std::error::Error for AlertRoutingValidationError {}

/// Typed deduplication identity: structured instance, rule/target,
/// metric/target, or a caller-supplied explicit key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AlertDedupeKey {
    Instance {
        instance_id: AlertInstanceId,
    },
    RuleTarget {
        rule_id: AlertRuleId,
        target: String,
    },
    MetricTarget {
        metric: AlertMetric,
        target: String,
    },
    Explicit {
        key: String,
    },
}

impl AlertDedupeKey {
    #[must_use]
    pub fn explicit(key: impl Into<String>) -> Self {
        Self::Explicit { key: key.into() }
    }

    /// Validate the explicit key component; structured variants carry
    /// already-typed identities.
    pub fn validate(&self) -> Result<(), AlertRoutingValidationError> {
        if let Self::Explicit { key } = self {
            let trimmed = key.trim();
            if trimmed.is_empty()
                || key.chars().count() > MAX_ROUTING_ID_CHARS
                || key.chars().any(char::is_control)
            {
                return Err(AlertRoutingValidationError::InvalidExplicitDedupeKey);
            }
        }
        Ok(())
    }
}

/// Whether one supplied fact raises or resolves an alert instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertFactKind {
    Triggered,
    Recovered,
}

/// One alert fact evaluated by the pure router.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertRoutingFact {
    pub kind: AlertFactKind,
    pub instance_id: AlertInstanceId,
    pub rule_id: AlertRuleId,
    pub metric: AlertMetric,
    pub target_label: String,
    #[serde(with = "severity_wire")]
    pub severity: AlertSeverity,
    pub observed_at_ms: u64,
    pub dedupe_key: AlertDedupeKey,
}

impl AlertRoutingFact {
    /// Reject facts that cannot be routed deterministically.
    pub fn validate(&self) -> Result<(), AlertRoutingValidationError> {
        if self.rule_id.as_str().trim().is_empty() {
            return Err(AlertRoutingValidationError::EmptyRuleId);
        }
        self.dedupe_key.validate()
    }
}

/// Weekday names in ISO order (Monday first) for weekly silence schedules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    const fn from_index(index: i128) -> Self {
        match index.rem_euclid(7) {
            0 => Self::Monday,
            1 => Self::Tuesday,
            2 => Self::Wednesday,
            3 => Self::Thursday,
            4 => Self::Friday,
            5 => Self::Saturday,
            _ => Self::Sunday,
        }
    }
}

/// Whether a silence window is allowed to suppress delivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SilenceWindowState {
    #[default]
    Active,
    Paused,
    Disabled,
}

/// Absolute millisecond range or weekly local-time range with a fixed
/// timezone offset (minutes east of UTC, `-840..=840`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SilenceSchedule {
    Absolute {
        start_ms: u64,
        end_ms: u64,
    },
    Weekly {
        weekdays: Vec<Weekday>,
        start_minute: u16,
        end_minute: u16,
        utc_offset_minutes: i16,
    },
}

impl SilenceSchedule {
    /// Whether the supplied timestamp lies inside the half-open window
    /// `[start, end)`. Weekly windows that wrap midnight carry the start
    /// weekday into the following day's early hours.
    #[must_use]
    pub fn contains(&self, at_ms: u64) -> bool {
        match self {
            Self::Absolute { start_ms, end_ms } => at_ms >= *start_ms && at_ms < *end_ms,
            Self::Weekly {
                weekdays,
                start_minute,
                end_minute,
                utc_offset_minutes,
            } => {
                if start_minute == end_minute {
                    return false;
                }
                let local_ms = i128::from(at_ms) + i128::from(*utc_offset_minutes) * 60_000;
                let minute_of_day = local_ms.div_euclid(60_000).rem_euclid(1_440) as u16;
                let day_index = local_ms.div_euclid(86_400_000).rem_euclid(7);
                // 1970-01-01 was Thursday; Monday is index 0.
                let weekday = Weekday::from_index(day_index + 3);
                let previous = Weekday::from_index(day_index + 2);
                if start_minute < end_minute {
                    weekdays.contains(&weekday)
                        && minute_of_day >= *start_minute
                        && minute_of_day < *end_minute
                } else {
                    (weekdays.contains(&weekday) && minute_of_day >= *start_minute)
                        || (weekdays.contains(&previous) && minute_of_day < *end_minute)
                }
            }
        }
    }
}

/// One named silence window. Paused and disabled windows never suppress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SilenceWindow {
    pub id: String,
    pub schedule: SilenceSchedule,
    pub state: SilenceWindowState,
}

impl SilenceWindow {
    #[must_use]
    pub fn new(id: impl Into<String>, schedule: SilenceSchedule) -> Self {
        Self {
            id: id.into(),
            schedule,
            state: SilenceWindowState::Active,
        }
    }

    #[must_use]
    pub fn paused(mut self) -> Self {
        self.state = SilenceWindowState::Paused;
        self
    }

    #[must_use]
    pub fn disabled(mut self) -> Self {
        self.state = SilenceWindowState::Disabled;
        self
    }

    #[must_use]
    pub fn active_at(&self, at_ms: u64) -> bool {
        matches!(self.state, SilenceWindowState::Active) && self.schedule.contains(at_ms)
    }
}
