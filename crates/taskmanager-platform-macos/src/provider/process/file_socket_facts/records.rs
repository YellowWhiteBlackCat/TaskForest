//! `proc_pidinfo`-style FD/vnode/socket fixture record parser.
//!
//! Records are pure key/value lines (`fd=3 vnode=REG path=...`,
//! `fd=7 socket inode=... family=... transport=... local=...`). Socket
//! descriptors appear in both the open-files and socket facts because one
//! FD record carries both views.

use taskforest_core::core::macos_process_facts::{
    MacosFactSourceKind, MacosFilePath, MacosOpenFileFact, MacosOpenFileKind,
    MacosProcessFactsBounds, MacosProcessIdentity, MacosSocketFact, MacosSourceSnapshot,
    sort_open_file_facts, sort_socket_facts,
};
use taskforest_core::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionEndpoint, ConnectionTransport, ProcessConnection,
};

use super::common::{
    bounded_input, classify_failure_fixture, failure_snapshot, infer_family, is_unspecified_token,
    parse_connection_state, parse_endpoint, parse_family_token, parse_path_value,
    parse_transport_token, parse_u64_token,
};

/// Combined open-files and socket facts parsed from a `proc_pidinfo` fixture.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ParsedProcPidinfoFacts {
    pub(crate) open_files: MacosSourceSnapshot<MacosOpenFileFact>,
    pub(crate) sockets: MacosSourceSnapshot<MacosSocketFact>,
}

pub(crate) fn parse_proc_pidinfo_records(
    input: &str,
    _identity: &MacosProcessIdentity,
    bounds: MacosProcessFactsBounds,
) -> ParsedProcPidinfoFacts {
    let bounds = bounds.hardened();
    let (bounded, input_truncated) = bounded_input(input, bounds.max_input_bytes);
    if let Some(outcome) = classify_failure_fixture(bounded) {
        return ParsedProcPidinfoFacts {
            open_files: failure_snapshot(MacosFactSourceKind::OpenFiles, outcome),
            sockets: failure_snapshot(MacosFactSourceKind::Sockets, outcome),
        };
    }
    let mut open_rows = Vec::new();
    let mut socket_rows = Vec::new();
    let mut malformed_lines = 0_usize;
    let mut open_truncated = input_truncated;
    let socket_truncated = input_truncated;
    for raw_line in bounded.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(parsed) = parse_proc_record_line(line, bounds.max_path_chars) else {
            malformed_lines += 1;
            continue;
        };
        if parsed.open_path_truncated {
            open_truncated = true;
        }
        if let Some(open) = parsed.open {
            open_rows.push(open);
        }
        if let Some(socket) = parsed.socket {
            socket_rows.push(socket);
        }
    }
    sort_open_file_facts(&mut open_rows);
    sort_socket_facts(&mut socket_rows);
    ParsedProcPidinfoFacts {
        open_files: MacosSourceSnapshot::from_parse(
            MacosFactSourceKind::OpenFiles,
            open_rows,
            bounds.max_open_files,
            malformed_lines,
            open_truncated,
        ),
        sockets: MacosSourceSnapshot::from_parse(
            MacosFactSourceKind::Sockets,
            socket_rows,
            bounds.max_sockets,
            malformed_lines,
            socket_truncated,
        ),
    }
}

fn classify_vnode_type(token: &str) -> MacosOpenFileKind {
    match token.trim().to_ascii_uppercase().as_str() {
        "REG" | "REGULAR" | "VREG" => MacosOpenFileKind::RegularFile,
        "DIR" | "DIRECTORY" | "VDIR" => MacosOpenFileKind::Directory,
        "CHR" | "CHRDEV" | "BLK" | "BLKDEV" | "VCHR" | "VBLK" => MacosOpenFileKind::Device,
        "FIFO" | "PIPE" | "VFIFO" => MacosOpenFileKind::Pipe,
        "SOCK" | "SOCKET" | "VSOCK" => MacosOpenFileKind::Socket,
        "LNK" | "SYMLINK" | "VLNK" => MacosOpenFileKind::Other,
        "" => MacosOpenFileKind::Unknown,
        _ => MacosOpenFileKind::Unknown,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProcRecordKind {
    Vnode,
    Socket,
    Pipe,
    Device,
    Other,
    Unknown,
}

impl ProcRecordKind {
    fn from_token(token: &str) -> Option<Self> {
        match token.trim().to_ascii_lowercase().as_str() {
            "vnode" => Some(Self::Vnode),
            "socket" => Some(Self::Socket),
            "pipe" => Some(Self::Pipe),
            "device" => Some(Self::Device),
            "other" => Some(Self::Other),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }
}

struct ParsedProcLine {
    open: Option<MacosOpenFileFact>,
    socket: Option<MacosSocketFact>,
    open_path_truncated: bool,
}

fn split_proc_path(line: &str) -> (&str, Option<&str>) {
    let bytes = line.as_bytes();
    for (index, _) in line.match_indices("path=") {
        if index == 0 || bytes[index - 1].is_ascii_whitespace() {
            let head = line[..index].trim_end();
            let value = line[index + 5..].trim();
            return (head, Some(value));
        }
    }
    (line, None)
}

fn parse_proc_record_line(line: &str, max_path_chars: usize) -> Option<ParsedProcLine> {
    let (head, path_value) = split_proc_path(line);
    let mut fd: Option<u32> = None;
    let mut record_kind: Option<ProcRecordKind> = None;
    let mut vnode_type: Option<&str> = None;
    let mut inode: Option<u64> = None;
    let mut family_token: Option<&str> = None;
    let mut transport_token: Option<&str> = None;
    let mut local_token: Option<&str> = None;
    let mut remote_token: Option<&str> = None;
    let mut state_token: Option<&str> = None;
    for token in head.split_whitespace() {
        let (key, value) = match token.split_once('=') {
            Some((key, value)) => (key, Some(value)),
            None => (token, None),
        };
        match key {
            "fd" => fd = Some(value?.parse::<u32>().ok()?),
            "vnode" => {
                record_kind = Some(ProcRecordKind::Vnode);
                if let Some(value) = value {
                    vnode_type = Some(value);
                }
            }
            "record" | "kind" | "type" => {
                record_kind = Some(ProcRecordKind::from_token(value?)?);
            }
            "vtype" | "vnode_type" => vnode_type = Some(value?),
            "socket" if value.is_none() => record_kind = Some(ProcRecordKind::Socket),
            "pipe" if value.is_none() => record_kind = Some(ProcRecordKind::Pipe),
            "device" if value.is_none() => record_kind = Some(ProcRecordKind::Device),
            "other" if value.is_none() => record_kind = Some(ProcRecordKind::Other),
            "unknown" if value.is_none() => record_kind = Some(ProcRecordKind::Unknown),
            "inode" | "socket_inode" => inode = Some(parse_u64_token(value?)?),
            "family" => family_token = Some(value?),
            "transport" | "proto" => transport_token = Some(value?),
            "local" => local_token = Some(value?),
            "remote" => remote_token = Some(value?),
            "state" => state_token = Some(value?),
            _ => return None,
        }
    }
    let fd = fd?;
    let record_kind = record_kind?;
    let open_kind = match record_kind {
        ProcRecordKind::Vnode => classify_vnode_type(vnode_type.unwrap_or("")),
        ProcRecordKind::Socket => MacosOpenFileKind::Socket,
        ProcRecordKind::Pipe => MacosOpenFileKind::Pipe,
        ProcRecordKind::Device => MacosOpenFileKind::Device,
        ProcRecordKind::Other => MacosOpenFileKind::Other,
        ProcRecordKind::Unknown => MacosOpenFileKind::Unknown,
    };
    let (path, deleted, open_path_truncated) = match path_value {
        Some(value) => parse_path_value(value, max_path_chars),
        None => (MacosFilePath::Unavailable, false, false),
    };
    let open = Some(MacosOpenFileFact {
        fd: Some(fd),
        descriptor: None,
        kind: open_kind,
        path,
        deleted,
        socket_inode: if matches!(record_kind, ProcRecordKind::Socket) {
            inode
        } else {
            None
        },
    });
    if record_kind != ProcRecordKind::Socket {
        return Some(ParsedProcLine {
            open,
            socket: None,
            open_path_truncated,
        });
    }
    let transport = parse_transport_token(transport_token?)?;
    let family_hint = match family_token {
        Some(token) => parse_family_token(token)?,
        None => ConnectionAddressFamily::Unspecified,
    };
    let local_token = local_token?;
    let local = parse_proc_endpoint(local_token, &transport, &family_hint)?;
    let remote = match remote_token {
        Some(token) if !is_unspecified_token(token) => {
            parse_proc_endpoint(token, &transport, &family_hint)?
        }
        _ => ConnectionEndpoint::Unspecified,
    };
    let state = parse_connection_state(state_token, &transport);
    let family = if matches!(family_hint, ConnectionAddressFamily::Unspecified) {
        infer_family(&local, &remote)
    } else {
        family_hint
    };
    let connection = ProcessConnection {
        transport,
        family,
        local,
        remote,
        state,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    };
    let socket = Some(MacosSocketFact {
        fd: Some(fd),
        socket_inode: inode,
        connection,
    });
    Some(ParsedProcLine {
        open,
        socket,
        open_path_truncated,
    })
}

fn parse_proc_endpoint(
    token: &str,
    transport: &ConnectionTransport,
    family: &ConnectionAddressFamily,
) -> Option<ConnectionEndpoint> {
    if matches!(transport, ConnectionTransport::Local) {
        if is_unspecified_token(token) {
            return Some(ConnectionEndpoint::Unspecified);
        }
        return Some(ConnectionEndpoint::Local {
            path: token.trim().to_owned(),
        });
    }
    parse_endpoint(token, family)
}
