//! Typed errors and stable failure-receipt codes for structured exports.
//!
//! Encoders fail closed: they never write an unbounded, partially encoded, or
//! silently truncated document. Each variant maps to one snake_case code that
//! app-host/CLI receipts can persist without parsing display text.

use std::fmt;

use super::schema::{ExportUnit, ExportValueKind};

/// The role of a chart label that failed validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartLabelRole {
    Title,
    Series,
}

impl ChartLabelRole {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Series => "series",
        }
    }
}

/// Everything a structured-export encoder can reject with a typed reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StructuredExportError {
    /// Column count is zero or exceeds [`super::schema::MAX_EXPORT_COLUMNS`].
    InvalidColumnCount { count: usize, max: usize },
    /// A column name is empty, too long, or outside the portable identifier set.
    InvalidColumnName { index: usize, name: String },
    /// Two columns share one name.
    DuplicateColumnName { name: String },
    /// A `timestamp_ms` column must be unsigned unix milliseconds.
    InconsistentTimestampColumn {
        unit: ExportUnit,
        kind: ExportValueKind,
    },
    /// A row was added past [`super::schema::MAX_EXPORT_ROWS`].
    TooManyRows { count: usize, max: usize },
    /// A row's cell count disagrees with the column count.
    ColumnCountMismatch {
        row: usize,
        expected: usize,
        actual: usize,
    },
    /// A cell's typed value kind disagrees with its column kind.
    CellTypeMismatch {
        row: usize,
        column: usize,
        expected: ExportValueKind,
        actual: ExportValueKind,
    },
    /// A text cell exceeds [`super::schema::MAX_EXPORT_FIELD_CHARS`].
    FieldTooLong {
        row: usize,
        column: usize,
        chars: usize,
        max: usize,
    },
    /// A numeric cell is NaN or infinite; JSON/CSV never fabricate a zero.
    NonFiniteNumber { row: usize, column: usize },
    /// The encoded artifact would exceed the configured hard byte ceiling.
    OutputLimitExceeded { limit: usize },
    /// Chart width/height are out of range or exceed the pixel budget.
    InvalidChartDimensions { width: u32, height: u32 },
    /// A chart needs at least one series.
    NoChartSeries,
    /// A chart has more than [`super::chart::MAX_CHART_SERIES`] series.
    TooManyChartSeries { count: usize, max: usize },
    /// A chart series has no points.
    EmptyChartSeries { series: usize },
    /// One series exceeds [`super::chart::MAX_CHART_POINTS_PER_SERIES`].
    TooManyChartPointsPerSeries {
        series: usize,
        count: usize,
        max: usize,
    },
    /// All series together exceed [`super::chart::MAX_CHART_TOTAL_POINTS`].
    TooManyChartPoints { count: usize, max: usize },
    /// A chart title or series label exceeds [`super::chart::MAX_CHART_LABEL_CHARS`].
    ChartLabelTooLong {
        role: ChartLabelRole,
        series: Option<usize>,
        chars: usize,
        max: usize,
    },
    /// A chart label contains a control character unsafe for SVG/XML text.
    ChartLabelControlCharacter {
        role: ChartLabelRole,
        series: Option<usize>,
    },
    /// A series timestamp moved backwards; charts require non-decreasing time.
    NonMonotonicChartTimestamps { series: usize, index: usize },
    /// A chart value was NaN or infinite.
    NonFiniteChartValue { series: usize, index: usize },
    /// The observed value span cannot be represented as a finite axis range.
    ChartValueRangeOverflow,
    /// Bitmap dimensions are zero, too large, or exceed the pixel budget.
    InvalidBitmapDimensions { width: u32, height: u32 },
}

impl StructuredExportError {
    /// Stable locale-neutral code suitable for an export failure receipt.
    #[must_use]
    pub const fn stable_code(&self) -> &'static str {
        match self {
            Self::InvalidColumnCount { .. } => "invalid_column_count",
            Self::InvalidColumnName { .. } => "invalid_column_name",
            Self::DuplicateColumnName { .. } => "duplicate_column_name",
            Self::InconsistentTimestampColumn { .. } => "inconsistent_timestamp_column",
            Self::TooManyRows { .. } => "too_many_rows",
            Self::ColumnCountMismatch { .. } => "column_count_mismatch",
            Self::CellTypeMismatch { .. } => "cell_type_mismatch",
            Self::FieldTooLong { .. } => "field_too_long",
            Self::NonFiniteNumber { .. } => "non_finite_number",
            Self::OutputLimitExceeded { .. } => "output_limit_exceeded",
            Self::InvalidChartDimensions { .. } => "invalid_chart_dimensions",
            Self::NoChartSeries => "no_chart_series",
            Self::TooManyChartSeries { .. } => "too_many_chart_series",
            Self::EmptyChartSeries { .. } => "empty_chart_series",
            Self::TooManyChartPointsPerSeries { .. } => "too_many_chart_points_per_series",
            Self::TooManyChartPoints { .. } => "too_many_chart_points",
            Self::ChartLabelTooLong { .. } => "chart_label_too_long",
            Self::ChartLabelControlCharacter { .. } => "chart_label_control_character",
            Self::NonMonotonicChartTimestamps { .. } => "non_monotonic_chart_timestamps",
            Self::NonFiniteChartValue { .. } => "non_finite_chart_value",
            Self::ChartValueRangeOverflow => "chart_value_range_overflow",
            Self::InvalidBitmapDimensions { .. } => "invalid_bitmap_dimensions",
        }
    }
}

impl fmt::Display for StructuredExportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidColumnCount { count, max } => {
                write!(
                    formatter,
                    "table has {count} columns; allowed range is 1..={max}"
                )
            }
            Self::InvalidColumnName { index, name } => {
                write!(formatter, "column {index} has invalid name {name:?}")
            }
            Self::DuplicateColumnName { name } => {
                write!(formatter, "duplicate column name {name:?}")
            }
            Self::InconsistentTimestampColumn { unit, kind } => write!(
                formatter,
                "timestamp_ms must be unsigned unix_ms, got {} {}",
                kind.code(),
                unit.code()
            ),
            Self::TooManyRows { count, max } => {
                write!(formatter, "export has {count} rows; maximum is {max}")
            }
            Self::ColumnCountMismatch {
                row,
                expected,
                actual,
            } => write!(
                formatter,
                "row {row} has {actual} cells; expected {expected}"
            ),
            Self::CellTypeMismatch {
                row,
                column,
                expected,
                actual,
            } => write!(
                formatter,
                "row {row} column {column} expects {} but got {}",
                expected.code(),
                actual.code()
            ),
            Self::FieldTooLong {
                row,
                column,
                chars,
                max,
            } => write!(
                formatter,
                "row {row} column {column} has {chars} characters; maximum is {max}"
            ),
            Self::NonFiniteNumber { row, column } => write!(
                formatter,
                "row {row} column {column} is not a finite number"
            ),
            Self::OutputLimitExceeded { limit } => {
                write!(formatter, "encoded export exceeds {limit} output bytes")
            }
            Self::InvalidChartDimensions { width, height } => {
                write!(
                    formatter,
                    "chart dimensions {width}x{height} are out of range"
                )
            }
            Self::NoChartSeries => formatter.write_str("chart requires at least one series"),
            Self::TooManyChartSeries { count, max } => {
                write!(formatter, "chart has {count} series; maximum is {max}")
            }
            Self::EmptyChartSeries { series } => {
                write!(formatter, "chart series {series} has no points")
            }
            Self::TooManyChartPointsPerSeries { series, count, max } => write!(
                formatter,
                "chart series {series} has {count} points; maximum is {max}"
            ),
            Self::TooManyChartPoints { count, max } => {
                write!(
                    formatter,
                    "chart has {count} total points; maximum is {max}"
                )
            }
            Self::ChartLabelTooLong {
                role,
                series,
                chars,
                max,
            } => write_label_error(
                formatter,
                *role,
                *series,
                &format!("has {chars} characters; maximum is {max}"),
            ),
            Self::ChartLabelControlCharacter { role, series } => {
                write_label_error(formatter, *role, *series, "contains a control character")
            }
            Self::NonMonotonicChartTimestamps { series, index } => write!(
                formatter,
                "chart series {series} point {index} moves timestamp backwards"
            ),
            Self::NonFiniteChartValue { series, index } => write!(
                formatter,
                "chart series {series} point {index} is not a finite value"
            ),
            Self::ChartValueRangeOverflow => {
                formatter.write_str("chart value range cannot be represented as a finite axis")
            }
            Self::InvalidBitmapDimensions { width, height } => {
                write!(
                    formatter,
                    "bitmap dimensions {width}x{height} are out of range"
                )
            }
        }
    }
}

fn write_label_error(
    formatter: &mut fmt::Formatter<'_>,
    role: ChartLabelRole,
    series: Option<usize>,
    detail: &str,
) -> fmt::Result {
    match series {
        Some(index) => write!(formatter, "chart {} {index} label {detail}", role.code()),
        None => write!(formatter, "chart {} label {detail}", role.code()),
    }
}

impl std::error::Error for StructuredExportError {}
