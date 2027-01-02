//! Serializable alert routing policy: typed targets, per-route minimum
//! severity and opt-in state, silence windows, dedupe window, escalation
//! ladder, recovery behavior and bounded delivery retry policy.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::core::alerts::AlertSeverity;

use super::model::{
    AlertRoutingValidationError, MAX_DELIVERY_ATTEMPTS, MAX_ESCALATION_STEPS, MAX_ROUTING_ID_CHARS,
    MAX_ROUTING_ROUTES, MAX_SILENCE_WINDOWS, MAX_TIMEZONE_OFFSET_MINUTES, MINUTES_PER_DAY,
    SilenceSchedule, SilenceWindow, is_valid_identifier,
};

/// Typed destination reference. Core never opens a socket or notification
/// channel; adapters are injected by the application layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AlertRouteTarget {
    LocalNotification { channel_id: String },
    Webhook { endpoint_id: String },
    AuditOnly,
}

impl AlertRouteTarget {
    /// Only webhook delivery crosses the local trust boundary and is
    /// therefore treated as external sending.
    #[must_use]
    pub const fn is_external(&self) -> bool {
        matches!(self, Self::Webhook { .. })
    }

    #[must_use]
    pub fn reference_id(&self) -> Option<&str> {
        match self {
            Self::LocalNotification { channel_id } => Some(channel_id.as_str()),
            Self::Webhook { endpoint_id } => Some(endpoint_id.as_str()),
            Self::AuditOnly => None,
        }
    }
}

/// One route from alert severity to a typed target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertRoute {
    pub id: String,
    pub target: AlertRouteTarget,
    /// Default-off per route; external webhook routes require an explicit
    /// enable decision before any delivery request can be produced.
    pub enabled: bool,
    #[serde(with = "super::model::severity_wire")]
    pub min_severity: AlertSeverity,
    pub notify_recovery: bool,
}

impl AlertRoute {
    #[must_use]
    pub fn new(id: impl Into<String>, target: AlertRouteTarget) -> Self {
        Self {
            id: id.into(),
            target,
            enabled: false,
            min_severity: AlertSeverity::Warning,
            notify_recovery: true,
        }
    }

    #[must_use]
    pub fn enabled(mut self) -> Self {
        self.enabled = true;
        self
    }

    #[must_use]
    pub fn with_min_severity(mut self, min_severity: AlertSeverity) -> Self {
        self.min_severity = min_severity;
        self
    }

    #[must_use]
    pub fn without_recovery(mut self) -> Self {
        self.notify_recovery = false;
        self
    }
}

/// Deduplication suppression window for equivalent occurrences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DedupePolicy {
    pub suppression_window_ms: u64,
}

/// One delayed escalation rung. Delays are measured from the triggering fact
/// timestamp and must increase strictly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscalationStep {
    pub delay_ms: u64,
    pub route_ids: Vec<String>,
}

/// Bounded escalation ladder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscalationPolicy {
    pub steps: Vec<EscalationStep>,
    pub max_escalations: u8,
}

/// Recovery/resolution notification switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryPolicy {
    pub notify: bool,
}

impl Default for RecoveryPolicy {
    fn default() -> Self {
        Self { notify: true }
    }
}

/// Bounded immediate retry budget handed to an injected delivery adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryRetryPolicy {
    pub max_attempts: u8,
}

impl Default for DeliveryRetryPolicy {
    fn default() -> Self {
        Self { max_attempts: 3 }
    }
}

/// Complete pure routing policy. The default has no routes, no silence
/// windows, no dedupe/escalation and therefore sends nothing externally.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertRoutingPolicy {
    pub routes: Vec<AlertRoute>,
    pub silence_windows: Vec<SilenceWindow>,
    pub dedupe: Option<DedupePolicy>,
    pub escalation: Option<EscalationPolicy>,
    pub recovery: RecoveryPolicy,
    pub retry: DeliveryRetryPolicy,
}

impl AlertRoutingPolicy {
    /// Validate every bounded policy dimension before evaluation.
    pub fn validate(&self) -> Result<(), AlertRoutingValidationError> {
        if self.routes.len() > MAX_ROUTING_ROUTES {
            return Err(AlertRoutingValidationError::TooManyRoutes {
                count: self.routes.len(),
            });
        }
        let mut route_ids = HashSet::with_capacity(self.routes.len());
        for route in &self.routes {
            if !is_valid_identifier(&route.id, MAX_ROUTING_ID_CHARS) {
                return Err(AlertRoutingValidationError::EmptyOrInvalidRouteId {
                    route_id: route.id.clone(),
                });
            }
            if !route_ids.insert(route.id.as_str()) {
                return Err(AlertRoutingValidationError::DuplicateRouteId {
                    route_id: route.id.clone(),
                });
            }
            if route
                .target
                .reference_id()
                .is_some_and(|reference| !is_valid_identifier(reference, MAX_ROUTING_ID_CHARS))
            {
                return Err(AlertRoutingValidationError::InvalidRouteTargetReference {
                    route_id: route.id.clone(),
                });
            }
        }

        if self.silence_windows.len() > MAX_SILENCE_WINDOWS {
            return Err(AlertRoutingValidationError::TooManySilenceWindows {
                count: self.silence_windows.len(),
            });
        }
        let mut window_ids = HashSet::with_capacity(self.silence_windows.len());
        for window in &self.silence_windows {
            validate_silence_window(window)?;
            if !window_ids.insert(window.id.as_str()) {
                return Err(AlertRoutingValidationError::DuplicateSilenceWindowId {
                    window_id: window.id.clone(),
                });
            }
        }

        if self
            .dedupe
            .as_ref()
            .is_some_and(|dedupe| dedupe.suppression_window_ms == 0)
        {
            return Err(AlertRoutingValidationError::ZeroDedupeWindow);
        }

        if let Some(escalation) = &self.escalation {
            validate_escalation(escalation, &route_ids)?;
        }

        if self.retry.max_attempts == 0 || self.retry.max_attempts > MAX_DELIVERY_ATTEMPTS {
            return Err(AlertRoutingValidationError::InvalidRetryAttempts {
                max_attempts: self.retry.max_attempts,
            });
        }
        Ok(())
    }
}

fn validate_silence_window(window: &SilenceWindow) -> Result<(), AlertRoutingValidationError> {
    if !is_valid_identifier(&window.id, MAX_ROUTING_ID_CHARS) {
        return Err(AlertRoutingValidationError::EmptyOrInvalidSilenceWindowId {
            window_id: window.id.clone(),
        });
    }
    match &window.schedule {
        SilenceSchedule::Absolute { start_ms, end_ms } => {
            if start_ms >= end_ms {
                return Err(AlertRoutingValidationError::EmptyAbsoluteWindow {
                    window_id: window.id.clone(),
                });
            }
        }
        SilenceSchedule::Weekly {
            weekdays,
            start_minute,
            end_minute,
            utc_offset_minutes,
        } => {
            if weekdays.is_empty() {
                return Err(AlertRoutingValidationError::EmptyWeekdays {
                    window_id: window.id.clone(),
                });
            }
            for (index, weekday) in weekdays.iter().enumerate() {
                if weekdays[..index].contains(weekday) {
                    return Err(AlertRoutingValidationError::DuplicateWeekday {
                        window_id: window.id.clone(),
                    });
                }
            }
            if *start_minute >= MINUTES_PER_DAY {
                return Err(AlertRoutingValidationError::MinuteOutOfRange {
                    window_id: window.id.clone(),
                    minute: *start_minute,
                });
            }
            if *end_minute >= MINUTES_PER_DAY {
                return Err(AlertRoutingValidationError::MinuteOutOfRange {
                    window_id: window.id.clone(),
                    minute: *end_minute,
                });
            }
            if start_minute == end_minute {
                return Err(AlertRoutingValidationError::EmptyWeeklyWindow {
                    window_id: window.id.clone(),
                });
            }
            if utc_offset_minutes.unsigned_abs() > MAX_TIMEZONE_OFFSET_MINUTES.unsigned_abs() {
                return Err(AlertRoutingValidationError::TimezoneOffsetOutOfRange {
                    window_id: window.id.clone(),
                    offset_minutes: *utc_offset_minutes,
                });
            }
        }
    }
    Ok(())
}

fn validate_escalation(
    escalation: &EscalationPolicy,
    route_ids: &HashSet<&str>,
) -> Result<(), AlertRoutingValidationError> {
    if escalation.steps.is_empty() {
        return Err(AlertRoutingValidationError::EmptyEscalationSteps);
    }
    if escalation.steps.len() > MAX_ESCALATION_STEPS {
        return Err(AlertRoutingValidationError::TooManyEscalationSteps {
            count: escalation.steps.len(),
        });
    }
    let max_escalations = usize::from(escalation.max_escalations);
    if max_escalations == 0 || max_escalations > escalation.steps.len() {
        return Err(AlertRoutingValidationError::InvalidMaxEscalations {
            max_escalations: escalation.max_escalations,
        });
    }
    let mut previous_delay = 0u64;
    for (step_index, step) in escalation.steps.iter().enumerate() {
        if step.delay_ms == 0 {
            return Err(AlertRoutingValidationError::ZeroEscalationDelay { step: step_index });
        }
        if step_index > 0 && step.delay_ms <= previous_delay {
            return Err(AlertRoutingValidationError::NonIncreasingEscalationDelay {
                step: step_index,
            });
        }
        previous_delay = step.delay_ms;
        if step.route_ids.is_empty() {
            return Err(AlertRoutingValidationError::EmptyEscalationRoutes { step: step_index });
        }
        for (index, route_id) in step.route_ids.iter().enumerate() {
            if !route_ids.contains(route_id.as_str()) {
                return Err(AlertRoutingValidationError::UnknownEscalationRoute {
                    step: step_index,
                    route_id: route_id.clone(),
                });
            }
            if step.route_ids[..index]
                .iter()
                .any(|existing| existing == route_id)
            {
                return Err(AlertRoutingValidationError::DuplicateEscalationRoute {
                    step: step_index,
                    route_id: route_id.clone(),
                });
            }
        }
    }
    Ok(())
}
