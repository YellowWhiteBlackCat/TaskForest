//! Session-local presentation of the application-owned alert history.
//! This module never fetches host logs, evaluates rules, or sends notifications.

use std::sync::Arc;

use taskforest_core::core::alerts::{
    AlertEvent, AlertEventId, AlertEventKind, AlertMetric, AlertSeverity,
};
use taskmanager_application::i18n::{alert_metric_label, alert_severity_label, t};
use taskmanager_shell::presentation::ProcessLifecycleEvent;
use taskmanager_shell::presentation::missing_value;

use super::overlay::OverlayInfo;
use super::{LocalBar, Session};
use crate::text::one_line;

/// The same three filters as the 0.6.x Event Center. Activated means a
/// historical transition, not the current set of active alerts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EventFilter {
    #[default]
    All,
    Active,
    Cleared,
}

impl EventFilter {
    pub const ALL: [Self; 3] = [Self::All, Self::Active, Self::Cleared];

    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Active => "active",
            Self::Cleared => "cleared",
        }
    }

    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::All => "common.all",
            Self::Active => "events.active",
            Self::Cleared => "events.cleared",
        }
    }

    const fn matches(self, kind: AlertEventKind) -> bool {
        match self {
            Self::All => true,
            Self::Active => matches!(kind, AlertEventKind::Activated),
            Self::Cleared => matches!(kind, AlertEventKind::Cleared),
        }
    }
}

/// Identity of a rendered, nonempty corpus, independent of its filter.
/// The owner allocates monotonically increasing event IDs even after Clear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EventBatch {
    first: AlertEventId,
    through: AlertEventId,
    count: usize,
}

impl EventBatch {
    fn current(events: &[AlertEvent]) -> Option<Self> {
        Some(Self {
            first: events.first()?.id,
            through: events.last()?.id,
            count: events.len(),
        })
    }

    #[must_use]
    pub const fn count(self) -> usize {
        self.count
    }
}

/// Opaque authority for one specific clear review, even if the same
/// batch is reviewed again after a cancellation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventClearReview {
    batch: EventBatch,
    sequence: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventCenterIntent {
    Filter(EventFilter),
    MarkRead(EventBatch),
    AskClear(EventBatch),
    ConfirmClear(EventClearReview),
    Close,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertEventRow {
    pub id: AlertEventId,
    pub unread: bool,
    pub severity: AlertSeverity,
    pub heading: String,
    pub target: String,
    pub reading: String,
    pub stamp: String,
}

impl AlertEventRow {
    fn from_event(event: &AlertEvent, unread: bool) -> Self {
        let kind = match event.kind {
            AlertEventKind::Activated => t("events.activated"),
            AlertEventKind::Cleared => t("events.cleared"),
        };
        let metric = event.alert.metric;
        let unit = match metric {
            AlertMetric::DiskTemperatureC => " °C",
            AlertMetric::SmartCriticalWarning => "",
            _ => "%",
        };
        let reading = |value: f32| {
            if value.is_finite() {
                format!("{value:.1}{unit}")
            } else {
                missing_value().to_owned()
            }
        };
        Self {
            id: event.id,
            unread,
            severity: event.alert.severity,
            heading: format!("{kind} · {}", alert_metric_label(metric)),
            target: one_line(&event.alert.target).into_owned(),
            reading: format!(
                "{} / {}",
                reading(event.alert.value),
                reading(event.alert.threshold)
            ),
            stamp: format!("{} ms", event.observed_at_ms),
        }
    }

    #[must_use]
    pub fn text(&self) -> String {
        format!(
            "{} · {} · {} · {}",
            self.heading,
            self.severity_text(),
            self.details(),
            self.stamp
        )
    }

    #[must_use]
    pub fn severity_text(&self) -> &'static str {
        alert_severity_label(self.severity)
    }

    #[must_use]
    pub fn details(&self) -> String {
        format!("{} · {}", self.target, self.reading)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventCenterDocument {
    pub filter: EventFilter,
    pub unread: usize,
    pub batch: Option<EventBatch>,
    pub review: Option<EventClearReview>,
    pub changed: bool,
    pub alerts: Vec<AlertEventRow>,
    pub trace: Vec<ProcessLifecycleEvent>,
}

impl EventCenterDocument {
    #[must_use]
    pub fn unread_text(&self) -> String {
        unread_text(self.unread)
    }
}

pub(crate) fn unread_text(count: usize) -> String {
    t("events.unread").replace("{count}", &count.to_string())
}

/// UI state only: the retained readings and event identities live in
/// AlertCenter. Read-through never writes disk or changes delivery policy.
#[derive(Default)]
pub(super) struct EventCenterState {
    filter: EventFilter,
    read_through: Option<AlertEventId>,
    review: Option<EventClearReview>,
    sequence: u64,
    changed: bool,
}

impl EventCenterState {
    pub(super) const fn reviewing(&self) -> bool {
        self.review.is_some()
    }

    pub(super) fn cancel_review(&mut self) -> bool {
        self.review.take().is_some()
    }

    fn unread(&self, id: AlertEventId) -> bool {
        self.read_through.is_none_or(|through| id > through)
    }
}

#[must_use]
pub fn lifecycle_trace_text(event: &ProcessLifecycleEvent) -> String {
    format!(
        "{} · {} · {} · {} ms",
        t(event.kind.i18n_key()),
        event.pid,
        one_line(&event.name),
        event.observed_at_ms,
    )
}

impl Session {
    pub fn open_alert_events(&mut self) {
        self.show_bar(LocalBar::Events);
    }

    pub fn close_alert_events(&mut self) {
        if self.local_bar == LocalBar::Events && !self.events.reviewing() {
            self.events.changed = false;
            self.close_bar(LocalBar::Events);
        }
    }

    fn event_controls_live(&self) -> bool {
        self.local_bar == LocalBar::Events && !self.confirmation_active() && self.failed.is_none()
    }

    pub(super) fn clear_history_prompt(&self) -> Option<OverlayInfo> {
        let review = self.events.review?;
        Some(OverlayInfo {
            title: t("events.clear_title").to_owned(),
            body: t("events.clear_body").replace("{count}", &review.batch.count().to_string()),
            confirm_label: t("common.clear").to_owned(),
        })
    }

    pub(super) fn alert_unread_count(&self) -> usize {
        self.shell
            .projection()
            .alert_center
            .event_history()
            .iter()
            .filter(|event| self.events.unread(event.id))
            .count()
    }

    pub(super) fn event_document(&self, unread: usize) -> Arc<EventCenterDocument> {
        let events = self.shell.projection().alert_center.event_history();
        Arc::new(EventCenterDocument {
            filter: self.events.filter,
            unread,
            batch: EventBatch::current(events),
            review: self.events.review,
            changed: self.events.changed,
            alerts: events
                .iter()
                .rev()
                .filter(|event| self.events.filter.matches(event.kind))
                .map(|event| AlertEventRow::from_event(event, self.events.unread(event.id)))
                .collect(),
            trace: self
                .shell
                .process_lifecycle_events()
                .into_iter()
                .rev()
                .collect(),
        })
    }

    /// Only the currently mounted Events inspector can change read state.
    /// Clear compares the batch at both button presses so it can never erase
    /// events which were not presented to the user before their review.
    pub fn event_center_action(&mut self, intent: EventCenterIntent) {
        if let EventCenterIntent::ConfirmClear(review) = intent {
            self.confirm_event_clear(review);
            return;
        }
        if !self.event_controls_live() {
            return;
        }
        let events = self.shell.projection().alert_center.event_history();
        let current = EventBatch::current(events);
        match intent {
            EventCenterIntent::Filter(filter) => self.events.filter = filter,
            EventCenterIntent::MarkRead(batch) => {
                if events.iter().any(|event| event.id == batch.through) {
                    self.events.read_through = Some(
                        self.events
                            .read_through
                            .map_or(batch.through, |before| before.max(batch.through)),
                    );
                }
            }
            EventCenterIntent::AskClear(batch) => {
                self.events.changed = current != Some(batch);
                if !self.events.changed
                    && let Some(sequence) = self.events.sequence.checked_add(1)
                {
                    self.events.sequence = sequence;
                    self.events.review = Some(EventClearReview { batch, sequence });
                }
            }
            EventCenterIntent::Close => self.close_alert_events(),
            EventCenterIntent::ConfirmClear(_) => {}
        }
    }

    fn confirm_event_clear(&mut self, review: EventClearReview) {
        if self.local_bar != LocalBar::Events
            || self.failed.is_some()
            || self.signal_review.is_some()
            || self.shell.pending_confirmation().is_some()
            || self.events.review != Some(review)
        {
            return;
        }
        self.events.review = None;
        let events = self.shell.projection().alert_center.event_history();
        self.events.changed = EventBatch::current(events) != Some(review.batch);
        if !self.events.changed {
            self.events.read_through = None;
            self.shell.clear_alert_event_history();
        }
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_event_center_tests.rs"]
mod tests;
