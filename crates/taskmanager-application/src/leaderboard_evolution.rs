//! Bounded process-leaderboard sample history and playback selection.
//!
//! The controller retains timestamped process sets, owns stepping, metric
//! selection and frame timing, and folds each frame through the pure core
//! ranking rules. Rendering and copy stay with the presentation layer.

use std::sync::Arc;

use taskforest_core::core::process::{
    LeaderboardEvolutionRow, LeaderboardMetric, MAX_LEADERBOARD_ROWS, ProcessItem,
    leaderboard_evolution,
};

/// Maximum recorded process samples retained per session.
pub const MAX_LEADERBOARD_SAMPLES: usize = 24;
/// Time one recorded leaderboard frame remains visible during playback.
pub const LEADERBOARD_PLAYBACK_FRAME_MS: u64 = 800;

#[derive(Clone, Debug)]
struct LeaderboardSample {
    timestamp_ms: u64,
    processes: Arc<[ProcessItem]>,
}

/// One render-bound leaderboard frame plus its playback selection.
#[derive(Clone, Debug, PartialEq)]
pub struct LeaderboardProjection {
    pub earliest_timestamp_ms: u64,
    pub previous_timestamp_ms: Option<u64>,
    pub current_timestamp_ms: u64,
    pub cursor_index: usize,
    pub total_samples: usize,
    pub metric: LeaderboardMetric,
    pub playing: bool,
    pub rows: Vec<LeaderboardEvolutionRow>,
}

/// Bounded recorded leaderboard history with cursor and playback state.
#[derive(Clone, Debug)]
pub struct LeaderboardEvolutionController {
    samples: Vec<LeaderboardSample>,
    cursor: usize,
    metric: LeaderboardMetric,
    playing: bool,
    follow_tail: bool,
    frame_elapsed_ms: u64,
}

impl Default for LeaderboardEvolutionController {
    fn default() -> Self {
        Self {
            samples: Vec::new(),
            cursor: 0,
            metric: LeaderboardMetric::Cpu,
            playing: false,
            follow_tail: true,
            frame_elapsed_ms: 0,
        }
    }
}

impl LeaderboardEvolutionController {
    #[must_use]
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    #[must_use]
    pub fn contains_timestamp(&self, timestamp_ms: u64) -> bool {
        self.samples
            .iter()
            .any(|sample| sample.timestamp_ms == timestamp_ms)
    }

    #[must_use]
    pub const fn metric(&self) -> LeaderboardMetric {
        self.metric
    }

    #[must_use]
    pub const fn is_playing(&self) -> bool {
        self.playing
    }

    #[must_use]
    pub fn can_step_previous(&self) -> bool {
        self.cursor > 0
    }

    #[must_use]
    pub fn can_step_next(&self) -> bool {
        self.cursor.saturating_add(1) < self.samples.len()
    }

    /// Record one observed process sample. Missing timestamps and duplicate
    /// timestamps are rejected; the ring keeps the newest bound in order.
    pub fn record(&mut self, timestamp_ms: u64, processes: &[ProcessItem]) -> bool {
        if timestamp_ms == 0 || self.contains_timestamp(timestamp_ms) {
            return false;
        }
        self.samples.push(LeaderboardSample {
            timestamp_ms,
            processes: Arc::from(processes),
        });
        self.samples.sort_by_key(|sample| sample.timestamp_ms);
        if self.samples.len() > MAX_LEADERBOARD_SAMPLES {
            let excess = self.samples.len() - MAX_LEADERBOARD_SAMPLES;
            self.samples.drain(..excess);
            if !self.follow_tail {
                self.cursor = self.cursor.saturating_sub(excess);
            }
        }
        let last = self.samples.len().saturating_sub(1);
        self.cursor = if self.follow_tail {
            last
        } else {
            self.cursor.min(last)
        };
        true
    }

    /// Clear all samples and playback state.
    pub fn clear(&mut self) {
        self.samples.clear();
        self.cursor = 0;
        self.playing = false;
        self.follow_tail = true;
        self.frame_elapsed_ms = 0;
    }

    /// Select the previous recorded frame and pause playback.
    pub fn step_previous(&mut self) -> bool {
        if !self.can_step_previous() {
            return false;
        }
        self.cursor -= 1;
        self.playing = false;
        self.follow_tail = false;
        self.frame_elapsed_ms = 0;
        true
    }

    /// Select the next recorded frame and pause playback.
    pub fn step_next(&mut self) -> bool {
        if !self.can_step_next() {
            return false;
        }
        self.cursor += 1;
        self.playing = false;
        self.follow_tail = false;
        self.frame_elapsed_ms = 0;
        true
    }

    /// Toggle playback. Starting from the final sample restarts at the first.
    pub fn toggle_playback(&mut self) -> bool {
        if self.samples.len() < 2 {
            return false;
        }
        if self.playing {
            self.playing = false;
            self.frame_elapsed_ms = 0;
            return true;
        }
        if !self.can_step_next() {
            self.cursor = 0;
        }
        self.playing = true;
        self.follow_tail = false;
        self.frame_elapsed_ms = 0;
        true
    }

    /// Advance playback using real elapsed time. One frame lasts
    /// [`LEADERBOARD_PLAYBACK_FRAME_MS`]; reaching the final frame pauses.
    pub fn advance_playback(&mut self, elapsed_ms: u64) -> bool {
        if !self.playing || self.samples.len() < 2 {
            return false;
        }
        self.frame_elapsed_ms = self.frame_elapsed_ms.saturating_add(elapsed_ms);
        let mut changed = false;
        while self.frame_elapsed_ms >= LEADERBOARD_PLAYBACK_FRAME_MS {
            self.frame_elapsed_ms -= LEADERBOARD_PLAYBACK_FRAME_MS;
            if !self.can_step_next() {
                self.playing = false;
                self.frame_elapsed_ms = 0;
                break;
            }
            self.cursor += 1;
            changed = true;
            if !self.can_step_next() {
                self.playing = false;
                self.frame_elapsed_ms = 0;
                break;
            }
        }
        changed
    }

    /// Select the resource metric ranked by the leaderboard.
    pub fn set_metric(&mut self, metric: LeaderboardMetric) -> bool {
        if self.metric == metric {
            return false;
        }
        self.metric = metric;
        true
    }

    /// Build the current frame over the retained samples.
    #[must_use]
    pub fn projection(&self) -> Option<LeaderboardProjection> {
        let current = self.samples.get(self.cursor)?;
        let earliest = self.samples.first()?.timestamp_ms;
        let previous = self
            .cursor
            .checked_sub(1)
            .and_then(|index| self.samples.get(index));
        let rows = leaderboard_evolution(
            previous.map(|sample| sample.processes.as_ref()),
            &current.processes,
            self.metric,
            MAX_LEADERBOARD_ROWS,
        );
        Some(LeaderboardProjection {
            earliest_timestamp_ms: earliest,
            previous_timestamp_ms: previous.map(|sample| sample.timestamp_ms),
            current_timestamp_ms: current.timestamp_ms,
            cursor_index: self.cursor,
            total_samples: self.samples.len(),
            metric: self.metric,
            playing: self.playing,
            rows,
        })
    }
}

#[cfg(test)]
#[path = "../tests/headless/application_leaderboard_evolution_tests.rs"]
mod tests;
