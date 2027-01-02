//! Validation rules for custom dashboard pages, layouts, card metric
//! references and preset metadata (OPS-0913).
//!
//! Validation is pure: grid bounds, overlap rejection, duplicate identifiers,
//! token/label caps and metric reference compatibility are checked before any
//! document is accepted for import or export.

use std::collections::HashSet;
use std::fmt;

use super::schema::{DashboardDocument, DashboardPresetMetadata};
use super::types::{
    DashboardGrid, DashboardMetricRef, DashboardPage, DashboardPlacement, DashboardRange,
    DashboardScale, DashboardUnit, MAX_DASHBOARD_CARDS_PER_PAGE, MAX_DASHBOARD_CARDS_PER_SECTION,
    MAX_DASHBOARD_FORMAT_PRECISION, MAX_DASHBOARD_GRID_COLUMNS, MAX_DASHBOARD_GRID_ROWS,
    MAX_DASHBOARD_ID_CHARS, MAX_DASHBOARD_PAGES, MAX_DASHBOARD_PRESET_LABEL_CHARS,
    MAX_DASHBOARD_RANGE_MAGNITUDE, MAX_DASHBOARD_SECTIONS_PER_PAGE, MAX_DASHBOARD_TITLE_KEY_CHARS,
};

/// Typed validation failure for a dashboard document or page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DashboardValidationError {
    EmptyPages,
    TooManyPages {
        count: usize,
        max: usize,
    },
    InvalidToken {
        scope: &'static str,
        index: usize,
        field: &'static str,
        reason: &'static str,
    },
    DuplicateId {
        scope: &'static str,
        index: usize,
        id: String,
    },
    InvalidGrid {
        page: usize,
        reason: &'static str,
    },
    EmptySections {
        page: usize,
    },
    TooManySections {
        page: usize,
        count: usize,
        max: usize,
    },
    EmptyCards {
        page: usize,
        section: usize,
    },
    TooManyCardsInSection {
        page: usize,
        section: usize,
        count: usize,
        max: usize,
    },
    TooManyCardsInPage {
        page: usize,
        count: usize,
        max: usize,
    },
    InvalidPlacement {
        scope: &'static str,
        page: usize,
        index: usize,
        reason: &'static str,
    },
    PlacementOutOfBounds {
        scope: &'static str,
        page: usize,
        index: usize,
    },
    PlacementOverlap {
        scope: &'static str,
        page: usize,
        first: usize,
        second: usize,
    },
    InvalidMetricReference {
        page: usize,
        section: usize,
        card: usize,
        reason: &'static str,
    },
    InvalidPresetMetadata {
        field: &'static str,
        reason: &'static str,
    },
}

impl fmt::Display for DashboardValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPages => formatter.write_str("dashboard document has no pages"),
            Self::TooManyPages { count, max } => {
                write!(
                    formatter,
                    "dashboard document has {count} pages (max {max})"
                )
            }
            Self::InvalidToken {
                scope,
                index,
                field,
                reason,
            } => write!(formatter, "invalid {scope} {index} {field}: {reason}"),
            Self::DuplicateId { scope, index, id } => {
                write!(formatter, "duplicate {scope} id {id} at index {index}")
            }
            Self::InvalidGrid { page, reason } => {
                write!(formatter, "invalid grid on page {page}: {reason}")
            }
            Self::EmptySections { page } => {
                write!(formatter, "page {page} has no sections")
            }
            Self::TooManySections { page, count, max } => {
                write!(formatter, "page {page} has {count} sections (max {max})")
            }
            Self::EmptyCards { page, section } => {
                write!(formatter, "page {page} section {section} has no cards")
            }
            Self::TooManyCardsInSection {
                page,
                section,
                count,
                max,
            } => write!(
                formatter,
                "page {page} section {section} has {count} cards (max {max})"
            ),
            Self::TooManyCardsInPage { page, count, max } => {
                write!(formatter, "page {page} has {count} cards (max {max})")
            }
            Self::InvalidPlacement {
                scope,
                page,
                index,
                reason,
            } => write!(
                formatter,
                "invalid {scope} placement {index} on page {page}: {reason}"
            ),
            Self::PlacementOutOfBounds { scope, page, index } => write!(
                formatter,
                "{scope} placement {index} leaves page {page} grid"
            ), // keep short
            Self::PlacementOverlap {
                scope,
                page,
                first,
                second,
            } => write!(
                formatter,
                "{scope} placements {first} and {second} overlap on page {page}"
            ),
            Self::InvalidMetricReference {
                page,
                section,
                card,
                reason,
            } => write!(
                formatter,
                "invalid metric reference on page {page} section {section} card {card}: {reason}"
            ),
            Self::InvalidPresetMetadata { field, reason } => {
                write!(formatter, "invalid preset {field}: {reason}")
            }
        }
    }
}

impl std::error::Error for DashboardValidationError {}

/// Stable token policy shared by page, section, card and preset identifiers.
fn token_violation(value: &str, max_chars: usize) -> Option<&'static str> {
    if value.is_empty() {
        return Some("must not be empty");
    }
    if value.trim() != value {
        return Some("must not have surrounding whitespace");
    }
    if value.chars().count() > max_chars {
        return Some("exceeds maximum length");
    }
    if value.contains("..") {
        return Some("must not contain path traversal");
    }
    if value.chars().any(char::is_control) {
        return Some("must not contain control characters");
    }
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
    {
        return Some("must use the portable identifier token set");
    }
    None
}

/// Optional community label policy: bounded trimmed text, no control
/// characters and no URL/script schemes (the label is inert data).
fn label_violation(value: &str) -> Option<&'static str> {
    if value.is_empty() {
        return Some("must not be empty");
    }
    if value.trim() != value {
        return Some("must not have surrounding whitespace");
    }
    if value.chars().count() > MAX_DASHBOARD_PRESET_LABEL_CHARS {
        return Some("exceeds maximum length");
    }
    if value.chars().any(char::is_control) {
        return Some("must not contain control characters");
    }
    let lower = value.to_ascii_lowercase();
    if value.contains("://")
        || lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("vbscript:")
    {
        return Some("must not contain URL or script schemes");
    }
    None
}

fn validate_placement(
    placement: &DashboardPlacement,
    rows: u16,
    columns: u16,
    scope: &'static str,
    page: usize,
    index: usize,
) -> Result<(), DashboardValidationError> {
    if placement.row_span == 0 || placement.column_span == 0 {
        return Err(DashboardValidationError::InvalidPlacement {
            scope,
            page,
            index,
            reason: "span must be at least one cell",
        });
    }
    let bottom = u32::from(placement.row) + u32::from(placement.row_span);
    let right = u32::from(placement.column) + u32::from(placement.column_span);
    if bottom > u32::from(rows) || right > u32::from(columns) {
        return Err(DashboardValidationError::PlacementOutOfBounds { scope, page, index });
    }
    Ok(())
}

fn range_violation(
    range: &DashboardRange,
    scale: DashboardScale,
    unit: DashboardUnit,
) -> Option<&'static str> {
    match (range.min, range.max) {
        (None, None) => {
            if scale == DashboardScale::Logarithmic {
                Some("logarithmic scale requires a fixed positive range")
            } else {
                None
            }
        }
        (Some(min), Some(max)) => {
            if !min.is_finite() || !max.is_finite() {
                return Some("range bounds must be finite");
            }
            if min >= max {
                return Some("range min must be less than max");
            }
            if min.abs() > MAX_DASHBOARD_RANGE_MAGNITUDE
                || max.abs() > MAX_DASHBOARD_RANGE_MAGNITUDE
            {
                return Some("range bound exceeds magnitude limit");
            }
            if unit == DashboardUnit::Percent && (min < 0.0 || max > 100.0) {
                return Some("percent range must stay within 0..=100");
            }
            if scale == DashboardScale::Logarithmic && min <= 0.0 {
                return Some("logarithmic scale requires a positive minimum");
            }
            None
        }
        _ => Some("range must provide both min and max or neither"),
    }
}

fn metric_ref_violation(metric_ref: &DashboardMetricRef) -> Option<&'static str> {
    if metric_ref.unit != metric_ref.metric.expected_unit() {
        return Some("unit does not match metric");
    }
    if metric_ref.format.precision > MAX_DASHBOARD_FORMAT_PRECISION {
        return Some("format precision exceeds limit");
    }
    if let Some(series) = metric_ref.series
        && !metric_ref.metric.supports_series(series)
    {
        return Some("series scope is not supported by metric");
    }
    range_violation(&metric_ref.range, metric_ref.scale, metric_ref.unit)
}

impl DashboardPage {
    /// Validate this page on its own (page index zero).
    pub fn validate(&self) -> Result<(), DashboardValidationError> {
        validate_page(self, 0)
    }
}

impl DashboardDocument {
    /// Validate preset metadata, page limits, identifiers and every layout.
    pub fn validate(&self) -> Result<(), DashboardValidationError> {
        if let Some(preset) = &self.preset {
            preset.validate()?;
        }
        if self.pages.is_empty() {
            return Err(DashboardValidationError::EmptyPages);
        }
        if self.pages.len() > MAX_DASHBOARD_PAGES {
            return Err(DashboardValidationError::TooManyPages {
                count: self.pages.len(),
                max: MAX_DASHBOARD_PAGES,
            });
        }
        let mut page_ids = HashSet::with_capacity(self.pages.len());
        for (index, page) in self.pages.iter().enumerate() {
            validate_page(page, index)?;
            if !page_ids.insert(page.id.as_str()) {
                return Err(DashboardValidationError::DuplicateId {
                    scope: "page",
                    index,
                    id: page.id.clone(),
                });
            }
        }
        Ok(())
    }
}

impl DashboardPresetMetadata {
    /// Validate stable preset id/title tokens and the optional label cap.
    pub fn validate(&self) -> Result<(), DashboardValidationError> {
        if let Some(reason) = token_violation(&self.id, MAX_DASHBOARD_ID_CHARS) {
            return Err(DashboardValidationError::InvalidPresetMetadata {
                field: "id",
                reason,
            });
        }
        if let Some(reason) = token_violation(&self.title_key, MAX_DASHBOARD_TITLE_KEY_CHARS) {
            return Err(DashboardValidationError::InvalidPresetMetadata {
                field: "title_key",
                reason,
            });
        }
        if let Some(label) = &self.author_label
            && let Some(reason) = label_violation(label)
        {
            return Err(DashboardValidationError::InvalidPresetMetadata {
                field: "author_label",
                reason,
            });
        }
        Ok(())
    }
}

fn validate_grid(grid: DashboardGrid, page: usize) -> Result<(), DashboardValidationError> {
    if grid.rows == 0 || grid.rows > MAX_DASHBOARD_GRID_ROWS {
        return Err(DashboardValidationError::InvalidGrid {
            page,
            reason: "rows must be between 1 and 24",
        });
    }
    if grid.columns == 0 || grid.columns > MAX_DASHBOARD_GRID_COLUMNS {
        return Err(DashboardValidationError::InvalidGrid {
            page,
            reason: "columns must be between 1 and 12",
        });
    }
    Ok(())
}

fn validate_page(page: &DashboardPage, page_index: usize) -> Result<(), DashboardValidationError> {
    if let Some(reason) = token_violation(&page.id, MAX_DASHBOARD_ID_CHARS) {
        return Err(DashboardValidationError::InvalidToken {
            scope: "page",
            index: page_index,
            field: "id",
            reason,
        });
    }
    if let Some(reason) = token_violation(&page.title_key, MAX_DASHBOARD_TITLE_KEY_CHARS) {
        return Err(DashboardValidationError::InvalidToken {
            scope: "page",
            index: page_index,
            field: "title_key",
            reason,
        });
    }
    validate_grid(page.grid, page_index)?;
    if page.sections.is_empty() {
        return Err(DashboardValidationError::EmptySections { page: page_index });
    }
    if page.sections.len() > MAX_DASHBOARD_SECTIONS_PER_PAGE {
        return Err(DashboardValidationError::TooManySections {
            page: page_index,
            count: page.sections.len(),
            max: MAX_DASHBOARD_SECTIONS_PER_PAGE,
        });
    }

    let mut section_ids = HashSet::with_capacity(page.sections.len());
    for (section_index, section) in page.sections.iter().enumerate() {
        if let Some(reason) = token_violation(&section.id, MAX_DASHBOARD_ID_CHARS) {
            return Err(DashboardValidationError::InvalidToken {
                scope: "section",
                index: section_index,
                field: "id",
                reason,
            });
        }
        if let Some(reason) = token_violation(&section.title_key, MAX_DASHBOARD_TITLE_KEY_CHARS) {
            return Err(DashboardValidationError::InvalidToken {
                scope: "section",
                index: section_index,
                field: "title_key",
                reason,
            });
        }
        if !section_ids.insert(section.id.as_str()) {
            return Err(DashboardValidationError::DuplicateId {
                scope: "section",
                index: section_index,
                id: section.id.clone(),
            });
        }
        validate_placement(
            &section.placement,
            page.grid.rows,
            page.grid.columns,
            "section",
            page_index,
            section_index,
        )?;
        if section.cards.is_empty() {
            return Err(DashboardValidationError::EmptyCards {
                page: page_index,
                section: section_index,
            });
        }
        if section.cards.len() > MAX_DASHBOARD_CARDS_PER_SECTION {
            return Err(DashboardValidationError::TooManyCardsInSection {
                page: page_index,
                section: section_index,
                count: section.cards.len(),
                max: MAX_DASHBOARD_CARDS_PER_SECTION,
            });
        }
    }

    for first in 0..page.sections.len() {
        for second in (first + 1)..page.sections.len() {
            if page.sections[first]
                .placement
                .overlaps(&page.sections[second].placement)
            {
                return Err(DashboardValidationError::PlacementOverlap {
                    scope: "section",
                    page: page_index,
                    first,
                    second,
                });
            }
        }
    }

    let mut card_ids = HashSet::new();
    let mut total_cards = 0usize;
    for (section_index, section) in page.sections.iter().enumerate() {
        let section_rows = section.placement.row_span;
        let section_columns = section.placement.column_span;
        for (card_index, card) in section.cards.iter().enumerate() {
            if let Some(reason) = token_violation(&card.id, MAX_DASHBOARD_ID_CHARS) {
                return Err(DashboardValidationError::InvalidToken {
                    scope: "card",
                    index: card_index,
                    field: "id",
                    reason,
                });
            }
            if let Some(reason) = token_violation(&card.title_key, MAX_DASHBOARD_TITLE_KEY_CHARS) {
                return Err(DashboardValidationError::InvalidToken {
                    scope: "card",
                    index: card_index,
                    field: "title_key",
                    reason,
                });
            }
            if !card_ids.insert(card.id.as_str()) {
                return Err(DashboardValidationError::DuplicateId {
                    scope: "card",
                    index: card_index,
                    id: card.id.clone(),
                });
            }
            validate_placement(
                &card.placement,
                section_rows,
                section_columns,
                "card",
                page_index,
                card_index,
            )?;
            if let Some(reason) = metric_ref_violation(&card.metric) {
                return Err(DashboardValidationError::InvalidMetricReference {
                    page: page_index,
                    section: section_index,
                    card: card_index,
                    reason,
                });
            }
        }
        for first in 0..section.cards.len() {
            for second in (first + 1)..section.cards.len() {
                if section.cards[first]
                    .placement
                    .overlaps(&section.cards[second].placement)
                {
                    return Err(DashboardValidationError::PlacementOverlap {
                        scope: "card",
                        page: page_index,
                        first,
                        second,
                    });
                }
            }
        }
        total_cards += section.cards.len();
    }
    if total_cards > MAX_DASHBOARD_CARDS_PER_PAGE {
        return Err(DashboardValidationError::TooManyCardsInPage {
            page: page_index,
            count: total_cards,
            max: MAX_DASHBOARD_CARDS_PER_PAGE,
        });
    }
    Ok(())
}
