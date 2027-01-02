//! Typed chart specification, validation, and shared vector/raster geometry.
//!
//! A chart is a bounded list of timestamped series with an explicit observed
//! `Option<f64>` value. `None` is a missing sample: line charts break the path
//! and bar charts emit no bar, so a gap is never drawn as zero. SVG and PNG
//! render the same [`ChartOp`] geometry, keeping both artifacts consistent.

use std::collections::{BTreeMap, BTreeSet};

use zhuge_ui_core::value::interval_fraction;

use super::error::{ChartLabelRole, StructuredExportError};

/// Minimum chart width or height in pixels.
pub const MIN_CHART_DIMENSION: u32 = 64;
/// Maximum chart/bitmap width or height in pixels.
pub const MAX_CHART_DIMENSION: u32 = 4096;
/// Maximum chart/bitmap pixel count (bounds memory and output bytes).
pub const MAX_CHART_PIXELS: u64 = 4_194_304;
/// Maximum series in one chart.
pub const MAX_CHART_SERIES: usize = 8;
/// Maximum points in one series.
pub const MAX_CHART_POINTS_PER_SERIES: usize = 2048;
/// Maximum points across all series in one chart.
pub const MAX_CHART_TOTAL_POINTS: usize = 8192;
/// Maximum characters in a chart title or series label.
pub const MAX_CHART_LABEL_CHARS: usize = 128;

/// RGB chart color shared by SVG hex and PNG pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChartColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl ChartColor {
    pub const WHITE: Self = Self::new(255, 255, 255);
    pub const BLACK: Self = Self::new(0, 0, 0);

    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Lowercase `#rrggbb` SVG color spelling.
    #[must_use]
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// Chart rendering family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartKind {
    Line,
    Bar,
}

impl ChartKind {
    /// Every chart kind, in declaration order.
    pub const ALL: [Self; 2] = [Self::Line, Self::Bar];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Bar => "bar",
        }
    }
}

/// One timestamped chart sample. `value: None` is a missing gap.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartPoint {
    pub timestamp_ms: u64,
    pub value: Option<f64>,
}

impl ChartPoint {
    #[must_use]
    pub const fn observed(timestamp_ms: u64, value: f64) -> Self {
        Self {
            timestamp_ms,
            value: Some(value),
        }
    }

    #[must_use]
    pub const fn missing(timestamp_ms: u64) -> Self {
        Self {
            timestamp_ms,
            value: None,
        }
    }
}

/// One named, colored chart series.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartSeries {
    pub label: String,
    pub color: ChartColor,
    pub points: Vec<ChartPoint>,
}

impl ChartSeries {
    #[must_use]
    pub fn new(label: impl Into<String>, color: ChartColor, points: Vec<ChartPoint>) -> Self {
        Self {
            label: label.into(),
            color,
            points,
        }
    }
}

/// Complete bounded chart description supplied by a caller.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartSpec {
    pub title: String,
    pub kind: ChartKind,
    pub width: u32,
    pub height: u32,
    pub series: Vec<ChartSeries>,
}

impl ChartSpec {
    #[must_use]
    pub fn new(
        title: impl Into<String>,
        kind: ChartKind,
        width: u32,
        height: u32,
        series: Vec<ChartSeries>,
    ) -> Self {
        Self {
            title: title.into(),
            kind,
            width,
            height,
            series,
        }
    }
}

/// One primitive emitted by shared chart geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChartOp {
    Segment {
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        color: ChartColor,
    },
    Bar {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        color: ChartColor,
    },
    Point {
        x: i32,
        y: i32,
        color: ChartColor,
    },
}

/// Validated chart scene shared by the SVG and PNG renderers.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChartScene {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) plot_x: i32,
    pub(crate) plot_y: i32,
    pub(crate) plot_width: i32,
    pub(crate) plot_height: i32,
    pub(crate) ops: Vec<ChartOp>,
}

#[derive(Clone, Copy)]
struct ChartGeometry {
    plot_x: i32,
    plot_y: i32,
    plot_width: i32,
    plot_height: i32,
    x_min: u64,
    x_max: u64,
    y_min: f64,
    y_max: f64,
}

impl ChartGeometry {
    fn map_x(self, timestamp_ms: u64) -> i32 {
        if self.x_max <= self.x_min {
            return self.plot_x + self.plot_width / 2;
        }
        let ratio = interval_fraction(
            timestamp_ms as f64,
            self.x_min as f64,
            self.x_max as f64,
            0.0,
        );
        self.plot_x + quantize(ratio * f64::from(self.plot_width), 0, self.plot_width)
    }

    fn map_y(self, value: f64) -> i32 {
        if self.y_max.is_nan() || self.y_min.is_nan() || self.y_max <= self.y_min {
            return self.plot_y + self.plot_height;
        }
        let ratio = interval_fraction(value, self.y_min, self.y_max, 0.0);
        let offset = quantize(ratio * f64::from(self.plot_height), 0, self.plot_height);
        self.plot_y + self.plot_height - offset
    }
}

/// Validate a chart and build its bounded shared geometry.
pub(crate) fn build_chart_scene(spec: &ChartSpec) -> Result<ChartScene, StructuredExportError> {
    validate_chart(spec)?;
    let width = dimension_to_i32(spec.width, spec)?;
    let height = dimension_to_i32(spec.height, spec)?;
    let left = (width / 6).clamp(8, 48);
    let right = (width / 12).clamp(4, 16);
    let top = (height / 6).clamp(8, 32);
    let bottom = (height / 8).clamp(6, 24);
    let plot_x = left;
    let plot_y = top;
    let plot_width = width - left - right;
    let plot_height = height - top - bottom;
    let (y_min, y_max) = value_range(spec)?;
    let (x_min, x_max) = timestamp_range(spec);
    let geometry = ChartGeometry {
        plot_x,
        plot_y,
        plot_width,
        plot_height,
        x_min,
        x_max,
        y_min,
        y_max,
    };
    let mut ops = Vec::new();
    match spec.kind {
        ChartKind::Line => line_ops(spec, geometry, &mut ops),
        ChartKind::Bar => bar_ops(spec, geometry, &mut ops)?,
    }
    Ok(ChartScene {
        width: spec.width,
        height: spec.height,
        plot_x,
        plot_y,
        plot_width,
        plot_height,
        ops,
    })
}

fn validate_chart(spec: &ChartSpec) -> Result<(), StructuredExportError> {
    let invalid_dimensions = spec.width < MIN_CHART_DIMENSION
        || spec.height < MIN_CHART_DIMENSION
        || spec.width > MAX_CHART_DIMENSION
        || spec.height > MAX_CHART_DIMENSION
        || u64::from(spec.width) * u64::from(spec.height) > MAX_CHART_PIXELS;
    if invalid_dimensions {
        return Err(StructuredExportError::InvalidChartDimensions {
            width: spec.width,
            height: spec.height,
        });
    }
    validate_label(&spec.title, ChartLabelRole::Title, None)?;
    if spec.series.is_empty() {
        return Err(StructuredExportError::NoChartSeries);
    }
    if spec.series.len() > MAX_CHART_SERIES {
        return Err(StructuredExportError::TooManyChartSeries {
            count: spec.series.len(),
            max: MAX_CHART_SERIES,
        });
    }
    let mut total_points = 0usize;
    for (series_index, series) in spec.series.iter().enumerate() {
        validate_label(&series.label, ChartLabelRole::Series, Some(series_index))?;
        if series.points.is_empty() {
            return Err(StructuredExportError::EmptyChartSeries {
                series: series_index,
            });
        }
        if series.points.len() > MAX_CHART_POINTS_PER_SERIES {
            return Err(StructuredExportError::TooManyChartPointsPerSeries {
                series: series_index,
                count: series.points.len(),
                max: MAX_CHART_POINTS_PER_SERIES,
            });
        }
        total_points = total_points.saturating_add(series.points.len());
        if total_points > MAX_CHART_TOTAL_POINTS {
            return Err(StructuredExportError::TooManyChartPoints {
                count: total_points,
                max: MAX_CHART_TOTAL_POINTS,
            });
        }
        let mut last_timestamp = None;
        for (point_index, point) in series.points.iter().enumerate() {
            if let Some(previous) = last_timestamp
                && point.timestamp_ms < previous
            {
                return Err(StructuredExportError::NonMonotonicChartTimestamps {
                    series: series_index,
                    index: point_index,
                });
            }
            last_timestamp = Some(point.timestamp_ms);
            if let Some(value) = point.value
                && !value.is_finite()
            {
                return Err(StructuredExportError::NonFiniteChartValue {
                    series: series_index,
                    index: point_index,
                });
            }
        }
    }
    Ok(())
}

fn validate_label(
    label: &str,
    role: ChartLabelRole,
    series: Option<usize>,
) -> Result<(), StructuredExportError> {
    let chars = label.chars().count();
    if chars > MAX_CHART_LABEL_CHARS {
        return Err(StructuredExportError::ChartLabelTooLong {
            role,
            series,
            chars,
            max: MAX_CHART_LABEL_CHARS,
        });
    }
    if label.chars().any(char::is_control) {
        return Err(StructuredExportError::ChartLabelControlCharacter { role, series });
    }
    Ok(())
}

fn dimension_to_i32(value: u32, spec: &ChartSpec) -> Result<i32, StructuredExportError> {
    i32::try_from(value).map_err(|_| StructuredExportError::InvalidChartDimensions {
        width: spec.width,
        height: spec.height,
    })
}

fn value_range(spec: &ChartSpec) -> Result<(f64, f64), StructuredExportError> {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut observed = false;
    for series in &spec.series {
        for point in &series.points {
            if let Some(value) = point.value {
                observed = true;
                min = min.min(value);
                max = max.max(value);
            }
        }
    }
    if !observed {
        return Ok((0.0, 1.0));
    }
    if matches!(spec.kind, ChartKind::Bar) {
        min = min.min(0.0);
        max = max.max(0.0);
    }
    if max <= min {
        let pad = if min == 0.0 {
            1.0
        } else {
            (min.abs() * 0.1).max(f64::MIN_POSITIVE)
        };
        let low = min - pad;
        let high = max + pad;
        if !low.is_finite() || !high.is_finite() || high <= low {
            return Err(StructuredExportError::ChartValueRangeOverflow);
        }
        return Ok((low, high));
    }
    let span = max - min;
    if !span.is_finite() {
        return Err(StructuredExportError::ChartValueRangeOverflow);
    }
    Ok((min, max))
}

fn timestamp_range(spec: &ChartSpec) -> (u64, u64) {
    let mut min = u64::MAX;
    let mut max = 0u64;
    let mut seen = false;
    for series in &spec.series {
        for point in &series.points {
            seen = true;
            min = min.min(point.timestamp_ms);
            max = max.max(point.timestamp_ms);
        }
    }
    if seen { (min, max) } else { (0, 0) }
}

fn line_ops(spec: &ChartSpec, geometry: ChartGeometry, ops: &mut Vec<ChartOp>) {
    for series in &spec.series {
        let mut run: Vec<(i32, i32)> = Vec::new();
        for point in &series.points {
            match point.value {
                Some(value) => {
                    run.push((geometry.map_x(point.timestamp_ms), geometry.map_y(value)))
                }
                None => flush_line_run(&mut run, series.color, ops),
            }
        }
        flush_line_run(&mut run, series.color, ops);
    }
}

fn flush_line_run(run: &mut Vec<(i32, i32)>, color: ChartColor, ops: &mut Vec<ChartOp>) {
    match run.as_slice() {
        [] => {}
        [(x, y)] => ops.push(ChartOp::Point {
            x: *x,
            y: *y,
            color,
        }),
        points => {
            for pair in points.windows(2) {
                ops.push(ChartOp::Segment {
                    x1: pair[0].0,
                    y1: pair[0].1,
                    x2: pair[1].0,
                    y2: pair[1].1,
                    color,
                });
            }
        }
    }
    run.clear();
}

fn bar_ops(
    spec: &ChartSpec,
    geometry: ChartGeometry,
    ops: &mut Vec<ChartOp>,
) -> Result<(), StructuredExportError> {
    let mut timestamps = BTreeSet::new();
    for series in &spec.series {
        for point in &series.points {
            timestamps.insert(point.timestamp_ms);
        }
    }
    if timestamps.is_empty() {
        return Ok(());
    }
    let count =
        i32::try_from(timestamps.len()).map_err(|_| StructuredExportError::TooManyChartPoints {
            count: timestamps.len(),
            max: MAX_CHART_TOTAL_POINTS,
        })?;
    let mut slots = BTreeMap::new();
    for (index, timestamp) in timestamps.iter().enumerate() {
        let slot = i32::try_from(index).map_err(|_| StructuredExportError::TooManyChartPoints {
            count: timestamps.len(),
            max: MAX_CHART_TOTAL_POINTS,
        })?;
        slots.insert(*timestamp, slot);
    }
    let series_count = i32::try_from(spec.series.len()).map_err(|_| {
        StructuredExportError::TooManyChartSeries {
            count: spec.series.len(),
            max: MAX_CHART_SERIES,
        }
    })?;
    let base_y = geometry.map_y(0.0);
    let plot_right = geometry.plot_x.saturating_add(geometry.plot_width);
    for (series_index, series) in spec.series.iter().enumerate() {
        let series_i =
            i32::try_from(series_index).map_err(|_| StructuredExportError::TooManyChartSeries {
                count: spec.series.len(),
                max: MAX_CHART_SERIES,
            })?;
        for point in &series.points {
            let Some(value) = point.value else {
                continue;
            };
            let Some(&slot) = slots.get(&point.timestamp_ms) else {
                continue;
            };
            let node_start = geometry.plot_x + (slot * geometry.plot_width) / count;
            let node_end = geometry.plot_x + ((slot + 1) * geometry.plot_width) / count;
            let group_width = (node_end - node_start).max(1);
            let bar_x = node_start + (group_width * series_i) / series_count;
            let bar_width = (group_width / series_count).max(1);
            if bar_x >= plot_right {
                continue;
            }
            let bar_width = bar_width.min(plot_right - bar_x);
            let value_y = geometry.map_y(value);
            let top = value_y.min(base_y);
            let bottom = value_y.max(base_y);
            let height = bottom - top;
            if height <= 0 || bar_width <= 0 {
                continue;
            }
            ops.push(ChartOp::Bar {
                x: bar_x,
                y: top,
                width: bar_width,
                height,
                color: series.color,
            });
        }
    }
    Ok(())
}

/// Round a finite in-range coordinate without an unchecked float-to-int cast.
fn quantize(value: f64, min: i32, max: i32) -> i32 {
    if !value.is_finite() || value <= f64::from(min) {
        return min;
    }
    if value >= f64::from(max) {
        return max;
    }
    let rounded = value.round();
    let mut low = min;
    let mut high = max;
    while low < high {
        let mid = low + (high - low + 1) / 2;
        if f64::from(mid) <= rounded {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    low
}
