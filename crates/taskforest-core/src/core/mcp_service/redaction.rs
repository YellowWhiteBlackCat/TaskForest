//! Default-deny redaction for every MCP tool output (OPS-0910 / DIAG-0809).
//!
//! Tool payloads are sanitized before they are serialized into a response or
//! measured by the audit log. The policy reuses the shared diagnostic text
//! redactor ([`redact_diagnostic_text`]) and the diagnostic bundle path/IP
//! redactor, and additionally withholds process argument vectors, usernames,
//! host labels, MAC addresses and sensitive key/value pairs. Redaction is
//! fail-closed: an unexpected sanitizer error replaces the field with a fixed
//! placeholder instead of retaining raw text.

use std::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

use crate::core::diagnostics::{DiagnosticBundlePlan, DiagnosticSource};
use crate::core::on_demand_diagnostics::redact_diagnostic_text;
use crate::core::process_telemetry::is_sensitive_environment_key;

/// Maximum characters retained for one redacted text field.
pub const MAX_MCP_FIELD_CHARS: usize = 512;
/// Maximum characters inspected before redaction. Tail truncation cannot hide
/// the leading token of a sensitive value or path.
pub const MAX_MCP_REDACTION_INPUT_CHARS: usize = 4096;

/// Placeholder substituted for a withheld process argument vector.
pub const REDACTED_ARGS_PLACEHOLDER: &str = "<redacted-args>";
/// Placeholder substituted for a withheld username/owner field.
pub const REDACTED_USER_PLACEHOLDER: &str = "<redacted-user>";
/// Placeholder substituted for a withheld host label.
pub const REDACTED_HOST_PLACEHOLDER: &str = "<redacted-host>";
/// Placeholder substituted for a withheld MAC address.
pub const REDACTED_MAC_PLACEHOLDER: &str = "<redacted-mac>";
/// Placeholder substituted for a withheld IPv4 address.
pub const REDACTED_IPV4_PLACEHOLDER: &str = "<redacted-ipv4>";
/// Placeholder substituted for a withheld IPv6 address.
pub const REDACTED_IPV6_PLACEHOLDER: &str = "<redacted-ipv6>";
/// Placeholder substituted for a withheld secret value.
pub const REDACTED_SECRET_PLACEHOLDER: &str = "<redacted-secret>";
/// Fail-closed placeholder used when the shared sanitizer refuses a field.
pub const REDACTED_FAIL_CLOSED_PLACEHOLDER: &str = "<redacted>";

/// Redaction policy applied to every MCP tool result. Only the fully redacted
/// policy exists; there is no reveal or unredacted switch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpRedactionPolicy {
    #[default]
    DefaultExcludesSensitive,
}

impl McpRedactionPolicy {
    /// Sanitize one free-form text field and bound it to `max_chars`.
    #[must_use]
    pub fn sanitize_text(self, text: &str, max_chars: usize) -> String {
        let limit = max_chars.min(MAX_MCP_FIELD_CHARS);
        if limit == 0 || text.is_empty() {
            return String::new();
        }
        let prefix: String = text.chars().take(MAX_MCP_REDACTION_INPUT_CHARS).collect();
        let collapsed = redact_diagnostic_text(&prefix, usize::MAX);
        let keyed = mask_sensitive_tokens(&collapsed);
        let addressed = redact_address_tokens(&keyed);
        let located = redact_paths_and_ips(&addressed);
        let no_mac = redact_mac_tokens(&located);
        bound_chars(&no_mac, limit)
    }

    /// Withhold a process argument vector (command line) entirely.
    #[must_use]
    pub fn redact_process_arguments(self, raw: &str) -> String {
        if raw.trim().is_empty() {
            String::new()
        } else {
            REDACTED_ARGS_PLACEHOLDER.to_owned()
        }
    }

    /// Withhold an owner/username field entirely.
    #[must_use]
    pub fn redact_username(self, raw: &str) -> String {
        if raw.trim().is_empty() {
            String::new()
        } else {
            REDACTED_USER_PLACEHOLDER.to_owned()
        }
    }

    /// Withhold a host label entirely.
    #[must_use]
    pub fn redact_host(self, raw: &str) -> String {
        if raw.trim().is_empty() {
            String::new()
        } else {
            REDACTED_HOST_PLACEHOLDER.to_owned()
        }
    }
}

fn bound_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    if limit == 0 {
        return String::new();
    }
    if limit == 1 {
        return "…".to_owned();
    }
    let mut bounded: String = text.chars().take(limit - 1).collect();
    bounded.push('…');
    bounded
}

fn redact_paths_and_ips(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let sources = vec![DiagnosticSource {
        name: "mcp-field".to_owned(),
        contents: text.to_owned(),
    }];
    match DiagnosticBundlePlan::prepare(sources, std::iter::empty::<String>()) {
        Ok(plan) => plan.sanitized_contents("mcp-field").map_or_else(
            || REDACTED_FAIL_CLOSED_PLACEHOLDER.to_owned(),
            ToOwned::to_owned,
        ),
        Err(_) => REDACTED_FAIL_CLOSED_PLACEHOLDER.to_owned(),
    }
}

fn is_sensitive_field_key(key: &str) -> bool {
    let normalized = key
        .trim()
        .trim_matches(['"', '\''])
        .trim_start_matches('-')
        .to_ascii_lowercase()
        .replace(['-', '.'], "_");
    if normalized.is_empty() {
        return false;
    }
    if is_sensitive_environment_key(&normalized) {
        return true;
    }
    matches!(
        normalized.as_str(),
        "user"
            | "username"
            | "owner"
            | "login"
            | "path"
            | "file"
            | "args"
            | "argv"
            | "cmdline"
            | "command"
            | "ip"
            | "ipv4"
            | "ipv6"
            | "mac"
            | "host"
            | "hostname"
            | "bearer"
            | "password"
            | "passwd"
            | "ssid"
    ) || normalized.ends_with("_user")
        || normalized.ends_with("_owner")
        || normalized.ends_with("_path")
        || normalized.ends_with("_args")
        || normalized.ends_with("_host")
        || normalized.ends_with("_ip")
        || normalized.ends_with("_mac")
}

fn split_key_value(token: &str) -> Option<(&str, char, &str)> {
    let separator_index = token.find(['=', ':'])?;
    let separator = token.as_bytes()[separator_index] as char;
    let key = &token[..separator_index];
    let value = &token[separator_index + 1..];
    Some((key, separator, value))
}

fn mask_sensitive_tokens(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut redact_next = false;
    for (index, token) in text.split(' ').enumerate() {
        if index > 0 {
            output.push(' ');
        }
        if token.is_empty() {
            continue;
        }
        if redact_next {
            if token.eq_ignore_ascii_case("bearer") {
                output.push_str(token);
            } else {
                output.push_str(REDACTED_SECRET_PLACEHOLDER);
                redact_next = false;
            }
            continue;
        }
        if token.eq_ignore_ascii_case("bearer") {
            output.push_str(token);
            redact_next = true;
            continue;
        }
        match split_key_value(token) {
            Some((key, separator, value)) if is_sensitive_field_key(key) => {
                output.push_str(key);
                output.push(separator);
                if value.is_empty() {
                    redact_next = true;
                } else if value.eq_ignore_ascii_case("bearer") {
                    output.push_str(value);
                    redact_next = true;
                } else {
                    output.push_str(REDACTED_SECRET_PLACEHOLDER);
                }
            }
            _ => output.push_str(token),
        }
    }
    output
}

fn is_token_delimiter(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            ',' | ';' | '(' | ')' | '[' | ']' | '{' | '}' | '"' | '\''
        )
}

fn redact_address_tokens(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut start = None;
    for (index, character) in text.char_indices() {
        if is_token_delimiter(character) {
            if let Some(token_start) = start.take() {
                output.push_str(&redact_address_token(&text[token_start..index]));
            }
            output.push(character);
        } else if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(token_start) = start {
        output.push_str(&redact_address_token(&text[token_start..]));
    }
    output
}

fn redact_address_token(token: &str) -> String {
    if let Some((scheme, rest)) = token.split_once("://") {
        let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(host_end);
        let redacted = redact_authority(authority);
        return format!("{scheme}://{redacted}{tail}");
    }
    if token.parse::<Ipv4Addr>().is_ok() {
        return REDACTED_IPV4_PLACEHOLDER.to_owned();
    }
    match token.rsplit_once(':') {
        Some((host, port)) if host.parse::<Ipv4Addr>().is_ok() => {
            format!("{REDACTED_IPV4_PLACEHOLDER}:{port}")
        }
        _ => token.to_owned(),
    }
}

fn redact_authority(authority: &str) -> String {
    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((_, host_port)) => (true, host_port),
        None => (false, authority),
    };
    let redacted_host = redact_host_port(host_port);
    if userinfo {
        format!("{REDACTED_SECRET_PLACEHOLDER}@{redacted_host}")
    } else {
        redacted_host
    }
}

fn redact_host_port(host_port: &str) -> String {
    if let Some(rest) = host_port.strip_prefix('[')
        && let Some((host, port)) = rest.split_once(']')
    {
        if host.parse::<Ipv6Addr>().is_ok() {
            return format!("[{REDACTED_IPV6_PLACEHOLDER}]{port}");
        }
        return host_port.to_owned();
    }
    if host_port.parse::<Ipv4Addr>().is_ok() {
        return REDACTED_IPV4_PLACEHOLDER.to_owned();
    }
    match host_port.rsplit_once(':') {
        Some((host, port)) if host.parse::<Ipv4Addr>().is_ok() => {
            format!("{REDACTED_IPV4_PLACEHOLDER}:{port}")
        }
        _ => host_port.to_owned(),
    }
}

fn is_mac_token(token: &str) -> bool {
    let trimmed = token.trim_matches(|character: char| {
        !character.is_ascii_alphanumeric() && character != ':' && character != '-'
    });
    let separator = if trimmed.contains(':') {
        ':'
    } else if trimmed.contains('-') {
        '-'
    } else {
        return false;
    };
    let count = trimmed.split(separator).count();
    (count == 6 || count == 8)
        && trimmed.split(separator).all(|part| {
            part.len() == 2 && part.chars().all(|character| character.is_ascii_hexdigit())
        })
}

fn redact_mac_tokens(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut start = None;
    for (index, character) in text.char_indices() {
        if is_token_delimiter(character) {
            if let Some(token_start) = start.take() {
                let token = &text[token_start..index];
                if is_mac_token(token) {
                    output.push_str(REDACTED_MAC_PLACEHOLDER);
                } else {
                    output.push_str(token);
                }
            }
            output.push(character);
        } else if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(token_start) = start {
        let token = &text[token_start..];
        if is_mac_token(token) {
            output.push_str(REDACTED_MAC_PLACEHOLDER);
        } else {
            output.push_str(token);
        }
    }
    output
}
