//! Terminal geometry: measure display cells, never bytes or scalar count.
//! Provider text cannot add rows, terminal commands or bidi overrides.

use std::borrow::Cow;

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(super) use crate::text::one_line;

/// Byte end for the longest prefix that fits, and the last word break.
fn prefix(value: &str, width: usize) -> (usize, usize) {
    let mut cells = 0;
    let mut word = 0;
    for (index, cluster) in value.grapheme_indices(true) {
        cells += cluster.width();
        if cells > width {
            return (index, word);
        }
        if cluster == " " {
            word = index + 1;
        }
    }
    (value.len(), word)
}

pub(crate) fn clip(value: &str, width: usize) -> Cow<'_, str> {
    let clean = one_line(value);
    if width == 0 {
        return Cow::Borrowed("");
    }
    if clean.width() <= width {
        return clean;
    }
    let (end, _) = prefix(&clean, width - 1);
    Cow::Owned(format!("{}…", &clean[..end]))
}

pub(super) fn padded(value: &str, width: usize, numeric: bool) -> String {
    let text = clip(value, width);
    let pad = " ".repeat(width.saturating_sub(text.width()));
    if numeric {
        format!("{pad}{text}")
    } else {
        format!("{text}{pad}")
    }
}

/// Wrap one logical line lazily. A single cluster wider than the entire
/// viewport takes an ellipsis rather than causing a loop or half a glyph.
pub(crate) fn wrap(value: &str, width: usize) -> impl Iterator<Item = String> + '_ {
    let clean = one_line(value);
    let mut cursor = Some(0);
    std::iter::from_fn(move || {
        let start = cursor.take()?;
        let rest = &clean[start..];
        let (end, word) = prefix(rest, width);
        if end == rest.len() {
            return Some(rest.to_owned());
        }
        if end == 0 {
            let cluster = rest.graphemes(true).next()?;
            let next = start + cluster.len();
            cursor = (next < clean.len()).then_some(next);
            return Some("…".to_owned());
        }
        let split = if word > end / 2 { word } else { end };
        cursor = Some(start + split);
        Some(rest[..split].trim_end().to_owned())
    })
}
