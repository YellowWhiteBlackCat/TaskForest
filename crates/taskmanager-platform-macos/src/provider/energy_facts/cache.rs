//! Cache activity and sysctl-style key/value fixture parsers (PLAT-0903).
//!
//! Pure, bounded parsers for `sysctl`-style key/value fixtures and the system
//! Cache / Content Caching activity facts. They never spawn a command, read a
//! file, or read a clock; inactive or unavailable caching never fabricates a
//! cache metric as zero.

use std::collections::BTreeMap;

use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::core::energy_facts::CacheActivityFacts;

use super::parsers::{
    EnergySourceStatus, EnergySourceStatusKind, MAX_ENERGY_FIXTURE_BYTES, bounded_text,
    normalize_column, normalize_token,
};

/// Hard entry bound applied to one key/value fixture.
pub const MAX_KEY_VALUE_ENTRIES: usize = 256;

/// Parsed `sysctl`-style key/value fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyValueParse {
    /// Lowercased key -> trimmed value map.
    pub entries: BTreeMap<String, String>,
    /// Typed parser status and bounds counters.
    pub status: EnergySourceStatus,
}

/// Parsed system Cache / Content Caching fixture.
#[derive(Debug, Clone, PartialEq)]
pub struct CacheActivityParse {
    /// Typed cache activity facts.
    pub facts: CacheActivityFacts,
    /// Typed parser status and bounds counters.
    pub status: EnergySourceStatus,
}

/// Parse a bounded `sysctl`-style key/value fixture (`key: value` or
/// `key = value`). Keys are lowercased; comments and blank lines are ignored.
#[must_use]
pub fn parse_key_value_fixture(fixture: &str) -> KeyValueParse {
    let (text, input_truncated) = bounded_text(fixture, MAX_ENERGY_FIXTURE_BYTES);
    let mut entries = BTreeMap::new();
    let mut data_lines = 0usize;
    let mut rows_parsed = 0usize;
    let mut rows_skipped = 0usize;
    let mut rows_truncated = 0usize;
    for line in text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        data_lines += 1;
        let pair = line.split_once(':').or_else(|| line.split_once('='));
        let Some((key, value)) = pair else {
            rows_skipped += 1;
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim().trim_matches('"').to_owned();
        if key.is_empty() || value.is_empty() {
            rows_skipped += 1;
            continue;
        }
        if entries.len() >= MAX_KEY_VALUE_ENTRIES && !entries.contains_key(&key) {
            rows_truncated += 1;
            continue;
        }
        rows_parsed += 1;
        entries.insert(key, value);
    }
    let kind = if entries.is_empty() {
        if data_lines == 0 {
            EnergySourceStatusKind::Empty
        } else {
            EnergySourceStatusKind::Malformed
        }
    } else {
        EnergySourceStatusKind::Parsed
    };
    KeyValueParse {
        status: EnergySourceStatus {
            kind,
            rows_parsed,
            rows_skipped,
            rows_truncated,
            input_truncated,
        },
        entries,
    }
}

fn lookup_normalized<'a>(entries: &'a BTreeMap<String, String>, wanted: &str) -> Option<&'a str> {
    let wanted = normalize_column(wanted);
    entries
        .iter()
        .find(|(key, _)| normalize_column(key) == wanted)
        .map(|(_, value)| value.as_str())
}

fn parse_u64_option(value: Option<&str>) -> Option<u64> {
    let value = value?.trim();
    let normalized = normalize_token(value);
    if value == "-" || matches!(normalized.as_str(), "" | "gap" | "unknown") {
        return None;
    }
    value.parse::<u64>().ok()
}

/// Parse a bounded system Cache / Content Caching key/value fixture.
///
/// Recognized keys: `content_caching` (`active`, `inactive`, `unsupported`,
/// `unknown`) plus optional `cache_bytes`, `cache_hits`, `cache_misses`,
/// `bytes_served`, and `bytes_uploaded`. Metrics are only populated when
/// Content Caching is active; missing or invalid metric cells stay
/// typed-unavailable rather than zero.
#[must_use]
pub fn parse_cache_activity_fixture(fixture: &str, observed_at_ms: u64) -> CacheActivityParse {
    let parsed = parse_key_value_fixture(fixture);
    let mut status = parsed.status;
    if status.kind != EnergySourceStatusKind::Parsed {
        return CacheActivityParse {
            facts: CacheActivityFacts::unavailable(status.diagnostic_state()),
            status,
        };
    }
    let Some(caching_raw) = lookup_normalized(&parsed.entries, "content_caching") else {
        status.kind = EnergySourceStatusKind::Malformed;
        return CacheActivityParse {
            facts: CacheActivityFacts::unavailable(DiagnosticEvidenceState::MissingObservation),
            status,
        };
    };
    let facts = match normalize_token(caching_raw).as_str() {
        "active" | "on" | "enabled" | "true" | "1" => CacheActivityFacts::active(
            observed_at_ms,
            parse_u64_option(lookup_normalized(&parsed.entries, "cache_bytes")),
            parse_u64_option(lookup_normalized(&parsed.entries, "cache_hits")),
            parse_u64_option(lookup_normalized(&parsed.entries, "cache_misses")),
            parse_u64_option(lookup_normalized(&parsed.entries, "bytes_served")),
            parse_u64_option(lookup_normalized(&parsed.entries, "bytes_uploaded")),
        ),
        "inactive" | "off" | "disabled" | "false" | "0" => CacheActivityFacts::inactive(),
        "unsupported" => CacheActivityFacts::unsupported(),
        "unknown" => CacheActivityFacts::unavailable(DiagnosticEvidenceState::MissingObservation),
        _ => {
            status.kind = EnergySourceStatusKind::Malformed;
            CacheActivityFacts::unavailable(DiagnosticEvidenceState::MissingObservation)
        }
    };
    CacheActivityParse { facts, status }
}
