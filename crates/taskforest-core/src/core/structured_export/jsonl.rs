//! Bounded, deterministic JSON Lines streaming encoder.
//!
//! Line one is a self-describing schema record carrying the schema id,
//! revision, timestamp unit and every column's name/unit/kind. Each following
//! line is one row: `values` holds typed JSON values (`null` for a missing
//! cell, never `0`), and `missing` maps missing column names to their stable
//! unavailable-state token. Strings are JSON-escaped by scalar value; the
//! writer is hand-rolled so byte output is deterministic and control characters
//! (including C0/C1) never appear raw inside a JSON string.

use super::error::StructuredExportError;
use super::schema::{
    ExportCell, ExportColumn, ExportTable, ExportUnit, JSONL_SCHEMA_ID, MAX_EXPORT_OUTPUT_BYTES,
    STRUCTURED_EXPORT_SCHEMA_VERSION, validate_columns, validate_row,
};

/// Streaming-like pure JSON Lines encoder over a fixed column contract.
#[derive(Clone, Debug)]
pub struct JsonlEncoder {
    columns: Vec<ExportColumn>,
    output: String,
    max_output_bytes: usize,
    row_index: usize,
}

impl JsonlEncoder {
    /// Start a JSON Lines document by writing its schema record.
    pub fn new(
        columns: &[ExportColumn],
        max_output_bytes: usize,
    ) -> Result<Self, StructuredExportError> {
        validate_columns(columns)?;
        let limit = max_output_bytes.min(MAX_EXPORT_OUTPUT_BYTES);
        let line = encode_schema_line(columns);
        if line.len() > limit {
            return Err(StructuredExportError::OutputLimitExceeded { limit });
        }
        Ok(Self {
            columns: columns.to_vec(),
            output: line,
            max_output_bytes: limit,
            row_index: 0,
        })
    }

    /// Validate and append one row record.
    pub fn push_row(&mut self, row: &[ExportCell]) -> Result<(), StructuredExportError> {
        validate_row(&self.columns, self.row_index, row)?;
        let line = encode_row_line(&self.columns, row);
        let next_len = self.output.len().saturating_add(line.len());
        if next_len > self.max_output_bytes {
            return Err(StructuredExportError::OutputLimitExceeded {
                limit: self.max_output_bytes,
            });
        }
        self.output.push_str(&line);
        self.row_index = self.row_index.saturating_add(1);
        Ok(())
    }

    /// Finish and return the complete bounded document.
    #[must_use]
    pub fn finish(self) -> String {
        self.output
    }
}

/// Encode a table with the hard output ceiling.
pub fn encode_jsonl(table: &ExportTable) -> Result<String, StructuredExportError> {
    encode_jsonl_with_limit(table, MAX_EXPORT_OUTPUT_BYTES)
}

/// Encode a table with a caller-supplied byte ceiling (clamped to the hard
/// ceiling).
pub fn encode_jsonl_with_limit(
    table: &ExportTable,
    max_output_bytes: usize,
) -> Result<String, StructuredExportError> {
    let mut encoder = JsonlEncoder::new(table.columns(), max_output_bytes)?;
    for row in table.rows() {
        encoder.push_row(row)?;
    }
    Ok(encoder.finish())
}

fn encode_schema_line(columns: &[ExportColumn]) -> String {
    let mut line = String::from("{\"record\":\"schema\",\"schema\":");
    write_json_string(JSONL_SCHEMA_ID, &mut line);
    line.push_str(",\"schema_version\":");
    line.push_str(&STRUCTURED_EXPORT_SCHEMA_VERSION.to_string());
    line.push_str(",\"timestamp_unit\":");
    write_json_string(ExportUnit::UnixMillis.code(), &mut line);
    line.push_str(",\"columns\":[");
    for (index, column) in columns.iter().enumerate() {
        if index > 0 {
            line.push(',');
        }
        line.push_str("{\"name\":");
        write_json_string(column.name(), &mut line);
        line.push_str(",\"unit\":");
        write_json_string(column.unit().code(), &mut line);
        line.push_str(",\"kind\":");
        write_json_string(column.kind().code(), &mut line);
        line.push('}');
    }
    line.push_str("]}\n");
    line
}

fn encode_row_line(columns: &[ExportColumn], row: &[ExportCell]) -> String {
    let mut line = String::from("{\"record\":\"row\",\"values\":{");
    for (index, (column, cell)) in columns.iter().zip(row).enumerate() {
        if index > 0 {
            line.push(',');
        }
        write_json_string(column.name(), &mut line);
        line.push(':');
        write_json_value(cell, &mut line);
    }
    line.push_str("},\"missing\":{");
    let mut first = true;
    for (column, cell) in columns.iter().zip(row) {
        if let ExportCell::Missing(reason) = cell {
            if !first {
                line.push(',');
            }
            first = false;
            write_json_string(column.name(), &mut line);
            line.push(':');
            write_json_string(reason.code(), &mut line);
        }
    }
    line.push_str("}}\n");
    line
}

fn write_json_value(cell: &ExportCell, out: &mut String) {
    match cell {
        ExportCell::Text(value) => write_json_string(value, out),
        ExportCell::Integer(value) => out.push_str(&value.to_string()),
        ExportCell::Unsigned(value) => out.push_str(&value.to_string()),
        ExportCell::Real(value) => out.push_str(&format!("{value}")),
        ExportCell::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        ExportCell::Missing(_) => out.push_str("null"),
    }
}

fn write_json_string(value: &str, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch.is_control() => {
                let code = u32::from(ch);
                out.push_str("\\u");
                for shift in [12_u32, 8, 4, 0] {
                    let nibble = (code >> shift) & 0x0F;
                    if let Some(hex) = char::from_digit(nibble, 16) {
                        out.push(hex);
                    }
                }
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}
