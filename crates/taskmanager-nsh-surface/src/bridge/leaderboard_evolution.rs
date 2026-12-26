//! Recorded process-leaderboard evolution view for the History page.
//!
//! The application controller owns bounded samples, frame timing and metric
//! selection; core owns ranking and rank-shift classification; presentation
//! owns localized row formatting.

use std::sync::Arc;

use taskforest_core::core::ScalarObservation;
use taskforest_core::core::process::{LeaderboardMetric, ProcessItem, ProcessScalarObservations};
use taskforest_core::core::units::UnitPreferences;
use taskmanager_shell::presentation::{
    LeaderboardRowText, leaderboard_position_text, leaderboard_row_texts, leaderboard_summary,
};

use super::{AppPage, LocalBar, Session};

/// Pointer actions for leaderboard stepping, playback and metric selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaderboardAction {
    StepPrevious,
    StepNext,
    TogglePlay,
    SelectMetric(LeaderboardMetric),
}

/// Renderable leaderboard evolution frame for the History page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LeaderboardEvolutionView {
    pub empty: bool,
    pub metric: LeaderboardMetric,
    pub position: String,
    pub summary: String,
    pub rows: Vec<LeaderboardRowText>,
    pub can_previous: bool,
    pub can_next: bool,
    pub playing: bool,
}

impl Session {
    pub(super) fn leaderboard_evolution_view(
        &self,
        units: UnitPreferences,
    ) -> Arc<LeaderboardEvolutionView> {
        let Some(projection) = self.leaderboard_evolution.projection() else {
            return Arc::new(LeaderboardEvolutionView {
                empty: true,
                ..LeaderboardEvolutionView::default()
            });
        };
        Arc::new(LeaderboardEvolutionView {
            empty: false,
            metric: projection.metric,
            position: leaderboard_position_text(
                projection.cursor_index,
                projection.total_samples,
                projection.current_timestamp_ms,
                projection.earliest_timestamp_ms,
            ),
            summary: leaderboard_summary(&projection.rows),
            rows: leaderboard_row_texts(&projection.rows, projection.metric, units),
            can_previous: self.leaderboard_evolution.can_step_previous(),
            can_next: self.leaderboard_evolution.can_step_next(),
            playing: projection.playing,
        })
    }

    /// Advance leaderboard playback only while its History page is shown.
    pub(super) fn advance_leaderboard_playback(&mut self, elapsed_ms: u64) {
        if self.shell.page() == AppPage::AppHistory && self.leaderboard_evolution.is_playing() {
            let _ = self.leaderboard_evolution.advance_playback(elapsed_ms);
        }
    }

    pub fn leaderboard_action(&mut self, action: LeaderboardAction) -> bool {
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
            LeaderboardAction::StepPrevious => self.leaderboard_evolution.step_previous(),
            LeaderboardAction::StepNext => self.leaderboard_evolution.step_next(),
            LeaderboardAction::TogglePlay => self.leaderboard_evolution.toggle_playback(),
            LeaderboardAction::SelectMetric(metric) => {
                self.leaderboard_evolution.set_metric(metric)
            }
        }
    }

    /// Seed three deterministic process samples with rank shifts for the
    /// History leaderboard-evolution capture.
    pub fn seed_demo_leaderboard_evolution(&mut self) {
        if !self.demo || self.platform.is_some() {
            return;
        }
        let projection = self.shell.projection();
        let Some(processes) = projection.processes.as_ref() else {
            return;
        };
        let baseline: Vec<ProcessItem> = processes.as_ref().clone();
        let mut middle = baseline.clone();
        middle.retain(|item| item.pid != 1550);
        if let Some(process) = middle.iter_mut().find(|item| item.pid == 4201) {
            set_process_load(process, 20.0, 2_680 * 1024 * 1024);
        }
        if let Some(process) = middle.iter_mut().find(|item| item.pid == 1810) {
            set_process_load(process, 4.0, 1_120 * 1024 * 1024);
        }
        if let Some(process) = middle.iter_mut().find(|item| item.pid == 8842) {
            set_process_load(process, 48.0, 1_536 * 1024 * 1024);
        }
        middle.push(new_process(
            9002,
            900_200,
            "build-worker",
            12.5,
            768 * 1024 * 1024,
        ));

        let mut latest = middle.clone();
        latest.retain(|item| item.pid != 1810);
        if let Some(process) = latest.iter_mut().find(|item| item.pid == 9002) {
            set_process_load(process, 55.0, 2 * 1024 * 1024 * 1024);
        }
        if let Some(process) = latest.iter_mut().find(|item| item.pid == 8842) {
            set_process_load(process, 32.0, 1_536 * 1024 * 1024);
        }
        if let Some(process) = latest.iter_mut().find(|item| item.pid == 4201) {
            set_process_load(process, 16.0, 2_560 * 1024 * 1024);
        }
        latest.push(new_process(
            9003,
            900_300,
            "telemetry-agent",
            14.0,
            256 * 1024 * 1024,
        ));

        let base_timestamp = 1_700_000_000_000_u64;
        self.leaderboard_evolution.clear();
        self.leaderboard_evolution.record(base_timestamp, &baseline);
        self.leaderboard_evolution
            .record(base_timestamp + 300_000, &middle);
        self.leaderboard_evolution
            .record(base_timestamp + 600_000, &latest);
    }
}

fn set_process_load(process: &mut ProcessItem, cpu_pct: f32, memory_bytes: u64) {
    let mut scalars: ProcessScalarObservations = *process.scalar_observations();
    scalars.cpu_percentage = ScalarObservation::available(cpu_pct, 1);
    scalars.memory_bytes = ScalarObservation::available(memory_bytes, 1);
    process.apply_scalar_observations(scalars);
}

fn new_process(
    pid: u32,
    start_token: u64,
    name: &str,
    cpu_pct: f32,
    memory_bytes: u64,
) -> ProcessItem {
    let mut process = ProcessItem::new(pid, name);
    process.apply_scalar_observations(ProcessScalarObservations {
        start_token: ScalarObservation::available(start_token, 1),
        cpu_percentage: ScalarObservation::available(cpu_pct, 1),
        memory_bytes: ScalarObservation::available(memory_bytes, 1),
        ..ProcessScalarObservations::default()
    });
    process
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_leaderboard_evolution_tests.rs"]
mod tests;
