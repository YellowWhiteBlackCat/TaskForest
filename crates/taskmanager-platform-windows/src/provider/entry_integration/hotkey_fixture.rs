//! Pure hotkey registration fixture parser and conflict validator (ADR-069).
//!
//! Fixture format (one registration per line): `owner|chord`, for example
//! `other-app|Ctrl+Alt+T`. Blank lines and lines starting with `#` or `;` are
//! ignored. No OS hotkey API is called.

use taskforest_core::core::system_entry::{
    HotkeyChord, HotkeyChordError, MAX_HOTKEY_OWNER_CHARS, MAX_HOTKEY_REGISTRATIONS,
    SystemEntryPlatform,
};

/// Maximum fixture lines accepted.
pub const MAX_HOTKEY_FIXTURE_LINES: usize = 256;
/// Maximum characters accepted on one fixture line.
pub const MAX_HOTKEY_FIXTURE_LINE_CHARS: usize = 512;
/// Maximum hotkey registrations retained in one fixture.
pub const MAX_HOTKEY_FIXTURE_ENTRIES: usize = 128;

/// Fixture input read outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyFixtureRead {
    FixtureText(String),
    PermissionDenied,
}

/// Typed malformed hotkey fixture line issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyFixtureLineIssue {
    MissingFields,
    EmptyOwner,
    WhitespacePadding,
    ControlCharacter,
    TooLong,
}

/// Typed hotkey fixture validation error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyFixtureError {
    PermissionDenied,
    Unsupported {
        platform: SystemEntryPlatform,
    },
    MalformedLine {
        line: usize,
        issue: HotkeyFixtureLineIssue,
    },
    InvalidChord {
        line: Option<usize>,
        issue: HotkeyChordError,
    },
    Conflict {
        chord: HotkeyChord,
        owner: String,
    },
    TooManyEntries {
        count: usize,
        max: usize,
    },
    LineTooLong {
        line: usize,
        chars: usize,
        max: usize,
    },
}

/// One parsed hotkey registration fixture entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyFixtureEntry {
    pub owner: String,
    pub chord: HotkeyChord,
}

/// Parsed hotkey registration fixture.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HotkeyRegistrationFixture {
    entries: Vec<HotkeyFixtureEntry>,
}

impl HotkeyRegistrationFixture {
    /// Parsed entries in deterministic order.
    #[must_use]
    pub fn entries(&self) -> &[HotkeyFixtureEntry] {
        &self.entries
    }
}

/// Parse hotkey registration fixture text.
pub fn parse_hotkey_fixture(
    read: &HotkeyFixtureRead,
) -> Result<HotkeyRegistrationFixture, HotkeyFixtureError> {
    let HotkeyFixtureRead::FixtureText(text) = read else {
        return Err(HotkeyFixtureError::PermissionDenied);
    };
    if text.lines().count() > MAX_HOTKEY_FIXTURE_LINES {
        return Err(HotkeyFixtureError::TooManyEntries {
            count: text.lines().count(),
            max: MAX_HOTKEY_FIXTURE_LINES,
        });
    }
    let mut entries: Vec<HotkeyFixtureEntry> = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        let chars = raw.chars().count();
        if chars > MAX_HOTKEY_FIXTURE_LINE_CHARS {
            return Err(HotkeyFixtureError::LineTooLong {
                line: line_number,
                chars,
                max: MAX_HOTKEY_FIXTURE_LINE_CHARS,
            });
        }
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if trimmed.chars().any(char::is_control) {
            return Err(HotkeyFixtureError::MalformedLine {
                line: line_number,
                issue: HotkeyFixtureLineIssue::ControlCharacter,
            });
        }
        let Some((owner, chord_text)) = trimmed.split_once('|') else {
            return Err(HotkeyFixtureError::MalformedLine {
                line: line_number,
                issue: HotkeyFixtureLineIssue::MissingFields,
            });
        };
        if owner.is_empty() {
            return Err(HotkeyFixtureError::MalformedLine {
                line: line_number,
                issue: HotkeyFixtureLineIssue::EmptyOwner,
            });
        }
        if owner.trim() != owner || chord_text.trim() != chord_text {
            return Err(HotkeyFixtureError::MalformedLine {
                line: line_number,
                issue: HotkeyFixtureLineIssue::WhitespacePadding,
            });
        }
        if owner.chars().any(char::is_control) || owner.chars().count() > MAX_HOTKEY_OWNER_CHARS {
            return Err(HotkeyFixtureError::MalformedLine {
                line: line_number,
                issue: HotkeyFixtureLineIssue::TooLong,
            });
        }
        let chord =
            HotkeyChord::parse(chord_text).map_err(|issue| HotkeyFixtureError::InvalidChord {
                line: Some(line_number),
                issue,
            })?;
        if entries.len() >= MAX_HOTKEY_FIXTURE_ENTRIES || entries.len() >= MAX_HOTKEY_REGISTRATIONS
        {
            return Err(HotkeyFixtureError::TooManyEntries {
                count: entries.len() + 1,
                max: MAX_HOTKEY_FIXTURE_ENTRIES,
            });
        }
        entries.push(HotkeyFixtureEntry {
            owner: owner.to_owned(),
            chord,
        });
    }
    entries.sort_by(|left, right| {
        left.chord
            .stable_token()
            .cmp(&right.chord.stable_token())
            .then_with(|| left.owner.cmp(&right.owner))
    });
    Ok(HotkeyRegistrationFixture { entries })
}

/// Result of validating a proposed hotkey chord against a registration
/// fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyFixtureValidation {
    pub platform: SystemEntryPlatform,
    pub chord: HotkeyChord,
    pub conflict_free: bool,
    pub existing_registrations: usize,
    pub release_on_disable: bool,
    pub uses_low_level_keyboard_hook: bool,
}

/// Validate a proposed global show/hide hotkey chord against fixture state.
/// Non-Windows platforms, permission denial, malformed fixtures, invalid
/// chords, and conflicts are typed failures.
pub fn validate_hotkey_registration_fixture(
    platform: SystemEntryPlatform,
    read: &HotkeyFixtureRead,
    proposed: &HotkeyChord,
) -> Result<HotkeyFixtureValidation, HotkeyFixtureError> {
    if platform != SystemEntryPlatform::Windows {
        return Err(HotkeyFixtureError::Unsupported { platform });
    }
    proposed
        .validate()
        .map_err(|issue| HotkeyFixtureError::InvalidChord { line: None, issue })?;
    let fixture = parse_hotkey_fixture(read)?;
    if let Some(existing) = fixture
        .entries
        .iter()
        .find(|entry| entry.chord == *proposed)
    {
        return Err(HotkeyFixtureError::Conflict {
            chord: *proposed,
            owner: existing.owner.clone(),
        });
    }
    Ok(HotkeyFixtureValidation {
        platform,
        chord: *proposed,
        conflict_free: true,
        existing_registrations: fixture.entries.len(),
        release_on_disable: true,
        uses_low_level_keyboard_hook: false,
    })
}
