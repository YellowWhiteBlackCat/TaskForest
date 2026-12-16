//! Cell fit is a host capability, not a second card catalog.
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::ChartSlots;
use unicode_width::UnicodeWidthStr;
use zhuge_ui_core::value::interval_fraction;

use super::{ChartId, Lane, PerformanceCharts};
use crate::bridge::ViewModel;
use crate::snapshot::cells::clip;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChartRow {
    pub card: ChartId,
    /// None names the card's overall trace. Direction rows have a lane.
    pub lane: Option<Lane>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChartRowText {
    pub heading: String,
    pub trace: String,
}

impl ChartRowText {
    #[must_use]
    pub fn text(&self) -> String {
        if self.trace.is_empty() {
            self.heading.clone()
        } else {
            format!("{}  {}", self.heading, self.trace)
        }
    }
}

impl ChartRow {
    #[must_use]
    pub const fn main(card: ChartId) -> Self {
        Self { card, lane: None }
    }

    #[must_use]
    pub fn resolve(self, vm: &ViewModel, columns: usize) -> ChartRowText {
        let Some(card) = PerformanceCharts::new(vm).card(self.card) else {
            return ChartRowText::default();
        };
        if columns == 0 {
            return ChartRowText::default();
        }
        let lane = self.lane.unwrap_or(if card.is_dual() {
            Lane::Aggregate
        } else {
            Lane::Primary
        });
        let name = card.lane_label(lane);
        let samples = card.traces.lane(lane);
        let mut value = if samples.iter().any(|sample| sample.is_finite()) {
            card.format_value(samples.last().copied())
        } else {
            card.status_key()
                .map_or_else(|| card.format_value(None), |key| t(key).to_owned())
        };
        if columns >= 64
            && self.lane.is_none()
            && let Some(span) = card.measured_span()
        {
            value.push_str(" · ");
            value.push_str(&span);
        }
        let mark = if card.is_dual() { lane.mark() } else { "" };
        let mut trace_columns = (columns / 3).min(24);
        if !samples.iter().any(|sample| sample.is_finite()) || columns < 28 {
            trace_columns = 0;
        }
        let controls = usize::from(trace_columns > 0) * 2;
        let heading_width = columns.saturating_sub(trace_columns + controls);
        let prefix = if mark.is_empty() {
            String::new()
        } else {
            format!("{mark} ")
        };
        let reserved = prefix.width() + value.width() + 2;
        let title = clip(name, heading_width.saturating_sub(reserved));
        let heading = if title.is_empty() {
            clip(&format!("{prefix}{value}"), heading_width).into_owned()
        } else {
            clip(&format!("{prefix}{title}: {value}"), heading_width).into_owned()
        };
        let trace = render_trace(
            samples,
            card.traces.span(),
            card.capacity,
            card.peak,
            trace_columns,
        );
        ChartRowText { heading, trace }
    }
}

/// Same fixed slots as the graphical plot. A terminal cannot draw every
/// sample, so each cell takes the nearest *actual* observation's height.
/// Leading capacity and missing readings stay blank, including at zero.
pub(crate) fn render_trace(
    samples: &[f32],
    span: usize,
    capacity: usize,
    peak: f32,
    cols: usize,
) -> String {
    let width = cols.saturating_sub(1) as f32;
    let slots = ChartSlots::new(samples.len(), capacity.max(span), width);
    let oldest = slots.x(0);
    (0..cols)
        .map(|column| {
            let x = column as f32;
            if x < oldest - 0.5 {
                return ' ';
            }
            let index = if cols == 1 {
                samples.len().checked_sub(1)
            } else {
                slots.index_at(x)
            };
            let Some(value) = index.and_then(|i| samples.get(i)).filter(|v| v.is_finite()) else {
                return ' ';
            };
            cell_glyph(*value, [0.0, peak])
        })
        .collect()
}

fn cell_glyph(value: f32, [low, high]: [f32; 2]) -> char {
    const RAMP: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let level = interval_fraction(value, low, high, 0.0);
    RAMP[(level * 7.0).round() as usize]
}

/// When the terminal condenses a persisted envelope, leave a cell blank
/// if any constituent slot is missing. Nearest-neighbor alone can skip an
/// entire outage and paint it as contiguous measured data.
pub(crate) fn render_replay_trace(samples: &[f32], axis: [f32; 2], columns: usize) -> String {
    let width = columns.min(samples.len());
    (0..width)
        .map(|col| {
            let floor = col * samples.len() / width;
            let ceiling = (col + 1) * samples.len() / width;
            let bucket = &samples[floor..ceiling];
            if bucket.iter().any(|value| !value.is_finite()) {
                ' '
            } else {
                cell_glyph(bucket[bucket.len() / 2], axis)
            }
        })
        .collect()
}
