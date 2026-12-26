//! Typed ViewModel contract for telemetry stat panels (ARCH.md §8.1
//! "一次折叠，四端渲染", phase 2).
//!
//! One fold, four renderers: producers hand the frontend an
//! already-folded [`StatRow`] list — label plus value with typed
//! presentation semantics — and each renderer consumes it without
//! re-deriving observations from metrics. The GPUI producers fold here
//! today; the iced and TUI frontends migrate onto the same contract when
//! they are touched (触碰迁移律), not before.
//!
//! `value: None` keeps the row: the fact is applicable but uncollected
//! this sample, and the renderer draws the ONE shared dash in its own
//! dim style (`presentation::MISSING_VALUE` for the
//! glyph). A fact that does not exist on the host is omitted by the
//! producer instead of parked as a dash.

use taskmanager_ui_contract::{FactTone, IconId};

/// Which section of a detail page a row belongs to.
///
/// A device page mixes readings that change every tick with facts that do
/// not. Keeping them in one flat list makes the reader hunt for the live
/// number; grouping them lets the renderer put the live facts first and the
/// static specification below, the way GNOME Resources and Mission Center
/// separate usage from properties.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StatGroup {
    /// A reading that changes with the live sample.
    #[default]
    Live,
    /// A fact about the device that does not change between samples.
    Spec,
}

/// One stat row: label + value with typed presentation semantics.
/// Renderers MUST NOT fold observations themselves; they consume this.
///
/// A row may carry a semantic [`IconId`]: the producer declares which
/// glyph marks the reading, so every frontend binds the same mark instead
/// of inventing one per renderer. The icon is a scan anchor for the reader,
/// never the only carrier of meaning — the label still names the fact.
#[derive(Clone, Debug, PartialEq)]
pub enum StatRow {
    /// Label + value. `None` value = applicable-but-uncollected → renderer
    /// draws the shared dash (dimmed per its own style).
    Text {
        label: String,
        value: Option<String>,
        group: StatGroup,
        icon: Option<IconId>,
        tone: Option<FactTone>,
    },
    /// Label + used/total pair already formatted ("x / y").
    Pair {
        label: String,
        value: Option<String>,
        group: StatGroup,
        icon: Option<IconId>,
        tone: Option<FactTone>,
    },
    /// Label + three-item trend summary (latest, average, peak) with a canonical full representation.
    Trend {
        label: String,
        latest: String,
        average: String,
        peak: String,
        raw_full: String,
        group: StatGroup,
        icon: Option<IconId>,
        tone: Option<FactTone>,
    },
}

impl StatRow {
    /// Constructor sugar mirroring the old tuple producers.
    #[must_use]
    pub fn text(label: impl Into<String>, value: Option<String>) -> Self {
        Self::Text {
            label: label.into(),
            value,
            group: StatGroup::Live,
            icon: None,
            tone: None,
        }
    }

    /// A row that carries a fact about the device rather than a live reading.
    #[must_use]
    pub fn spec(label: impl Into<String>, value: Option<String>) -> Self {
        Self::Text {
            label: label.into(),
            value,
            group: StatGroup::Spec,
            icon: None,
            tone: None,
        }
    }

    /// Constructor sugar for used/total pair rows ("x / y" pre-formatted).
    #[must_use]
    pub fn pair(label: impl Into<String>, value: Option<String>) -> Self {
        Self::Pair {
            label: label.into(),
            value,
            group: StatGroup::Live,
            icon: None,
            tone: None,
        }
    }

    /// A detail line that CONTINUES the fact above it.
    ///
    /// A compound fact whose parts do not fit one line is not crammed into a
    /// single string: the owner emits the parts as separate rows and marks
    /// the extra ones as continuations (they carry no label of their own).
    /// A renderer therefore shows one labelled fact with its detail lines
    /// underneath, and a reader never has to parse "53 °C · Avg 42 · Max 51"
    /// to learn which number belongs to which fact.
    #[must_use]
    pub fn continuation(value: impl Into<String>) -> Self {
        Self::Text {
            label: String::new(),
            value: Some(value.into()),
            group: StatGroup::Live,
            icon: None,
            tone: None,
        }
    }

    /// Constructor sugar for trend rows (latest / avg / peak + raw string).
    #[must_use]
    pub fn trend(
        label: impl Into<String>,
        latest: impl Into<String>,
        average: impl Into<String>,
        peak: impl Into<String>,
        raw_full: impl Into<String>,
    ) -> Self {
        Self::Trend {
            label: label.into(),
            latest: latest.into(),
            average: average.into(),
            peak: peak.into(),
            raw_full: raw_full.into(),
            group: StatGroup::Live,
            icon: None,
            tone: None,
        }
    }

    /// Attach the semantic glyph and scan tone that mark this reading.
    ///
    /// The glyph is a scan anchor and the tint marks the fact's device
    /// family: the label keeps naming the fact, so neither carries meaning
    /// on its own.
    #[must_use]
    pub fn with_icon(mut self, icon: IconId, tone: FactTone) -> Self {
        match &mut self {
            Self::Text {
                icon: icon_slot,
                tone: tone_slot,
                ..
            }
            | Self::Pair {
                icon: icon_slot,
                tone: tone_slot,
                ..
            }
            | Self::Trend {
                icon: icon_slot,
                tone: tone_slot,
                ..
            } => {
                *icon_slot = Some(icon);
                *tone_slot = Some(tone);
            }
        }
        self
    }

    /// The semantic glyph the producer declared for this row, if any.
    #[must_use]
    pub fn icon(&self) -> Option<IconId> {
        match self {
            Self::Text { icon, .. } | Self::Pair { icon, .. } | Self::Trend { icon, .. } => *icon,
        }
    }

    /// The scan tone the producer declared for this row, if any.
    #[must_use]
    pub fn tone(&self) -> Option<FactTone> {
        match self {
            Self::Text { tone, .. } | Self::Pair { tone, .. } | Self::Trend { tone, .. } => *tone,
        }
    }

    /// The row label (already locale-resolved by the producer).
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Text { label, .. } | Self::Pair { label, .. } | Self::Trend { label, .. } => {
                label
            }
        }
    }

    /// The section this row belongs to. A renderer groups by it instead of
    /// guessing from the label.
    #[must_use]
    pub fn group(&self) -> StatGroup {
        match self {
            Self::Text { group, .. } | Self::Pair { group, .. } | Self::Trend { group, .. } => {
                *group
            }
        }
    }

    /// Present value or `None`-for-dash (applicable but uncollected).
    #[must_use]
    pub fn value(&self) -> Option<&str> {
        match self {
            Self::Text { value, .. } | Self::Pair { value, .. } => value.as_deref(),
            Self::Trend { raw_full, .. } => Some(raw_full.as_str()),
        }
    }

    /// Split parts for multiline / wrap trend layout: (latest, avg, peak).
    #[must_use]
    pub fn trend_parts(&self) -> Option<(&str, &str, &str)> {
        match self {
            Self::Trend {
                latest,
                average,
                peak,
                ..
            } => Some((latest.as_str(), average.as_str(), peak.as_str())),
            Self::Text { .. } | Self::Pair { .. } => None,
        }
    }

    /// Whether this row CONTINUES the fact above it.
    ///
    /// A compound fact whose parts do not fit one line is not truncated and
    /// not crammed: the owner emits the parts as separate rows, and the
    /// continuation rows carry no label of their own. The renderer keeps the
    /// continuation under the fact it belongs to, so a reader sees one
    /// labelled fact with its detail lines, never several facts glued into
    /// one string.
    #[must_use]
    pub fn is_continuation(&self) -> bool {
        match self {
            Self::Text { label, .. } | Self::Pair { label, .. } => label.is_empty(),
            Self::Trend { label, .. } => label.is_empty(),
        }
    }
}

#[cfg(test)]
#[path = "../tests/headless/shell_viewmodel.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/headless/shell_viewmodel_groups.rs"]
mod group_tests;
