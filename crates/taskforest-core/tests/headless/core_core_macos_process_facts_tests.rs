//! test-intent: behavior
//!
//! PLAT-0904 core macOS process-facts behavior: typed source outcomes,
//! fail-closed identity validation, deterministic ordering/bounds, serde
//! round-trip, and projections into file-occupation reverse lookup and the
//! port/connection browser.

use std::net::SocketAddr;

use super::*;
use crate::core::device_state::DeviceStatus;
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::file_occupation::{FileOccupationQueryAvailability, OccupationPathScope};
use crate::core::port_browser::{PortQuery, PortQueryAvailability, SocketOwner};
use crate::core::process::identity::ProcessLiveKey;
use crate::core::process_telemetry::{
    ConnectionAddressFamily, ConnectionEndpoint, ConnectionState, ConnectionTransport,
    ProcessConnection, ProcessIdentity,
};

fn identity(pid: u32, start_token: u64) -> MacosProcessIdentity {
    MacosProcessIdentity::new(pid, start_token, Some("worker".to_owned()))
}

fn open_file(fd: u32, kind: MacosOpenFileKind, path: MacosFilePath) -> MacosOpenFileFact {
    MacosOpenFileFact {
        fd: Some(fd),
        descriptor: None,
        kind,
        path,
        deleted: false,
        socket_inode: None,
    }
}

fn connection(
    transport: ConnectionTransport,
    family: ConnectionAddressFamily,
    local: ConnectionEndpoint,
    remote: ConnectionEndpoint,
    state: ConnectionState,
) -> ProcessConnection {
    ProcessConnection {
        transport,
        family,
        local,
        remote,
        state,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    }
}

fn socket(fd: u32, connection: ProcessConnection) -> MacosSocketFact {
    MacosSocketFact {
        fd: Some(fd),
        socket_inode: None,
        connection,
    }
}

fn lock(
    path: &str,
    kind: MacosFileLockKind,
    fd: u32,
    identity: &MacosProcessIdentity,
) -> MacosFileLockFact {
    MacosFileLockFact {
        path: MacosFilePath::observed(path),
        kind,
        holder: Some(MacosFileLockHolder::from_identity(identity)),
        fd: Some(fd),
        lock_id: None,
        start: None,
        end: None,
    }
}

fn snapshot(
    identity: MacosProcessIdentity,
    open_files: MacosSourceSnapshot<MacosOpenFileFact>,
    sockets: MacosSourceSnapshot<MacosSocketFact>,
    locks: MacosSourceSnapshot<MacosFileLockFact>,
) -> MacosProcessFactsSnapshot {
    MacosProcessFactsSnapshot::new(Some(1_000), identity, open_files, sockets, locks)
}

#[test]
fn observed_empty_is_distinct_from_unavailable_sources() {
    let empty = snapshot(
        identity(100, 10),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::OpenFiles),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Sockets),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Locks),
    );
    assert_eq!(
        empty.availability(),
        MacosProcessFactsAvailability::Complete
    );
    assert!(empty.is_confirmed_empty());
    assert!(empty.open_files.is_empty_observed());
    assert!(empty.open_files.is_available());
    assert_eq!(
        empty.open_files.evidence_state(),
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(empty.open_files.outcome.stable_code(), "observed_empty");

    let restricted = snapshot(
        identity(100, 10),
        MacosSourceSnapshot::permission_denied(MacosFactSourceKind::OpenFiles),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Sockets),
        MacosSourceSnapshot::system_process_restricted(MacosFactSourceKind::Locks),
    );
    assert_eq!(
        restricted.availability(),
        MacosProcessFactsAvailability::Partial
    );
    assert!(!restricted.is_confirmed_empty());
    assert!(!restricted.open_files.is_empty_observed());
    assert!(!restricted.open_files.is_available());
    assert!(!restricted.locks.is_available());
    assert_eq!(
        restricted.open_files.outcome,
        MacosSourceOutcome::PermissionDenied
    );
    assert_eq!(
        restricted.locks.outcome,
        MacosSourceOutcome::SystemProcessRestricted
    );
    assert_eq!(
        restricted.open_files.evidence_state(),
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(
        restricted.locks.evidence_state(),
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_ne!(
        restricted.open_files.outcome.stable_code(),
        restricted.sockets.outcome.stable_code()
    );

    let unsupported =
        MacosSourceSnapshot::<MacosOpenFileFact>::unsupported(MacosFactSourceKind::OpenFiles);
    assert_eq!(unsupported.outcome, MacosSourceOutcome::Unsupported);
    assert_eq!(
        unsupported.evidence_state(),
        DiagnosticEvidenceState::Unsupported
    );
    assert!(!unsupported.is_empty_observed());

    let malformed =
        MacosSourceSnapshot::<MacosOpenFileFact>::malformed(MacosFactSourceKind::OpenFiles, 3);
    assert_eq!(malformed.outcome, MacosSourceOutcome::Malformed);
    assert_eq!(
        malformed.evidence_state(),
        DiagnosticEvidenceState::ExternalBlocked
    );
    assert!(!malformed.is_available());
    assert_eq!(malformed.malformed_lines, 3);

    let all_failed = snapshot(
        identity(100, 10),
        MacosSourceSnapshot::permission_denied(MacosFactSourceKind::OpenFiles),
        MacosSourceSnapshot::system_process_restricted(MacosFactSourceKind::Sockets),
        MacosSourceSnapshot::unsupported(MacosFactSourceKind::Locks),
    );
    assert_eq!(
        all_failed.availability(),
        MacosProcessFactsAvailability::Unavailable
    );
    assert!(!all_failed.is_confirmed_empty());
}

#[test]
fn identity_validation_fails_closed_on_zero_and_mismatch() {
    assert_eq!(
        identity(0, 10).live_key().unwrap_err(),
        MacosProcessIdentityError::InvalidPid
    );
    assert_eq!(
        identity(100, 0).live_key().unwrap_err(),
        MacosProcessIdentityError::MissingStartToken
    );
    let key = identity(100, 10).live_key().expect("valid identity");
    assert_eq!(key.pid(), 100);
    assert_eq!(key.start_token(), 10);

    let observed = identity(100, 11);
    assert_eq!(
        observed
            .validate_against(ProcessIdentity {
                pid: 100,
                start_token: 10,
            })
            .unwrap_err(),
        MacosProcessIdentityError::StartTokenMismatch {
            expected: 10,
            observed: 11,
        }
    );
    assert_eq!(
        identity(101, 10)
            .validate_against(ProcessIdentity {
                pid: 100,
                start_token: 10,
            })
            .unwrap_err(),
        MacosProcessIdentityError::PidMismatch {
            expected: 100,
            observed: 101,
        }
    );
    assert_eq!(
        MacosProcessIdentityError::StartTokenMismatch {
            expected: 1,
            observed: 2,
        }
        .stable_code(),
        "start_token_mismatch"
    );

    let invalid = snapshot(
        identity(100, 0),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::OpenFiles),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Sockets),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Locks),
    );
    assert_eq!(
        invalid.availability(),
        MacosProcessFactsAvailability::Unavailable
    );
    assert!(!invalid.is_confirmed_empty());
    assert_eq!(
        invalid.project_file_occupation().unwrap_err(),
        MacosProcessIdentityError::MissingStartToken
    );
    assert_eq!(
        invalid.project_port_browser().unwrap_err(),
        MacosProcessIdentityError::MissingStartToken
    );

    let mismatched = snapshot(
        identity(100, 11),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::OpenFiles),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Sockets),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Locks),
    );
    assert_eq!(
        mismatched
            .validate_against(ProcessIdentity {
                pid: 100,
                start_token: 10,
            })
            .unwrap_err(),
        MacosProcessIdentityError::StartTokenMismatch {
            expected: 10,
            observed: 11,
        }
    );
    assert_eq!(
        mismatched
            .validate_against(ProcessIdentity {
                pid: 100,
                start_token: 10,
            })
            .unwrap_err()
            .stable_code(),
        "start_token_mismatch"
    );
}

#[test]
fn file_occupation_projection_reverse_lookup_matches_paths_ghosts_and_locks() {
    let process = identity(4_242, 777);
    let open_files = MacosSourceSnapshot::observed(
        MacosFactSourceKind::OpenFiles,
        vec![
            open_file(
                5,
                MacosOpenFileKind::RegularFile,
                MacosFilePath::observed("/Users/<user>/app.log"),
            ),
            MacosOpenFileFact {
                fd: Some(6),
                descriptor: None,
                kind: MacosOpenFileKind::RegularFile,
                path: MacosFilePath::observed("/Users/<user>/app.log (deleted)"),
                deleted: true,
                socket_inode: None,
            },
            open_file(
                7,
                MacosOpenFileKind::Directory,
                MacosFilePath::observed("/Users/<user>"),
            ),
            MacosOpenFileFact {
                fd: Some(8),
                descriptor: None,
                kind: MacosOpenFileKind::Socket,
                path: MacosFilePath::Unavailable,
                deleted: false,
                socket_inode: Some(55),
            },
        ],
    );
    let locks = MacosSourceSnapshot::observed(
        MacosFactSourceKind::Locks,
        vec![
            lock(
                "/Users/<user>/app.log",
                MacosFileLockKind::Write,
                5,
                &process,
            ),
            lock(
                "/Users/<user>/app.log",
                MacosFileLockKind::Read,
                6,
                &process,
            ),
        ],
    );
    let facts = snapshot(
        process,
        open_files,
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Sockets),
        locks,
    );
    assert_eq!(
        facts.availability(),
        MacosProcessFactsAvailability::Complete
    );
    let projected = facts
        .project_file_occupation()
        .expect("projection succeeds");
    assert_eq!(projected.observed_at_ms, Some(1_000));
    assert_eq!(projected.processes.len(), 1);
    assert_eq!(projected.processes[0].identity.pid, 4_242);
    assert_eq!(projected.processes[0].identity.start_token, Some(777));
    assert_eq!(projected.locks.entries.len(), 2);
    assert_eq!(projected.scan.handles_scanned, 4);

    let exact = projected.lookup_path("/Users/<user>/app.log", OccupationPathScope::Exact, 10);
    assert_eq!(
        exact.availability,
        FileOccupationQueryAvailability::Complete
    );
    assert_eq!(exact.evidence, DiagnosticEvidenceState::Observed);
    assert!(exact.failures.is_empty());
    assert_eq!(exact.matches.len(), 2);
    assert_eq!(exact.matches[0].handle.fd(), Some(5));
    assert!(!exact.matches[0].ghost);
    assert_eq!(exact.matches[1].handle.fd(), Some(6));
    assert!(exact.matches[1].ghost);
    assert_eq!(exact.matches[0].locks.len(), 2);
    assert!(
        exact.matches[0]
            .locks
            .iter()
            .any(|entry| entry.mode == "WRITE" && entry.pid == Some(4_242))
    );
    assert!(
        exact.matches[0]
            .locks
            .iter()
            .any(|entry| entry.mode == "READ")
    );

    let subtree = projected.lookup_path("/Users/<user>", OccupationPathScope::DirectorySubtree, 10);
    assert_eq!(subtree.matches.len(), 3);
    assert!(
        subtree
            .matches
            .iter()
            .any(|entry| entry.handle.fd() == Some(7))
    );

    let empty_lookup =
        projected.lookup_path("/Users/<user>/missing", OccupationPathScope::Exact, 10);
    assert!(empty_lookup.is_confirmed_no_match());

    let redacted = snapshot(
        identity(4_243, 778),
        MacosSourceSnapshot::observed(
            MacosFactSourceKind::OpenFiles,
            vec![open_file(
                3,
                MacosOpenFileKind::RegularFile,
                MacosFilePath::Redacted,
            )],
        ),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Sockets),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Locks),
    );
    let redacted_projection = redacted
        .project_file_occupation()
        .expect("redacted path still projects");
    let redacted_lookup =
        redacted_projection.lookup_path("/Users/<user>/secret", OccupationPathScope::Exact, 10);
    assert_eq!(
        redacted_lookup.availability,
        FileOccupationQueryAvailability::Partial
    );
    assert!(redacted_lookup.matches.is_empty());
    assert!(!redacted_lookup.is_confirmed_no_match());
    assert!(
        redacted_lookup
            .failures
            .iter()
            .any(|failure| failure.state == DiagnosticEvidenceState::MissingObservation)
    );

    let partial = snapshot(
        identity(4_244, 779),
        MacosSourceSnapshot::partial(
            MacosFactSourceKind::OpenFiles,
            vec![open_file(
                4,
                MacosOpenFileKind::RegularFile,
                MacosFilePath::observed("/tmp/partial.log"),
            )],
            2,
            false,
        ),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Sockets),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Locks),
    );
    assert_eq!(
        partial.availability(),
        MacosProcessFactsAvailability::Partial
    );
    let partial_projection = partial
        .project_file_occupation()
        .expect("partial source still projects rows");
    let partial_lookup =
        partial_projection.lookup_path("/tmp/partial.log", OccupationPathScope::Exact, 10);
    assert_eq!(
        partial_lookup.availability,
        FileOccupationQueryAvailability::Partial
    );
    assert_eq!(partial_lookup.matches.len(), 1);
    assert!(!partial_lookup.is_confirmed_no_match());
}

#[test]
fn port_browser_projection_owns_connections_and_keeps_failures_typed() {
    let process = identity(4_242, 777);
    let sockets = MacosSourceSnapshot::observed(
        MacosFactSourceKind::Sockets,
        vec![
            socket(
                8,
                connection(
                    ConnectionTransport::Tcp,
                    ConnectionAddressFamily::Ipv6,
                    ConnectionEndpoint::Ip(SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], 9_090))),
                    ConnectionEndpoint::Unspecified,
                    ConnectionState::Listen,
                ),
            ),
            socket(
                7,
                connection(
                    ConnectionTransport::Tcp,
                    ConnectionAddressFamily::Ipv4,
                    ConnectionEndpoint::Ip(SocketAddr::from(([127, 0, 0, 1], 8_080))),
                    ConnectionEndpoint::Ip(SocketAddr::from(([10, 0, 0, 2], 443))),
                    ConnectionState::Established,
                ),
            ),
        ],
    );
    let facts = snapshot(
        process,
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::OpenFiles),
        sockets,
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Locks),
    );
    let projected = facts.project_port_browser().expect("projection succeeds");
    assert_eq!(projected.observed_at_ms, Some(1_000));
    assert_eq!(projected.processes.len(), 1);
    assert_eq!(projected.processes[0].identity.pid, 4_242);
    assert_eq!(projected.processes[0].identity.start_token, 777);
    assert_eq!(
        projected.processes[0].network.state.status,
        DeviceStatus::Healthy
    );

    let by_port = projected.lookup_by_port(8_080, 10);
    assert_eq!(by_port.availability, PortQueryAvailability::Complete);
    assert_eq!(by_port.evidence, DiagnosticEvidenceState::Observed);
    assert_eq!(by_port.rows.len(), 1);
    assert_eq!(by_port.rows[0].local_port(), Some(8_080));
    assert_eq!(by_port.rows[0].remote_port(), Some(443));
    assert_eq!(
        by_port.rows[0].owner,
        SocketOwner::Exact(ProcessLiveKey::new(4_242, 777).expect("valid key"))
    );
    assert_eq!(by_port.rows[0].process_name.as_deref(), Some("worker"));
    assert_eq!(
        by_port.rows[0].connection.transport,
        ConnectionTransport::Tcp
    );

    let by_pid = projected.query(&PortQuery {
        pid: Some(4_242),
        ..PortQuery::default()
    });
    assert_eq!(by_pid.rows.len(), 2);
    assert_eq!(by_pid.rows[0].local_port(), Some(8_080));
    assert_eq!(by_pid.rows[1].local_port(), Some(9_090));
    assert!(by_pid.rows[1].is_listener());

    let empty = snapshot(
        identity(4_242, 777),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::OpenFiles),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Sockets),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Locks),
    );
    let empty_projected = empty.project_port_browser().expect("projection succeeds");
    let empty_result = empty_projected.query(&PortQuery::default());
    assert_eq!(empty_result.availability, PortQueryAvailability::Complete);
    assert!(empty_result.is_confirmed_no_match());

    let restricted = snapshot(
        identity(4_242, 777),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::OpenFiles),
        MacosSourceSnapshot::system_process_restricted(MacosFactSourceKind::Sockets),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Locks),
    );
    assert_eq!(
        restricted.availability(),
        MacosProcessFactsAvailability::Partial
    );
    let restricted_projected = restricted
        .project_port_browser()
        .expect("restricted process still projects typed failure");
    let restricted_result = restricted_projected.query(&PortQuery::default());
    assert_eq!(
        restricted_result.availability,
        PortQueryAvailability::Unavailable
    );
    assert_eq!(
        restricted_result.evidence,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert!(!restricted_result.is_confirmed_no_match());
    assert!(!restricted_result.failures.is_empty());

    let malformed = snapshot(
        identity(4_242, 777),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::OpenFiles),
        MacosSourceSnapshot::malformed(MacosFactSourceKind::Sockets, 1),
        MacosSourceSnapshot::observed_empty(MacosFactSourceKind::Locks),
    );
    let malformed_result = malformed
        .project_port_browser()
        .expect("malformed source projects typed failure")
        .query(&PortQuery::default());
    assert_eq!(
        malformed_result.evidence,
        DiagnosticEvidenceState::ExternalBlocked
    );
    assert!(!malformed_result.is_confirmed_no_match());
}

#[test]
fn snapshot_bounds_sorting_and_serde_round_trip() {
    let process = identity(4_242, 777);
    let unsorted_open = MacosSourceSnapshot::observed(
        MacosFactSourceKind::OpenFiles,
        vec![
            open_file(
                9,
                MacosOpenFileKind::RegularFile,
                MacosFilePath::observed("/z"),
            ),
            open_file(
                2,
                MacosOpenFileKind::RegularFile,
                MacosFilePath::observed("/b"),
            ),
            open_file(
                4,
                MacosOpenFileKind::RegularFile,
                MacosFilePath::observed("/a"),
            ),
        ],
    );
    let unsorted_sockets = MacosSourceSnapshot::observed(
        MacosFactSourceKind::Sockets,
        vec![
            socket(
                3,
                connection(
                    ConnectionTransport::Udp,
                    ConnectionAddressFamily::Ipv4,
                    ConnectionEndpoint::Ip(SocketAddr::from(([0, 0, 0, 0], 53))),
                    ConnectionEndpoint::Unspecified,
                    ConnectionState::Unconnected,
                ),
            ),
            socket(
                1,
                connection(
                    ConnectionTransport::Tcp,
                    ConnectionAddressFamily::Ipv4,
                    ConnectionEndpoint::Ip(SocketAddr::from(([127, 0, 0, 1], 80))),
                    ConnectionEndpoint::Unspecified,
                    ConnectionState::Listen,
                ),
            ),
        ],
    );
    let unsorted_locks = MacosSourceSnapshot::observed(
        MacosFactSourceKind::Locks,
        vec![
            lock("/z", MacosFileLockKind::Write, 3, &process),
            lock("/a", MacosFileLockKind::Read, 1, &process),
        ],
    );
    let bounded = snapshot(process, unsorted_open, unsorted_sockets, unsorted_locks).bounded(
        MacosProcessFactsBounds {
            max_open_files: 2,
            max_sockets: 1,
            max_locks: 1,
            ..MacosProcessFactsBounds::default()
        },
    );
    assert_eq!(
        bounded
            .open_files
            .rows
            .iter()
            .map(|fact| fact.fd)
            .collect::<Vec<_>>(),
        vec![Some(2), Some(4)]
    );
    assert_eq!(bounded.open_files.outcome, MacosSourceOutcome::Partial);
    assert!(bounded.open_files.truncated);
    assert_eq!(bounded.sockets.rows.len(), 1);
    assert_eq!(bounded.sockets.rows[0].fd, Some(1));
    assert_eq!(bounded.locks.rows.len(), 1);
    assert_eq!(bounded.locks.rows[0].path, MacosFilePath::observed("/a"));
    assert_eq!(
        bounded.availability(),
        MacosProcessFactsAvailability::Partial
    );

    let encoded = serde_json::to_string(&bounded).expect("snapshot serializes");
    let decoded: MacosProcessFactsSnapshot =
        serde_json::from_str(&encoded).expect("snapshot deserializes");
    assert_eq!(decoded, bounded);
    assert_eq!(
        decoded.open_files.rows[0].path,
        MacosFilePath::observed("/b")
    );

    let redacted = MacosFilePath::Redacted;
    let unavailable = MacosFilePath::Unavailable;
    for path in [&redacted, &unavailable] {
        let encoded = serde_json::to_string(path).expect("path serializes");
        let decoded: MacosFilePath = serde_json::from_str(&encoded).expect("path deserializes");
        assert_eq!(&decoded, path);
    }
    let error = MacosProcessIdentityError::StartTokenMismatch {
        expected: 1,
        observed: 2,
    };
    let encoded = serde_json::to_string(&error).expect("error serializes");
    assert_eq!(
        serde_json::from_str::<MacosProcessIdentityError>(&encoded).expect("error deserializes"),
        error
    );
}
