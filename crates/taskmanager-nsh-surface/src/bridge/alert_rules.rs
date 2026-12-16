//! Alert-rules manager projections (GPUI dashboard panels parity):
//! rule row folds, next-custom-id allocation, disk target options,
//! and the adjustment semantics — pure folds over the shell-owned
//! managed rule set; edits travel the one shell edit seam.

use std::collections::HashSet;
use std::time::Duration;

use taskforest_core::core::alerts::{
    AlertMetric, AlertRule, AlertRuleConflictPolicy, AlertRuleId, AlertRuleTransferEntry,
    AlertSeverity, export_alert_rules_json, import_alert_rules_json,
};
use taskforest_core::core::metrics::DiskMetrics;
use taskmanager_application::{AlertRuleImportMode, ManagedAlertRule, ManagedAlertRuleEdit};

use super::LocalBar;
use super::Session;
use taskmanager_application::i18n::{alert_metric_label, alert_severity_label, t};

/// GPUI adjustment ceiling for the duration control.
const MAX_DURATION_SECS: u64 = 3_600;

/// One rule-row adjustment gesture (GPUI `RuleAdjustment` parity).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RuleAdjustment {
    Threshold(f32),
    Duration(i64),
    Hysteresis(f32),
    Severity,
    Target,
}

/// Disk target option (GPUI `AlertTargetOption` parity): the stored
/// rule target value plus its display label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct AlertTargetOption {
    pub(super) value: String,
    pub(super) label: String,
}

/// Disk target options in provider order, deduplicated by value
/// (GPUI `target_options` mirror).
pub(super) fn target_options(disks: &[DiskMetrics]) -> Vec<AlertTargetOption> {
    let mut seen = HashSet::new();
    disks
        .iter()
        .filter_map(|disk| {
            let value = if disk.device_id.trim().is_empty() {
                disk.name.trim()
            } else {
                disk.device_id.trim()
            };
            if value.is_empty() || !seen.insert(value.to_string()) {
                return None;
            }
            Some(AlertTargetOption {
                value: value.to_string(),
                label: if disk.name.trim().is_empty() {
                    value.to_string()
                } else {
                    disk.name.clone()
                },
            })
        })
        .collect()
}

/// Next free `custom-{n}` rule id (GPUI allocation mirror).
pub(super) fn next_custom_rule_id(rules: &[ManagedAlertRule]) -> String {
    let ids: HashSet<_> = rules
        .iter()
        .map(|managed| managed.rule.id.as_str())
        .collect();
    (1_u64..)
        .map(|index| format!("custom-{index}"))
        .find(|candidate| !ids.contains(candidate.as_str()))
        .unwrap_or_else(|| "custom-fallback".to_string())
}

/// Apply one adjustment to a rule in place (GPUI `apply_adjustment`
/// mirror, including the hysteresis clamp after threshold changes
/// and the severity cycle). Returns whether the rule changed.
pub(super) fn apply_adjustment(
    rule: &mut AlertRule,
    adjustment: RuleAdjustment,
    targets: &[AlertTargetOption],
) -> bool {
    let before = rule.clone();
    match adjustment {
        RuleAdjustment::Threshold(delta) => {
            rule.threshold = (rule.threshold + delta).clamp(0.0, rule.metric.threshold_ceiling());
            rule.hysteresis = rule.hysteresis.min(rule.threshold);
        }
        RuleAdjustment::Duration(delta) => {
            let seconds = if delta.is_negative() {
                rule.for_duration
                    .as_secs()
                    .saturating_sub(delta.unsigned_abs())
            } else {
                rule.for_duration
                    .as_secs()
                    .saturating_add(delta.unsigned_abs())
            };
            rule.for_duration = Duration::from_secs(seconds.min(MAX_DURATION_SECS));
        }
        RuleAdjustment::Hysteresis(delta) => {
            rule.hysteresis = (rule.hysteresis + delta).clamp(0.0, rule.threshold.max(0.0));
        }
        RuleAdjustment::Severity => {
            rule.severity = match rule.severity {
                AlertSeverity::Info => AlertSeverity::Warning,
                AlertSeverity::Warning => AlertSeverity::Critical,
                AlertSeverity::Critical => AlertSeverity::Info,
            };
        }
        RuleAdjustment::Target => cycle_target(rule, targets),
    }
    *rule != before
}

fn cycle_target(rule: &mut AlertRule, targets: &[AlertTargetOption]) {
    if !rule.metric.is_disk_scoped() || targets.is_empty() {
        rule.target = None;
        return;
    }
    rule.target = rule
        .target
        .as_ref()
        .and_then(|current| {
            targets
                .iter()
                .position(|target| target.value == *current || target.label == *current)
        })
        .and_then(|index| targets.get(index + 1))
        .or_else(|| rule.target.is_none().then(|| &targets[0]))
        .map(|target| target.value.clone());
}

/// One managed rule as the manager bar renders it (GPUI row values:
/// metric/severity owner labels, `{:.0}` threshold/hysteresis, the
/// duration-value template, and the target display value).
#[derive(Clone, Debug, PartialEq)]
pub struct AlertRuleRowView {
    pub id: String,
    pub metric_label: String,
    pub severity_label: String,
    pub enabled: bool,
    pub threshold_text: String,
    pub duration_text: String,
    pub hysteresis_text: String,
    pub target_text: String,
    /// Disk-scoped metrics carry an actionable target cycle control.
    pub disk_scoped: bool,
}

/// Bound manager rows in managed order.
pub(super) fn alert_rule_rows(rules: &[ManagedAlertRule]) -> Vec<AlertRuleRowView> {
    rules
        .iter()
        .map(|managed| {
            let rule = &managed.rule;
            let disk_scoped = rule.metric.is_disk_scoped();
            AlertRuleRowView {
                id: rule.id.as_str().to_owned(),
                metric_label: alert_metric_label(rule.metric).to_owned(),
                severity_label: alert_severity_label(rule.severity).to_owned(),
                enabled: managed.enabled,
                threshold_text: format!("{:.0}", rule.threshold),
                duration_text: t("alerts.duration_value")
                    .replace("{seconds}", &rule.for_duration.as_secs().to_string()),
                hysteresis_text: format!("{:.0}", rule.hysteresis),
                target_text: if !disk_scoped {
                    t("alerts.system_target").to_owned()
                } else {
                    rule.target
                        .clone()
                        .unwrap_or_else(|| t("alerts.all_disks").to_owned())
                },
                disk_scoped,
            }
        })
        .collect()
}

impl Session {
    /// Open the alert-rules manager bar (GPUI dashboard AlertRules
    /// panel parity, reached from the Alerts surface manage action).
    pub fn open_alert_rules(&mut self) {
        if !self.show_bar(LocalBar::AlertRules) {
            return;
        }
        self.alert_transfer_feedback = None;
    }

    /// Close the alert-rules manager bar.
    pub fn close_alert_rules(&mut self) {
        self.close_bar(LocalBar::AlertRules);
    }

    /// Apply one managed-rule edit through the shell seam (toggle /
    /// remove / add / update); failures stay typed in the shell.
    fn edit_alert_rule(&mut self, edit: ManagedAlertRuleEdit) {
        let _ = self.shell.edit_alert_rules(edit);
    }

    /// Toggle one rule's enabled state by stable id.
    pub fn toggle_alert_rule(&mut self, rule_id: &str) {
        self.edit_alert_rule(ManagedAlertRuleEdit::Toggle {
            rule_id: AlertRuleId::new(rule_id.to_owned()),
        });
    }

    /// Remove one rule by stable id.
    pub fn remove_alert_rule(&mut self, rule_id: &str) {
        self.edit_alert_rule(ManagedAlertRuleEdit::Remove {
            rule_id: AlertRuleId::new(rule_id.to_owned()),
        });
    }

    /// Apply one adjustment to one rule (GPUI `adjust_root` parity):
    /// clone the managed rule, fold the adjustment with the disk
    /// target options, and submit an Update only when it changed.
    pub fn adjust_alert_rule(&mut self, rule_id: &str, adjustment: RuleAdjustment) {
        let target_id = AlertRuleId::new(rule_id.to_owned());
        let Some(mut managed) = self
            .shell
            .projection()
            .alert_center
            .managed_rules()
            .iter()
            .find(|managed| managed.rule.id == target_id)
            .cloned()
        else {
            return;
        };
        let targets = target_options(
            self.shell
                .projection()
                .snapshot
                .as_ref()
                .map_or(&[], |snapshot| &snapshot.disks),
        );
        if apply_adjustment(&mut managed.rule, adjustment, &targets) {
            self.edit_alert_rule(ManagedAlertRuleEdit::Update { target_id, managed });
        }
    }

    /// Add the GPUI default custom rule (CPU ≥ 75% for 5s, hysteresis
    /// 5, Info, enabled) under the next free custom id.
    pub fn add_alert_rule(&mut self) {
        let id = next_custom_rule_id(self.shell.projection().alert_center.managed_rules());
        let rule = AlertRule::new(
            id,
            AlertMetric::CpuUsagePercent,
            AlertSeverity::Info,
            75.0,
            Duration::from_secs(5),
            5.0,
        );
        self.edit_alert_rule(ManagedAlertRuleEdit::Add(ManagedAlertRule::new(rule, true)));
    }

    /// Record the transient transfer feedback line (GPUI
    /// `action_feedback` template composition verbatim).
    pub fn record_alert_transfer_feedback(&mut self, action_key: &'static str, succeeded: bool) {
        let template = t(if succeeded {
            "feedback.action_succeeded"
        } else {
            "feedback.action_failed"
        });
        self.alert_transfer_feedback = Some(
            template
                .replace("{action}", t(action_key))
                .replace("{target}", t("alerts.manage")),
        );
    }

    /// Serialize the managed rules for clipboard export (GPUI
    /// transfer-entries fold over the current managed set).
    pub fn export_alert_rules_text(&self) -> Result<String, String> {
        let entries: Vec<AlertRuleTransferEntry> = self
            .shell
            .projection()
            .alert_center
            .managed_rules()
            .iter()
            .map(|managed| AlertRuleTransferEntry::new(managed.rule.clone(), managed.enabled))
            .collect();
        export_alert_rules_json(&entries).map_err(|error| error.to_string())
    }

    /// Import rules from clipboard text (GPUI import parity): parse
    /// the transfer document, then merge with ReplaceExisting through
    /// the one shell edit seam. Any failure folds to the typed failed
    /// feedback line; nothing is partially applied.
    pub fn import_alert_rules_text(&mut self, text: &str) {
        let result = import_alert_rules_json(text)
            .map(|entries| {
                entries
                    .into_iter()
                    .map(ManagedAlertRule::from)
                    .collect::<Vec<_>>()
            })
            .and_then(|rules| {
                self.shell
                    .edit_alert_rules(ManagedAlertRuleEdit::Import {
                        rules,
                        mode: AlertRuleImportMode::Merge(AlertRuleConflictPolicy::ReplaceExisting),
                    })
                    .map(|_| ())
            });
        self.record_alert_transfer_feedback("common.import", result.is_ok());
    }
}
