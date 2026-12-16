//! Synthetic, paired alert transitions used by the no-I/O demo. Seeding
//! history does not evaluate a rule, arm an active alert or send a notification.

use taskforest_core::core::alerts::{
    Alert, AlertEventKind, AlertInstanceId, AlertMetric, AlertRuleId, AlertSeverity,
    AlertTargetIdentity,
};
use taskmanager_application::AlertEventSeed;
use taskmanager_shell::ShellApp;

pub(super) fn seed_event_history(shell: &mut ShellApp) {
    let rule_id = AlertRuleId::new("demo-cpu-history");
    let warning = Alert {
        instance_id: AlertInstanceId::new(rule_id.clone(), AlertTargetIdentity::System),
        rule_id,
        target: "CPU".to_owned(),
        metric: AlertMetric::CpuUsagePercent,
        severity: AlertSeverity::Warning,
        value: 93.0,
        threshold: 90.0,
        active_since_ms: 3_590_000,
    };
    let cleared = Alert {
        value: 65.0,
        ..warning.clone()
    };
    shell.replace_alert_event_history(vec![
        AlertEventSeed {
            kind: AlertEventKind::Activated,
            alert: warning,
            observed_at_ms: 3_590_000,
        },
        AlertEventSeed {
            kind: AlertEventKind::Cleared,
            alert: cleared,
            observed_at_ms: 3_595_000,
        },
    ]);
}
