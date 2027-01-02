//! Shared bounded parsing helpers for the macOS fixture parsers.
//!
//! These helpers bound input bytes/path characters, classify typed failure
//! fixtures, and parse shared endpoint/state/transport tokens. They perform no
//! I/O and never spawn a command.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use taskforest_core::core::macos_process_facts::{
    MacosFactSourceKind, MacosFilePath, MacosSourceOutcome, MacosSourceSnapshot,
};
use taskforest_core::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionEndpoint, ConnectionState, ConnectionTransport,
};

pub(super) fn bounded_input(input: &str, max_bytes: usize) -> (&str, bool) {
    if input.len() <= max_bytes {
        return (input, false);
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    let slice = &input[..end];
    let complete = match slice.rfind('\n') {
        Some(index) => &slice[..=index],
        None => "",
    };
    (complete, true)
}

pub(super) fn bound_text(value: &str, max_chars: usize) -> (String, bool) {
    if value.chars().count() <= max_chars {
        (value.to_owned(), false)
    } else {
        (value.chars().take(max_chars).collect(), true)
    }
}

pub(super) fn classify_failure_fixture(input: &str) -> Option<MacosSourceOutcome> {
    for raw_line in input.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        let is_diagnostic = lower.starts_with("lsof:")
            || lower.starts_with("error ")
            || lower.starts_with("error=")
            || lower.starts_with("error:");
        if !is_diagnostic {
            continue;
        }
        if lower.contains("system_process_restricted")
            || lower.contains("system process")
            || lower.contains("protected process")
        {
            return Some(MacosSourceOutcome::SystemProcessRestricted);
        }
        if lower.contains("permission_denied")
            || lower.contains("permission denied")
            || lower.contains("operation not permitted")
            || lower.contains("not permitted")
        {
            return Some(MacosSourceOutcome::PermissionDenied);
        }
        if lower.contains("unsupported") {
            return Some(MacosSourceOutcome::Unsupported);
        }
        if lower.contains("malformed") {
            return Some(MacosSourceOutcome::Malformed);
        }
    }
    None
}

pub(super) fn failure_snapshot<T>(
    kind: MacosFactSourceKind,
    outcome: MacosSourceOutcome,
) -> MacosSourceSnapshot<T> {
    match outcome {
        MacosSourceOutcome::PermissionDenied => MacosSourceSnapshot::permission_denied(kind),
        MacosSourceOutcome::SystemProcessRestricted => {
            MacosSourceSnapshot::system_process_restricted(kind)
        }
        MacosSourceOutcome::Unsupported => MacosSourceSnapshot::unsupported(kind),
        MacosSourceOutcome::Malformed
        | MacosSourceOutcome::Observed
        | MacosSourceOutcome::ObservedEmpty
        | MacosSourceOutcome::Partial => MacosSourceSnapshot::malformed(kind, 1),
    }
}

pub(super) fn parse_path_value(value: &str, max_chars: usize) -> (MacosFilePath, bool, bool) {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed == "-"
        || trimmed == "???"
        || trimmed.eq_ignore_ascii_case("unknown")
    {
        return (MacosFilePath::Unavailable, false, false);
    }
    if trimmed.contains("<redacted>")
        || trimmed.eq_ignore_ascii_case("redacted")
        || trimmed == "(redacted)"
    {
        return (MacosFilePath::Redacted, false, false);
    }
    let deleted = trimmed.ends_with(" (deleted)");
    let (bounded, truncated) = bound_text(trimmed, max_chars);
    (MacosFilePath::Observed(bounded), deleted, truncated)
}

pub(super) fn parse_u64_token(token: &str) -> Option<u64> {
    let token = token.trim();
    if let Some(hex) = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).ok()
    } else {
        token.parse::<u64>().ok()
    }
}

pub(super) fn split_trailing_state(name: &str) -> (&str, Option<&str>) {
    let trimmed = name.trim();
    if let Some(stripped) = trimmed.strip_suffix(')')
        && let Some(open) = stripped.rfind('(')
    {
        let state = stripped[open + 1..].trim();
        let body = stripped[..open].trim_end();
        if !state.is_empty() && !body.is_empty() {
            return (body, Some(state));
        }
    }
    (trimmed, None)
}

pub(super) fn parse_local_endpoint(token: &str) -> ConnectionEndpoint {
    let token = token.trim();
    if token.is_empty() || token == "-" || token == "*" {
        ConnectionEndpoint::Unspecified
    } else {
        ConnectionEndpoint::Local {
            path: token.to_owned(),
        }
    }
}

pub(super) fn parse_connection_state(
    token: Option<&str>,
    transport: &ConnectionTransport,
) -> ConnectionState {
    let Some(token) = token else {
        return match transport {
            ConnectionTransport::Udp | ConnectionTransport::Local => ConnectionState::Unconnected,
            _ => ConnectionState::Unknown,
        };
    };
    let normalized = token.trim().to_ascii_uppercase().replace('-', "_");
    match normalized.as_str() {
        "ESTABLISHED" | "CONNECTED" => ConnectionState::Established,
        "SYN_SENT" => ConnectionState::SynSent,
        "SYN_RECEIVED" | "SYN_RCVD" | "SYN_RECV" => ConnectionState::SynReceived,
        "FIN_WAIT_1" | "FIN_WAIT1" => ConnectionState::FinWait1,
        "FIN_WAIT_2" | "FIN_WAIT2" => ConnectionState::FinWait2,
        "TIME_WAIT" => ConnectionState::TimeWait,
        "CLOSED" => ConnectionState::Closed,
        "CLOSE_WAIT" => ConnectionState::CloseWait,
        "LAST_ACK" => ConnectionState::LastAck,
        "LISTEN" | "LISTENING" => ConnectionState::Listen,
        "CLOSING" => ConnectionState::Closing,
        "UNCONNECTED" => ConnectionState::Unconnected,
        "UNKNOWN" => ConnectionState::Unknown,
        _ => ConnectionState::Unknown,
    }
}

pub(super) fn is_unspecified_token(token: &str) -> bool {
    let token = token.trim();
    token.is_empty()
        || token == "-"
        || token == "*:*"
        || token.eq_ignore_ascii_case("unspecified")
        || token.eq_ignore_ascii_case("none")
}

pub(super) fn parse_endpoint(
    token: &str,
    family: &ConnectionAddressFamily,
) -> Option<ConnectionEndpoint> {
    let token = token.trim();
    if token.is_empty() || is_unspecified_token(token) {
        return Some(ConnectionEndpoint::Unspecified);
    }
    if token == "*" {
        return Some(ConnectionEndpoint::Opaque {
            value: "*".to_owned(),
        });
    }
    if let Some(rest) = token.strip_prefix('*') {
        let port = rest.strip_prefix(':')?.parse::<u16>().ok()?;
        let address = match family {
            ConnectionAddressFamily::Ipv6 => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            _ => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        };
        return Some(ConnectionEndpoint::Ip(SocketAddr::new(address, port)));
    }
    if let Some(rest) = token.strip_prefix('[') {
        let (address, port_part) = rest.split_once(']')?;
        let port = port_part.strip_prefix(':')?.parse::<u16>().ok()?;
        let address = address.split('%').next().unwrap_or(address);
        let ip: IpAddr = address.parse().ok()?;
        if !family_accepts_ip(family, ip) {
            return None;
        }
        return Some(ConnectionEndpoint::Ip(SocketAddr::new(ip, port)));
    }
    if let Ok(address) = token.parse::<SocketAddr>() {
        if !family_accepts_ip(family, address.ip()) {
            return None;
        }
        return Some(ConnectionEndpoint::Ip(address));
    }
    if matches!(
        family,
        ConnectionAddressFamily::Ipv6 | ConnectionAddressFamily::Unspecified
    ) && let Some((address, port)) = token.rsplit_once(':')
    {
        let port = port.parse::<u16>().ok()?;
        let address = address.split('%').next().unwrap_or(address);
        let ip: IpAddr = address.parse().ok()?;
        if ip.is_ipv6() && family_accepts_ip(family, ip) {
            return Some(ConnectionEndpoint::Ip(SocketAddr::new(ip, port)));
        }
    }
    None
}

pub(super) fn family_accepts_ip(family: &ConnectionAddressFamily, ip: IpAddr) -> bool {
    match family {
        ConnectionAddressFamily::Ipv4 => ip.is_ipv4(),
        ConnectionAddressFamily::Ipv6 => ip.is_ipv6(),
        _ => true,
    }
}

pub(super) fn infer_family(
    local: &ConnectionEndpoint,
    remote: &ConnectionEndpoint,
) -> ConnectionAddressFamily {
    for endpoint in [local, remote] {
        if let ConnectionEndpoint::Ip(address) = endpoint {
            return match address {
                SocketAddr::V4(_) => ConnectionAddressFamily::Ipv4,
                SocketAddr::V6(_) => ConnectionAddressFamily::Ipv6,
            };
        }
    }
    if matches!(local, ConnectionEndpoint::Local { .. })
        || matches!(remote, ConnectionEndpoint::Local { .. })
    {
        return ConnectionAddressFamily::Local;
    }
    ConnectionAddressFamily::Unspecified
}

pub(super) fn parse_transport_token(token: &str) -> Option<ConnectionTransport> {
    let token = token.trim().to_ascii_lowercase();
    match token.as_str() {
        "" => None,
        "tcp" | "tcp4" | "tcp6" => Some(ConnectionTransport::Tcp),
        "udp" | "udp4" | "udp6" => Some(ConnectionTransport::Udp),
        "sctp" => Some(ConnectionTransport::Sctp),
        "local" | "unix" => Some(ConnectionTransport::Local),
        _ => Some(ConnectionTransport::Other(token)),
    }
}

pub(super) fn parse_family_token(token: &str) -> Option<ConnectionAddressFamily> {
    let token = token.trim().to_ascii_lowercase();
    match token.as_str() {
        "ipv4" | "v4" | "inet" => Some(ConnectionAddressFamily::Ipv4),
        "ipv6" | "v6" | "inet6" => Some(ConnectionAddressFamily::Ipv6),
        "local" | "unix" => Some(ConnectionAddressFamily::Local),
        "unspecified" | "unknown" | "" => Some(ConnectionAddressFamily::Unspecified),
        _ => Some(ConnectionAddressFamily::Other(token)),
    }
}
