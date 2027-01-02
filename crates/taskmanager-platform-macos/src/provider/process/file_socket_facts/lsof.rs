//! `lsof` fixture parsers for open files, sockets, and lock suffixes.
//!
//! The parsers are pure and bounded: they read fixture strings only, filter
//! rows to the requested process identity, and classify malformed lines and
//! failure fixtures into distinct typed outcomes.

use taskforest_core::core::macos_process_facts::{
    MacosFactSourceKind, MacosFileLockFact, MacosFileLockHolder, MacosFileLockKind, MacosFilePath,
    MacosOpenFileFact, MacosOpenFileKind, MacosProcessFactsBounds, MacosProcessIdentity,
    MacosSocketFact, MacosSourceSnapshot, sort_file_lock_facts, sort_open_file_facts,
    sort_socket_facts,
};
use taskforest_core::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionEndpoint, ConnectionTransport, ProcessConnection,
};

use super::common::{
    bounded_input, classify_failure_fixture, failure_snapshot, infer_family, is_unspecified_token,
    parse_connection_state, parse_endpoint, parse_local_endpoint, parse_path_value,
    parse_u64_token, split_trailing_state,
};

pub(crate) fn parse_lsof_open_files(
    input: &str,
    identity: &MacosProcessIdentity,
    bounds: MacosProcessFactsBounds,
) -> MacosSourceSnapshot<MacosOpenFileFact> {
    let kind = MacosFactSourceKind::OpenFiles;
    let bounds = bounds.hardened();
    let (bounded, input_truncated) = bounded_input(input, bounds.max_input_bytes);
    if let Some(outcome) = classify_failure_fixture(bounded) {
        return failure_snapshot(kind, outcome);
    }
    let mut rows = Vec::new();
    let mut malformed_lines = 0_usize;
    let mut truncated = input_truncated;
    for raw_line in bounded.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || is_lsof_header(line) {
            continue;
        }
        let Some(row) = parse_lsof_row(line) else {
            malformed_lines += 1;
            continue;
        };
        if row.pid != identity.pid {
            malformed_lines += 1;
            continue;
        }
        let Some(fd_token) = parse_fd_token(row.fd_token) else {
            malformed_lines += 1;
            continue;
        };
        let file_kind = classify_lsof_open_file_type(row.file_type);
        let (path, deleted, path_truncated) = if file_kind.is_socket() {
            (MacosFilePath::Unavailable, false, false)
        } else {
            parse_path_value(row.name, bounds.max_path_chars)
        };
        if path_truncated {
            truncated = true;
        }
        rows.push(MacosOpenFileFact {
            fd: fd_token.fd,
            descriptor: fd_token.descriptor,
            kind: file_kind,
            path,
            deleted,
            socket_inode: file_kind
                .is_socket()
                .then(|| parse_u64_token(row.node))
                .flatten(),
        });
    }
    sort_open_file_facts(&mut rows);
    MacosSourceSnapshot::from_parse(
        kind,
        rows,
        bounds.max_open_files,
        malformed_lines,
        truncated,
    )
}

/// Parse `lsof` lock suffix rows into typed file-lock facts.
pub(crate) fn parse_lsof_locks(
    input: &str,
    identity: &MacosProcessIdentity,
    bounds: MacosProcessFactsBounds,
) -> MacosSourceSnapshot<MacosFileLockFact> {
    let kind = MacosFactSourceKind::Locks;
    let bounds = bounds.hardened();
    let (bounded, input_truncated) = bounded_input(input, bounds.max_input_bytes);
    if let Some(outcome) = classify_failure_fixture(bounded) {
        return failure_snapshot(kind, outcome);
    }
    let mut rows = Vec::new();
    let mut malformed_lines = 0_usize;
    let mut truncated = input_truncated;
    for raw_line in bounded.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || is_lsof_header(line) {
            continue;
        }
        let Some(row) = parse_lsof_row(line) else {
            malformed_lines += 1;
            continue;
        };
        if row.pid != identity.pid {
            malformed_lines += 1;
            continue;
        }
        let Some(fd_token) = parse_fd_token(row.fd_token) else {
            malformed_lines += 1;
            continue;
        };
        let Some(lock_kind) = fd_token.lock else {
            continue;
        };
        let (path, _, path_truncated) = parse_path_value(row.name, bounds.max_path_chars);
        if path_truncated {
            truncated = true;
        }
        rows.push(MacosFileLockFact {
            path,
            kind: lock_kind,
            holder: Some(MacosFileLockHolder::from_identity(identity)),
            fd: fd_token.fd,
            lock_id: parse_u64_token(row.node).map(|inode| format!("inode:{inode}")),
            start: None,
            end: None,
        });
    }
    sort_file_lock_facts(&mut rows);
    MacosSourceSnapshot::from_parse(kind, rows, bounds.max_locks, malformed_lines, truncated)
}

/// Parse an `lsof -nP -i` network fixture, attributing only rows owned by `identity.pid`.
pub(crate) fn parse_lsof_network_connections(
    input: &str,
    identity: &MacosProcessIdentity,
    bounds: MacosProcessFactsBounds,
) -> MacosSourceSnapshot<MacosSocketFact> {
    let kind = MacosFactSourceKind::Sockets;
    let bounds = bounds.hardened();
    let (bounded, input_truncated) = bounded_input(input, bounds.max_input_bytes);
    if let Some(outcome) = classify_failure_fixture(bounded) {
        return failure_snapshot(kind, outcome);
    }
    let mut rows = Vec::new();
    let mut malformed_lines = 0_usize;
    let truncated = input_truncated;
    for raw_line in bounded.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || is_lsof_header(line) {
            continue;
        }
        let Some(row) = parse_lsof_row(line) else {
            malformed_lines += 1;
            continue;
        };
        if row.pid != identity.pid {
            continue;
        }
        let Some(fd_token) = parse_fd_token(row.fd_token) else {
            malformed_lines += 1;
            continue;
        };
        let Some(connection) = parse_lsof_connection(row.file_type, row.name) else {
            malformed_lines += 1;
            continue;
        };
        rows.push(MacosSocketFact {
            fd: fd_token.fd,
            socket_inode: parse_u64_token(row.node),
            connection,
        });
    }
    sort_socket_facts(&mut rows);
    MacosSourceSnapshot::from_parse(kind, rows, bounds.max_sockets, malformed_lines, truncated)
}

/// Parse a `proc_pidinfo`-style FD/vnode/socket record fixture.
struct LsofRow<'a> {
    pid: u32,
    fd_token: &'a str,
    file_type: &'a str,
    node: &'a str,
    name: &'a str,
}

fn is_lsof_header(line: &str) -> bool {
    let mut parts = line.split_whitespace();
    matches!(parts.next(), Some("COMMAND")) && matches!(parts.next(), Some("PID"))
}

fn parse_lsof_row(line: &str) -> Option<LsofRow<'_>> {
    let mut fields: Vec<&str> = Vec::with_capacity(8);
    let mut rest = line;
    for _ in 0..8 {
        rest = rest.trim_start();
        if rest.is_empty() {
            return None;
        }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        fields.push(&rest[..end]);
        rest = &rest[end..];
    }
    let name = rest.trim();
    if name.is_empty() {
        return None;
    }
    let pid = fields[1].parse::<u32>().ok()?;
    Some(LsofRow {
        pid,
        fd_token: fields[3],
        file_type: fields[4],
        node: fields[7],
        name,
    })
}

struct ParsedFdToken {
    fd: Option<u32>,
    descriptor: Option<String>,
    lock: Option<MacosFileLockKind>,
}

fn parse_fd_token(token: &str) -> Option<ParsedFdToken> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    let digit_end = token
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(token.len());
    if digit_end == 0 {
        if !token
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'))
        {
            return None;
        }
        return Some(ParsedFdToken {
            fd: None,
            descriptor: Some(token.to_owned()),
            lock: None,
        });
    }
    let fd = token[..digit_end].parse::<u32>().ok()?;
    let rest = &token[digit_end..];
    let lock = parse_fd_suffix(rest)?;
    Some(ParsedFdToken {
        fd: Some(fd),
        descriptor: None,
        lock,
    })
}

fn parse_fd_suffix(rest: &str) -> Option<Option<MacosFileLockKind>> {
    if rest.is_empty() {
        return Some(None);
    }
    if let Some(stripped) = rest.strip_prefix(':') {
        return parse_lock_token(stripped).map(Some);
    }
    let mut characters = rest.chars();
    let first = characters.next()?;
    if matches!(first, 'r' | 'w' | 'u' | 'R' | 'W' | 'U') {
        let leftover = characters.as_str();
        if leftover.is_empty() {
            return Some(None);
        }
        return parse_lock_token(leftover).map(Some);
    }
    parse_lock_token(rest).map(Some)
}

fn parse_lock_token(token: &str) -> Option<MacosFileLockKind> {
    let token = token.trim().strip_prefix(':').unwrap_or(token.trim());
    if token.is_empty() {
        return None;
    }
    if token.eq_ignore_ascii_case("LOCK") {
        return Some(MacosFileLockKind::WholeFile);
    }
    MacosFileLockKind::from_lsof_suffix(token)
}

fn classify_lsof_open_file_type(token: &str) -> MacosOpenFileKind {
    match token.trim().to_ascii_uppercase().as_str() {
        "REG" => MacosOpenFileKind::RegularFile,
        "DIR" => MacosOpenFileKind::Directory,
        "CHR" | "BLK" => MacosOpenFileKind::Device,
        "FIFO" | "PIPE" => MacosOpenFileKind::Pipe,
        "IPV4" | "IPV6" | "SOCK" | "TCP" | "UDP" | "UNIX" => MacosOpenFileKind::Socket,
        "KQUEUE" | "PSXSEM" | "PSXSHM" => MacosOpenFileKind::Other,
        _ => MacosOpenFileKind::Unknown,
    }
}

fn parse_lsof_connection(file_type: &str, name: &str) -> Option<ProcessConnection> {
    let (body, state_token) = split_trailing_state(name);
    let upper_type = file_type.trim().to_ascii_uppercase();
    if upper_type == "UNIX" {
        return parse_unix_connection(body, state_token);
    }
    let first = body.split_whitespace().next()?;
    let first_upper = first.to_ascii_uppercase();
    let (transport, endpoint_text) = match first_upper.as_str() {
        "TCP" => (ConnectionTransport::Tcp, body[first.len()..].trim()),
        "UDP" => (ConnectionTransport::Udp, body[first.len()..].trim()),
        "SCTP" => (ConnectionTransport::Sctp, body[first.len()..].trim()),
        "UNIX" => return parse_unix_connection(body[first.len()..].trim(), state_token),
        _ => {
            let transport = match upper_type.as_str() {
                "TCP" => ConnectionTransport::Tcp,
                "UDP" => ConnectionTransport::Udp,
                _ => return None,
            };
            (transport, body)
        }
    };
    if endpoint_text.is_empty() {
        return None;
    }
    let family_hint = match upper_type.as_str() {
        "IPV4" => ConnectionAddressFamily::Ipv4,
        "IPV6" => ConnectionAddressFamily::Ipv6,
        _ => ConnectionAddressFamily::Unspecified,
    };
    let (local_token, remote_token) = match endpoint_text.split_once("->") {
        Some((local, remote)) => (local.trim(), Some(remote.trim())),
        None => (endpoint_text.trim(), None),
    };
    let local = parse_endpoint(local_token, &family_hint)?;
    if matches!(local, ConnectionEndpoint::Unspecified) {
        return None;
    }
    let remote = match remote_token {
        Some(token) if !is_unspecified_token(token) => parse_endpoint(token, &family_hint)?,
        _ => ConnectionEndpoint::Unspecified,
    };
    let family = if matches!(family_hint, ConnectionAddressFamily::Unspecified) {
        infer_family(&local, &remote)
    } else {
        family_hint
    };
    let state = parse_connection_state(state_token, &transport);
    Some(ProcessConnection {
        transport,
        family,
        local,
        remote,
        state,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    })
}

fn parse_unix_connection(body: &str, state_token: Option<&str>) -> Option<ProcessConnection> {
    let text = body.trim();
    let endpoint_text = match text.split_once(char::is_whitespace) {
        Some((first, rest)) if first.eq_ignore_ascii_case("unix") => rest.trim(),
        _ => text,
    };
    if endpoint_text.is_empty() {
        return None;
    }
    let (local_text, remote_text) = match endpoint_text.split_once("->") {
        Some((local, remote)) => (local.trim(), Some(remote.trim())),
        None => (endpoint_text, None),
    };
    let local = parse_local_endpoint(local_text);
    let remote = match remote_text {
        Some(remote) => parse_local_endpoint(remote),
        None => ConnectionEndpoint::Unspecified,
    };
    if matches!(local, ConnectionEndpoint::Unspecified)
        && matches!(remote, ConnectionEndpoint::Unspecified)
    {
        return None;
    }
    let transport = ConnectionTransport::Local;
    let state = parse_connection_state(state_token, &transport);
    Some(ProcessConnection {
        transport,
        family: ConnectionAddressFamily::Local,
        local,
        remote,
        state,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    })
}
