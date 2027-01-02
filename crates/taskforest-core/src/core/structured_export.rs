//! Pure, bounded structured export encoders: CSV, JSONL, chart SVG, chart PNG.
//!
//! This is the core owner for machine-readable table and chart output. Every
//! encoder is a pure function over owned/borrowed domain values: no clock, no
//! filesystem, no process, and no external tool or crate is consulted. Callers
//! that persist an artifact stage the complete bounded bytes through the
//! host/application atomic-write seam (for example a staged temp file +
//! rename in `taskmanager-app-host` or the CLI); this module never writes a
//! partial document and every limit violation is a typed
//! [`StructuredExportError`] with a stable receipt code.
//!
//! # Uniform encoding contract
//!
//! * **Schema versions.** [`CSV_SCHEMA`], [`JSONL_SCHEMA`], [`CHART_SVG_SCHEMA`]
//!   and [`CHART_PNG_SCHEMA`] carry the one schema id/revision pair for each
//!   artifact kind through [`ExportFormat`]. JSONL embeds its schema record as
//!   the first line, SVG carries `data-schema`/`data-schema-version` on its
//!   root element, and PNG carries `tEXt` schema chunks. CSV is a plain RFC
//!   4180 table; its schema identity travels in [`CSV_FORMAT`] beside the
//!   header whose canonical column names carry the unit suffix (`*_ms`,
//!   `*_bytes`, `*_pct`, ...).
//! * **Timestamps.** A table may expose `timestamp_ms`; when present it must be
//!   an unsigned [`ExportUnit::UnixMillis`] column. Core never reads a clock;
//!   callers supply the observed instant.
//! * **Units.** Every column owns an [`ExportUnit`]; JSONL emits it beside each
//!   column. Values are emitted in the declared unit, never rescaled.
//! * **Missing values.** A missing scalar is [`ExportCell::Missing`] with one
//!   of the four honest unavailable states from
//!   [`crate::core::diagnostic_workbench::DiagnosticEvidenceState`]. It is
//!   never rendered as zero. CSV emits an empty unquoted field (a present
//!   empty text cell is quoted as `""`); JSONL emits `null` in `values` and
//!   the state code in the row's `missing` map.
//! * **CSV formula injection.** Every present *text* cell whose first scalar
//!   value is `=`, `+`, `-`, `@`, tab (`\t`) or carriage return (`\r`) is
//!   prefixed with a single apostrophe (`'`) before quoting. Typed numeric and
//!   boolean cells are emitted canonically (a typed `-5` stays `-5`; a text
//!   cell `"-5"` becomes `'-5`). RFC 4180 quoting doubles internal `"` and
//!   quotes fields containing `,`, `"`, CR or LF; UTF-8 is preserved by
//!   iterating scalar values rather than bytes.
//! * **Bounds.** Tables are capped by [`MAX_EXPORT_COLUMNS`],
//!   [`MAX_EXPORT_ROWS`], [`MAX_EXPORT_FIELD_CHARS`] and
//!   [`MAX_EXPORT_OUTPUT_BYTES`]; charts add [`MAX_CHART_SERIES`],
//!   [`MAX_CHART_POINTS_PER_SERIES`], [`MAX_CHART_TOTAL_POINTS`] and
//!   [`MAX_CHART_LABEL_CHARS`]. Limits fail closed with typed errors instead
//!   of silently truncating a document.
//! * **Determinism.** Encoding the same value twice yields byte-identical
//!   output; map-like chart inputs are ordered by timestamp rather than hash
//!   iteration.
//!
//! # Module map
//!
//! * [`schema`] — versioned formats, units, typed cells/columns/tables.
//! * [`csv`] — RFC 4180 streaming encoder with injection neutralization.
//! * [`jsonl`] — self-describing JSON Lines streaming encoder.
//! * [`chart`] — typed chart spec validation and shared raster/vector geometry.
//! * [`svg`] — deterministic SVG chart renderer with XML escaping.
//! * [`png`] — safe pure-Rust RGB bitmap and PNG encoder (stored DEFLATE,
//!   CRC32, Adler-32) plus chart rasterization.
//! * [`projections`] — typed tables over existing core projections.
//! * [`error`] — typed failures with stable receipt codes.

mod chart;
mod csv;
mod error;
mod jsonl;
mod png;
mod projections;
mod schema;
mod svg;

pub use chart::{
    ChartColor, ChartKind, ChartPoint, ChartSeries, ChartSpec, MAX_CHART_DIMENSION,
    MAX_CHART_LABEL_CHARS, MAX_CHART_PIXELS, MAX_CHART_POINTS_PER_SERIES, MAX_CHART_SERIES,
    MAX_CHART_TOTAL_POINTS, MIN_CHART_DIMENSION,
};
pub use csv::{CsvEncoder, encode_csv, encode_csv_with_limit};
pub use error::{ChartLabelRole, StructuredExportError};
pub use jsonl::{JsonlEncoder, encode_jsonl, encode_jsonl_with_limit};
pub use png::{PNG_SIGNATURE, RgbBitmap, crc32_png, encode_chart_png, encode_png};
pub use projections::{history_table, processes_table, services_table, startup_table};
pub use schema::{
    CHART_PNG_FORMAT, CHART_PNG_SCHEMA, CHART_PNG_SCHEMA_ID, CHART_SVG_FORMAT, CHART_SVG_SCHEMA,
    CHART_SVG_SCHEMA_ID, CSV_FORMAT, CSV_SCHEMA, CSV_SCHEMA_ID, ExportCell, ExportColumn,
    ExportFormat, ExportMissing, ExportTable, ExportUnit, ExportValueKind, JSONL_FORMAT,
    JSONL_SCHEMA, JSONL_SCHEMA_ID, MAX_COLUMN_NAME_CHARS, MAX_EXPORT_COLUMNS,
    MAX_EXPORT_FIELD_CHARS, MAX_EXPORT_OUTPUT_BYTES, MAX_EXPORT_ROWS,
    STRUCTURED_EXPORT_SCHEMA_VERSION, TIMESTAMP_COLUMN,
};
pub use svg::encode_chart_svg;
