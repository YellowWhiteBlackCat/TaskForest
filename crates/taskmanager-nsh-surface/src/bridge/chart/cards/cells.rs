//! Cell fit is a host capability, not a second card catalog.
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::ChartSlots;
use unicode_width::UnicodeWidthStr;
use zhuge_ui_core::value::interval_fraction;

use super::{ChartCursor, ChartId, Lane, PerformanceCharts};
use crate::bridge::ViewModel;
use crate::snapshot::cells::clip;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChartRow {
    pub card: ChartId,
    /// None names the card's overall trace. Direction rows have a lane.
    pub lane: Option<Lane>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChartSample {
    /// Absolute position from the oldest sample in the current window.
    pub index: usize,
    /// Number of samples in the lane that supplied this value.
    pub total: usize,
    /// Provider-measured timestamp, when the owner had one for this sample.
    pub measured_at: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChartRowText {
    pub heading: String,
    pub trace: String,
    /// The shared per-sample readout. A host may place this in a footer or
    /// inline cell; it is never recomputed by a host renderer.
    pub readout: String,
    /// The selected sample's typed index/label, if a cursor is active on a
    /// finite observation. Gaps intentionally carry no sample metadata.
    pub sample: Option<ChartSample>,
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

    /// Bounded cell text for an active cursor. `resolve_at` has already
    /// folded the index and measured timestamp into the heading before the
    /// width budget is applied; this method keeps that resolved label intact
    /// without duplicating it.
    #[must_use]
    pub fn cursor_text(&self, columns: usize) -> String {
        clip(&self.text(), columns).into_owned()
    }
}

impl ChartRow {
    #[must_use]
    pub const fn main(card: ChartId) -> Self {
        Self { card, lane: None }
    }

    #[must_use]
    pub fn resolve(self, vm: &ViewModel, columns: usize) -> ChartRowText {
        self.resolve_at(vm, columns, ChartCursor::Live)
    }

    /// Resolve one cell row with the shared keyboard/pointer cursor. The
    /// cursor is converted through `Traces::at`, so shorter lanes and gaps
    /// remain absent instead of borrowing the newest value.
    #[must_use]
    pub fn resolve_at(
        self,
        vm: &ViewModel,
        columns: usize,
        cursor: ChartCursor,
    ) -> ChartRowText {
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
        let hover = cursor.offset(card.traces.span());
        let sample_index = hover.and_then(|offset| {
            samples
                .len()
                .checked_sub(offset.saturating_add(1))
        });
        let selected = sample_index
            .and_then(|index| samples.get(index))
            .copied()
            .filter(|sample| sample.is_finite());
        let mut value = match (hover, selected) {
            (Some(_), Some(sample)) => card.format_value(Some(sample)),
            (Some(_), None) => card.format_value(None),
            (None, _) if samples.iter().any(|sample| sample.is_finite()) => {
                card.format_value(samples.last().copied())
            }
            (None, _) => card
                .status_key()
                .map_or_else(|| card.format_value(None), |key| t(key).to_owned()),
        };
        if let (Some(index), Some(offset)) = (sample_index, hover)
            && selected.is_some()
        {
            let position = format!("{}/{}", index + 1, samples.len());
            value.push_str(" · ");
            value.push_str(&position);
            if let Some(measured_at) = card.sample_label(offset) {
                value.push_str(" · ");
                value.push_str(&measured_at);
            }
        }
        let summary_ready = if card.is_dual() {
            card.traces
                .aggregate
                .iter()
                .filter(|sample| sample.is_finite())
                .take(2)
                .count()
                == 2
        } else {
            card.traces.status_key().is_none()
        };
        let show_summary = hover.is_none()
            && columns >= 64
            && self.card == ChartId::Headline
            && self.lane.is_none()
            && summary_ready;
        if show_summary {
            // The graphical card already paints this owner readout in its
            // footer. Keep the terminal headline on the same Latest / Avg /
            // Peak vocabulary instead of reducing the chart to its newest
            // point and a window duration.
            value = card.readout(None);
        } else if hover.is_none()
            && columns >= 64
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
        let sample = selected.map(|_| {
            let index = sample_index.expect("selected sample has an index");
            ChartSample {
                index,
                total: samples.len(),
                measured_at: hover.and_then(|offset| card.sample_label(offset)),
            }
        });
        ChartRowText {
            heading,
            trace,
            readout: card.readout(hover),
            sample,
        }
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
    let mut previous_index = None;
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
            let Some(index) = index else {
                return ' ';
            };
            let Some(value) = samples.get(index).filter(|v| v.is_finite()) else {
                return ' ';
            };
            // A cell may stand for more than one source sample. If any
            // skipped sample is a gap, keep the cell blank rather than
            // drawing a false continuous line across an outage. This mirrors
            // `render_replay_trace` and the desktop canvas' pen-down rule.
            let start = previous_index.unwrap_or_default().min(index);
            let end = previous_index.unwrap_or(index).max(index);
            let has_gap = samples[start..=end]
                .iter()
                .any(|sample| !sample.is_finite());
            previous_index = Some(index);
            if has_gap {
                return ' ';
            }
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
