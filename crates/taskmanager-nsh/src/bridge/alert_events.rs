//! Alert event-center projections (GPUI dashboard Events panel
//! parity): reversed/filtered transition rows, the unread fold, and
//! the read-through cursor — pure folds over the shell-owned event
//! history; clearing travels the shell seam.

use taskforest_core::core::alerts::{AlertEvent, AlertEventId, AlertEventKind};
use taskmanager_application::i18n::{alert_metric_label, t};
use taskmanager_shell::presentation::ProcessLifecycleEvent;

use super::Session;
use super::devices::LocalBar;

/// Event-center filter (GPUI `EventFilter` parity).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EventFilter {
    #[default]
    All,
    Active,
    Cleared,
}

impl EventFilter {
    /// Stable view-model token.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Active => "active",
            Self::Cleared => "cleared",
        }
    }

    /// Owner locale key for the pill label.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::All => "common.all",
            Self::Active => "events.active",
            Self::Cleared => "events.cleared",
        }
    }

    fn matches(self, kind: AlertEventKind) -> bool {
        match self {
            Self::All => true,
            Self::Active => kind == AlertEventKind::Activated,
            Self::Cleared => kind == AlertEventKind::Cleared,
        }
    }
}

/// Visible events: newest first, filter applied (GPUI
/// `visible_events` mirror).
pub(super) fn visible_events(events: &[AlertEvent], filter: EventFilter) -> Vec<AlertEvent> {
    events
        .iter()
        .rev()
        .filter(|event| filter.matches(event.kind))
        .cloned()
        .collect()
}

/// Unread count past the read-through cursor (GPUI `unread_count`
/// mirror); everything is unread before the first mark.
pub(super) fn unread_count(events: &[AlertEvent], read_through: Option<AlertEventId>) -> usize {
    events
        .iter()
        .filter(|event| read_through.is_none_or(|through| event.id > through))
        .count()
}

/// One event row as text: GPUI's two-line card folded to one line —
/// kind · metric · target · value / threshold · observed stamp.
pub(super) fn event_row_text(event: &AlertEvent) -> String {
    let kind = match event.kind {
        AlertEventKind::Activated => t("events.activated"),
        AlertEventKind::Cleared => t("events.cleared"),
    };
    format!(
        "{} · {} · {} · {:.1} / {:.1} · {} ms",
        kind,
        alert_metric_label(event.alert.metric),
        event.alert.target,
        event.alert.value,
        event.alert.threshold,
        event.observed_at_ms,
    )
}

/// One lifecycle trace row: kind · pid · name · observed stamp. The
/// trace trails the alert history in the same event surface; every
/// row is spelled from the shell-owned derivation, never re-diffed
/// in the frontend.
pub(super) fn trace_row_text(event: &ProcessLifecycleEvent) -> String {
    format!(
        "{} · {} · {} · {} ms",
        t(event.kind.i18n_key()),
        event.pid,
        event.name,
        event.observed_at_ms,
    )
}

/// Events-bar rows: filtered alert history first, then the newest
/// lifecycle trace rows; each section keeps its own `cap` budget.
pub(super) fn event_rows(
    events: &[AlertEvent],
    filter: EventFilter,
    trace: &[ProcessLifecycleEvent],
    cap: usize,
) -> Vec<String> {
    let mut rows: Vec<String> = visible_events(events, filter)
        .iter()
        .take(cap)
        .map(event_row_text)
        .collect();
    rows.extend(trace.iter().rev().take(cap).map(trace_row_text));
    rows
}

impl Session {
    /// Open the alert event-center bar (GPUI Events panel parity).
    pub fn open_alert_events(&mut self) {
        self.local_bar = LocalBar::Events;
    }

    /// Close the alert event-center bar.
    pub fn close_alert_events(&mut self) {
        self.close_bar(LocalBar::Events);
    }

    /// Set the event-center filter.
    pub fn set_events_filter(&mut self, filter: EventFilter) {
        self.events_filter = filter;
    }

    /// Mark every retained event read (GPUI `mark_all_read` parity).
    pub fn mark_all_events_read(&mut self) {
        self.events_read_through = self
            .shell
            .projection()
            .alert_center
            .event_history()
            .iter()
            .map(|event| event.id)
            .max();
    }

    /// Clear the retained history and the read-through cursor (GPUI
    /// clear pill parity: both resets travel together).
    pub fn clear_alert_events(&mut self) {
        self.events_read_through = None;
        self.shell.clear_alert_event_history();
    }
}
