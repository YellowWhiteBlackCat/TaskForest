//! Startup-page projections replicating GPUI's `startup_view`.
//!
//! The shell owns the ordering and narrowed rows. Discrete typed cells
//! feed both hosts. Boot evidence uses the existing application/core fold.

use std::collections::HashMap;
use std::fmt::Write;

use taskforest_core::core::device_state::DeviceStatus;
use taskforest_core::core::source::{SourceOutcome, SourceStatus};
use taskforest_core::core::startup::{
    BootTimeline, BootTimelineSegment, StartupBootEvidenceSnapshot, StartupEntry, segment_deltas,
};
use taskmanager_application::i18n::{control_error_detail, t};
use taskmanager_application::{
    AppPage, boot_timeline_rows, critical_chain_summary, failed_units_summary, merge_source_lines,
};
use taskmanager_shell::presentation::{MISSING_VALUE, startup_impact_text};
use taskmanager_shell::{
    FeedbackSource, InventoryRowId, ShellApp, StartupStatusFilter, matches_startup_status,
    matches_startup_text,
};

use super::{InventoryControls, InventoryFacts, ListRow, LocalBar, MAX_ROWS, Session, ViewModel};
use crate::text::one_line;

const BOOT_TIMING_PROVIDER: &str = "linux.startup.systemd-blame";

pub(super) fn is_inventory_source(source: &SourceStatus) -> bool {
    source.provider.as_str() != BOOT_TIMING_PROVIDER
}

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

/// Bind one frame of separately readable startup facts.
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
            title: one_line(&entry.name).into_owned(),
            detail: String::new(),
            inventory_facts: Some(InventoryFacts::Startup {
                impact: startup_impact_text(entry),
                source: entry.source,
                command: one_line(&entry.exec).into_owned(),
            }),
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
        let failure = match source.outcome {
            SourceOutcome::Partial(failure) | SourceOutcome::Unavailable(failure) => failure,
            _ => continue,
        };
        let provider = source.provider.as_str();
        let field = match provider {
            BOOT_TIMING_PROVIDER => t("startup.source_field_blame"),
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
        providers.push(format!(
            "{}: {}",
            one_line(provider),
            control_error_detail(failure)
        ));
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

/// One projection on the owner time axis. Activated-but-unmeasured rows
/// have a point, not an invented zero-duration interval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BootSegmentView {
    pub unit: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub duration_ms: Option<u64>,
    pub comparison: Option<BootComparison>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BootComparison {
    pub previous_ms: u64,
    pub delta_ms: i64,
}

/// Preserve Option duration from the typed observation: the core's 0 for
/// missing duration establishes chart geometry only, not a measurement.
fn observed_duration(
    evidence: &StartupBootEvidenceSnapshot,
    segment: &BootTimelineSegment,
) -> Option<u64> {
    let mut nodes = evidence.critical_chain.iter().filter(|node| {
        node.unit == segment.unit
            && node.activated_at_ms == Some(segment.start_ms)
            && (node.duration_ms == Some(segment.duration_ms)
                || node.duration_ms.is_none() && segment.duration_ms == 0)
    });
    let observed = nodes.next()?;
    nodes
        .all(|node| node.duration_ms == observed.duration_ms)
        .then_some(observed.duration_ms)
        .flatten()
}

fn comparable_durations(
    timeline: &BootTimeline,
    evidence: &StartupBootEvidenceSnapshot,
    baseline: Option<&BootTimeline>,
) -> HashMap<String, BootComparison> {
    let Some(baseline) = baseline else {
        return HashMap::new();
    };
    let mut current = timeline.clone();
    current.segments.retain(|row| {
        observed_duration(evidence, row).is_some_and(|duration| i64::try_from(duration).is_ok())
            && evidence
                .critical_chain
                .iter()
                .filter(|node| node.unit == row.unit)
                .count()
                == 1
    });
    let mut previous = baseline.clone();
    previous.segments.retain(|row| {
        // The legacy line does not distinguish an unmeasured previous
        // span from a real zero. Neither is asserted by the current UI.
        row.duration_ms > 0
            && i64::try_from(row.duration_ms).is_ok()
            && baseline
                .segments
                .iter()
                .filter(|other| other.unit == row.unit)
                .count()
                == 1
    });
    segment_deltas(&current, &previous)
        .into_iter()
        .map(|delta| {
            (
                delta.unit,
                BootComparison {
                    previous_ms: delta.previous_ms,
                    delta_ms: delta.delta_ms,
                },
            )
        })
        .collect()
}

pub(super) fn startup_boot_timeline(
    evidence: Option<&StartupBootEvidenceSnapshot>,
    baseline: Option<&BootTimeline>,
) -> (Vec<String>, Option<u64>, Vec<BootSegmentView>) {
    let Some(evidence) = evidence else {
        return (Vec::new(), None, Vec::new());
    };
    let Some(timeline) = boot_timeline_rows(evidence) else {
        return (Vec::new(), None, Vec::new());
    };
    let deltas = comparable_durations(&timeline, evidence, baseline);
    let segments: Vec<BootSegmentView> = timeline
        .segments
        .iter()
        .map(|segment| BootSegmentView {
            unit: one_line(&segment.unit).into_owned(),
            start_ms: segment.start_ms,
            end_ms: segment.end_ms,
            duration_ms: observed_duration(evidence, segment),
            comparison: deltas.get(&segment.unit).copied(),
        })
        .collect();
    let mut lines = Vec::new();
    if timeline.untimed_count > 0 {
        lines.push(format!(
            "{} · {} · {}",
            t("startup.timeline_untimed"),
            timeline.untimed_count,
            one_line(&timeline.untimed_units.join(" · "))
        ));
    }
    if timeline.collapsed_count > 0 {
        lines.push(t("common.more_rows").replace("{count}", &timeline.collapsed_count.to_string()));
    }
    (
        lines,
        (!segments.is_empty()).then_some(timeline.total_ms),
        segments,
    )
}

pub(super) fn startup_status_line(
    shell: &ShellApp,
    row: Option<&ListRow>,
    controls: &InventoryControls,
) -> String {
    if shell.page() != AppPage::Startup {
        return String::new();
    }
    if let Some(notice) = shell
        .feedback_notice()
        .filter(|notice| notice.source() == FeedbackSource::Control)
    {
        return one_line(notice.text()).into_owned();
    }
    controls.notice().map_or_else(
        || {
            row.map_or_else(
                || t("hint.select_startup").to_owned(),
                |row| format!("{} {}", t("hint.selected"), row.title),
            )
        },
        str::to_owned,
    )
}

impl Session {
    /// Open the read-only report using the same exclusive panel slot.
    pub fn open_startup_boot(&mut self) {
        if self.shell.page() == AppPage::Startup
            && self.shell.projection().startup_boot_evidence.is_some()
        {
            self.show_bar(LocalBar::StartupBoot);
        }
    }

    pub(super) fn inventory_empty_label(
        &self,
        startup: &[ListRow],
        users: &[ListRow],
    ) -> Option<String> {
        let store = self.shell.projection();
        match self.shell.page() {
            AppPage::Startup if startup.is_empty() => {
                let text = if !self.startup_query.is_empty()
                    || self.startup_filter != StartupStatusFilter::All
                {
                    let query = if self.startup_query.is_empty() {
                        self.startup_filter.label()
                    } else {
                        &self.startup_query
                    };
                    t("empty.no_match")
                        .replace("{noun}", t("tab.startup"))
                        .replace("{query}", &one_line(query))
                } else if store.startup_entries.is_none() {
                    t("status.waiting_for_snapshot").to_owned()
                } else {
                    t("empty.no_startup_reported").to_owned()
                };
                Some(text)
            }
            AppPage::Users if users.is_empty() => Some(
                if store.sessions.is_none() {
                    t("status.waiting_for_snapshot")
                } else {
                    t("users.no_sessions")
                }
                .to_owned(),
            ),
            _ => None,
        }
    }
}

/// Independent evidence summaries; an unobserved failed-unit count is not zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupEvidenceView {
    pub failed_units: String,
    pub critical_chain: String,
}

impl StartupEvidenceView {
    #[must_use]
    pub fn caption(&self) -> String {
        format!(
            "{}: {} · {}: {}",
            t("startup.failed_units"),
            self.failed_units,
            t("startup.critical_chain"),
            self.critical_chain
        )
    }
}

pub(super) fn startup_evidence(evidence: &StartupBootEvidenceSnapshot) -> StartupEvidenceView {
    let failed = if evidence.failed_units_failure.is_none()
        && evidence.failed_units.is_empty()
        && evidence.failed_units_state.status != DeviceStatus::Healthy
    {
        MISSING_VALUE.to_owned()
    } else {
        failed_units_summary(evidence)
    };
    StartupEvidenceView {
        failed_units: one_line(&failed).into_owned(),
        critical_chain: one_line(&critical_chain_summary(evidence, MISSING_VALUE)).into_owned(),
    }
}

impl BootSegmentView {
    #[must_use]
    pub fn duration_label(&self) -> String {
        self.duration_ms.map_or_else(
            || t("startup.impact_unmeasured").to_owned(),
            |duration| format!("{duration} ms"),
        )
    }

    #[must_use]
    pub fn timing_label(&self) -> String {
        let duration = self.duration_label();
        let mut label = if self.duration_ms.is_some() && self.start_ms != self.end_ms {
            format!("{duration} · {}–{} ms", self.start_ms, self.end_ms)
        } else {
            format!("{duration} · @{} ms", self.start_ms)
        };
        if let (Some(current), Some(comparison)) = (self.duration_ms, self.comparison) {
            let _ = write!(
                label,
                " · {}: {} ms → {current} ms ({:+} ms)",
                t("startup.timeline_vs_previous"),
                comparison.previous_ms,
                comparison.delta_ms
            );
        }
        label
    }

    #[must_use]
    pub fn text(&self) -> String {
        format!("{} · {}", self.unit, self.timing_label())
    }
}

impl ViewModel {
    #[must_use]
    pub fn startup_boot_title(&self) -> Option<String> {
        if self.startup_boot_lines.is_empty() && self.startup_boot_segments.is_empty() {
            return None;
        }
        let title = t("startup.timeline");
        Some(
            self.startup_boot_total_ms
                .filter(|total| *total > 0)
                .map_or_else(
                    || title.to_owned(),
                    |total| format!("{title} · 0–{total} ms"),
                ),
        )
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_startup_boot_tests.rs"]
mod tests;
