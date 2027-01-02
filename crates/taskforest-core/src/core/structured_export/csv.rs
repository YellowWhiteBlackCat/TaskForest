//! Bounded, deterministic RFC 4180 CSV streaming encoder.
//!
//! ## Exact cell policy
//!
//! * **Text cells** are formula-injection neutralized first: if the first
//!   scalar value is `=`, `+`, `-`, `@`, tab (`\t`) or carriage return (`\r`)
//!   (U+003D, U+002B, U+002D, U+0040, U+0009, U+000D), one apostrophe (`'`) is
//!   prefixed. The neutralized text is then RFC 4180 quoted when it contains a
//!   comma, double quote, CR or LF; internal quotes are doubled. A present
//!   empty text cell is emitted as `""` so it stays distinguishable from a
//!   missing cell.
//! * **Typed numeric/boolean cells** are emitted canonically (`-5`, `42.5`,
//!   `true`) and are not neutralized: their value cannot be an attacker-chosen
//!   formula string.
//! * **Missing cells** are one empty, unquoted field. They are never `0`.
//! * Multi-byte UTF-8 is copied character by character, never byte-wise.
//!
//! Rows are written one at a time into a bounded buffer; the encoder performs
//! no I/O and fails with [`StructuredExportError::OutputLimitExceeded`] before
//! returning an over-limit document.

use std::borrow::Cow;

use super::error::StructuredExportError;
use super::schema::{
    ExportCell, ExportColumn, ExportTable, MAX_EXPORT_OUTPUT_BYTES, validate_columns, validate_row,
};

/// Streaming-like pure CSV encoder over a fixed column contract.
#[derive(Clone, Debug)]
pub struct CsvEncoder {
    columns: Vec<ExportColumn>,
    output: String,
    max_output_bytes: usize,
    row_index: usize,
}

impl CsvEncoder {
    /// Start a CSV document by writing its header row. `max_output_bytes` is
    /// clamped to the module hard ceiling [`MAX_EXPORT_OUTPUT_BYTES`].
    pub fn new(
        columns: &[ExportColumn],
        max_output_bytes: usize,
    ) -> Result<Self, StructuredExportError> {
        validate_columns(columns)?;
        let limit = max_output_bytes.min(MAX_EXPORT_OUTPUT_BYTES);
        let mut header = String::new();
        for (index, column) in columns.iter().enumerate() {
            if index > 0 {
                header.push(',');
            }
            write_csv_text(column.name(), &mut header, false);
        }
        header.push('\n');
        if header.len() > limit {
            return Err(StructuredExportError::OutputLimitExceeded { limit });
        }
        Ok(Self {
            columns: columns.to_vec(),
            output: header,
            max_output_bytes: limit,
            row_index: 0,
        })
    }

    /// Validate and append one row.
    pub fn push_row(&mut self, row: &[ExportCell]) -> Result<(), StructuredExportError> {
        validate_row(&self.columns, self.row_index, row)?;
        let mut line = String::new();
        for (index, cell) in row.iter().enumerate() {
            if index > 0 {
                line.push(',');
            }
            write_csv_cell(cell, &mut line);
        }
        line.push('\n');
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
pub fn encode_csv(table: &ExportTable) -> Result<String, StructuredExportError> {
    encode_csv_with_limit(table, MAX_EXPORT_OUTPUT_BYTES)
}

/// Encode a table with a caller-supplied byte ceiling (clamped to the hard
/// ceiling). Useful for atomic-write staging limits and failure tests.
pub fn encode_csv_with_limit(
    table: &ExportTable,
    max_output_bytes: usize,
) -> Result<String, StructuredExportError> {
    let mut encoder = CsvEncoder::new(table.columns(), max_output_bytes)?;
    for row in table.rows() {
        encoder.push_row(row)?;
    }
    Ok(encoder.finish())
}

fn write_csv_cell(cell: &ExportCell, out: &mut String) {
    match cell {
        ExportCell::Text(text) => {
            let neutralized = neutralize_formula(text);
            write_csv_text(neutralized.as_ref(), out, true);
        }
        ExportCell::Integer(value) => out.push_str(&value.to_string()),
        ExportCell::Unsigned(value) => out.push_str(&value.to_string()),
        ExportCell::Real(value) => out.push_str(&format!("{value}")),
        ExportCell::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        ExportCell::Missing(_) => {}
    }
}

fn csv_formula_trigger(first: char) -> bool {
    matches!(first, '=' | '+' | '-' | '@' | '\t' | '\r')
}

fn neutralize_formula(text: &str) -> Cow<'_, str> {
    match text.chars().next() {
        Some(first) if csv_formula_trigger(first) => Cow::Owned(format!("'{text}")),
        _ => Cow::Borrowed(text),
    }
}

fn write_csv_text(text: &str, out: &mut String, quote_empty: bool) {
    let needs_quoting = (quote_empty && text.is_empty())
        || text.chars().any(|ch| matches!(ch, ',' | '"' | '\n' | '\r'));
    if !needs_quoting {
        out.push_str(text);
        return;
    }
    out.push('"');
    for ch in text.chars() {
        if ch == '"' {
            out.push('"');
        }
        out.push(ch);
    }
    out.push('"');
}
