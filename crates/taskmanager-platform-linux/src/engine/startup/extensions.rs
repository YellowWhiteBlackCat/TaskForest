//! Linux extended startup fixture parsers: systemd timers, cron jobs, and XDG
//! `.desktop` autostart entries (PLAT-0905).
//!
//! This is a pure fixture seam: it reads no filesystem path, spawns no
//! command, executes no shell, and performs no write. Callers supply bounded
//! fixture text plus an explicit existence set of target paths/units; a target
//! absent from that set is reported as typed invalidation evidence rather
//! than inferred from the live filesystem.
//!
//! Input byte size and row count are bounded, parsing is deterministic, and
//! malformed lines stay visible in the typed outcome (`Partial`/`Malformed`)
//! instead of collapsing into an observed empty list. `ObservedEmpty` and
//! `Unavailable` remain distinct via the core source snapshot type.

// This vertical slice is exercised through tests; wiring it into runtime
// composition is a separate task, so non-test dead code is scoped here.
#![cfg_attr(not(test), allow(dead_code))]

use std::collections::BTreeSet;
use std::path::Path;

use taskforest_core::core::startup::StartupScope;
use taskforest_core::core::startup_extensions::{
    MAX_STARTUP_EXTENSION_ID_CHARS, MAX_STARTUP_EXTENSION_LOCATOR_CHARS,
    MAX_STARTUP_EXTENSION_ROWS, StartupEnabledState, StartupExtensionIdentity,
    StartupExtensionKind, StartupExtensionOwner, StartupExtensionRow,
    StartupExtensionSourceSnapshot, StartupInvalidation, StartupSchedule,
    bounded_startup_extension_text, startup_scope_token,
};

use super::parse_desktop_entry;

/// Hard byte ceiling accepted by any fixture parser.
pub const MAX_STARTUP_EXTENSION_FIXTURE_BYTES: usize = 1_048_576;

fn bound_fixture(input: &str) -> (&str, bool) {
    if input.len() <= MAX_STARTUP_EXTENSION_FIXTURE_BYTES {
        return (input, false);
    }
    let mut end = MAX_STARTUP_EXTENSION_FIXTURE_BYTES;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    let prefix = &input[..end];
    let prefix = match prefix.rfind('\n') {
        Some(index) => &prefix[..index],
        None => prefix,
    };
    (prefix, true)
}

fn fnv1a64(value: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn bounded_locator(value: &str) -> String {
    bounded_startup_extension_text(value, MAX_STARTUP_EXTENSION_LOCATOR_CHARS)
}

fn bounded_id(value: &str) -> String {
    bounded_startup_extension_text(value, MAX_STARTUP_EXTENSION_ID_CHARS)
}

fn is_env_assignment(token: &str) -> bool {
    let Some((name, _)) = token.split_once('=') else {
        return false;
    };
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// Extract the executable token from a command/Exec string without shell
/// interpretation. Quoted leading paths are handled; `env` and leading
/// `KEY=VALUE` assignments are skipped.
fn extract_executable(command: &str) -> Option<String> {
    let mut rest = command.trim();
    loop {
        if rest.is_empty() {
            return None;
        }
        let (token, next_index) = if let Some(after) = rest.strip_prefix('"') {
            let end = after.find('"')?;
            (after[..end].to_owned(), 1 + end + 1)
        } else if let Some(after) = rest.strip_prefix('\'') {
            let end = after.find('\'')?;
            (after[..end].to_owned(), 1 + end + 1)
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            (rest[..end].to_owned(), end)
        };
        rest = rest.get(next_index..).unwrap_or("").trim_start();
        if token.is_empty() || token.eq_ignore_ascii_case("env") || is_env_assignment(&token) {
            continue;
        }
        return Some(token);
    }
}

fn executable_invalidation(
    executable: Option<&str>,
    existing_targets: &BTreeSet<String>,
) -> Option<StartupInvalidation> {
    let executable = executable?;
    if executable.starts_with('/') && !existing_targets.contains(executable) {
        Some(StartupInvalidation::executable_missing(executable))
    } else {
        None
    }
}

fn valid_unit_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 255
        && !token.starts_with('-')
        && token.contains('.')
        && token.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'_' | b'.' | b'@' | b'-')
        })
}

fn valid_timer_unit(unit: &str) -> bool {
    unit.ends_with(".timer") && unit.len() > ".timer".len() && valid_unit_token(unit)
}

fn is_timer_header(line: &str) -> bool {
    let upper = line.to_ascii_uppercase();
    upper.contains("NEXT") && upper.contains("UNIT") && upper.contains("ACTIVATES")
}

fn is_timer_summary(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.ends_with("timers listed.") || lower.ends_with("timers listed")
}

fn parse_timer_line(
    line: &str,
    scope: StartupScope,
    existing_targets: &BTreeSet<String>,
) -> Option<StartupExtensionRow> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let unit_index = tokens.iter().rposition(|token| token.ends_with(".timer"))?;
    let unit = tokens[unit_index];
    if !valid_timer_unit(unit) {
        return None;
    }
    let activates = tokens.get(unit_index + 1).copied();
    if let Some(activates) = activates
        && activates != "-"
        && !valid_unit_token(activates)
    {
        return None;
    }
    if tokens.get(unit_index + 2).is_some() {
        return None;
    }
    let activates_target = activates.filter(|token| *token != "-");
    let schedule_text = tokens[..unit_index].join(" ");
    let schedule = StartupSchedule::systemd_timer(
        (!schedule_text.is_empty()).then_some(schedule_text.as_str()),
        activates_target,
    );
    let invalidation = activates_target.and_then(|unit| {
        if existing_targets.contains(unit) {
            None
        } else {
            Some(StartupInvalidation::backing_unit_missing(unit))
        }
    });
    let id = bounded_id(&format!(
        "systemd-timer:{}:{}",
        startup_scope_token(scope),
        unit
    ));
    let identity = StartupExtensionIdentity::new(
        StartupExtensionKind::SystemdTimer,
        id,
        scope,
        bounded_locator(unit),
    );
    let mut row = StartupExtensionRow::new(identity, unit, schedule, StartupEnabledState::Unknown);
    row.invalidation = invalidation;
    Some(row)
}

/// Parse `systemctl list-timers` style fixture lines.
///
/// Header, summary, comment, and blank lines are ignored. Each valid line
/// yields a `SystemdTimer` row whose locator is the timer unit and whose
/// activated unit is checked against `existing_targets`. Enabled state is
/// `Unknown` because `list-timers` does not report unit enablement.
#[must_use]
pub fn parse_systemd_timers_fixture(
    input: &str,
    scope: StartupScope,
    existing_targets: &BTreeSet<String>,
) -> StartupExtensionSourceSnapshot {
    let (bounded, mut truncated) = bound_fixture(input);
    let mut rows = Vec::new();
    let mut malformed_lines = 0usize;
    for raw in bounded.lines() {
        let line = raw.trim();
        if line.is_empty()
            || line.starts_with('#')
            || is_timer_header(line)
            || is_timer_summary(line)
        {
            continue;
        }
        match parse_timer_line(line, scope, existing_targets) {
            Some(row) => {
                if rows.len() >= MAX_STARTUP_EXTENSION_ROWS {
                    truncated = true;
                    break;
                }
                rows.push(row);
            }
            None => malformed_lines += 1,
        }
    }
    StartupExtensionSourceSnapshot::from_parse(
        StartupExtensionKind::SystemdTimer,
        rows,
        malformed_lines,
        truncated,
    )
}

fn is_cron_env_line(line: &str) -> bool {
    let Some((name, _)) = line.split_once('=') else {
        return false;
    };
    !name.is_empty()
        && !name.chars().any(char::is_whitespace)
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn valid_cron_field(field: &str) -> bool {
    !field.is_empty()
        && field.len() <= 64
        && field.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(byte, b'*' | b'/' | b',' | b'-' | b'?' | b'#' | b'%')
        })
}

fn is_cron_nickname(token: &str) -> bool {
    matches!(
        token,
        "@reboot"
            | "@yearly"
            | "@annually"
            | "@monthly"
            | "@weekly"
            | "@daily"
            | "@midnight"
            | "@hourly"
    )
}

fn valid_cron_user(user: &str) -> bool {
    !user.is_empty()
        && user.len() <= 64
        && user
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn take_fields(line: &str, count: usize) -> Option<(Vec<&str>, &str)> {
    let mut fields = Vec::with_capacity(count);
    let mut rest = line;
    for _ in 0..count {
        rest = rest.trim_start();
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        if end == 0 {
            return None;
        }
        fields.push(&rest[..end]);
        rest = &rest[end..];
    }
    let command = rest.trim_start();
    if command.is_empty() {
        return None;
    }
    Some((fields, command))
}

fn parse_cron_line(
    line: &str,
    scope: StartupScope,
    owner: Option<&str>,
    existing_targets: &BTreeSet<String>,
) -> Option<StartupExtensionRow> {
    let system = scope == StartupScope::System;
    let (expression, command, line_user) = if line.starts_with('@') {
        let (nickname_fields, rest) = take_fields(line, 1)?;
        let nickname = nickname_fields[0];
        if !is_cron_nickname(nickname) {
            return None;
        }
        if system {
            let (user_fields, command) = take_fields(rest, 1)?;
            let user = user_fields[0];
            if !valid_cron_user(user) {
                return None;
            }
            (nickname.to_owned(), command, Some(user))
        } else {
            (nickname.to_owned(), rest, None)
        }
    } else {
        let field_count = if system { 6 } else { 5 };
        let (fields, command) = take_fields(line, field_count)?;
        if fields[..5].iter().any(|field| !valid_cron_field(field)) {
            return None;
        }
        if system && !valid_cron_user(fields[5]) {
            return None;
        }
        let expression = fields[..5].join(" ");
        let line_user = if system { Some(fields[5]) } else { None };
        (expression, command, line_user)
    };
    let command = command.trim();
    let executable = extract_executable(command);
    let invalidation = executable_invalidation(executable.as_deref(), existing_targets);
    let schedule = StartupSchedule::cron(&expression);
    let display_name = match executable.as_deref() {
        Some(executable) => Path::new(executable)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(executable),
        None => expression.as_str(),
    };
    let owner_user = line_user.or(owner);
    let owner_key = owner_user.unwrap_or("-");
    let hash = fnv1a64(&format!("{expression}\n{command}"));
    let id = bounded_id(&format!(
        "cron:{}:{owner_key}:{hash:016x}",
        startup_scope_token(scope)
    ));
    let locator = bounded_locator(&format!(
        "crontab:{}:{owner_key}",
        startup_scope_token(scope)
    ));
    let identity = StartupExtensionIdentity::new(StartupExtensionKind::CronJob, id, scope, locator);
    let mut row = StartupExtensionRow::new(
        identity,
        display_name,
        schedule,
        StartupEnabledState::Enabled,
    )
    .with_owner(StartupExtensionOwner::from_parts(owner_user, None, None));
    row.invalidation = invalidation;
    Some(row)
}

/// Parse a crontab text fixture.
///
/// Blank lines, `#` comments, and `NAME=value` environment lines are ignored.
/// `StartupScope::System` expects the system crontab user column; other scopes
/// use the user-crontab shape with `owner` as owner metadata. Uncommented cron
/// lines are enabled entries; commented lines are ignored per the fixture
/// contract. Executable paths are checked against `existing_targets`.
#[must_use]
pub fn parse_crontab_fixture(
    input: &str,
    scope: StartupScope,
    owner: Option<&str>,
    existing_targets: &BTreeSet<String>,
) -> StartupExtensionSourceSnapshot {
    let (bounded, mut truncated) = bound_fixture(input);
    let mut rows = Vec::new();
    let mut malformed_lines = 0usize;
    for raw in bounded.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || is_cron_env_line(line) {
            continue;
        }
        match parse_cron_line(line, scope, owner, existing_targets) {
            Some(row) => {
                if rows.len() >= MAX_STARTUP_EXTENSION_ROWS {
                    truncated = true;
                    break;
                }
                rows.push(row);
            }
            None => malformed_lines += 1,
        }
    }
    StartupExtensionSourceSnapshot::from_parse(
        StartupExtensionKind::CronJob,
        rows,
        malformed_lines,
        truncated,
    )
}

/// One XDG `.desktop` autostart fixture file supplied by a caller.
#[derive(Debug, Clone, Copy)]
pub struct XdgAutostartFixture<'a> {
    pub path: &'a str,
    pub text: &'a str,
    pub scope: StartupScope,
    pub owner: Option<&'a str>,
}

fn gnome_autostart_disabled(text: &str) -> bool {
    let mut in_entry = false;
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            in_entry = header.eq_ignore_ascii_case("Desktop Entry");
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("X-GNOME-Autostart-enabled")
            && value.trim().eq_ignore_ascii_case("false")
        {
            return true;
        }
    }
    false
}

fn parse_xdg_fixture(
    path: &str,
    text: &str,
    scope: StartupScope,
    owner: Option<&str>,
    existing_targets: &BTreeSet<String>,
) -> Option<StartupExtensionRow> {
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    let parsed = parse_desktop_entry(text);
    let name = parsed.name?;
    let exec = parsed.exec?;
    let hidden = parsed.hidden || gnome_autostart_disabled(text);
    let executable = extract_executable(&exec);
    let invalidation = executable_invalidation(executable.as_deref(), existing_targets);
    let file_name = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    let id = bounded_id(&format!(
        "xdg-autostart:{}:{}",
        startup_scope_token(scope),
        file_name
    ));
    let identity = StartupExtensionIdentity::new(
        StartupExtensionKind::XdgAutostart,
        id,
        scope,
        bounded_locator(path),
    );
    let enabled = if hidden {
        StartupEnabledState::Disabled
    } else {
        StartupEnabledState::Enabled
    };
    let mut row =
        StartupExtensionRow::new(identity, &name, StartupSchedule::LoginAutostart, enabled)
            .with_owner(StartupExtensionOwner::from_parts(owner, None, None));
    row.invalidation = invalidation;
    Some(row)
}

/// Parse a batch of XDG `.desktop` autostart fixture files.
///
/// Empty input or a fixture without a `[Desktop Entry]` name/Exec is typed:
/// no fixtures is `ObservedEmpty`, a file missing required fields counts as
/// malformed, and total input bytes/rows stay bounded. Executable paths are
/// checked against `existing_targets`; `Hidden=true`, `NoDisplay=true`, or
/// `X-GNOME-Autostart-enabled=false` yields `Disabled`.
#[must_use]
pub fn parse_xdg_autostart_fixtures(
    fixtures: &[XdgAutostartFixture<'_>],
    existing_targets: &BTreeSet<String>,
) -> StartupExtensionSourceSnapshot {
    let mut rows = Vec::new();
    let mut malformed_lines = 0usize;
    let mut truncated = false;
    let mut remaining_bytes = MAX_STARTUP_EXTENSION_FIXTURE_BYTES;
    for (index, fixture) in fixtures.iter().enumerate() {
        if rows.len() >= MAX_STARTUP_EXTENSION_ROWS {
            truncated = index < fixtures.len();
            break;
        }
        if remaining_bytes == 0 {
            truncated = true;
            break;
        }
        let text = if fixture.text.len() > remaining_bytes {
            truncated = true;
            let mut end = remaining_bytes;
            while end > 0 && !fixture.text.is_char_boundary(end) {
                end -= 1;
            }
            &fixture.text[..end]
        } else {
            fixture.text
        };
        remaining_bytes = remaining_bytes.saturating_sub(text.len());
        match parse_xdg_fixture(
            fixture.path,
            text,
            fixture.scope,
            fixture.owner,
            existing_targets,
        ) {
            Some(row) => rows.push(row),
            None => malformed_lines += 1,
        }
    }
    StartupExtensionSourceSnapshot::from_parse(
        StartupExtensionKind::XdgAutostart,
        rows,
        malformed_lines,
        truncated,
    )
}

/// Parse one XDG `.desktop` autostart fixture file.
#[must_use]
pub fn parse_xdg_autostart_fixture(
    path: &str,
    text: &str,
    scope: StartupScope,
    owner: Option<&str>,
    existing_targets: &BTreeSet<String>,
) -> StartupExtensionSourceSnapshot {
    parse_xdg_autostart_fixtures(
        &[XdgAutostartFixture {
            path,
            text,
            scope,
            owner,
        }],
        existing_targets,
    )
}

#[cfg(test)]
#[path = "../../../tests/headless/linux_engine_startup_extensions_tests.rs"]
mod tests;
