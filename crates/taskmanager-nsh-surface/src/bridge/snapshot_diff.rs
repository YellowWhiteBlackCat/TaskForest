//! Recorded full-system snapshot differential view for the History page.
//!
//! The shell projection is recorded at each newly observed aggregate
//! timestamp; the application controller owns the bounded ring and selection,
//! core owns the diff, and the presentation owner owns row wording.

use std::sync::Arc;

use taskforest_core::core::process::ProcessItem;
use taskforest_core::core::trace_export::TraceSourceIdentity;
use taskforest_core::core::units::UnitPreferences;
use taskforest_core::core::{
    PressureWindow, ProcessScalarObservations, ResourcePressure, ScalarObservation,
    SystemPressureSnapshot,
};
use taskmanager_application::i18n::t;
use taskmanager_application::trace_export::{
    TraceExportPayload, TraceExportState, TraceExportSubmitError, TraceExportTarget,
};
use taskmanager_shell::presentation::{
    SnapshotDiffProcessRow, SnapshotDiffResourceRow, missing_value, snapshot_diff_process_rows,
    snapshot_diff_process_summary, snapshot_diff_resource_rows, snapshot_diff_timestamp_text,
};

use super::{AppPage, LocalBar, Session};

/// Pointer actions for the snapshot differential selectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapshotDiffAction {
    StepBasePrevious,
    StepBaseNext,
    StepTargetPrevious,
    StepTargetNext,
    Swap,
    ExportTrace,
}

/// Renderable snapshot-differential state for the History page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SnapshotDiffView {
    pub empty: bool,
    pub base_label: String,
    pub target_label: String,
    pub can_step_base_previous: bool,
    pub can_step_base_next: bool,
    pub can_step_target_previous: bool,
    pub can_step_target_next: bool,
    pub can_swap: bool,
    pub can_export_trace: bool,
    pub trace_export_notice: Option<String>,
    pub process_summary: String,
    pub resources: Vec<SnapshotDiffResourceRow>,
    pub processes: Vec<SnapshotDiffProcessRow>,
}

impl Session {
    /// Record one complete live snapshot into both the differential and
    /// leaderboard histories.
    pub(super) fn record_snapshot_history(&mut self) {
        let projection = self.shell.projection();
        let Some(snapshot) = projection.snapshot.as_ref() else {
            return;
        };
        if self.snapshot_diff.contains_timestamp(snapshot.timestamp_ms) {
            return;
        }
        // A full-system diff includes the process set. Do not record a
        // partial snapshot as an empty process set when that source is
        // unavailable; the next complete observation will be recorded.
        let Some(processes) = projection.processes.as_ref() else {
            return;
        };
        let timestamp_ms = snapshot.timestamp_ms;
        let snapshot = snapshot.clone();
        let processes = processes.clone();
        self.snapshot_diff.record(&snapshot, &processes);
        self.leaderboard_evolution.record(timestamp_ms, &processes);
    }

    pub(super) fn snapshot_diff_view(&self, units: UnitPreferences) -> Arc<SnapshotDiffView> {
        let points = self.snapshot_diff.points();
        let Some(first) = points.first() else {
            return Arc::new(SnapshotDiffView {
                empty: true,
                trace_export_notice: self.trace_export_notice.clone(),
                ..SnapshotDiffView::default()
            });
        };
        let earliest = first.timestamp_ms;
        let base_index = self.snapshot_diff.base_index();
        let target_index = self.snapshot_diff.target_index();
        let last_index = points.len().saturating_sub(1);
        let base_label =
            self.snapshot_diff
                .base_timestamp_ms()
                .map_or_else(missing_value, |timestamp| {
                    format!(
                        "{}: {}",
                        t("snapshot_diff.base"),
                        snapshot_diff_timestamp_text(timestamp, earliest)
                    )
                });
        let target_label =
            self.snapshot_diff
                .target_timestamp_ms()
                .map_or_else(missing_value, |timestamp| {
                    format!(
                        "{}: {}",
                        t("snapshot_diff.target"),
                        snapshot_diff_timestamp_text(timestamp, earliest)
                    )
                });
        let diff = self.snapshot_diff.diff();
        let (process_summary, resources, processes) = match diff.as_ref() {
            Some(diff) => (
                snapshot_diff_process_summary(diff),
                snapshot_diff_resource_rows(diff, units),
                snapshot_diff_process_rows(diff, units),
            ),
            None => (String::new(), Vec::new(), Vec::new()),
        };
        let trace_export_active = self
            .trace_export
            .as_ref()
            .is_some_and(|session| session.state().is_active());
        Arc::new(SnapshotDiffView {
            empty: false,
            base_label,
            target_label,
            can_step_base_previous: base_index > 0,
            can_step_base_next: base_index < last_index,
            can_step_target_previous: target_index > 0,
            can_step_target_next: target_index < last_index,
            can_swap: base_index != target_index,
            can_export_trace: self.trace_export.is_some() && !trace_export_active,
            trace_export_notice: self.trace_export_notice.clone(),
            process_summary,
            resources,
            processes,
        })
    }

    pub fn snapshot_diff_action(&mut self, action: SnapshotDiffAction) -> bool {
        if self.shell.page() != AppPage::AppHistory
            || self.failed.is_some()
            || self.shell.pending_confirmation().is_some()
            || self.signal_review.is_some()
            || self.shell.interaction_surface().is_some()
            || self.shell.help_open()
            || self.shell.suggestions_open()
            || self.local_bar != LocalBar::None
        {
            return false;
        }
        match action {
            SnapshotDiffAction::StepBasePrevious => self.snapshot_diff.step_base(false),
            SnapshotDiffAction::StepBaseNext => self.snapshot_diff.step_base(true),
            SnapshotDiffAction::StepTargetPrevious => self.snapshot_diff.step_target(false),
            SnapshotDiffAction::StepTargetNext => self.snapshot_diff.step_target(true),
            SnapshotDiffAction::Swap => self.snapshot_diff.swap(),
            SnapshotDiffAction::ExportTrace => self.submit_trace_export(),
        }
    }

    fn submit_trace_export(&mut self) -> bool {
        self.submit_trace_export_to(TraceExportTarget::current_directory("taskforest-trace"))
    }

    pub(crate) fn submit_trace_export_to(&mut self, target: TraceExportTarget) -> bool {
        let samples = self.snapshot_diff.trace_samples();
        let Some(session) = self.trace_export.as_mut() else {
            self.trace_export_notice = Some(t("snapshot_diff.trace_export_unavailable").to_owned());
            return false;
        };
        if samples.is_empty() {
            self.trace_export_notice = Some(t("snapshot_diff.trace_export_no_data").to_owned());
            return false;
        }
        let host = self
            .shell
            .projection()
            .hardware
            .as_ref()
            .and_then(|hardware| hardware.hostname.clone())
            .filter(|host| !host.trim().is_empty())
            .unwrap_or_else(|| "unknown-host".to_owned());
        let payload = TraceExportPayload::new(
            TraceSourceIdentity::new(host, "taskforest"),
            samples,
            target,
        );
        match session.submit(payload) {
            Ok(_) => {
                self.trace_export_notice = Some(t("snapshot_diff.trace_export_queued").to_owned());
                true
            }
            Err(TraceExportSubmitError::Busy(_)) => {
                self.trace_export_notice = Some(t("snapshot_diff.trace_export_busy").to_owned());
                false
            }
            Err(TraceExportSubmitError::RequestSpaceExhausted) => {
                self.trace_export_notice =
                    Some(t("snapshot_diff.trace_export_unavailable").to_owned());
                false
            }
            Err(TraceExportSubmitError::Rejected(error)) => {
                self.trace_export_notice =
                    Some(t("snapshot_diff.trace_export_failed").replace("{}", error.detail()));
                false
            }
        }
    }

    pub(super) fn drain_trace_export(&mut self) {
        let Some(session) = self.trace_export.as_mut() else {
            return;
        };
        if session.drain() == 0 {
            return;
        }
        match session.state().clone() {
            TraceExportState::Ready { path, .. } => {
                self.trace_export_notice =
                    Some(t("snapshot_diff.trace_export_success").replace("{path}", &path));
            }
            TraceExportState::Failed { error, .. } => {
                self.trace_export_notice =
                    Some(t("snapshot_diff.trace_export_failed").replace("{}", error.detail()));
            }
            _ => {}
        }
    }

    /// Record two deterministic demo snapshots with process/resource changes
    /// for the History snapshot-difference capture.
    pub fn seed_demo_snapshot_diff(&mut self) {
        if !self.demo || self.platform.is_some() {
            return;
        }
        let Some(current) = self.shell.projection().snapshot.clone() else {
            return;
        };
        let processes = self.shell.projection().processes.clone();
        let mut base_processes: Vec<ProcessItem> =
            processes.as_deref().cloned().unwrap_or_default();
        let mut target_processes = base_processes.clone();
        if let Some(cargo) = base_processes.iter_mut().find(|item| item.pid == 8842) {
            set_process_scalars(cargo, 8842, 2.9, 512 * 1024 * 1024);
        }
        if let Some(cargo) = target_processes.iter_mut().find(|item| item.pid == 8842) {
            set_process_scalars(cargo, 8842, 12.5, 768 * 1024 * 1024);
        }
        target_processes.retain(|item| item.pid != 77);
        let mut worker = ProcessItem::new(9002, "build-worker");
        set_process_scalars(&mut worker, 9002, 6.5, 128 * 1024 * 1024);
        target_processes.push(worker);
        let mut agent = ProcessItem::new(9003, "telemetry-agent");
        set_process_scalars(&mut agent, 9003, 1.8, 48 * 1024 * 1024);
        target_processes.push(agent);

        let base_timestamp = 1_700_000_000_000_u64;
        let target_timestamp = base_timestamp + 300_000;
        let mut base = current.clone();
        base.timestamp_ms = base_timestamp;
        base.processes = base_processes.len();
        base.threads = Some(base_processes.len() * 3);
        base.cpu.set_global_usage(18.5, base_timestamp);
        base.memory.set_used_and_total(
            5 * 1024 * 1024 * 1024,
            16 * 1024 * 1024 * 1024,
            base_timestamp,
        );
        base.pressure = Some(demo_pressure(10.0, 4.0, 1.0, base_timestamp));
        let mut target = current;
        target.timestamp_ms = target_timestamp;
        target.processes = target_processes.len();
        target.threads = Some(target_processes.len() * 3);
        target.cpu.set_global_usage(27.5, target_timestamp);
        target.memory.set_used_and_total(
            6 * 1024 * 1024 * 1024,
            16 * 1024 * 1024 * 1024,
            target_timestamp,
        );
        target.pressure = Some(demo_pressure(42.0, 12.0, 3.0, target_timestamp));
        self.snapshot_diff.clear();
        self.snapshot_diff.record(&base, &base_processes);
        self.snapshot_diff.record(&target, &target_processes);
    }
}

fn set_process_scalars(
    process: &mut ProcessItem,
    start_token: u64,
    cpu_pct: f32,
    memory_bytes: u64,
) {
    let mut scalars: ProcessScalarObservations = *process.scalar_observations();
    scalars.start_token = ScalarObservation::available(start_token, 1);
    scalars.cpu_percentage = ScalarObservation::available(cpu_pct, 1);
    scalars.memory_bytes = ScalarObservation::available(memory_bytes, 1);
    process.apply_scalar_observations(scalars);
}

fn demo_pressure(
    cpu_some: f32,
    memory_some: f32,
    io_some: f32,
    observed_at_ms: u64,
) -> SystemPressureSnapshot {
    SystemPressureSnapshot {
        cpu: ScalarObservation::available(
            ResourcePressure::some_only(PressureWindow::new(cpu_some, 0.0, 0.0, 0)),
            observed_at_ms,
        ),
        memory: ScalarObservation::available(
            ResourcePressure::some_only(PressureWindow::new(memory_some, 0.0, 0.0, 0)),
            observed_at_ms,
        ),
        io: ScalarObservation::available(
            ResourcePressure::some_only(PressureWindow::new(io_some, 0.0, 0.0, 0)),
            observed_at_ms,
        ),
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_snapshot_diff_tests.rs"]
mod tests;
