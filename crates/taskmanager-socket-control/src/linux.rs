//! Linux netlink `SOCK_DIAG`/`SOCK_DESTROY` implementation and exact live
//! revalidation for one controlled TCP disconnect.
//!
//! The request/response wire format is written with plain byte encoding so
//! this crate stays safe Rust: `nlmsghdr` (16 bytes) + `inet_diag_req_v2`
//! (56 bytes) for requests, `inet_diag_msg` (72 bytes) for dump entries.
//! Socket id blocks returned by the kernel are reused verbatim in the destroy
//! request, preserving the kernel cookie that pins the exact socket instance.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};

use nix::errno::Errno;
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
use nix::sys::socket::{
    AddressFamily, MsgFlags, NetlinkAddr, SockFlag, SockProtocol, SockType, recv, sendto, socket,
};
use taskforest_core::{
    ConnectionState, FailureKind, TcpConnectionTuple, TcpDisconnectCommand,
    tcp_state_is_disconnectable,
};

use crate::procfs::{parse_proc_stat_start_token, parse_socket_inode_target};

const NLMSG_HDR_LEN: usize = 16;
const INET_DIAG_REQ_V2_LEN: usize = 56;
const INET_DIAG_MSG_LEN: usize = 72;
const INET_DIAG_SOCKID_LEN: usize = 48;
const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;
const NLM_F_REQUEST: u16 = 0x01;
const NLM_F_ACK: u16 = 0x04;
const NLM_F_DUMP: u16 = 0x300;
const SOCK_DIAG_BY_FAMILY: u16 = 20;
const SOCK_DESTROY: u16 = 21;
const AF_INET: u8 = 2;
const AF_INET6: u8 = 10;
const IPPROTO_TCP: u8 = 6;
const RECV_BUFFER_LEN: usize = 65_536;
const NETLINK_TIMEOUT_MS: u16 = 1_000;
const DUMP_SEQUENCE: u32 = 1;
const DESTROY_SEQUENCE: u32 = 2;

/// One live TCP socket exactly matching the confirmed four-tuple.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LiveTcpSocket {
    family: u8,
    /// Raw kernel `inet_diag_sockid` block reused verbatim in `SOCK_DESTROY`.
    sockid: [u8; INET_DIAG_SOCKID_LEN],
    state: ConnectionState,
    inode: u64,
}

/// Execute one validated controlled TCP disconnect.
///
/// Revalidates process identity, socket ownership, the exact four-tuple, and
/// the confirmed connection state against the live kernel/procfs state, then
/// sends one cookie-pinned `SOCK_DESTROY`. The caller has already validated
/// the request/confirmation/audit against a snapshot; this function is the
/// last fail-closed boundary immediately before the destructive syscall.
pub fn disconnect_tcp(command: &TcpDisconnectCommand) -> Result<(), FailureKind> {
    let live = verify_live_target(command)?;
    destroy_socket(&live)
}

fn verify_live_target(command: &TcpDisconnectCommand) -> Result<LiveTcpSocket, FailureKind> {
    let pid = command.target.process.pid();
    let expected_token = command.target.process.start_token();
    let tuple = command.target.connection;

    let first_token = read_proc_start_token(pid)?;
    if first_token != expected_token {
        return Err(FailureKind::IdentityChanged);
    }
    let owned_inodes = read_owned_socket_inodes(pid)?;
    let second_token = read_proc_start_token(pid)?;
    if second_token != expected_token {
        return Err(FailureKind::IdentityChanged);
    }

    let family = family_byte(tuple)?;
    let matches = query_exact_tcp(family, tuple)?;
    if matches.is_empty() {
        return Err(FailureKind::IdentityChanged);
    }
    if matches.len() > 1 {
        return Err(FailureKind::Rejected);
    }
    let Some(live) = matches.into_iter().next() else {
        return Err(FailureKind::Rejected);
    };
    if live.state != command.observed_state {
        return Err(FailureKind::IdentityChanged);
    }
    if !tcp_state_is_disconnectable(live.state) {
        return Err(FailureKind::Rejected);
    }
    if live.inode == 0 || !owned_inodes.contains(&live.inode) {
        return Err(FailureKind::IdentityChanged);
    }
    Ok(live)
}

fn family_byte(tuple: TcpConnectionTuple) -> Result<u8, FailureKind> {
    match (tuple.local, tuple.remote) {
        (SocketAddr::V4(_), SocketAddr::V4(_)) => Ok(AF_INET),
        (SocketAddr::V6(_), SocketAddr::V6(_)) => Ok(AF_INET6),
        _ => Err(FailureKind::Rejected),
    }
}

fn read_proc_start_token(pid: u32) -> Result<u64, FailureKind> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).map_err(map_proc_io)?;
    parse_proc_stat_start_token(&text).ok_or(FailureKind::ProviderFault)
}

fn read_owned_socket_inodes(pid: u32) -> Result<BTreeSet<u64>, FailureKind> {
    let entries = fs::read_dir(format!("/proc/{pid}/fd")).map_err(map_proc_io)?;
    let mut inodes = BTreeSet::new();
    for entry in entries {
        let entry = entry.map_err(map_proc_io)?;
        let Ok(target) = fs::read_link(entry.path()) else {
            continue;
        };
        if let Some(inode) = parse_socket_inode_target(&target.to_string_lossy()) {
            inodes.insert(inode);
        }
    }
    Ok(inodes)
}

fn map_proc_io(error: io::Error) -> FailureKind {
    match error.kind() {
        io::ErrorKind::NotFound => FailureKind::IdentityChanged,
        io::ErrorKind::PermissionDenied => FailureKind::PermissionDenied,
        _ => FailureKind::TemporarilyUnavailable,
    }
}

fn open_diag_socket() -> Result<OwnedFd, FailureKind> {
    socket(
        AddressFamily::Netlink,
        SockType::Raw,
        SockFlag::SOCK_CLOEXEC,
        SockProtocol::NetlinkSockDiag,
    )
    .map_err(errno_to_failure)
}

fn build_request(
    message_type: u16,
    flags: u16,
    sequence: u32,
    family: u8,
    states: u32,
    sockid: Option<&[u8; INET_DIAG_SOCKID_LEN]>,
) -> Vec<u8> {
    let total_len = NLMSG_HDR_LEN + INET_DIAG_REQ_V2_LEN;
    let mut request = vec![0u8; total_len];
    request[0..4].copy_from_slice(&(total_len as u32).to_ne_bytes());
    request[4..6].copy_from_slice(&message_type.to_ne_bytes());
    request[6..8].copy_from_slice(&flags.to_ne_bytes());
    request[8..12].copy_from_slice(&sequence.to_ne_bytes());
    let body = &mut request[NLMSG_HDR_LEN..];
    body[0] = family;
    body[1] = IPPROTO_TCP;
    body[4..8].copy_from_slice(&states.to_ne_bytes());
    if let Some(id) = sockid {
        body[8..8 + INET_DIAG_SOCKID_LEN].copy_from_slice(id);
    }
    request
}

fn send_request(fd: &OwnedFd, request: &[u8]) -> Result<(), FailureKind> {
    let kernel = NetlinkAddr::new(0, 0);
    let sent =
        sendto(fd.as_raw_fd(), request, &kernel, MsgFlags::empty()).map_err(errno_to_failure)?;
    if sent != request.len() {
        return Err(FailureKind::ProviderFault);
    }
    Ok(())
}

fn recv_with_timeout(fd: &OwnedFd, buffer: &mut [u8]) -> Result<usize, FailureKind> {
    let mut descriptors = [PollFd::new(fd.as_fd(), PollFlags::POLLIN)];
    let ready =
        poll(&mut descriptors, PollTimeout::from(NETLINK_TIMEOUT_MS)).map_err(errno_to_failure)?;
    if ready == 0 {
        return Err(FailureKind::TimedOut);
    }
    recv(fd.as_raw_fd(), buffer, MsgFlags::empty()).map_err(errno_to_failure)
}

fn query_exact_tcp(
    family: u8,
    tuple: TcpConnectionTuple,
) -> Result<Vec<LiveTcpSocket>, FailureKind> {
    let fd = open_diag_socket()?;
    let request = build_request(
        SOCK_DIAG_BY_FAMILY,
        NLM_F_REQUEST | NLM_F_DUMP,
        DUMP_SEQUENCE,
        family,
        u32::MAX,
        None,
    );
    send_request(&fd, &request)?;
    let mut matches = Vec::new();
    let mut buffer = vec![0u8; RECV_BUFFER_LEN];
    loop {
        let received = recv_with_timeout(&fd, &mut buffer)?;
        if received == 0 {
            return Err(FailureKind::TemporarilyUnavailable);
        }
        let mut offset = 0;
        let mut done = false;
        while offset + NLMSG_HDR_LEN <= received {
            let header = &buffer[offset..offset + NLMSG_HDR_LEN];
            let message_len =
                u32::from_ne_bytes([header[0], header[1], header[2], header[3]]) as usize;
            if message_len < NLMSG_HDR_LEN || offset + message_len > received {
                return Err(FailureKind::ProviderFault);
            }
            let message_type = u16::from_ne_bytes([header[4], header[5]]);
            let payload = &buffer[offset + NLMSG_HDR_LEN..offset + message_len];
            match message_type {
                NLMSG_ERROR => {
                    let code = parse_ack_error(payload)?;
                    if code != 0 {
                        return Err(map_query_errno(code));
                    }
                    done = true;
                }
                NLMSG_DONE => {
                    if let Some(code) = parse_done_error(payload)
                        && code != 0
                    {
                        return Err(map_query_errno(code));
                    }
                    done = true;
                }
                SOCK_DIAG_BY_FAMILY => {
                    if let Some(found) = parse_diag_message(payload, family, tuple)? {
                        matches.push(found);
                    }
                }
                _ => {}
            }
            offset += align4(message_len);
            if done {
                break;
            }
        }
        if done {
            break;
        }
    }
    Ok(matches)
}

fn destroy_socket(socket: &LiveTcpSocket) -> Result<(), FailureKind> {
    let fd = open_diag_socket()?;
    let request = build_request(
        SOCK_DESTROY,
        NLM_F_REQUEST | NLM_F_ACK,
        DESTROY_SEQUENCE,
        socket.family,
        0,
        Some(&socket.sockid),
    );
    send_request(&fd, &request)?;
    let mut buffer = vec![0u8; RECV_BUFFER_LEN];
    loop {
        let received = recv_with_timeout(&fd, &mut buffer)?;
        if received == 0 {
            return Err(FailureKind::TemporarilyUnavailable);
        }
        let mut offset = 0;
        while offset + NLMSG_HDR_LEN <= received {
            let header = &buffer[offset..offset + NLMSG_HDR_LEN];
            let message_len =
                u32::from_ne_bytes([header[0], header[1], header[2], header[3]]) as usize;
            if message_len < NLMSG_HDR_LEN || offset + message_len > received {
                return Err(FailureKind::ProviderFault);
            }
            let message_type = u16::from_ne_bytes([header[4], header[5]]);
            let payload = &buffer[offset + NLMSG_HDR_LEN..offset + message_len];
            match message_type {
                NLMSG_ERROR => {
                    let code = parse_ack_error(payload)?;
                    if code == 0 {
                        return Ok(());
                    }
                    return Err(map_errno(code));
                }
                NLMSG_DONE => {
                    if let Some(code) = parse_done_error(payload)
                        && code != 0
                    {
                        return Err(map_errno(code));
                    }
                    return Err(FailureKind::ProviderFault);
                }
                _ => {}
            }
            offset += align4(message_len);
        }
    }
}

fn parse_diag_message(
    payload: &[u8],
    expected_family: u8,
    tuple: TcpConnectionTuple,
) -> Result<Option<LiveTcpSocket>, FailureKind> {
    if payload.len() < INET_DIAG_MSG_LEN {
        return Err(FailureKind::ProviderFault);
    }
    if payload[0] != expected_family {
        return Ok(None);
    }
    let mut sockid = [0u8; INET_DIAG_SOCKID_LEN];
    sockid.copy_from_slice(&payload[4..4 + INET_DIAG_SOCKID_LEN]);
    let Some(local) = sockid_endpoint(&sockid, true, expected_family) else {
        return Ok(None);
    };
    let Some(remote) = sockid_endpoint(&sockid, false, expected_family) else {
        return Ok(None);
    };
    if local != tuple.local || remote != tuple.remote {
        return Ok(None);
    }
    let state = tcp_state_from_diag(payload[1]);
    let inode = u64::from(u32::from_ne_bytes([
        payload[68],
        payload[69],
        payload[70],
        payload[71],
    ]));
    Ok(Some(LiveTcpSocket {
        family: expected_family,
        sockid,
        state,
        inode,
    }))
}

fn sockid_endpoint(
    sockid: &[u8; INET_DIAG_SOCKID_LEN],
    local: bool,
    family: u8,
) -> Option<SocketAddr> {
    let port = if local {
        u16::from_be_bytes([sockid[0], sockid[1]])
    } else {
        u16::from_be_bytes([sockid[2], sockid[3]])
    };
    let address_offset = if local { 4 } else { 20 };
    let address = &sockid[address_offset..address_offset + 16];
    let ip = match family {
        AF_INET => IpAddr::V4(Ipv4Addr::new(
            address[0], address[1], address[2], address[3],
        )),
        AF_INET6 => {
            let mut bytes = [0u8; 16];
            bytes.copy_from_slice(address);
            IpAddr::V6(Ipv6Addr::from(bytes))
        }
        _ => return None,
    };
    Some(SocketAddr::new(ip, port))
}

fn tcp_state_from_diag(raw: u8) -> ConnectionState {
    match raw {
        1 => ConnectionState::Established,
        2 => ConnectionState::SynSent,
        3 => ConnectionState::SynReceived,
        4 => ConnectionState::FinWait1,
        5 => ConnectionState::FinWait2,
        6 => ConnectionState::TimeWait,
        7 => ConnectionState::Closed,
        8 => ConnectionState::CloseWait,
        9 => ConnectionState::LastAck,
        10 => ConnectionState::Listen,
        11 => ConnectionState::Closing,
        _ => ConnectionState::Unknown,
    }
}

fn parse_ack_error(payload: &[u8]) -> Result<i32, FailureKind> {
    if payload.len() < 4 {
        return Err(FailureKind::ProviderFault);
    }
    Ok(i32::from_ne_bytes([
        payload[0], payload[1], payload[2], payload[3],
    ]))
}

fn parse_done_error(payload: &[u8]) -> Option<i32> {
    (payload.len() >= 4)
        .then(|| i32::from_ne_bytes([payload[0], payload[1], payload[2], payload[3]]))
}

fn align4(length: usize) -> usize {
    (length + 3) & !3
}

fn errno_to_failure(errno: Errno) -> FailureKind {
    match errno {
        Errno::EPERM | Errno::EACCES => FailureKind::PermissionDenied,
        Errno::ENOENT | Errno::ESRCH => FailureKind::IdentityChanged,
        Errno::EOPNOTSUPP | Errno::ENOSYS => FailureKind::Unsupported,
        Errno::EINVAL => FailureKind::Rejected,
        Errno::EAGAIN | Errno::ENOBUFS | Errno::ENOMEM => FailureKind::TemporarilyUnavailable,
        Errno::ETIMEDOUT => FailureKind::TimedOut,
        _ => FailureKind::ProviderFault,
    }
}

fn map_errno(code: i32) -> FailureKind {
    errno_to_failure(Errno::from_raw(-code))
}

fn map_query_errno(code: i32) -> FailureKind {
    match Errno::from_raw(-code) {
        // A missing protocol diag handler means the kernel has no TCP
        // sock_diag support compiled in — typed unsupported, not identity.
        Errno::ENOENT | Errno::EOPNOTSUPP | Errno::ENOSYS => FailureKind::Unsupported,
        other => errno_to_failure(other),
    }
}

#[cfg(test)]
#[path = "../tests/headless/linux_socket_control.rs"]
mod tests;
