//! Pure deterministic Prometheus/OpenMetrics text renderer with bounded output.

use std::fmt;

use super::schema::{
    ExporterRedactionPolicy, MAX_EXPORTER_OUTPUT_BYTES, MAX_EXPORTER_SERIES, MetricSchema,
    MetricType, PROMETHEUS_EXPORTER_SCHEMA_VERSION,
};
use super::snapshot::{ExporterSnapshot, snapshot_metric_families};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetricLabel {
    pub name: &'static str,
    pub value: String,
}

impl MetricLabel {
    #[must_use]
    pub fn new(name: &'static str, value: impl Into<String>) -> Self {
        Self {
            name,
            value: value.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MetricSample {
    pub labels: Vec<MetricLabel>,
    pub value: f64,
}

impl MetricSample {
    #[must_use]
    pub fn new(value: f64) -> Self {
        Self {
            labels: Vec::new(),
            value,
        }
    }

    #[must_use]
    pub fn with_label(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.labels.push(MetricLabel::new(name, value));
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MetricFamily {
    pub schema: &'static MetricSchema,
    pub samples: Vec<MetricSample>,
}

impl MetricFamily {
    #[must_use]
    pub fn new(schema: &'static MetricSchema, samples: Vec<MetricSample>) -> Self {
        Self { schema, samples }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExporterFormat {
    Prometheus,
    OpenMetrics,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExporterLimits {
    pub max_series: usize,
    pub max_output_bytes: usize,
}

impl Default for ExporterLimits {
    fn default() -> Self {
        Self {
            max_series: MAX_EXPORTER_SERIES,
            max_output_bytes: MAX_EXPORTER_OUTPUT_BYTES,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExporterRenderOptions {
    pub format: ExporterFormat,
    pub policy: ExporterRedactionPolicy,
    pub limits: ExporterLimits,
}

impl Default for ExporterRenderOptions {
    fn default() -> Self {
        Self {
            format: ExporterFormat::Prometheus,
            policy: ExporterRedactionPolicy::default(),
            limits: ExporterLimits::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExporterRenderError {
    InvalidLimits,
    DuplicateFamily {
        metric: &'static str,
    },
    DuplicateLabel {
        metric: &'static str,
        label: &'static str,
    },
    UndeclaredLabel {
        metric: &'static str,
        label: &'static str,
    },
    SensitiveLabelDenied {
        metric: &'static str,
        label: &'static str,
    },
    NonFiniteValue {
        metric: &'static str,
    },
    NegativeCounterValue {
        metric: &'static str,
    },
    OutputTooLarge {
        limit_bytes: usize,
    },
}

impl fmt::Display for ExporterRenderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLimits => formatter.write_str("exporter render limits must be non-zero"),
            Self::DuplicateFamily { metric } => {
                write!(formatter, "duplicate metric family: {metric}")
            }
            Self::DuplicateLabel { metric, label } => {
                write!(formatter, "duplicate label {label} on {metric}")
            }
            Self::UndeclaredLabel { metric, label } => {
                write!(formatter, "undeclared label {label} on {metric}")
            }
            Self::SensitiveLabelDenied { metric, label } => {
                write!(formatter, "sensitive label {label} denied on {metric}")
            }
            Self::NonFiniteValue { metric } => {
                write!(formatter, "non-finite sample value on {metric}")
            }
            Self::NegativeCounterValue { metric } => {
                write!(formatter, "negative counter sample value on {metric}")
            }
            Self::OutputTooLarge { limit_bytes } => {
                write!(formatter, "exporter output exceeds {limit_bytes} bytes")
            }
        }
    }
}

impl std::error::Error for ExporterRenderError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExporterRenderLedger {
    pub schema_version: u32,
    pub series_rendered: usize,
    pub series_omitted: usize,
    pub truncated: bool,
    pub bytes: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExporterRender {
    pub text: String,
    pub ledger: ExporterRenderLedger,
}

#[must_use]
pub fn escape_label_value(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            _ => escaped.push(character),
        }
    }
    escaped
}

#[must_use]
pub fn escape_help(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            _ => escaped.push(character),
        }
    }
    escaped
}

struct PreparedSample {
    label_key: String,
    value: f64,
    line: String,
}

struct PreparedFamily {
    schema: &'static MetricSchema,
    samples: Vec<PreparedSample>,
}

fn prepare_family(
    family: &MetricFamily,
    policy: ExporterRedactionPolicy,
) -> Result<PreparedFamily, ExporterRenderError> {
    let schema = family.schema;
    if schema.metric_type == MetricType::Counter && family.samples.iter().any(|s| s.value < 0.0) {
        return Err(ExporterRenderError::NegativeCounterValue {
            metric: schema.name,
        });
    }
    let mut prepared_samples = Vec::with_capacity(family.samples.len());
    for sample in &family.samples {
        if !sample.value.is_finite() {
            return Err(ExporterRenderError::NonFiniteValue {
                metric: schema.name,
            });
        }
        for label in &sample.labels {
            let Some(declared) = schema
                .labels
                .iter()
                .find(|policy| policy.name == label.name)
            else {
                return Err(ExporterRenderError::UndeclaredLabel {
                    metric: schema.name,
                    label: label.name,
                });
            };
            if !policy.allows_label_class(declared.class) {
                return Err(ExporterRenderError::SensitiveLabelDenied {
                    metric: schema.name,
                    label: label.name,
                });
            }
        }
        let mut ordered_labels = Vec::with_capacity(schema.labels.len());
        for declared in schema.labels {
            let mut matching = sample
                .labels
                .iter()
                .filter(|label| label.name == declared.name);
            if let Some(label) = matching.next() {
                if matching.next().is_some() {
                    return Err(ExporterRenderError::DuplicateLabel {
                        metric: schema.name,
                        label: declared.name,
                    });
                }
                ordered_labels.push((label.name, label.value.as_str()));
            }
        }
        let mut label_key = String::new();
        for (name, value) in &ordered_labels {
            label_key.push_str(name);
            label_key.push('\u{1f}');
            label_key.push_str(value);
            label_key.push('\u{1e}');
        }
        let line = render_sample_line(schema.name, &ordered_labels, sample.value);
        prepared_samples.push(PreparedSample {
            label_key,
            value: sample.value,
            line,
        });
    }
    prepared_samples.sort_by(|left, right| {
        left.label_key
            .cmp(&right.label_key)
            .then_with(|| left.value.total_cmp(&right.value))
    });
    Ok(PreparedFamily {
        schema,
        samples: prepared_samples,
    })
}

fn render_sample_line(metric: &str, ordered_labels: &[(&'static str, &str)], value: f64) -> String {
    let mut line = String::from(metric);
    if !ordered_labels.is_empty() {
        line.push('{');
        for (index, (name, value)) in ordered_labels.iter().enumerate() {
            if index > 0 {
                line.push(',');
            }
            line.push_str(name);
            line.push_str("=\"");
            line.push_str(&escape_label_value(value));
            line.push('"');
        }
        line.push('}');
    }
    line.push(' ');
    if value == 0.0 {
        line.push('0');
    } else {
        line.push_str(&format!("{value}"));
    }
    line
}

fn append_line(
    text: &mut String,
    line: &str,
    limit_bytes: usize,
) -> Result<(), ExporterRenderError> {
    let next_len = text.len().saturating_add(line.len()).saturating_add(1);
    if next_len > limit_bytes {
        return Err(ExporterRenderError::OutputTooLarge { limit_bytes });
    }
    text.push_str(line);
    text.push('\n');
    Ok(())
}

/// Render deterministic Prometheus or OpenMetrics text from metric families.
///
/// The series cap truncates deterministically and reports the omitted count in
/// the returned ledger. Non-finite values, undeclared labels, duplicate labels
/// and labels denied by the redaction policy fail closed.
pub fn render_metric_families(
    families: &[MetricFamily],
    options: &ExporterRenderOptions,
) -> Result<ExporterRender, ExporterRenderError> {
    if options.limits.max_series == 0 || options.limits.max_output_bytes == 0 {
        return Err(ExporterRenderError::InvalidLimits);
    }
    let mut ordered_families: Vec<&MetricFamily> = families.iter().collect();
    ordered_families.sort_by_key(|family| family.schema.name);
    for pair in ordered_families.windows(2) {
        if pair[0].schema.name == pair[1].schema.name {
            return Err(ExporterRenderError::DuplicateFamily {
                metric: pair[0].schema.name,
            });
        }
    }
    let mut prepared_families = Vec::with_capacity(ordered_families.len());
    let mut total_series = 0usize;
    for family in ordered_families {
        let prepared = prepare_family(family, options.policy)?;
        total_series = total_series.saturating_add(prepared.samples.len());
        if !prepared.samples.is_empty() {
            prepared_families.push(prepared);
        }
    }
    let series_rendered = total_series.min(options.limits.max_series);
    let series_omitted = total_series.saturating_sub(series_rendered);
    let mut text = String::new();
    let mut emitted = 0usize;
    for family in &prepared_families {
        if emitted >= series_rendered {
            break;
        }
        let remaining = series_rendered - emitted;
        let take = remaining.min(family.samples.len());
        if take == 0 {
            continue;
        }
        let help = format!(
            "# HELP {} {}",
            family.schema.name,
            escape_help(family.schema.help)
        );
        append_line(&mut text, &help, options.limits.max_output_bytes)?;
        let type_line = format!(
            "# TYPE {} {}",
            family.schema.name,
            family.schema.metric_type.stable_code()
        );
        append_line(&mut text, &type_line, options.limits.max_output_bytes)?;
        for sample in family.samples.iter().take(take) {
            append_line(&mut text, &sample.line, options.limits.max_output_bytes)?;
            emitted += 1;
        }
    }
    if options.format == ExporterFormat::OpenMetrics {
        append_line(&mut text, "# EOF", options.limits.max_output_bytes)?;
    }
    let bytes = text.len();
    Ok(ExporterRender {
        text,
        ledger: ExporterRenderLedger {
            schema_version: PROMETHEUS_EXPORTER_SCHEMA_VERSION,
            series_rendered: emitted,
            series_omitted,
            truncated: series_omitted > 0,
            bytes,
        },
    })
}

/// Convert a snapshot and render it as Prometheus or OpenMetrics text.
pub fn render_snapshot(
    snapshot: &ExporterSnapshot,
    options: &ExporterRenderOptions,
) -> Result<ExporterRender, ExporterRenderError> {
    let families = snapshot_metric_families(snapshot);
    render_metric_families(&families, options)
}

/// Convenience entry point using the default redaction policy and bounds.
pub fn render_exporter(
    snapshot: &ExporterSnapshot,
    format: ExporterFormat,
) -> Result<ExporterRender, ExporterRenderError> {
    let options = ExporterRenderOptions {
        format,
        ..ExporterRenderOptions::default()
    };
    render_snapshot(snapshot, &options)
}
