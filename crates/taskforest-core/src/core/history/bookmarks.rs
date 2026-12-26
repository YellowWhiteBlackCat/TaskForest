//! Persisted timeline bookmark vocabulary and pure rules.
//!
//! Bookmarks are application-layer annotations over recorded history
//! timestamps: they never create samples or claim an observation. A malformed
//! record with no positive timestamp or no label is rejected, and every list
//! mutation stays sorted, deduplicated by timestamp, and bounded.

use serde::{Deserialize, Serialize};

/// Maximum persisted bookmarks retained in one configuration.
pub const MAX_HISTORY_BOOKMARKS: usize = 64;
/// Maximum characters retained in one incident label.
pub const MAX_HISTORY_BOOKMARK_LABEL_CHARS: usize = 64;

/// One persisted timeline bookmark record.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryBookmarkConfig {
    /// Recorded timestamp the marker points at.
    pub timestamp_ms: u64,
    /// User-supplied incident label.
    pub label: String,
}

/// One resolved bookmark row safe to present on a timeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryBookmark {
    pub timestamp_ms: u64,
    pub label: String,
}

/// Validation failure for one bookmark record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryBookmarkError {
    MissingTimestamp,
    EmptyLabel,
}

impl HistoryBookmarkError {
    /// Stable machine-readable failure code.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::MissingTimestamp => "missing_timestamp",
            Self::EmptyLabel => "empty_label",
        }
    }

    /// Locale-catalog key for this failure.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::MissingTimestamp => "history.bookmark.missing_timestamp",
            Self::EmptyLabel => "history.bookmark.empty_label",
        }
    }
}

fn normalize_label(raw: &str) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .chars()
        .take(MAX_HISTORY_BOOKMARK_LABEL_CHARS)
        .collect()
}

/// Validate and normalize one bookmark record without mutating the list.
pub fn sanitize_history_bookmark(
    config: &HistoryBookmarkConfig,
) -> Result<HistoryBookmarkConfig, HistoryBookmarkError> {
    if config.timestamp_ms == 0 {
        return Err(HistoryBookmarkError::MissingTimestamp);
    }
    let label = normalize_label(&config.label);
    if label.is_empty() {
        return Err(HistoryBookmarkError::EmptyLabel);
    }
    Ok(HistoryBookmarkConfig {
        timestamp_ms: config.timestamp_ms,
        label,
    })
}

/// Drop invalid records, keep the newest record per timestamp, sort by
/// timestamp, and retain the most recent bounded window.
pub fn normalize_history_bookmarks(bookmarks: &mut Vec<HistoryBookmarkConfig>) {
    let mut normalized: Vec<HistoryBookmarkConfig> = Vec::new();
    for raw in bookmarks.drain(..) {
        let Ok(entry) = sanitize_history_bookmark(&raw) else {
            continue;
        };
        if let Some(existing) = normalized
            .iter_mut()
            .find(|item| item.timestamp_ms == entry.timestamp_ms)
        {
            *existing = entry;
        } else {
            normalized.push(entry);
        }
    }
    normalized.sort_by_key(|entry| entry.timestamp_ms);
    if normalized.len() > MAX_HISTORY_BOOKMARKS {
        let drain_count = normalized.len() - MAX_HISTORY_BOOKMARKS;
        normalized.drain(..drain_count);
    }
    *bookmarks = normalized;
}

/// Insert or replace one bookmark by timestamp.
pub fn set_history_bookmark(
    bookmarks: &mut Vec<HistoryBookmarkConfig>,
    config: &HistoryBookmarkConfig,
) -> Result<HistoryBookmark, HistoryBookmarkError> {
    let entry = sanitize_history_bookmark(config)?;
    let mut next = std::mem::take(bookmarks);
    normalize_history_bookmarks(&mut next);
    next.retain(|item| item.timestamp_ms != entry.timestamp_ms);
    let resolved = HistoryBookmark {
        timestamp_ms: entry.timestamp_ms,
        label: entry.label.clone(),
    };
    next.push(entry);
    normalize_history_bookmarks(&mut next);
    *bookmarks = next;
    Ok(resolved)
}

/// Remove the exact timestamp bookmark. Returns whether a valid record was
/// removed; malformed records are normalized away in the same pass.
pub fn remove_history_bookmark(
    bookmarks: &mut Vec<HistoryBookmarkConfig>,
    timestamp_ms: u64,
) -> bool {
    normalize_history_bookmarks(bookmarks);
    let Some(index) = bookmarks
        .iter()
        .position(|entry| entry.timestamp_ms == timestamp_ms)
    else {
        return false;
    };
    bookmarks.remove(index);
    true
}

/// Resolve the persisted records into sorted, valid bookmark rows.
#[must_use]
pub fn sorted_history_bookmarks(bookmarks: &[HistoryBookmarkConfig]) -> Vec<HistoryBookmark> {
    let mut normalized = bookmarks.to_vec();
    normalize_history_bookmarks(&mut normalized);
    normalized
        .into_iter()
        .map(|entry| HistoryBookmark {
            timestamp_ms: entry.timestamp_ms,
            label: entry.label,
        })
        .collect()
}

/// Whether one bookmark timestamp sits inside an observed playback span.
#[must_use]
pub const fn history_bookmark_in_span(timestamp_ms: u64, start_ms: u64, end_ms: u64) -> bool {
    end_ms > start_ms && timestamp_ms >= start_ms && timestamp_ms <= end_ms
}

/// Offset of one bookmark from the span start when it falls inside the span.
#[must_use]
pub const fn history_bookmark_offset_ms(
    timestamp_ms: u64,
    start_ms: u64,
    end_ms: u64,
) -> Option<u64> {
    if history_bookmark_in_span(timestamp_ms, start_ms, end_ms) {
        Some(timestamp_ms - start_ms)
    } else {
        None
    }
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_history_bookmark_tests.rs"]
mod tests;
