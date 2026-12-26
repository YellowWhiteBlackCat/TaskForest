//! Plain-text boundaries shared by both NSH hosts.

use std::borrow::Cow;

fn control(ch: char) -> bool {
    ch.is_control()
        || matches!(ch, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Preserve names as data, not layout: control characters and bidi
/// overrides in provider fields cannot add a row or reorder its labels.
pub(crate) fn one_line(value: &str) -> Cow<'_, str> {
    if value.contains(control) {
        Cow::Owned(value.replace(control, " "))
    } else {
        Cow::Borrowed(value)
    }
}
