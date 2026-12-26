//! Pure multi-speed playback state for recorded history replays.
//!
//! The cursor advances only while playing and only over an explicit recorded
//! time span. It never invents samples or moves when no span is bound, so a
//! renderer can present the same controls and readout across every history
//! window without owning timing rules or integer-overflow risk.

/// One selectable playback rate for a history replay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HistoryReplaySpeed {
    Half,
    #[default]
    Normal,
    Double,
    Fast,
}

impl HistoryReplaySpeed {
    /// Every selectable speed in display order.
    pub const ALL: [Self; 4] = [Self::Half, Self::Normal, Self::Double, Self::Fast];

    /// Stable compact token (`0.5x` / `1x` / `2x` / `5x`).
    #[must_use]
    pub const fn compact_token(self) -> &'static str {
        match self {
            Self::Half => "0.5x",
            Self::Normal => "1x",
            Self::Double => "2x",
            Self::Fast => "5x",
        }
    }

    /// Locale-catalog key for the speed label.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Half => "perf.replay.speed.half",
            Self::Normal => "perf.replay.speed.normal",
            Self::Double => "perf.replay.speed.double",
            Self::Fast => "perf.replay.speed.fast",
        }
    }

    const fn numerator(self) -> u64 {
        match self {
            Self::Half => 1,
            Self::Normal => 1,
            Self::Double => 2,
            Self::Fast => 5,
        }
    }

    const fn denominator(self) -> u64 {
        match self {
            Self::Half => 2,
            Self::Normal | Self::Double | Self::Fast => 1,
        }
    }

    /// Scale real elapsed milliseconds into recorded-timeline milliseconds at
    /// this speed. Saturates instead of overflowing.
    #[must_use]
    pub const fn scale_elapsed_ms(self, elapsed_ms: u64) -> u64 {
        let scaled =
            (elapsed_ms as u128) * (self.numerator() as u128) / (self.denominator() as u128);
        if scaled > u64::MAX as u128 {
            u64::MAX
        } else {
            scaled as u64
        }
    }
}

/// Whether the replay cursor is paused, advancing, or at the end of its span.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HistoryReplayPlaybackStatus {
    #[default]
    Paused,
    Playing,
    Ended,
}

/// One bounded playback cursor over the recorded history span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryReplayPlayback {
    speed: HistoryReplaySpeed,
    status: HistoryReplayPlaybackStatus,
    start_ms: u64,
    end_ms: u64,
    position_ms: u64,
}

impl Default for HistoryReplayPlayback {
    fn default() -> Self {
        Self::new()
    }
}

impl HistoryReplayPlayback {
    /// A paused cursor at normal speed with no bound span.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            speed: HistoryReplaySpeed::Normal,
            status: HistoryReplayPlaybackStatus::Paused,
            start_ms: 0,
            end_ms: 0,
            position_ms: 0,
        }
    }

    #[must_use]
    pub const fn speed(&self) -> HistoryReplaySpeed {
        self.speed
    }

    #[must_use]
    pub const fn status(&self) -> HistoryReplayPlaybackStatus {
        self.status
    }

    #[must_use]
    pub const fn is_playing(&self) -> bool {
        matches!(self.status, HistoryReplayPlaybackStatus::Playing)
    }

    #[must_use]
    pub const fn start_ms(&self) -> u64 {
        self.start_ms
    }

    #[must_use]
    pub const fn end_ms(&self) -> u64 {
        self.end_ms
    }

    /// Elapsed recorded milliseconds from the span start.
    #[must_use]
    pub const fn position_ms(&self) -> u64 {
        self.position_ms
    }

    /// Total recorded milliseconds in the bound span.
    #[must_use]
    pub const fn duration_ms(&self) -> u64 {
        self.end_ms.saturating_sub(self.start_ms)
    }

    /// Whether a non-empty recorded span is bound.
    #[must_use]
    pub const fn has_span(&self) -> bool {
        self.end_ms > self.start_ms
    }

    /// Recorded timestamp at the cursor.
    #[must_use]
    pub const fn current_ms(&self) -> u64 {
        self.start_ms.saturating_add(self.position_ms)
    }

    /// Fraction of the bound span consumed, clamped to `0.0..=1.0`.
    #[must_use]
    pub fn fraction(&self) -> f32 {
        let duration = self.duration_ms();
        if duration == 0 {
            return 0.0;
        }
        let fraction = self.position_ms as f64 / duration as f64;
        fraction.clamp(0.0, 1.0) as f32
    }

    /// Replace the recorded span, rewind to its start and pause. Speed is a
    /// user preference and is retained.
    pub fn bind_span(&mut self, start_ms: u64, end_ms: u64) -> bool {
        let (start_ms, end_ms) = if end_ms >= start_ms {
            (start_ms, end_ms)
        } else {
            (end_ms, start_ms)
        };
        let changed = self.start_ms != start_ms
            || self.end_ms != end_ms
            || self.position_ms != 0
            || { self.status != HistoryReplayPlaybackStatus::Paused };
        self.start_ms = start_ms;
        self.end_ms = end_ms;
        self.position_ms = 0;
        self.status = HistoryReplayPlaybackStatus::Paused;
        changed
    }

    /// Drop the bound span and rewind while retaining the speed preference.
    pub fn clear_span(&mut self) -> bool {
        self.bind_span(0, 0)
    }

    /// Rewind to the beginning of the current span and pause.
    pub fn rewind(&mut self) -> bool {
        let changed = self.position_ms != 0 || self.status != HistoryReplayPlaybackStatus::Paused;
        self.position_ms = 0;
        self.status = HistoryReplayPlaybackStatus::Paused;
        changed
    }

    /// Select a playback speed without changing play/pause state.
    pub fn set_speed(&mut self, speed: HistoryReplaySpeed) -> bool {
        if self.speed == speed {
            return false;
        }
        self.speed = speed;
        true
    }

    /// Move the cursor to a recorded offset, clamped to the bound span.
    pub fn seek(&mut self, position_ms: u64) -> bool {
        let duration = self.duration_ms();
        let next = position_ms.min(duration);
        let status = if duration > 0 && next >= duration {
            HistoryReplayPlaybackStatus::Ended
        } else if self.status == HistoryReplayPlaybackStatus::Ended {
            HistoryReplayPlaybackStatus::Paused
        } else {
            self.status
        };
        let changed = self.position_ms != next || self.status != status;
        self.position_ms = next;
        self.status = status;
        changed
    }

    /// Start or resume playback. A cursor at the end restarts from zero; an
    /// unbound span stays paused.
    pub fn play(&mut self) -> bool {
        if !self.has_span() {
            return false;
        }
        if self.duration_ms() == 0 {
            return false;
        }
        let restart = self.position_ms >= self.duration_ms()
            || self.status == HistoryReplayPlaybackStatus::Ended;
        if restart {
            self.position_ms = 0;
        }
        let changed = restart || self.status != HistoryReplayPlaybackStatus::Playing;
        self.status = HistoryReplayPlaybackStatus::Playing;
        changed
    }

    /// Pause a playing cursor; other states are unchanged.
    pub fn pause(&mut self) -> bool {
        if self.status != HistoryReplayPlaybackStatus::Playing {
            return false;
        }
        self.status = HistoryReplayPlaybackStatus::Paused;
        true
    }

    /// Toggle between playing and paused. An ended cursor restarts playback.
    pub fn toggle(&mut self) -> bool {
        if self.is_playing() {
            self.pause()
        } else {
            self.play()
        }
    }

    /// Advance a playing cursor by real elapsed milliseconds scaled by the
    /// selected speed, saturating cleanly at the span end. Returns whether the
    /// cursor or status changed.
    pub fn advance(&mut self, elapsed_ms: u64) -> bool {
        if self.status != HistoryReplayPlaybackStatus::Playing {
            return false;
        }
        let duration = self.duration_ms();
        if duration == 0 || elapsed_ms == 0 {
            return false;
        }
        let scaled = self.speed.scale_elapsed_ms(elapsed_ms);
        if scaled == 0 {
            return false;
        }
        let next = self.position_ms.saturating_add(scaled).min(duration);
        let ended = next >= duration;
        let changed = next != self.position_ms
            || (ended && self.status != HistoryReplayPlaybackStatus::Ended);
        self.position_ms = next;
        if ended {
            self.status = HistoryReplayPlaybackStatus::Ended;
        }
        changed
    }
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_history_playback_tests.rs"]
mod tests;
