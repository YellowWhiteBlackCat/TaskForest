//! Typed panel data binding for custom-dashboard cards (OPS-0913).
//!
//! A card binds to a closed metric reference; an adapter supplies typed
//! readings and series points. Unavailable metrics stay typed with
//! [`DashboardDataState`] (a 1:1 projection of
//! [`DiagnosticEvidenceState`]) and never collapse into a numeric zero. This
//! module performs no OS access and reads no clock.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;

use super::types::{
    DashboardAggregation, DashboardCard, DashboardCardKind, DashboardFormat, DashboardMetric,
    DashboardMetricRef, DashboardRange, DashboardScale, DashboardSeries, DashboardUnit,
    MAX_DASHBOARD_PANEL_SERIES_POINTS,
};

/// Honest availability state of one bound dashboard panel. Every variant maps
/// one-to-one to [`DiagnosticEvidenceState`]; only `Observed` may carry a
/// current reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DashboardDataState {
    Observed,
    MissingObservation,
    PermissionDenied,
    Unsupported,
    ExternalBlocked,
}

impl DashboardDataState {
    /// Every state, in canonical order.
    pub const ALL: [Self; 5] = [
        Self::Observed,
        Self::MissingObservation,
        Self::PermissionDenied,
        Self::Unsupported,
        Self::ExternalBlocked,
    ];

    /// Whether this state carries a real observation.
    #[must_use]
    pub const fn is_observed(self) -> bool {
        matches!(self, Self::Observed)
    }

    /// Stable machine-readable token shared with the diagnostic vocabulary.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::MissingObservation => "missing_observation",
            Self::PermissionDenied => "permission_denied",
            Self::Unsupported => "unsupported",
            Self::ExternalBlocked => "external_blocked",
        }
    }
}

impl From<DiagnosticEvidenceState> for DashboardDataState {
    fn from(state: DiagnosticEvidenceState) -> Self {
        match state {
            DiagnosticEvidenceState::Observed => Self::Observed,
            DiagnosticEvidenceState::MissingObservation => Self::MissingObservation,
            DiagnosticEvidenceState::PermissionDenied => Self::PermissionDenied,
            DiagnosticEvidenceState::Unsupported => Self::Unsupported,
            DiagnosticEvidenceState::ExternalBlocked => Self::ExternalBlocked,
        }
    }
}

impl From<DashboardDataState> for DiagnosticEvidenceState {
    fn from(state: DashboardDataState) -> Self {
        match state {
            DashboardDataState::Observed => Self::Observed,
            DashboardDataState::MissingObservation => Self::MissingObservation,
            DashboardDataState::PermissionDenied => Self::PermissionDenied,
            DashboardDataState::Unsupported => Self::Unsupported,
            DashboardDataState::ExternalBlocked => Self::ExternalBlocked,
        }
    }
}

/// Typed numeric reading matching one [`DashboardUnit`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "unit", content = "value", rename_all = "snake_case")]
pub enum DashboardMetricValue {
    Percent(f64),
    Bytes(u64),
    BytesPerSecond(u64),
    Celsius(f64),
    Watts(f64),
    Count(u64),
}

impl DashboardMetricValue {
    /// Unit family of this reading.
    #[must_use]
    pub const fn unit(self) -> DashboardUnit {
        match self {
            Self::Percent(_) => DashboardUnit::Percent,
            Self::Bytes(_) => DashboardUnit::Bytes,
            Self::BytesPerSecond(_) => DashboardUnit::BytesPerSecond,
            Self::Celsius(_) => DashboardUnit::Celsius,
            Self::Watts(_) => DashboardUnit::Watts,
            Self::Count(_) => DashboardUnit::Count,
        }
    }

    /// Validate that floating-point readings are finite.
    pub fn validate(self) -> Result<(), DashboardDataError> {
        let finite = match self {
            Self::Percent(value) | Self::Celsius(value) | Self::Watts(value) => value.is_finite(),
            Self::Bytes(_) | Self::BytesPerSecond(_) | Self::Count(_) => true,
        };
        if finite {
            Ok(())
        } else {
            Err(DashboardDataError::InvalidReading(
                "floating-point reading must be finite",
            ))
        }
    }
}

/// One bounded series sample. `reading: None` is an explicit gap, never zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardSeriesPoint {
    pub observed_at_ms: u64,
    #[serde(default)]
    pub reading: Option<DashboardMetricValue>,
}

impl DashboardSeriesPoint {
    /// One measured point.
    #[must_use]
    pub const fn measured(observed_at_ms: u64, reading: DashboardMetricValue) -> Self {
        Self {
            observed_at_ms,
            reading: Some(reading),
        }
    }

    /// One explicit gap point.
    #[must_use]
    pub const fn gap(observed_at_ms: u64) -> Self {
        Self {
            observed_at_ms,
            reading: None,
        }
    }
}

/// Typed binding derived from one card's metric reference.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DashboardCardBinding {
    pub card_id: String,
    pub title_key: String,
    pub kind: DashboardCardKind,
    pub metric: DashboardMetric,
    pub unit: DashboardUnit,
    pub aggregation: DashboardAggregation,
    pub series: Option<DashboardSeries>,
    pub range: DashboardRange,
    pub scale: DashboardScale,
    pub format: DashboardFormat,
}

impl DashboardCardBinding {
    /// Stable metric id token bound by this card.
    #[must_use]
    pub const fn metric_id(&self) -> &'static str {
        self.metric.stable_id()
    }
}

impl DashboardCard {
    /// Derive the typed binding from this card's metric reference.
    #[must_use]
    pub fn binding(&self) -> DashboardCardBinding {
        DashboardCardBinding {
            card_id: self.id.clone(),
            title_key: self.title_key.clone(),
            kind: self.kind,
            metric: self.metric.metric,
            unit: self.metric.unit,
            aggregation: self.metric.aggregation,
            series: self.metric.series,
            range: self.metric.range.clone(),
            scale: self.metric.scale,
            format: self.metric.format,
        }
    }
}

/// Strict panel-data construction failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DashboardDataError {
    ObservedRequiresReading,
    UnavailableCarriesReading,
    UnitMismatch {
        expected: DashboardUnit,
        actual: DashboardUnit,
    },
    InvalidReading(&'static str),
    TooManySeriesPoints {
        count: usize,
        max: usize,
    },
}

impl fmt::Display for DashboardDataError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ObservedRequiresReading => {
                formatter.write_str("an observed panel requires a typed reading")
            }
            Self::UnavailableCarriesReading => {
                formatter.write_str("an unavailable panel must not carry a current reading")
            }
            Self::UnitMismatch { expected, actual } => write!(
                formatter,
                "reading unit {actual:?} does not match expected unit {expected:?}"
            ),
            Self::InvalidReading(reason) => write!(formatter, "invalid reading: {reason}"),
            Self::TooManySeriesPoints { count, max } => {
                write!(formatter, "panel has {count} series points (max {max})")
            }
        }
    }
}

impl std::error::Error for DashboardDataError {}

/// Bound panel data for one card. Unavailable states keep `reading: None`
/// instead of substituting zero.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DashboardPanelData {
    pub card_id: String,
    pub binding: DashboardCardBinding,
    pub state: DashboardDataState,
    pub reading: Option<DashboardMetricValue>,
    pub points: Vec<DashboardSeriesPoint>,
}

impl DashboardPanelData {
    /// Construct an observed panel with a reading that matches the card's
    /// metric unit.
    pub fn observed(
        card: &DashboardCard,
        reading: DashboardMetricValue,
        points: Vec<DashboardSeriesPoint>,
    ) -> Result<Self, DashboardDataError> {
        Self::from_evidence(
            card,
            DiagnosticEvidenceState::Observed,
            Some(reading),
            points,
        )
    }

    /// Construct a typed unavailable panel with no current reading.
    pub fn unavailable(
        card: &DashboardCard,
        evidence: DiagnosticEvidenceState,
    ) -> Result<Self, DashboardDataError> {
        Self::from_evidence(card, evidence, None, Vec::new())
    }

    /// Construct panel data from a diagnostic-workbench evidence state while
    /// enforcing reading/state/unit consistency.
    pub fn from_evidence(
        card: &DashboardCard,
        evidence: DiagnosticEvidenceState,
        reading: Option<DashboardMetricValue>,
        points: Vec<DashboardSeriesPoint>,
    ) -> Result<Self, DashboardDataError> {
        let binding = card.binding();
        let expected_unit = binding.metric.expected_unit();
        validate_points(&points, expected_unit)?;
        let state = DashboardDataState::from(evidence);
        if state.is_observed() {
            let reading = reading.ok_or(DashboardDataError::ObservedRequiresReading)?;
            validate_reading(reading, expected_unit)?;
            Ok(Self {
                card_id: binding.card_id.clone(),
                binding,
                state,
                reading: Some(reading),
                points,
            })
        } else {
            if reading.is_some() {
                return Err(DashboardDataError::UnavailableCarriesReading);
            }
            Ok(Self {
                card_id: binding.card_id.clone(),
                binding,
                state,
                reading: None,
                points,
            })
        }
    }

    /// Whether this panel currently carries an observed reading.
    #[must_use]
    pub const fn has_reading(&self) -> bool {
        self.state.is_observed() && self.reading.is_some()
    }

    /// The current reading, if observed.
    #[must_use]
    pub fn reading(&self) -> Option<&DashboardMetricValue> {
        self.reading.as_ref()
    }

    /// Project this panel's availability state back to the shared diagnostic
    /// evidence state.
    #[must_use]
    pub const fn evidence_state(&self) -> DiagnosticEvidenceState {
        match self.state {
            DashboardDataState::Observed => DiagnosticEvidenceState::Observed,
            DashboardDataState::MissingObservation => DiagnosticEvidenceState::MissingObservation,
            DashboardDataState::PermissionDenied => DiagnosticEvidenceState::PermissionDenied,
            DashboardDataState::Unsupported => DiagnosticEvidenceState::Unsupported,
            DashboardDataState::ExternalBlocked => DiagnosticEvidenceState::ExternalBlocked,
        }
    }
}

/// Build a typed binding directly from a metric reference, stamping the card's
/// identifiers. Useful for projections that already hold a card shape.
#[must_use]
pub fn bind_dashboard_metric(
    card_id: impl Into<String>,
    title_key: impl Into<String>,
    kind: DashboardCardKind,
    metric_ref: &DashboardMetricRef,
) -> DashboardCardBinding {
    DashboardCardBinding {
        card_id: card_id.into(),
        title_key: title_key.into(),
        kind,
        metric: metric_ref.metric,
        unit: metric_ref.unit,
        aggregation: metric_ref.aggregation,
        series: metric_ref.series,
        range: metric_ref.range.clone(),
        scale: metric_ref.scale,
        format: metric_ref.format,
    }
}

fn validate_reading(
    reading: DashboardMetricValue,
    expected: DashboardUnit,
) -> Result<(), DashboardDataError> {
    reading.validate()?;
    let actual = reading.unit();
    if actual != expected {
        return Err(DashboardDataError::UnitMismatch { expected, actual });
    }
    Ok(())
}

fn validate_points(
    points: &[DashboardSeriesPoint],
    expected: DashboardUnit,
) -> Result<(), DashboardDataError> {
    if points.len() > MAX_DASHBOARD_PANEL_SERIES_POINTS {
        return Err(DashboardDataError::TooManySeriesPoints {
            count: points.len(),
            max: MAX_DASHBOARD_PANEL_SERIES_POINTS,
        });
    }
    for point in points {
        if let Some(reading) = point.reading {
            validate_reading(reading, expected)?;
        }
    }
    Ok(())
}
