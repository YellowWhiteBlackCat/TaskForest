//! Versioned JSON import/export and v1-to-current migration for custom
//! dashboards and community preset packages (OPS-0913).
//!
//! Community presets are inert data: the schema has no script, command,
//! executable or URL field, all nested DTOs reject unknown fields, and
//! document/label sizes and every layout/reference are validated before a
//! document is accepted. Nothing here performs I/O, resolves URLs or reads a
//! clock.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::types::{
    DASHBOARD_SCHEMA_ID, DASHBOARD_SCHEMA_VERSION, DASHBOARD_SCHEMA_VERSION_V1, DashboardCard,
    DashboardCardKind, DashboardGrid, DashboardMetric, DashboardMetricRef, DashboardPage,
    DashboardPlacement, DashboardSection, MAX_DASHBOARD_DOCUMENT_BYTES,
};
use super::validate::DashboardValidationError;

/// Optional metadata accompanying pages in an imported/exported dashboard or
/// community preset package. Titles remain locale-neutral keys; the optional
/// author label is bounded inert text, never executed or resolved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardPresetMetadata {
    pub id: String,
    pub title_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_label: Option<String>,
}

impl DashboardPresetMetadata {
    /// Build metadata with no author label.
    #[must_use]
    pub fn new(id: impl Into<String>, title_key: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title_key: title_key.into(),
            author_label: None,
        }
    }

    /// Attach a bounded author label.
    #[must_use]
    pub fn with_author_label(mut self, label: impl Into<String>) -> Self {
        self.author_label = Some(label.into());
        self
    }
}

/// A validated custom-dashboard document: optional preset metadata plus one
/// or more typed pages.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardDocument {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<DashboardPresetMetadata>,
    pub pages: Vec<DashboardPage>,
}

impl DashboardDocument {
    /// Build a document without preset metadata.
    #[must_use]
    pub fn new(pages: Vec<DashboardPage>) -> Self {
        Self {
            preset: None,
            pages,
        }
    }

    /// Build a document that carries preset metadata.
    #[must_use]
    pub fn with_preset(preset: DashboardPresetMetadata, pages: Vec<DashboardPage>) -> Self {
        Self {
            preset: Some(preset),
            pages,
        }
    }
}

/// Result of importing a dashboard document, including whether v1 migration
/// ran.
#[derive(Clone, Debug, PartialEq)]
pub struct DashboardImport {
    pub document: DashboardDocument,
    pub migrated_from: Option<u32>,
}

/// Strict dashboard import/export failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DashboardTransferError {
    DocumentTooLarge { bytes: usize, max: usize },
    InvalidJson(String),
    UnsupportedSchema(String),
    UnsupportedVersion { found: u32 },
    Validation(DashboardValidationError),
    Serialization(String),
}

impl fmt::Display for DashboardTransferError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DocumentTooLarge { bytes, max } => {
                write!(formatter, "dashboard document is {bytes} bytes (max {max})")
            }
            Self::InvalidJson(error) => write!(formatter, "invalid dashboard JSON: {error}"),
            Self::UnsupportedSchema(schema) => {
                write!(formatter, "unsupported dashboard schema: {schema}")
            }
            Self::UnsupportedVersion { found } => {
                write!(formatter, "unsupported dashboard schema version: {found}")
            }
            Self::Validation(error) => write!(formatter, "invalid dashboard: {error}"),
            Self::Serialization(error) => {
                write!(formatter, "could not serialize dashboard: {error}")
            }
        }
    }
}

impl std::error::Error for DashboardTransferError {}

impl From<DashboardValidationError> for DashboardTransferError {
    fn from(error: DashboardValidationError) -> Self {
        Self::Validation(error)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DashboardDocumentWireV2 {
    schema: String,
    schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preset: Option<DashboardPresetMetadata>,
    pages: Vec<DashboardPage>,
}

#[derive(Debug, Deserialize)]
struct DocumentHeader {
    schema: String,
    #[serde(default)]
    schema_version: Option<u32>,
    #[serde(default)]
    version: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DashboardDocumentV1 {
    schema: String,
    version: u32,
    pages: Vec<DashboardPageV1>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DashboardPageV1 {
    id: String,
    title_key: String,
    columns: u16,
    sections: Vec<DashboardSectionV1>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DashboardSectionV1 {
    id: String,
    title_key: String,
    row: u16,
    column: u16,
    row_span: u16,
    column_span: u16,
    cards: Vec<DashboardCardV1>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DashboardCardV1 {
    id: String,
    title_key: String,
    kind: DashboardCardKindV1,
    metric_id: String,
    row: u16,
    column: u16,
    row_span: u16,
    column_span: u16,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DashboardCardKindV1 {
    Grid,
    Line,
    Sparkline,
    Gauge,
    Bar,
    Table,
}

impl DashboardCardKindV1 {
    const fn migrate(self) -> DashboardCardKind {
        match self {
            Self::Grid => DashboardCardKind::Grid,
            Self::Line | Self::Sparkline => DashboardCardKind::Line,
            Self::Gauge => DashboardCardKind::Gauge,
            Self::Bar => DashboardCardKind::Bar,
            Self::Table => DashboardCardKind::Table,
        }
    }
}

/// Serialize a validated dashboard or community preset document using the
/// current schema version. Field order and pretty formatting are stable and
/// the payload is bounded by [`MAX_DASHBOARD_DOCUMENT_BYTES`].
pub fn export_dashboard_json(
    document: &DashboardDocument,
) -> Result<String, DashboardTransferError> {
    document.validate()?;
    let wire = DashboardDocumentWireV2 {
        schema: DASHBOARD_SCHEMA_ID.to_owned(),
        schema_version: DASHBOARD_SCHEMA_VERSION,
        preset: document.preset.clone(),
        pages: document.pages.clone(),
    };
    let mut json = serde_json::to_string_pretty(&wire)
        .map_err(|error| DashboardTransferError::Serialization(error.to_string()))?;
    json.push('\n');
    let bytes = json.len();
    if bytes > MAX_DASHBOARD_DOCUMENT_BYTES {
        return Err(DashboardTransferError::DocumentTooLarge {
            bytes,
            max: MAX_DASHBOARD_DOCUMENT_BYTES,
        });
    }
    Ok(json)
}

/// Parse and validate a dashboard document, migrating a v1 document when
/// present and reporting that migration through [`DashboardImport`].
pub fn parse_dashboard_document(json: &str) -> Result<DashboardImport, DashboardTransferError> {
    let bytes = json.len();
    if bytes > MAX_DASHBOARD_DOCUMENT_BYTES {
        return Err(DashboardTransferError::DocumentTooLarge {
            bytes,
            max: MAX_DASHBOARD_DOCUMENT_BYTES,
        });
    }
    let header: DocumentHeader = serde_json::from_str(json)
        .map_err(|error| DashboardTransferError::InvalidJson(error.to_string()))?;
    if header.schema != DASHBOARD_SCHEMA_ID {
        return Err(DashboardTransferError::UnsupportedSchema(header.schema));
    }
    match (header.schema_version, header.version) {
        (Some(version), None) => {
            if version != DASHBOARD_SCHEMA_VERSION {
                return Err(DashboardTransferError::UnsupportedVersion { found: version });
            }
            parse_v2(json)
        }
        (None, Some(version)) => {
            if version != DASHBOARD_SCHEMA_VERSION_V1 {
                return Err(DashboardTransferError::UnsupportedVersion { found: version });
            }
            parse_v1(json)
        }
        (Some(_), Some(_)) => Err(DashboardTransferError::InvalidJson(
            "document must not declare both schema_version and version".to_owned(),
        )),
        (None, None) => Err(DashboardTransferError::InvalidJson(
            "document is missing schema_version".to_owned(),
        )),
    }
}

/// Parse, migrate and validate a dashboard document, returning the current
/// document shape.
pub fn import_dashboard_json(json: &str) -> Result<DashboardDocument, DashboardTransferError> {
    parse_dashboard_document(json).map(|import| import.document)
}

fn parse_v2(json: &str) -> Result<DashboardImport, DashboardTransferError> {
    let wire: DashboardDocumentWireV2 = serde_json::from_str(json)
        .map_err(|error| DashboardTransferError::InvalidJson(error.to_string()))?;
    if wire.schema != DASHBOARD_SCHEMA_ID {
        return Err(DashboardTransferError::UnsupportedSchema(wire.schema));
    }
    if wire.schema_version != DASHBOARD_SCHEMA_VERSION {
        return Err(DashboardTransferError::UnsupportedVersion {
            found: wire.schema_version,
        });
    }
    let document = DashboardDocument {
        preset: wire.preset,
        pages: wire.pages,
    };
    document.validate()?;
    Ok(DashboardImport {
        document,
        migrated_from: None,
    })
}

fn parse_v1(json: &str) -> Result<DashboardImport, DashboardTransferError> {
    let wire: DashboardDocumentV1 = serde_json::from_str(json)
        .map_err(|error| DashboardTransferError::InvalidJson(error.to_string()))?;
    if wire.schema != DASHBOARD_SCHEMA_ID {
        return Err(DashboardTransferError::UnsupportedSchema(wire.schema));
    }
    if wire.version != DASHBOARD_SCHEMA_VERSION_V1 {
        return Err(DashboardTransferError::UnsupportedVersion {
            found: wire.version,
        });
    }
    let mut pages = Vec::with_capacity(wire.pages.len());
    for (page_index, page) in wire.pages.into_iter().enumerate() {
        pages.push(migrate_page_v1(page_index, page)?);
    }
    let document = DashboardDocument::new(pages);
    document.validate()?;
    Ok(DashboardImport {
        document,
        migrated_from: Some(DASHBOARD_SCHEMA_VERSION_V1),
    })
}

fn migrate_page_v1(
    page_index: usize,
    page: DashboardPageV1,
) -> Result<DashboardPage, DashboardTransferError> {
    let mut max_bottom = 0_u32;
    for section in &page.sections {
        let bottom = u32::from(section.row) + u32::from(section.row_span);
        max_bottom = max_bottom.max(bottom);
    }
    let rows =
        u16::try_from(max_bottom.max(1)).map_err(|_| DashboardValidationError::InvalidGrid {
            page: page_index,
            reason: "legacy grid rows overflow",
        })?;
    let mut sections = Vec::with_capacity(page.sections.len());
    for (section_index, section) in page.sections.into_iter().enumerate() {
        let placement = DashboardPlacement::new(
            section.row,
            section.column,
            section.row_span,
            section.column_span,
        );
        let mut cards = Vec::with_capacity(section.cards.len());
        for (card_index, card) in section.cards.into_iter().enumerate() {
            let metric = DashboardMetric::from_stable_id(&card.metric_id).ok_or(
                DashboardValidationError::InvalidMetricReference {
                    page: page_index,
                    section: section_index,
                    card: card_index,
                    reason: "unknown legacy metric id",
                },
            )?;
            cards.push(DashboardCard {
                id: card.id,
                title_key: card.title_key,
                kind: card.kind.migrate(),
                metric: DashboardMetricRef::new(metric),
                placement: DashboardPlacement::new(
                    card.row,
                    card.column,
                    card.row_span,
                    card.column_span,
                ),
            });
        }
        sections.push(DashboardSection {
            id: section.id,
            title_key: section.title_key,
            placement,
            cards,
        });
    }
    Ok(DashboardPage {
        id: page.id,
        title_key: page.title_key,
        grid: DashboardGrid::new(rows, page.columns),
        sections,
    })
}
