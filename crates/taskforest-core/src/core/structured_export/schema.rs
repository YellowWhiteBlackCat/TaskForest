//! Versioned formats, units, typed cells and bounded table construction.
//!
//! A table is a small typed matrix: every column declares a unit and value
//! kind, every row carries typed cells, and missing scalars keep the
//! diagnostic-workbench unavailable state that produced them.

use crate::core::diagnostic_workbench::DiagnosticSchema;

use super::error::StructuredExportError;

/// Revision shared by every structured-export schema in this slice.
pub const STRUCTURED_EXPORT_SCHEMA_VERSION: u32 = 1;

/// Stable identifier of the CSV table export schema.
pub const CSV_SCHEMA_ID: &str = "taskforest.csv.v1";
/// Stable identifier of the JSON Lines export schema.
pub const JSONL_SCHEMA_ID: &str = "taskforest.jsonl.v1";
/// Stable identifier of the SVG chart export schema.
pub const CHART_SVG_SCHEMA_ID: &str = "taskforest.chart-svg.v1";
/// Stable identifier of the PNG chart export schema.
pub const CHART_PNG_SCHEMA_ID: &str = "taskforest.chart-png.v1";

/// Canonical timestamp column name. When present it must be unsigned unix
/// milliseconds.
pub const TIMESTAMP_COLUMN: &str = "timestamp_ms";
/// Maximum columns in one table.
pub const MAX_EXPORT_COLUMNS: usize = 64;
/// Maximum rows in one table.
pub const MAX_EXPORT_ROWS: usize = 10_000;
/// Maximum characters in one text cell.
pub const MAX_EXPORT_FIELD_CHARS: usize = 4096;
/// Maximum characters in one column name.
pub const MAX_COLUMN_NAME_CHARS: usize = 64;
/// Hard byte ceiling for any single encoded artifact.
pub const MAX_EXPORT_OUTPUT_BYTES: usize = 16 * 1024 * 1024;

/// Schema descriptor for CSV table exports.
pub const CSV_SCHEMA: DiagnosticSchema =
    DiagnosticSchema::new(CSV_SCHEMA_ID, STRUCTURED_EXPORT_SCHEMA_VERSION);
/// Schema descriptor for JSON Lines exports.
pub const JSONL_SCHEMA: DiagnosticSchema =
    DiagnosticSchema::new(JSONL_SCHEMA_ID, STRUCTURED_EXPORT_SCHEMA_VERSION);
/// Schema descriptor for SVG charts.
pub const CHART_SVG_SCHEMA: DiagnosticSchema =
    DiagnosticSchema::new(CHART_SVG_SCHEMA_ID, STRUCTURED_EXPORT_SCHEMA_VERSION);
/// Schema descriptor for PNG charts.
pub const CHART_PNG_SCHEMA: DiagnosticSchema =
    DiagnosticSchema::new(CHART_PNG_SCHEMA_ID, STRUCTURED_EXPORT_SCHEMA_VERSION);

/// One encoded artifact's format contract: schema identity, media type, and
/// extension. Host/application writers use this manifest for atomic-write
/// staging and failure receipts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportFormat {
    pub schema: DiagnosticSchema,
    pub media_type: &'static str,
    pub extension: &'static str,
}

/// CSV format contract.
pub const CSV_FORMAT: ExportFormat = ExportFormat {
    schema: CSV_SCHEMA,
    media_type: "text/csv; charset=utf-8",
    extension: "csv",
};
/// JSON Lines format contract.
pub const JSONL_FORMAT: ExportFormat = ExportFormat {
    schema: JSONL_SCHEMA,
    media_type: "application/x-ndjson; charset=utf-8",
    extension: "jsonl",
};
/// SVG chart format contract.
pub const CHART_SVG_FORMAT: ExportFormat = ExportFormat {
    schema: CHART_SVG_SCHEMA,
    media_type: "image/svg+xml; charset=utf-8",
    extension: "svg",
};
/// PNG chart format contract.
pub const CHART_PNG_FORMAT: ExportFormat = ExportFormat {
    schema: CHART_PNG_SCHEMA,
    media_type: "image/png",
    extension: "png",
};

/// Canonical unit token attached to one export column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExportUnit {
    Unitless,
    UnixMillis,
    Percent,
    Bytes,
    BytesPerSecond,
    Mebibytes,
    Seconds,
    Celsius,
    Megahertz,
    Watts,
    Rpm,
    Count,
}

impl ExportUnit {
    /// Every unit, in declaration order.
    pub const ALL: [Self; 12] = [
        Self::Unitless,
        Self::UnixMillis,
        Self::Percent,
        Self::Bytes,
        Self::BytesPerSecond,
        Self::Mebibytes,
        Self::Seconds,
        Self::Celsius,
        Self::Megahertz,
        Self::Watts,
        Self::Rpm,
        Self::Count,
    ];

    /// Stable machine-readable unit token used in JSONL schema records.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Unitless => "unitless",
            Self::UnixMillis => "unix_ms",
            Self::Percent => "percent",
            Self::Bytes => "bytes",
            Self::BytesPerSecond => "bytes_per_second",
            Self::Mebibytes => "mebibytes",
            Self::Seconds => "seconds",
            Self::Celsius => "celsius",
            Self::Megahertz => "megahertz",
            Self::Watts => "watts",
            Self::Rpm => "rpm",
            Self::Count => "count",
        }
    }
}

/// Typed cell value kind declared by a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExportValueKind {
    Text,
    Integer,
    Unsigned,
    Real,
    Bool,
}

impl ExportValueKind {
    /// Every kind, in declaration order.
    pub const ALL: [Self; 5] = [
        Self::Text,
        Self::Integer,
        Self::Unsigned,
        Self::Real,
        Self::Bool,
    ];

    /// Stable machine-readable kind token used in JSONL schema records.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Integer => "integer",
            Self::Unsigned => "unsigned",
            Self::Real => "real",
            Self::Bool => "bool",
        }
    }
}

/// A missing scalar's honest unavailable state.
///
/// This is a non-observed projection of
/// [`crate::core::diagnostic_workbench::DiagnosticEvidenceState`]; construction
/// rejects `Observed` so a missing cell can never silently carry a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExportMissing(crate::core::diagnostic_workbench::DiagnosticEvidenceState);

impl ExportMissing {
    pub const MISSING_OBSERVATION: Self =
        Self(crate::core::diagnostic_workbench::DiagnosticEvidenceState::MissingObservation);
    pub const PERMISSION_DENIED: Self =
        Self(crate::core::diagnostic_workbench::DiagnosticEvidenceState::PermissionDenied);
    pub const UNSUPPORTED: Self =
        Self(crate::core::diagnostic_workbench::DiagnosticEvidenceState::Unsupported);
    pub const EXTERNAL_BLOCKED: Self =
        Self(crate::core::diagnostic_workbench::DiagnosticEvidenceState::ExternalBlocked);
    /// Every unavailable state, in product order.
    pub const ALL: [Self; 4] = [
        Self::MISSING_OBSERVATION,
        Self::PERMISSION_DENIED,
        Self::UNSUPPORTED,
        Self::EXTERNAL_BLOCKED,
    ];

    /// Convert a workbench evidence state into a missing reason. `Observed`
    /// is not missing and returns `None`.
    #[must_use]
    pub const fn from_state(
        state: crate::core::diagnostic_workbench::DiagnosticEvidenceState,
    ) -> Option<Self> {
        if state.is_observed() {
            None
        } else {
            Some(Self(state))
        }
    }

    /// The owning diagnostic-workbench state.
    #[must_use]
    pub const fn state(self) -> crate::core::diagnostic_workbench::DiagnosticEvidenceState {
        self.0
    }

    /// Stable state token shared with diagnostic exports and JSONL output.
    #[must_use]
    pub const fn code(self) -> &'static str {
        self.0.stable_code()
    }
}

impl From<ExportMissing> for crate::core::diagnostic_workbench::DiagnosticEvidenceState {
    fn from(missing: ExportMissing) -> Self {
        missing.0
    }
}

/// One typed value in a structured export row.
///
/// A missing value is an explicit [`ExportCell::Missing`] variant, never a
/// typed zero. Non-finite reals are rejected by validation.
#[derive(Clone, Debug, PartialEq)]
pub enum ExportCell {
    Text(String),
    Integer(i64),
    Unsigned(u64),
    Real(f64),
    Bool(bool),
    Missing(ExportMissing),
}

impl ExportCell {
    #[must_use]
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }

    #[must_use]
    pub const fn integer(value: i64) -> Self {
        Self::Integer(value)
    }

    #[must_use]
    pub const fn unsigned(value: u64) -> Self {
        Self::Unsigned(value)
    }

    #[must_use]
    pub const fn real(value: f64) -> Self {
        Self::Real(value)
    }

    #[must_use]
    pub const fn boolean(value: bool) -> Self {
        Self::Bool(value)
    }

    #[must_use]
    pub const fn missing(reason: ExportMissing) -> Self {
        Self::Missing(reason)
    }

    /// Value kind of a present cell; `None` for a missing cell.
    #[must_use]
    pub const fn kind(&self) -> Option<ExportValueKind> {
        match self {
            Self::Text(_) => Some(ExportValueKind::Text),
            Self::Integer(_) => Some(ExportValueKind::Integer),
            Self::Unsigned(_) => Some(ExportValueKind::Unsigned),
            Self::Real(_) => Some(ExportValueKind::Real),
            Self::Bool(_) => Some(ExportValueKind::Bool),
            Self::Missing(_) => None,
        }
    }
}

/// One typed column declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportColumn {
    name: String,
    unit: ExportUnit,
    kind: ExportValueKind,
}

impl ExportColumn {
    /// Construct a column; validation happens when a table/encoder is built.
    #[must_use]
    pub fn new(name: impl Into<String>, unit: ExportUnit, kind: ExportValueKind) -> Self {
        Self {
            name: name.into(),
            unit,
            kind,
        }
    }

    /// The canonical `timestamp_ms` column.
    #[must_use]
    pub fn timestamp() -> Self {
        Self::new(
            TIMESTAMP_COLUMN,
            ExportUnit::UnixMillis,
            ExportValueKind::Unsigned,
        )
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub const fn unit(&self) -> ExportUnit {
        self.unit
    }

    #[must_use]
    pub const fn kind(&self) -> ExportValueKind {
        self.kind
    }
}

/// A validated, bounded table of typed rows.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportTable {
    columns: Vec<ExportColumn>,
    rows: Vec<Vec<ExportCell>>,
}

impl ExportTable {
    /// Create an empty table after validating its column contract.
    pub fn new(columns: Vec<ExportColumn>) -> Result<Self, StructuredExportError> {
        validate_columns(&columns)?;
        Ok(Self {
            columns,
            rows: Vec::new(),
        })
    }

    /// Create a table pre-populated with rows.
    pub fn from_rows(
        columns: Vec<ExportColumn>,
        rows: Vec<Vec<ExportCell>>,
    ) -> Result<Self, StructuredExportError> {
        if rows.len() > MAX_EXPORT_ROWS {
            return Err(StructuredExportError::TooManyRows {
                count: rows.len(),
                max: MAX_EXPORT_ROWS,
            });
        }
        let mut table = Self::new(columns)?;
        for row in rows {
            table.push_row(row)?;
        }
        Ok(table)
    }

    /// Append one row after validating width, types, finite numbers and bounds.
    pub fn push_row(&mut self, row: Vec<ExportCell>) -> Result<(), StructuredExportError> {
        validate_row(&self.columns, self.rows.len(), &row)?;
        self.rows.push(row);
        Ok(())
    }

    #[must_use]
    pub fn columns(&self) -> &[ExportColumn] {
        &self.columns
    }

    #[must_use]
    pub fn rows(&self) -> &[Vec<ExportCell>] {
        &self.rows
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

pub(crate) fn validate_columns(columns: &[ExportColumn]) -> Result<(), StructuredExportError> {
    if columns.is_empty() || columns.len() > MAX_EXPORT_COLUMNS {
        return Err(StructuredExportError::InvalidColumnCount {
            count: columns.len(),
            max: MAX_EXPORT_COLUMNS,
        });
    }
    for (index, column) in columns.iter().enumerate() {
        if !is_valid_column_name(&column.name) {
            return Err(StructuredExportError::InvalidColumnName {
                index,
                name: column.name.clone(),
            });
        }
        if columns[..index]
            .iter()
            .any(|other| other.name == column.name)
        {
            return Err(StructuredExportError::DuplicateColumnName {
                name: column.name.clone(),
            });
        }
        if column.name == TIMESTAMP_COLUMN
            && (column.unit != ExportUnit::UnixMillis || column.kind != ExportValueKind::Unsigned)
        {
            return Err(StructuredExportError::InconsistentTimestampColumn {
                unit: column.unit,
                kind: column.kind,
            });
        }
    }
    Ok(())
}

pub(crate) fn validate_row(
    columns: &[ExportColumn],
    row_index: usize,
    row: &[ExportCell],
) -> Result<(), StructuredExportError> {
    if row_index >= MAX_EXPORT_ROWS {
        return Err(StructuredExportError::TooManyRows {
            count: row_index.saturating_add(1),
            max: MAX_EXPORT_ROWS,
        });
    }
    if row.len() != columns.len() {
        return Err(StructuredExportError::ColumnCountMismatch {
            row: row_index,
            expected: columns.len(),
            actual: row.len(),
        });
    }
    for (column_index, (column, cell)) in columns.iter().zip(row).enumerate() {
        if let Some(actual) = cell.kind()
            && actual != column.kind
        {
            return Err(StructuredExportError::CellTypeMismatch {
                row: row_index,
                column: column_index,
                expected: column.kind,
                actual,
            });
        }
        if let ExportCell::Text(text) = cell {
            let chars = text.chars().count();
            if chars > MAX_EXPORT_FIELD_CHARS {
                return Err(StructuredExportError::FieldTooLong {
                    row: row_index,
                    column: column_index,
                    chars,
                    max: MAX_EXPORT_FIELD_CHARS,
                });
            }
        }
        if let ExportCell::Real(value) = cell
            && !value.is_finite()
        {
            return Err(StructuredExportError::NonFiniteNumber {
                row: row_index,
                column: column_index,
            });
        }
    }
    Ok(())
}

fn is_valid_column_name(name: &str) -> bool {
    if name.is_empty() || name.chars().count() > MAX_COLUMN_NAME_CHARS {
        return false;
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let first_ok = first.is_ascii_alphabetic() || first == '_';
    first_ok && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-'))
}
