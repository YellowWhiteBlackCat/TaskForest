//! Deterministic human-readable summary for snapshot differential documents.

use super::types::{SnapshotResourceDelta, SystemSnapshotDiff};

fn summary_number(value: Option<f64>) -> String {
    match value.filter(|value| value.is_finite()) {
        Some(value) => format!("{value:.3}"),
        None => "unobserved".to_owned(),
    }
}

fn summary_resource(resource: &SnapshotResourceDelta) -> String {
    let Some(subject) = resource.subject.as_deref() else {
        return format!(
            "{}{}: {} -> {} ({})",
            resource.group.stable_code(),
            resource.metric.stable_code(),
            summary_number(resource.base),
            summary_number(resource.target),
            summary_number(resource.delta)
        );
    };
    format!(
        "{}.{}[{}]: {} -> {} ({})",
        resource.group.stable_code(),
        resource.metric.stable_code(),
        subject,
        summary_number(resource.base),
        summary_number(resource.target),
        summary_number(resource.delta)
    )
}

/// Deterministic human-readable summary of a snapshot differential. UI
/// frontends localize their own projection; this canonical text travels in
/// the exported JSON so external tools can read a summary without the schema.
#[must_use]
pub fn snapshot_diff_summary_text(diff: &SystemSnapshotDiff) -> String {
    let relation = if diff.cross_host {
        "cross-host"
    } else {
        "same-host"
    };
    let mut parts = vec![format!(
        "{}@{}ms -> {}@{}ms ({relation})",
        diff.base_source.host,
        diff.base_timestamp_ms,
        diff.target_source.host,
        diff.target_timestamp_ms
    )];
    parts.extend(diff.resources.iter().map(summary_resource));
    parts.push(format!(
        "processes: +{} -{} ~{} !{}",
        diff.added_processes,
        diff.removed_processes,
        diff.changed_processes,
        diff.identity_changed_processes
    ));
    parts.push(format!(
        "services: +{} -{} ~{}",
        diff.added_services, diff.removed_services, diff.changed_services
    ));
    let group_text = diff
        .groups
        .iter()
        .map(|group| {
            format!(
                "{}={}/{}",
                group.group.stable_code(),
                group.base_state.stable_code(),
                group.target_state.stable_code()
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    parts.push(format!("groups: {group_text}"));
    if diff.truncated {
        parts.push("truncated=true".to_owned());
    }
    parts.join("; ")
}
