//! Startup-page projections replicating GPUI's `startup_view`.
//!
//! Rows bind the GPUI five-column census in one text line (status,
//! impact, source, command) over the shell-owned sort, narrowed by the
//! frontend-local status filter and search query through the shared
//! shell matchers. The degraded-source explanation and the boot
//! critical-chain timeline replicate GPUI's pure gates in text form;
//! baseline deltas mirror GPUI's chip rule through the core
//! `segment_deltas` owner. The production baseline source is the
//! same opt-in boot-history lane GPUI has today: no shared
//! boot-comparison client feeds it yet, so the session baseline
//! stays `None` outside fixtures (NSH-0701).

use std::collections::HashMap;

use taskforest_core::core::source::{SourceOutcome, SourceStatus};
use taskforest_core::core::startup::{
    BootTimeline, DEFAULT_BOOT_TIMELINE_MAX_SEGMENTS, DEFAULT_BOOT_TIMELINE_MAX_UNTIMED,
    StartupBootEvidenceSnapshot, StartupEntry, segment_deltas,
};
use taskmanager_application::i18n::t;
use taskmanager_application::merge_source_lines;
use taskmanager_shell::presentation::startup_impact_text;
use taskmanager_shell::{
    InventoryRowId, ShellApp, StartupStatusFilter, matches_startup_status, matches_startup_text,
};

use super::{ListRow, MAX_ROWS};

/// Startup rows in shell sort order with the status filter and the
/// frontend-local search query applied (name or exec substring).
pub(super) fn filtered_startup_entries<'a>(
    shell: &'a ShellApp,
    filter: StartupStatusFilter,
    query: &str,
) -> Vec<&'a StartupEntry> {
    shell
        .sorted_startup_entries()
        .into_iter()
        .filter(|entry| {
            matches_startup_status(entry.enabled, filter)
                && matches_startup_text(&entry.name, &entry.exec, query)
        })
        .collect()
}

/// Bind startup rows: title is the entry name; the detail folds the
/// remaining GPUI columns in order — enabled state, impact with its
/// evidence, bare source label, command.
pub(super) fn startup_rows(
    shell: &ShellApp,
    entries: &[&StartupEntry],
    start: usize,
) -> Vec<ListRow> {
    entries
        .iter()
        .skip(start)
        .take(MAX_ROWS)
        .map(|entry| ListRow {
            service_status: None,
            anchor: InventoryRowId::from_startup(entry)
                .and_then(|id| shell.anchor_inventory_row(&id)),
            key: entry.locator.as_str().to_owned(),
            title: entry.name.clone(),
            detail: format!(
                "{} · {} · {} · {}",
                t(if entry.enabled {
                    "common.enabled"
                } else {
                    "common.disabled"
                }),
                startup_impact_text(entry),
                entry.source.as_str(),
                entry.exec,
            ),
            enabled: entry.enabled,
        })
        .collect()
}

/// GPUI `startup_source_detail`: name the exact degraded facet (and its
/// provider) per Partial/Unavailable source; the systemd-blame facet
/// degrades only the per-entry boot cost, never the inventory itself.
pub(super) fn startup_source_detail(sources: &[SourceStatus]) -> Option<String> {
    let mut fields = Vec::new();
    let mut providers = Vec::new();
    let mut inventory_degraded = false;
    for source in sources {
        if !matches!(
            source.outcome,
            SourceOutcome::Partial(_) | SourceOutcome::Unavailable(_)
        ) {
            continue;
        }
        let provider = source.provider.as_str();
        let field = match provider {
            "linux.startup.systemd-blame" => t("startup.source_field_blame"),
            "linux.startup.xdg" => {
                inventory_degraded = true;
                t("startup.source_field_xdg")
            }
            "linux.startup.systemd-user" => {
                inventory_degraded = true;
                t("startup.source_field_systemd")
            }
            "linux.startup.openrc" => {
                inventory_degraded = true;
                t("startup.source_field_openrc")
            }
            "linux.startup.init-detection" => {
                inventory_degraded = true;
                t("startup.source_field_init")
            }
            _ => {
                inventory_degraded = true;
                t("startup.source_field_generic")
            }
        };
        fields.push(field);
        providers.push(provider);
    }
    if fields.is_empty() {
        return None;
    }
    Some(
        t("startup.source_missing_detail")
            .replace("{fields}", &fields.join("、"))
            .replace("{providers}", &providers.join(" · "))
            .replace(
                "{availability}",
                t(if inventory_degraded {
                    "startup.source_inventory_degraded"
                } else {
                    "startup.source_inventory_available"
                }),
            ),
    )
}

/// Whether the merged startup-source notice is retryable (GPUI offers
/// its Refresh affordance under the same owner policy).
pub(super) fn startup_source_retryable(sources: &[SourceStatus]) -> bool {
    merge_source_lines(sources).is_some_and(|merged| merged.notice.is_retryable())
}

/// One measured critical-chain segment for the graphical waterfall
/// rows (GPUI paints each segment as a duration bar of
/// `fraction_of_total` width, minimum 2px).
#[derive(Clone, Debug, PartialEq)]
pub struct BootSegmentView {
    pub unit: String,
    pub duration_ms: u64,
    pub fraction: f32,
    /// Signed delta against the previous boot's same-unit segment
    /// (`current - previous`); `None` without a baseline or without
    /// a measured counterpart in both boots (GPUI chip rule).
    pub delta_ms: Option<i64>,
}

/// Boot critical-chain timeline as (untimed/collapsed text lines,
/// total span, graphical segments). GPUI's pure gate: a typed chain
/// failure or an empty chain renders nothing; untimed units are
/// listed, never placed on the axis. `baseline` adds per-unit deltas
/// through the core owner; without one every delta stays `None`.
pub(super) fn startup_boot_timeline(
    evidence: Option<&StartupBootEvidenceSnapshot>,
    baseline: Option<&BootTimeline>,
) -> (Vec<String>, Option<u64>, Vec<BootSegmentView>) {
    let Some(evidence) = evidence else {
        return (Vec::new(), None, Vec::new());
    };
    if evidence.critical_chain_failure.is_some() {
        return (Vec::new(), None, Vec::new());
    }
    let timeline = BootTimeline::from_critical_chain(
        &evidence.critical_chain,
        DEFAULT_BOOT_TIMELINE_MAX_SEGMENTS,
        DEFAULT_BOOT_TIMELINE_MAX_UNTIMED,
    );
    if timeline.segments.is_empty() && timeline.untimed_count == 0 {
        return (Vec::new(), None, Vec::new());
    }
    let deltas: HashMap<String, i64> = baseline
        .map(|baseline| {
            segment_deltas(&timeline, baseline)
                .into_iter()
                .map(|delta| (delta.unit, delta.delta_ms))
                .collect()
        })
        .unwrap_or_default();
    let segments: Vec<BootSegmentView> = timeline
        .segments
        .iter()
        .map(|segment| BootSegmentView {
            unit: segment.unit.clone(),
            duration_ms: segment.duration_ms,
            fraction: timeline.fraction_of_total(segment),
            delta_ms: deltas.get(&segment.unit).copied(),
        })
        .collect();
    let mut lines: Vec<String> = Vec::new();
    if timeline.untimed_count > 0 {
        lines.push(format!(
            "{} · {} · {}",
            t("startup.timeline_untimed"),
            timeline.untimed_count,
            timeline.untimed_units.join(" · ")
        ));
    }
    if timeline.collapsed_count > 0 {
        lines.push(format!("+{}", timeline.collapsed_count));
    }
    (lines, Some(timeline.total_ms), segments)
}
