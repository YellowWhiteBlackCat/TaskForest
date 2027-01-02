//! test-intent: behavior
//!
//! PLAT-0904 macOS fixture-parser behavior: lsof open files, network
//! connections/ownership, lock suffixes, proc_pidinfo FD/vnode/socket records,
//! typed malformed/permission/system-restricted outcomes, bounds, and
//! deterministic ordering.

use super::*;
use taskforest_core::core::macos_process_facts::{
    MacosFactSourceKind, MacosFileLockKind, MacosFilePath, MacosOpenFileKind,
    MacosProcessFactsBounds, MacosProcessIdentity, MacosSourceOutcome,
};
use taskforest_core::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionEndpoint, ConnectionState, ConnectionTransport,
};

fn identity(pid: u32) -> MacosProcessIdentity {
    MacosProcessIdentity::new(pid, 777, Some("worker".to_owned()))
}

fn bounds() -> MacosProcessFactsBounds {
    MacosProcessFactsBounds::default()
}

fn open_files_fixture() -> &'static str {
    "COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\n\
     worker 4242 alice cwd DIR 1,4 4096 101 /Users/<user>/project\n\
     worker 4242 alice txt REG 1,4 1024 102 /usr/local/bin/worker\n\
     worker 4242 alice 0r CHR 16,0 0t0 103 /dev/null\n\
     worker 4242 alice 3u REG 1,4 512 104 /Users/<user>/app.log\n\
     worker 4242 alice 4u REG 1,4 0 105 /Users/<user>/app.log (deleted)\n\
     worker 4242 alice 5u FIFO 0,0 0t0 106 pipe:[42]\n\
     worker 4242 alice 6u IPv4 0x0 0t0 107 TCP 127.0.0.1:8080 (LISTEN)\n\
     worker 4242 alice 7u REG 1,4 0 108 <redacted>\n\
     worker 4242 alice 8u REG 1,4 0 109 -\n"
}

fn network_fixture() -> &'static str {
    "COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\n\
     worker 4242 alice 7u IPv4 0x1 0t0 1234 TCP 127.0.0.1:8080 (LISTEN)\n\
     worker 4242 alice 8u IPv4 0x2 0t0 1235 TCP 10.0.0.5:5000->93.184.216.34:443 (ESTABLISHED)\n\
     worker 4242 alice 9u IPv6 0x3 0t0 1236 TCP [::1]:9090->[::1]:54321 (ESTABLISHED)\n\
     worker 4242 alice 10u IPv4 0x4 0t0 1237 UDP *:5353\n\
     other 9999 bob 3u IPv4 0x5 0t0 1238 TCP 192.168.1.2:22 (LISTEN)\n\
     worker 4242 alice 11u unix 0x6 0t0 1239 /var/run/worker.sock (LISTEN)\n"
}

fn locks_fixture() -> &'static str {
    "COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\n\
     worker 4242 alice 3u:r REG 1,4 0 201 /Users/<user>/read.lock\n\
     worker 4242 alice 4u:w REG 1,4 0 202 /Users/<user>/write.lock\n\
     worker 4242 alice 5uu REG 1,4 0 203 /Users/<user>/rw.lock\n\
     worker 4242 alice 6uLOCK REG 1,4 0 204 /Users/<user>/whole.lock\n\
     worker 4242 alice 7u REG 1,4 0 205 /Users/<user>/unlocked.log\n"
}

fn proc_fixture() -> &'static str {
    "fd=3 vnode=REG path=/Users/<user>/app.log\n\
     fd=4 vnode=DIR path=/Users/<user>/My Project\n\
     fd=5 pipe path=pipe:[42]\n\
     fd=6 device path=/dev/null\n\
     fd=7 socket inode=12345 family=ipv4 transport=tcp local=127.0.0.1:8080 remote=10.0.0.2:443 state=ESTABLISHED\n\
     fd=8 socket inode=0x3039 family=ipv6 transport=udp local=[::1]:5353 state=UNCONNECTED\n"
}

#[test]
fn parse_lsof_open_files_fixture_classifies_kinds_paths_and_deleted() {
    let parsed = parse_lsof_open_files(open_files_fixture(), &identity(4_242), bounds());
    assert_eq!(parsed.outcome, MacosSourceOutcome::Observed);
    assert_eq!(parsed.kind, MacosFactSourceKind::OpenFiles);
    assert_eq!(parsed.malformed_lines, 0);
    assert!(!parsed.truncated);
    assert_eq!(parsed.rows.len(), 9);

    // Deterministic order: numeric fds ascending, then pseudo descriptors.
    assert_eq!(parsed.rows[0].fd, Some(0));
    assert_eq!(parsed.rows[1].fd, Some(3));
    assert_eq!(parsed.rows[7].descriptor.as_deref(), Some("cwd"));
    assert_eq!(parsed.rows[7].fd, None);
    assert_eq!(parsed.rows[8].descriptor.as_deref(), Some("txt"));

    let cwd = &parsed.rows[7];
    assert_eq!(cwd.kind, MacosOpenFileKind::Directory);
    assert_eq!(cwd.path, MacosFilePath::observed("/Users/<user>/project"));

    let txt = &parsed.rows[8];
    assert_eq!(txt.kind, MacosOpenFileKind::RegularFile);
    assert_eq!(txt.path, MacosFilePath::observed("/usr/local/bin/worker"));

    let device = parsed
        .rows
        .iter()
        .find(|fact| fact.fd == Some(0))
        .expect("fd 0 row");
    assert_eq!(device.kind, MacosOpenFileKind::Device);
    assert_eq!(device.path, MacosFilePath::observed("/dev/null"));

    let live = parsed
        .rows
        .iter()
        .find(|fact| fact.fd == Some(3))
        .expect("fd 3 row");
    assert_eq!(live.kind, MacosOpenFileKind::RegularFile);
    assert_eq!(live.path, MacosFilePath::observed("/Users/<user>/app.log"));
    assert!(!live.deleted);
    assert!(live.to_handle_observation().is_some());

    let deleted = parsed
        .rows
        .iter()
        .find(|fact| fact.fd == Some(4))
        .expect("fd 4 row");
    assert!(deleted.deleted);
    assert_eq!(
        deleted.path,
        MacosFilePath::observed("/Users/<user>/app.log (deleted)")
    );

    let pipe = parsed
        .rows
        .iter()
        .find(|fact| fact.fd == Some(5))
        .expect("fd 5 row");
    assert_eq!(pipe.kind, MacosOpenFileKind::Pipe);
    assert_eq!(pipe.path, MacosFilePath::observed("pipe:[42]"));

    let socket = parsed
        .rows
        .iter()
        .find(|fact| fact.fd == Some(6))
        .expect("fd 6 row");
    assert_eq!(socket.kind, MacosOpenFileKind::Socket);
    assert!(socket.is_socket());
    assert_eq!(socket.path, MacosFilePath::Unavailable);
    assert_eq!(socket.socket_inode, Some(107));

    let redacted = parsed
        .rows
        .iter()
        .find(|fact| fact.fd == Some(7))
        .expect("fd 7 row");
    assert_eq!(redacted.path, MacosFilePath::Redacted);
    let redacted_handle = redacted.to_handle_observation().expect("fd handle");
    assert_eq!(
        redacted_handle.state,
        taskforest_core::DiagnosticEvidenceState::MissingObservation
    );

    let unavailable = parsed
        .rows
        .iter()
        .find(|fact| fact.fd == Some(8))
        .expect("fd 8 row");
    assert_eq!(unavailable.path, MacosFilePath::Unavailable);
}

#[test]
fn parse_lsof_network_connections_attributes_owner_and_endpoints() {
    let parsed = parse_lsof_network_connections(network_fixture(), &identity(4_242), bounds());
    assert_eq!(parsed.outcome, MacosSourceOutcome::Observed);
    assert_eq!(parsed.kind, MacosFactSourceKind::Sockets);
    assert_eq!(parsed.malformed_lines, 0);
    assert_eq!(parsed.rows.len(), 5);
    assert!(parsed.rows.iter().all(|fact| fact.fd != Some(3)));

    let listener = parsed
        .rows
        .iter()
        .find(|fact| fact.fd == Some(7))
        .expect("listener row");
    assert_eq!(listener.connection.transport, ConnectionTransport::Tcp);
    assert_eq!(listener.connection.family, ConnectionAddressFamily::Ipv4);
    assert_eq!(listener.connection.state, ConnectionState::Listen);
    assert!(listener.is_listener());
    assert_eq!(listener.bound_port(), Some(8_080));
    assert_eq!(listener.remote_port(), None);
    assert_eq!(listener.connection.remote, ConnectionEndpoint::Unspecified);
    assert_eq!(listener.socket_inode, Some(1234));

    let established = parsed
        .rows
        .iter()
        .find(|fact| fact.fd == Some(8))
        .expect("established row");
    assert_eq!(established.connection.state, ConnectionState::Established);
    assert_eq!(established.local_port(), Some(5_000));
    assert_eq!(established.remote_port(), Some(443));
    assert_eq!(
        established.connection.local,
        ConnectionEndpoint::Ip("10.0.0.5:5000".parse().expect("ipv4 local"))
    );
    assert_eq!(
        established.connection.remote,
        ConnectionEndpoint::Ip("93.184.216.34:443".parse().expect("ipv4 remote"))
    );

    let ipv6 = parsed
        .rows
        .iter()
        .find(|fact| fact.fd == Some(9))
        .expect("ipv6 row");
    assert_eq!(ipv6.connection.family, ConnectionAddressFamily::Ipv6);
    assert_eq!(ipv6.bound_port(), Some(9_090));
    assert_eq!(ipv6.remote_port(), Some(54_321));
    assert_eq!(
        ipv6.connection.local,
        ConnectionEndpoint::Ip("[::1]:9090".parse().expect("ipv6 local"))
    );

    let udp = parsed
        .rows
        .iter()
        .find(|fact| fact.fd == Some(10))
        .expect("udp row");
    assert_eq!(udp.connection.transport, ConnectionTransport::Udp);
    assert_eq!(udp.connection.state, ConnectionState::Unconnected);
    assert_eq!(udp.bound_port(), Some(5_353));
    assert_eq!(
        udp.connection.local,
        ConnectionEndpoint::Ip("0.0.0.0:5353".parse().expect("wildcard local"))
    );

    let unix = parsed
        .rows
        .iter()
        .find(|fact| fact.fd == Some(11))
        .expect("unix row");
    assert_eq!(unix.connection.transport, ConnectionTransport::Local);
    assert_eq!(unix.connection.family, ConnectionAddressFamily::Local);
    assert_eq!(unix.connection.state, ConnectionState::Listen);
    assert_eq!(
        unix.connection.local,
        ConnectionEndpoint::Local {
            path: "/var/run/worker.sock".to_owned()
        }
    );

    // Connection ownership is per-process: the other PID is parsed for its own identity only.
    let other = parse_lsof_network_connections(network_fixture(), &identity(9_999), bounds());
    assert_eq!(other.outcome, MacosSourceOutcome::Observed);
    assert_eq!(other.rows.len(), 1);
    assert_eq!(other.rows[0].fd, Some(3));
    assert_eq!(other.rows[0].bound_port(), Some(22));
}

#[test]
fn parse_lsof_locks_fixture_reads_lock_suffixes_and_holder_identity() {
    let parsed = parse_lsof_locks(locks_fixture(), &identity(4_242), bounds());
    assert_eq!(parsed.outcome, MacosSourceOutcome::Observed);
    assert_eq!(parsed.kind, MacosFactSourceKind::Locks);
    assert_eq!(parsed.malformed_lines, 0);
    assert_eq!(parsed.rows.len(), 4);
    assert!(
        parsed
            .rows
            .iter()
            .all(|fact| fact.path != MacosFilePath::observed("/Users/<user>/unlocked.log"))
    );

    let read = parsed
        .rows
        .iter()
        .find(|fact| fact.path == MacosFilePath::observed("/Users/<user>/read.lock"))
        .expect("read lock");
    assert_eq!(read.kind, MacosFileLockKind::Read);
    assert_eq!(read.fd, Some(3));
    assert_eq!(read.lock_id.as_deref(), Some("inode:201"));

    let write = parsed
        .rows
        .iter()
        .find(|fact| fact.path == MacosFilePath::observed("/Users/<user>/write.lock"))
        .expect("write lock");
    assert_eq!(write.kind, MacosFileLockKind::Write);

    let read_write = parsed
        .rows
        .iter()
        .find(|fact| fact.path == MacosFilePath::observed("/Users/<user>/rw.lock"))
        .expect("read-write lock");
    assert_eq!(read_write.kind, MacosFileLockKind::ReadWrite);

    let whole = parsed
        .rows
        .iter()
        .find(|fact| fact.path == MacosFilePath::observed("/Users/<user>/whole.lock"))
        .expect("whole-file lock");
    assert_eq!(whole.kind, MacosFileLockKind::WholeFile);

    for fact in &parsed.rows {
        let holder = fact.holder.as_ref().expect("holder identity");
        assert_eq!(holder.pid, 4_242);
        assert_eq!(holder.start_token, Some(777));
        assert_eq!(holder.process_name.as_deref(), Some("worker"));
        assert_eq!(holder.live_key().map(|key| key.start_token()), Some(777));
        let entry = fact.to_file_lock_entry();
        assert_eq!(entry.pid, Some(4_242));
        assert_eq!(entry.mode, fact.kind.mode_token());
        assert_eq!(
            entry.status,
            taskforest_core::core::file_occupation::FileLockStatus::Held
        );
    }
}

#[test]
fn parse_proc_pidinfo_records_fixture_parses_vnode_and_socket_fds() {
    let parsed: ParsedProcPidinfoFacts =
        parse_proc_pidinfo_records(proc_fixture(), &identity(4_242), bounds());
    assert_eq!(parsed.open_files.outcome, MacosSourceOutcome::Observed);
    assert_eq!(parsed.open_files.rows.len(), 6);
    assert_eq!(parsed.sockets.outcome, MacosSourceOutcome::Observed);
    assert_eq!(parsed.sockets.rows.len(), 2);
    assert_eq!(parsed.open_files.malformed_lines, 0);
    assert_eq!(parsed.sockets.malformed_lines, 0);

    let file = parsed
        .open_files
        .rows
        .iter()
        .find(|fact| fact.fd == Some(3))
        .expect("vnode regular file");
    assert_eq!(file.kind, MacosOpenFileKind::RegularFile);
    assert_eq!(file.path, MacosFilePath::observed("/Users/<user>/app.log"));

    let directory = parsed
        .open_files
        .rows
        .iter()
        .find(|fact| fact.fd == Some(4))
        .expect("vnode directory");
    assert_eq!(directory.kind, MacosOpenFileKind::Directory);
    assert_eq!(
        directory.path,
        MacosFilePath::observed("/Users/<user>/My Project")
    );

    let pipe = parsed
        .open_files
        .rows
        .iter()
        .find(|fact| fact.fd == Some(5))
        .expect("pipe record");
    assert_eq!(pipe.kind, MacosOpenFileKind::Pipe);
    assert_eq!(pipe.path, MacosFilePath::observed("pipe:[42]"));

    let device = parsed
        .open_files
        .rows
        .iter()
        .find(|fact| fact.fd == Some(6))
        .expect("device record");
    assert_eq!(device.kind, MacosOpenFileKind::Device);
    assert_eq!(device.path, MacosFilePath::observed("/dev/null"));

    let socket_fd = parsed
        .open_files
        .rows
        .iter()
        .find(|fact| fact.fd == Some(7))
        .expect("socket fd record");
    assert_eq!(socket_fd.kind, MacosOpenFileKind::Socket);
    assert_eq!(socket_fd.path, MacosFilePath::Unavailable);
    assert_eq!(socket_fd.socket_inode, Some(12_345));

    let tcp = parsed
        .sockets
        .rows
        .iter()
        .find(|fact| fact.fd == Some(7))
        .expect("tcp socket");
    assert_eq!(tcp.connection.transport, ConnectionTransport::Tcp);
    assert_eq!(tcp.connection.family, ConnectionAddressFamily::Ipv4);
    assert_eq!(tcp.connection.state, ConnectionState::Established);
    assert_eq!(tcp.bound_port(), Some(8_080));
    assert_eq!(tcp.remote_port(), Some(443));
    assert_eq!(tcp.socket_inode, Some(12_345));

    let udp = parsed
        .sockets
        .rows
        .iter()
        .find(|fact| fact.fd == Some(8))
        .expect("udp socket");
    assert_eq!(udp.connection.transport, ConnectionTransport::Udp);
    assert_eq!(udp.connection.family, ConnectionAddressFamily::Ipv6);
    assert_eq!(udp.connection.state, ConnectionState::Unconnected);
    assert_eq!(udp.bound_port(), Some(5_353));
    assert_eq!(udp.socket_inode, Some(0x3039));
}

#[test]
fn malformed_fixture_is_typed_distinct_from_observed_empty() {
    let header_only = "COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\n";
    let empty = parse_lsof_open_files(header_only, &identity(4_242), bounds());
    assert_eq!(empty.outcome, MacosSourceOutcome::ObservedEmpty);
    assert!(empty.is_empty_observed());
    assert!(empty.is_available());
    assert!(empty.rows.is_empty());
    assert_eq!(
        empty.evidence_state(),
        taskforest_core::DiagnosticEvidenceState::Observed
    );

    let malformed = parse_lsof_open_files(
        "garbage line\nnot lsof at all\n",
        &identity(4_242),
        bounds(),
    );
    assert_eq!(malformed.outcome, MacosSourceOutcome::Malformed);
    assert!(!malformed.is_available());
    assert!(!malformed.is_empty_observed());
    assert_eq!(malformed.malformed_lines, 2);
    assert!(malformed.rows.is_empty());
    assert_eq!(
        malformed.evidence_state(),
        taskforest_core::DiagnosticEvidenceState::ExternalBlocked
    );

    let partial = parse_lsof_open_files(
        "worker 4242 alice 3u REG 1,4 0 1 /tmp/a\ngarbage line\n",
        &identity(4_242),
        bounds(),
    );
    assert_eq!(partial.outcome, MacosSourceOutcome::Partial);
    assert!(partial.is_partial());
    assert!(partial.is_available());
    assert_eq!(partial.rows.len(), 1);
    assert_eq!(partial.malformed_lines, 1);

    let wrong_owner = parse_lsof_open_files(
        "worker 9999 alice 3u REG 1,4 0 1 /tmp/a\n",
        &identity(4_242),
        bounds(),
    );
    assert_eq!(wrong_owner.outcome, MacosSourceOutcome::Malformed);
    assert!(!wrong_owner.is_empty_observed());

    let network_malformed = parse_lsof_network_connections(
        "worker 4242 alice 3u IPv4 0x1 0t0 1 TCP not-an-endpoint\n",
        &identity(4_242),
        bounds(),
    );
    assert_eq!(network_malformed.outcome, MacosSourceOutcome::Malformed);

    let proc_malformed = parse_proc_pidinfo_records("fd=3 nonsense\n", &identity(4_242), bounds());
    assert_eq!(
        proc_malformed.open_files.outcome,
        MacosSourceOutcome::Malformed
    );
    assert_eq!(
        proc_malformed.sockets.outcome,
        MacosSourceOutcome::Malformed
    );

    let proc_partial = parse_proc_pidinfo_records(
        "fd=3 vnode=REG path=/tmp/a\nfd=4 nonsense\n",
        &identity(4_242),
        bounds(),
    );
    assert_eq!(proc_partial.open_files.outcome, MacosSourceOutcome::Partial);
    assert_eq!(proc_partial.open_files.rows.len(), 1);
    assert_eq!(proc_partial.sockets.outcome, MacosSourceOutcome::Malformed);
    assert!(proc_partial.sockets.rows.is_empty());
    assert!(!proc_partial.sockets.is_empty_observed());
}

#[test]
fn permission_denied_and_system_process_restricted_are_typed_not_empty() {
    let denied = parse_lsof_open_files(LSOF_PERMISSION_DENIED_FIXTURE, &identity(4_242), bounds());
    assert_eq!(denied.outcome, MacosSourceOutcome::PermissionDenied);
    assert!(denied.rows.is_empty());
    assert!(!denied.is_empty_observed());
    assert!(!denied.is_available());
    assert_eq!(
        denied.evidence_state(),
        taskforest_core::DiagnosticEvidenceState::PermissionDenied
    );

    let restricted = parse_lsof_locks(
        LSOF_SYSTEM_PROCESS_RESTRICTED_FIXTURE,
        &identity(4_242),
        bounds(),
    );
    assert_eq!(
        restricted.outcome,
        MacosSourceOutcome::SystemProcessRestricted
    );
    assert!(restricted.rows.is_empty());
    assert!(!restricted.is_empty_observed());
    assert!(!restricted.is_available());
    assert_ne!(denied.outcome, restricted.outcome);
    assert_ne!(
        denied.outcome.stable_code(),
        restricted.outcome.stable_code()
    );

    let network_restricted = parse_lsof_network_connections(
        "ERROR system_process_restricted\n",
        &identity(4_242),
        bounds(),
    );
    assert_eq!(
        network_restricted.outcome,
        MacosSourceOutcome::SystemProcessRestricted
    );
    assert!(!network_restricted.is_empty_observed());

    let proc_denied = parse_proc_pidinfo_records(
        PROC_PIDINFO_PERMISSION_DENIED_FIXTURE,
        &identity(4_242),
        bounds(),
    );
    assert_eq!(
        proc_denied.open_files.outcome,
        MacosSourceOutcome::PermissionDenied
    );
    assert_eq!(
        proc_denied.sockets.outcome,
        MacosSourceOutcome::PermissionDenied
    );
    assert!(!proc_denied.open_files.is_empty_observed());
    assert!(!proc_denied.sockets.is_empty_observed());

    let proc_restricted = parse_proc_pidinfo_records(
        "ERROR system_process_restricted\n",
        &identity(4_242),
        bounds(),
    );
    assert_eq!(
        proc_restricted.open_files.outcome,
        MacosSourceOutcome::SystemProcessRestricted
    );
    assert_eq!(
        proc_restricted.sockets.outcome,
        MacosSourceOutcome::SystemProcessRestricted
    );

    let unsupported = parse_lsof_open_files("ERROR unsupported\n", &identity(4_242), bounds());
    assert_eq!(unsupported.outcome, MacosSourceOutcome::Unsupported);
    assert!(!unsupported.is_empty_observed());

    let malformed = parse_lsof_open_files("ERROR malformed\n", &identity(4_242), bounds());
    assert_eq!(malformed.outcome, MacosSourceOutcome::Malformed);
    assert!(!malformed.is_empty_observed());
}

#[test]
fn bounds_limit_input_rows_and_paths() {
    let fixture = "COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\n\
                   worker 4242 alice 3u REG 1,4 0 1 /tmp/a\n\
                   worker 4242 alice 4u REG 1,4 0 2 /tmp/b\n\
                   worker 4242 alice 5u REG 1,4 0 3 /tmp/c\n";
    let row_bounded = parse_lsof_open_files(
        fixture,
        &identity(4_242),
        MacosProcessFactsBounds {
            max_open_files: 2,
            ..MacosProcessFactsBounds::default()
        },
    );
    assert_eq!(row_bounded.rows.len(), 2);
    assert_eq!(row_bounded.rows[0].fd, Some(3));
    assert_eq!(row_bounded.rows[1].fd, Some(4));
    assert!(row_bounded.truncated);
    assert_eq!(row_bounded.outcome, MacosSourceOutcome::Partial);

    let input_bounded = parse_lsof_open_files(
        fixture,
        &identity(4_242),
        MacosProcessFactsBounds {
            max_input_bytes: fixture.len() - 6,
            ..MacosProcessFactsBounds::default()
        },
    );
    assert!(input_bounded.truncated);
    assert_eq!(input_bounded.rows.len(), 2);
    assert_eq!(input_bounded.outcome, MacosSourceOutcome::Partial);

    let path_bounded = parse_lsof_open_files(
        "worker 4242 alice 3u REG 1,4 0 1 /Users/<user>/app.log\n",
        &identity(4_242),
        MacosProcessFactsBounds {
            max_path_chars: 4,
            ..MacosProcessFactsBounds::default()
        },
    );
    assert!(path_bounded.truncated);
    assert_eq!(path_bounded.outcome, MacosSourceOutcome::Partial);
    assert_eq!(path_bounded.rows[0].path, MacosFilePath::observed("/Use"));

    let socket_bounded = parse_lsof_network_connections(
        network_fixture(),
        &identity(4_242),
        MacosProcessFactsBounds {
            max_sockets: 1,
            ..MacosProcessFactsBounds::default()
        },
    );
    assert_eq!(socket_bounded.rows.len(), 1);
    assert!(socket_bounded.truncated);
    assert_eq!(socket_bounded.outcome, MacosSourceOutcome::Partial);

    let lock_bounded = parse_lsof_locks(
        locks_fixture(),
        &identity(4_242),
        MacosProcessFactsBounds {
            max_locks: 1,
            ..MacosProcessFactsBounds::default()
        },
    );
    assert_eq!(lock_bounded.rows.len(), 1);
    assert!(lock_bounded.truncated);
    assert_eq!(lock_bounded.outcome, MacosSourceOutcome::Partial);

    let empty_bounded = parse_lsof_open_files(
        fixture,
        &identity(4_242),
        MacosProcessFactsBounds {
            max_input_bytes: 1,
            ..MacosProcessFactsBounds::default()
        },
    );
    assert!(empty_bounded.truncated);
    assert!(empty_bounded.rows.is_empty());
    assert_eq!(empty_bounded.outcome, MacosSourceOutcome::Malformed);
}

#[test]
fn parsers_produce_deterministic_order_across_reordered_input() {
    let open_forward = parse_lsof_open_files(open_files_fixture(), &identity(4_242), bounds());
    let open_reordered = parse_lsof_open_files(
        "COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\n\
         worker 4242 alice 8u REG 1,4 0 109 -\n\
         worker 4242 alice 3u REG 1,4 512 104 /Users/<user>/app.log\n\
         worker 4242 alice cwd DIR 1,4 4096 101 /Users/<user>/project\n\
         worker 4242 alice 6u IPv4 0x0 0t0 107 TCP 127.0.0.1:8080 (LISTEN)\n\
         worker 4242 alice 0r CHR 16,0 0t0 103 /dev/null\n\
         worker 4242 alice 5u FIFO 0,0 0t0 106 pipe:[42]\n\
         worker 4242 alice 7u REG 1,4 0 108 <redacted>\n\
         worker 4242 alice 4u REG 1,4 0 105 /Users/<user>/app.log (deleted)\n\
         worker 4242 alice txt REG 1,4 1024 102 /usr/local/bin/worker\n",
        &identity(4_242),
        bounds(),
    );
    assert_eq!(open_forward.rows, open_reordered.rows);

    let network_forward =
        parse_lsof_network_connections(network_fixture(), &identity(4_242), bounds());
    let network_reordered = parse_lsof_network_connections(
        "COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\n\
         worker 4242 alice 11u unix 0x6 0t0 1239 /var/run/worker.sock (LISTEN)\n\
         worker 4242 alice 9u IPv6 0x3 0t0 1236 TCP [::1]:9090->[::1]:54321 (ESTABLISHED)\n\
         worker 4242 alice 7u IPv4 0x1 0t0 1234 TCP 127.0.0.1:8080 (LISTEN)\n\
         worker 4242 alice 10u IPv4 0x4 0t0 1237 UDP *:5353\n\
         worker 4242 alice 8u IPv4 0x2 0t0 1235 TCP 10.0.0.5:5000->93.184.216.34:443 (ESTABLISHED)\n",
        &identity(4_242),
        bounds(),
    );
    assert_eq!(network_forward.rows, network_reordered.rows);

    let locks_forward = parse_lsof_locks(locks_fixture(), &identity(4_242), bounds());
    let locks_reordered = parse_lsof_locks(
        "COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\n\
         worker 4242 alice 6uLOCK REG 1,4 0 204 /Users/<user>/whole.lock\n\
         worker 4242 alice 3u:r REG 1,4 0 201 /Users/<user>/read.lock\n\
         worker 4242 alice 5uu REG 1,4 0 203 /Users/<user>/rw.lock\n\
         worker 4242 alice 4u:w REG 1,4 0 202 /Users/<user>/write.lock\n\
         worker 4242 alice 7u REG 1,4 0 205 /Users/<user>/unlocked.log\n",
        &identity(4_242),
        bounds(),
    );
    assert_eq!(locks_forward.rows, locks_reordered.rows);

    let proc_forward = parse_proc_pidinfo_records(proc_fixture(), &identity(4_242), bounds());
    let proc_reordered = parse_proc_pidinfo_records(
        "fd=8 socket inode=0x3039 family=ipv6 transport=udp local=[::1]:5353 state=UNCONNECTED\n\
         fd=3 vnode=REG path=/Users/<user>/app.log\n\
         fd=7 socket inode=12345 family=ipv4 transport=tcp local=127.0.0.1:8080 remote=10.0.0.2:443 state=ESTABLISHED\n\
         fd=5 pipe path=pipe:[42]\n\
         fd=4 vnode=DIR path=/Users/<user>/My Project\n\
         fd=6 device path=/dev/null\n",
        &identity(4_242),
        bounds(),
    );
    assert_eq!(proc_forward.open_files.rows, proc_reordered.open_files.rows);
    assert_eq!(proc_forward.sockets.rows, proc_reordered.sockets.rows);
}
