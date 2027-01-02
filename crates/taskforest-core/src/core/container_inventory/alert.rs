//! Container alert rule bindings and pure evaluation over inventory snapshots.
//!
//! Rules bind typed predicates to container metrics (CPU, memory, restart
//! count and running state). Evaluation is stateless, deterministic and pure:
//! missing, denied, daemon-unavailable or runtime-absent fields produce no
//! signal at all, so absent observations can never trigger a false low or
//! zero-valued alert. No rule can start, stop, restart, exec in or remove a
//! container.

use serde::{Deserialize, Serialize};

use crate::core::alerts::{AlertRuleId, AlertSeverity};
use crate::core::process::container::ContainerRuntime;

use super::model::{ContainerInventoryEntry, ContainerInventoryIdentity, ContainerRunState};
use super::snapshot::ContainerInventorySnapshot;

/// Maximum number of alert facts emitted by one evaluation pass.
pub const MAX_CONTAINER_ALERT_FACTS: usize = 1_024;

/// Metric family bound by one container alert rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerAlertMetric {
    CpuUsagePercent,
    MemoryUsagePercent,
    RestartCount,
    NotRunning,
}

impl ContainerAlertMetric {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::CpuUsagePercent => "cpu_usage_percent",
            Self::MemoryUsagePercent => "memory_usage_percent",
            Self::RestartCount => "restart_count",
            Self::NotRunning => "not_running",
        }
    }

    #[must_use]
    pub const fn unit_suffix(self) -> &'static str {
        match self {
            Self::CpuUsagePercent | Self::MemoryUsagePercent => "%",
            Self::RestartCount => "",
            Self::NotRunning => "",
        }
    }
}

/// Typed threshold or state condition bound to one container metric.
///
/// Missing observations never satisfy a condition: an observed value must be
/// present and finite before a rule can trigger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "metric", rename_all = "snake_case")]
pub enum ContainerAlertCondition {
    CpuUsagePercent { threshold_percent: f32 },
    MemoryUsagePercent { threshold_percent: f32 },
    RestartCount { threshold: u64 },
    StateNotRunning,
}

impl ContainerAlertCondition {
    #[must_use]
    pub const fn metric(&self) -> ContainerAlertMetric {
        match self {
            Self::CpuUsagePercent { .. } => ContainerAlertMetric::CpuUsagePercent,
            Self::MemoryUsagePercent { .. } => ContainerAlertMetric::MemoryUsagePercent,
            Self::RestartCount { .. } => ContainerAlertMetric::RestartCount,
            Self::StateNotRunning => ContainerAlertMetric::NotRunning,
        }
    }

    /// Percent thresholds must be finite and non-negative; count and state
    /// bindings are always valid.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self {
            Self::CpuUsagePercent { threshold_percent }
            | Self::MemoryUsagePercent { threshold_percent } => {
                threshold_percent.is_finite() && *threshold_percent >= 0.0
            }
            Self::RestartCount { .. } | Self::StateNotRunning => true,
        }
    }
}

/// Optional exact-target filter for a container alert rule.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContainerAlertTarget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<ContainerRuntime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl ContainerAlertTarget {
    #[must_use]
    pub const fn for_runtime(runtime: ContainerRuntime) -> Self {
        Self {
            runtime: Some(runtime),
            container_id: None,
            name: None,
        }
    }

    #[must_use]
    pub fn matches(&self, identity: &ContainerInventoryIdentity) -> bool {
        self.runtime
            .is_none_or(|runtime| runtime == identity.runtime)
            && self
                .container_id
                .as_deref()
                .is_none_or(|container_id| container_id == identity.container_id)
            && self
                .name
                .as_deref()
                .is_none_or(|name| identity.name.as_deref() == Some(name))
    }
}

/// One container alert rule binding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerAlertRule {
    pub id: AlertRuleId,
    #[serde(with = "alert_severity_wire")]
    pub severity: AlertSeverity,
    pub condition: ContainerAlertCondition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<ContainerAlertTarget>,
}

impl ContainerAlertRule {
    #[must_use]
    pub fn new(
        id: impl Into<AlertRuleId>,
        severity: AlertSeverity,
        condition: ContainerAlertCondition,
    ) -> Self {
        Self {
            id: id.into(),
            severity,
            condition,
            target: None,
        }
    }

    #[must_use]
    pub fn for_target(mut self, target: ContainerAlertTarget) -> Self {
        self.target = Some(target);
        self
    }
}

/// Typed observed evidence behind one emitted alert fact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "metric", rename_all = "snake_case")]
pub enum ContainerAlertObservation {
    CpuUsagePercent {
        observed_percent: f32,
        threshold_percent: f32,
    },
    MemoryUsagePercent {
        observed_percent: f32,
        threshold_percent: f32,
    },
    RestartCount {
        observed_count: u64,
        threshold: u64,
    },
    NotRunning {
        observed_state: ContainerRunState,
    },
}

impl ContainerAlertObservation {
    #[must_use]
    pub const fn metric(&self) -> ContainerAlertMetric {
        match self {
            Self::CpuUsagePercent { .. } => ContainerAlertMetric::CpuUsagePercent,
            Self::MemoryUsagePercent { .. } => ContainerAlertMetric::MemoryUsagePercent,
            Self::RestartCount { .. } => ContainerAlertMetric::RestartCount,
            Self::NotRunning { .. } => ContainerAlertMetric::NotRunning,
        }
    }
}

/// One typed alert fact emitted for an observed container metric.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerAlertFact {
    pub rule_id: AlertRuleId,
    #[serde(with = "alert_severity_wire")]
    pub severity: AlertSeverity,
    pub identity: ContainerInventoryIdentity,
    pub observation: ContainerAlertObservation,
    pub observed_at_ms: u64,
}

impl ContainerAlertFact {
    #[must_use]
    pub const fn metric(&self) -> ContainerAlertMetric {
        self.observation.metric()
    }
}

/// Evaluate container alert rules against one bounded inventory snapshot.
///
/// The result is sorted deterministically by `(rule_id, identity)` and capped
/// at [`MAX_CONTAINER_ALERT_FACTS`]. Invalid rules and missing observations
/// produce no facts.
#[must_use]
pub fn evaluate_container_alerts(
    rules: &[ContainerAlertRule],
    snapshot: &ContainerInventorySnapshot,
) -> Vec<ContainerAlertFact> {
    let mut facts = Vec::new();
    for rule in rules {
        if !rule.condition.is_valid() {
            continue;
        }
        for entry in &snapshot.containers {
            if let Some(target) = &rule.target
                && !target.matches(&entry.identity)
            {
                continue;
            }
            let Some(observation) = evaluate_condition(&rule.condition, entry) else {
                continue;
            };
            facts.push(ContainerAlertFact {
                rule_id: rule.id.clone(),
                severity: rule.severity,
                identity: entry.identity.clone(),
                observation,
                observed_at_ms: snapshot.observed_at_ms,
            });
        }
    }
    facts.sort_by(|left, right| {
        left.rule_id
            .cmp(&right.rule_id)
            .then_with(|| left.identity.cmp(&right.identity))
    });
    facts.truncate(MAX_CONTAINER_ALERT_FACTS);
    facts
}

fn evaluate_condition(
    condition: &ContainerAlertCondition,
    entry: &ContainerInventoryEntry,
) -> Option<ContainerAlertObservation> {
    match condition {
        ContainerAlertCondition::CpuUsagePercent { threshold_percent } => {
            let observed = *entry.facts.cpu_percent.value()?;
            if !observed.is_finite() || observed < *threshold_percent {
                return None;
            }
            Some(ContainerAlertObservation::CpuUsagePercent {
                observed_percent: observed,
                threshold_percent: *threshold_percent,
            })
        }
        ContainerAlertCondition::MemoryUsagePercent { threshold_percent } => {
            let observed = entry.facts.memory_usage_percent()?;
            if !observed.is_finite() || observed < *threshold_percent {
                return None;
            }
            Some(ContainerAlertObservation::MemoryUsagePercent {
                observed_percent: observed,
                threshold_percent: *threshold_percent,
            })
        }
        ContainerAlertCondition::RestartCount { threshold } => {
            let observed = *entry.facts.restart_count.value()?;
            if observed < *threshold {
                return None;
            }
            Some(ContainerAlertObservation::RestartCount {
                observed_count: observed,
                threshold: *threshold,
            })
        }
        ContainerAlertCondition::StateNotRunning => {
            let observed = *entry.state.value()?;
            if observed.is_running() {
                return None;
            }
            Some(ContainerAlertObservation::NotRunning {
                observed_state: observed,
            })
        }
    }
}

mod alert_severity_wire {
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
