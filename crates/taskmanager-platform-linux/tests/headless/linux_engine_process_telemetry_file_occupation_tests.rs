//! Behavior tests for the Linux file-occupation parsers, bounded scanner,
//! fixture reverse lookup, ghost detection, mount-namespace views, and typed
//! partial results.

use super::*;
use taskforest_core::core::file_occupation::{
    FileLockStatus, FileOccupationFailure, FileOccupationFailureSource, FileOccupationQuery,
    FileOccupationQueryAvailability, FileOccupationScanStatus, MountNamespaceRelation,
    OccupationPathScope,
};

fn query(path: &str, scope: OccupationPathScope, limit: usize) -> FileOccupationQuery {
    FileOccupationQuery {
        path: path.to_owned(),
        scope,
        mount_namespace_inode: None,
        include_ghosts: true,
        limit,
    }
}

#[test]
fn fd_target_parser_classifies_sockets_pipes_anon_devices_and_deleted_paths() {
    let path = parse_proc_fd_target("/var/log/my app.log (deleted)");
    assert_eq!(path.raw_target, "/var/log/my app.log (deleted)");
    assert_eq!(path.normalized_path.as_deref(), Some("/var/log/my app.log"));
    assert!(path.ghost);
    assert_eq!(path.kind, OccupationTargetKind::Path);

    let live = parse_proc_fd_target("/var//log/./app.log");
    assert_eq!(live.normalized_path.as_deref(), Some("/var/log/app.log"));
    assert!(!live.ghost);
    assert_eq!(live.kind, OccupationTargetKind::Path);

    let device = parse_proc_fd_target("/dev/null (deleted)");
    assert_eq!(device.kind, OccupationTargetKind::Device);
    assert_eq!(device.normalized_path.as_deref(), Some("/dev/null"));
    assert!(device.ghost);

    let socket = parse_proc_fd_target("socket:[4242]");
    assert_eq!(socket.kind, OccupationTargetKind::Socket);
    assert_eq!(socket.normalized_path, None);
    assert!(!socket.ghost);
    assert_eq!(socket.raw_target, "socket:[4242]");

    let pipe = parse_proc_fd_target("pipe:[12345]");
    assert_eq!(pipe.kind, OccupationTargetKind::Pipe);
    assert_eq!(pipe.normalized_path, None);

    let anon = parse_proc_fd_target("anon_inode:[eventpoll]");
    assert_eq!(anon.kind, OccupationTargetKind::Anonymous);
    assert_eq!(anon.normalized_path, None);

    let memfd = parse_proc_fd_target("/memfd:buffer (deleted)");
    assert_eq!(memfd.kind, OccupationTargetKind::Anonymous);
    assert!(!memfd.ghost);
    assert_eq!(memfd.normalized_path, None);

    let empty = parse_proc_fd_target("");
    assert_eq!(empty.kind, OccupationTargetKind::Other);
    assert_eq!(empty.normalized_path, None);
    assert!(!empty.ghost);
}

#[test]
fn proc_locks_parser_handles_blocked_ofd_and_malformed_rows() {
    let text = "\
2: -> FLOCK ADVISORY READ 200 08:02:777 10 20
1: POSIX ADVISORY WRITE 100 08:01:42 0 EOF
3: OFDLCK MANDATORY WRITE -1 00:1e:999 0 4095
malformed row
4: POSIX ADVISORY WRITE nope 08:01:1 0 EOF
";
    let locks = parse_proc_locks(text);
    assert_eq!(locks.len(), 3);
    assert_eq!(locks[0].lock_id, "1");
    assert_eq!(locks[0].lock_type, "POSIX");
    assert_eq!(locks[0].class, "ADVISORY");
    assert_eq!(locks[0].mode, "WRITE");
    assert_eq!(locks[0].status, FileLockStatus::Held);
    assert_eq!(locks[0].pid, Some(100));
    assert_eq!(locks[0].device, "08:01");
    assert_eq!(locks[0].inode, 42);
    assert_eq!(locks[0].start, 0);
    assert_eq!(locks[0].end, None);
    assert_eq!(locks[0].mode, "WRITE");
    assert_eq!(locks[0].status, FileLockStatus::Held);
    assert_eq!(locks[0].pid, Some(100));
    assert_ne!(locks[0].pid, Some(200));

    assert_eq!(locks[1].lock_id, "2");
    assert_eq!(locks[1].lock_type, "FLOCK");
    assert_eq!(locks[1].mode, "READ");
    assert_eq!(locks[1].status, FileLockStatus::Blocked);
    assert_eq!(locks[1].end, Some(20));

    assert_eq!(locks[2].lock_id, "3");
    assert_eq!(locks[2].lock_type, "OFDLCK");
    assert_eq!(locks[2].class, "MANDATORY");
    assert_eq!(locks[2].pid, None);
    assert_eq!(locks[2].end, Some(4095));
    assert_eq!(locks[2].device, "00:1e");
    assert_eq!(locks[2].inode, 999);

    assert!(parse_proc_locks("").is_empty());
}

#[test]
fn stat_and_mountinfo_parsers_handle_spaces_parentheses_and_escapes() {
    let stat = format!("123 (my (app) worker) S {}777", "0 ".repeat(18));
    assert_eq!(
        parse_proc_stat_comm_and_start_token(&stat),
        Some(("my (app) worker".to_owned(), 777))
    );
    assert_eq!(parse_proc_stat_comm_and_start_token("123 (no close"), None);
    assert_eq!(parse_proc_stat_comm_and_start_token("123 () S short"), None);

    assert_eq!(unescape_mountinfo_field("/mnt/my\\040data"), "/mnt/my data");
    assert_eq!(
        unescape_mountinfo_field("tab\\011nl\\012slash\\134"),
        "tab\tnl\nslash\\"
    );
    assert_eq!(unescape_mountinfo_field("plain"), "plain");
    assert_eq!(unescape_mountinfo_field("bad\\9"), "bad\\9");

    let mountinfo = "\
36 35 98:0 /mnt1 /mnt2 rw,noatime shared:1 - ext3 /dev/root rw
1 0 8:1 / / rw,relatime shared:1 - ext4 /dev/my\\040disk rw
";
    let hint = parse_mountinfo_root_hint(mountinfo).expect("root mount present");
    assert_eq!(hint.root, "/");
    assert_eq!(hint.mount_point, "/");
    assert_eq!(hint.fs_type, "ext4");
    assert_eq!(hint.source, "/dev/my disk");
    assert_eq!(
        parse_mountinfo_root_hint("1 0 8:1 / /mnt rw - ext4 x rw"),
        None
    );
}

#[test]
fn io_error_mapping_keeps_failure_states_distinct() {
    let permission = io::Error::from(io::ErrorKind::PermissionDenied);
    assert_eq!(
        file_occupation_evidence_state_for_io_error(&permission),
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(
        file_occupation_evidence_state_for_io_error(&io::Error::from(io::ErrorKind::NotFound)),
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(
        file_occupation_evidence_state_for_io_error(&io::Error::from(io::ErrorKind::Unsupported)),
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        file_occupation_evidence_state_for_io_error(&io::Error::other("boom")),
        DiagnosticEvidenceState::ExternalBlocked
    );
}

#[cfg(unix)]
fn fixture_root(name: &str) -> std::path::PathBuf {
    let root = crate::test_support::repo_temp_dir().join(format!("file-occupation-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create fixture root");
    root
}

#[cfg(unix)]
fn write_stat(root: &Path, pid: u32, comm: &str, start_token: u64) {
    let proc_dir = root.join(pid.to_string());
    std::fs::create_dir_all(&proc_dir).expect("create process dir");
    let stat = format!("{} ({}) S {}{}", pid, comm, "0 ".repeat(18), start_token);
    std::fs::write(proc_dir.join("stat"), stat).expect("write stat fixture");
}

#[cfg(unix)]
fn create_process(root: &Path, pid: u32, comm: &str, start_token: u64, targets: &[(u32, &str)]) {
    write_stat(root, pid, comm, start_token);
    let fd_dir = root.join(pid.to_string()).join("fd");
    std::fs::create_dir_all(&fd_dir).expect("create fd dir");
    for (fd, target) in targets {
        std::os::unix::fs::symlink(target, fd_dir.join(fd.to_string()))
            .expect("create fd symlink fixture");
    }
}

#[cfg(unix)]
fn write_mount_fixture(root: &Path, pid: u32, namespace: &str, root_path: &str, mountinfo: &str) {
    let proc_dir = root.join(pid.to_string());
    std::fs::create_dir_all(proc_dir.join("ns")).expect("create ns dir");
    std::os::unix::fs::symlink(namespace, proc_dir.join("ns/mnt")).expect("link ns/mnt");
    std::os::unix::fs::symlink(root_path, proc_dir.join("root")).expect("link root");
    std::fs::write(proc_dir.join("mountinfo"), mountinfo).expect("write mountinfo");
}

#[cfg(unix)]
#[test]
fn scanner_reads_fixture_reverse_lookup_ghosts_mount_views_and_partial_failure() {
    let root = fixture_root("full");
    std::fs::write(
        root.join("locks"),
        "2: -> FLOCK ADVISORY READ 200 08:02:777 10 20\n\
         1: POSIX ADVISORY WRITE 100 08:01:42 0 EOF\n",
    )
    .expect("write locks");

    create_process(&root, 1, "init", 1, &[]);
    write_mount_fixture(
        &root,
        1,
        "mnt[4026531840]",
        "/",
        "1 0 8:1 / / rw - ext4 /dev/sda1 rw\n",
    );

    create_process(
        &root,
        100,
        "editor",
        7_000,
        &[
            (3, "/data/shared.log"),
            (4, "/data/removed.log (deleted)"),
            (5, "/data/my app.txt"),
            (6, "/dev/null"),
            (7, "/data/archive"),
        ],
    );
    write_mount_fixture(
        &root,
        100,
        "mnt[4026531840]",
        "/",
        "1 0 8:1 / / rw - ext4 /dev/sda1 rw\n",
    );

    create_process(
        &root,
        200,
        "container app",
        8_000,
        &[(3, "/data/shared.log")],
    );
    write_mount_fixture(
        &root,
        200,
        "mnt[4026532000]",
        "/var/lib/container/merged",
        "1 0 0:50 /merged / rw - overlay overlay rw\n",
    );

    // Process 300 has a stat file but no fd directory: typed missing observation.
    write_stat(&root, 300, "vanished", 9_000);

    let cancel = FileOccupationCancelToken::new();
    let snapshot = scan_file_occupation_from_proc_root(
        &root,
        1_000,
        FileOccupationScanBounds::default(),
        &cancel,
    );

    assert!(snapshot.scan.performed);
    assert_eq!(snapshot.scan.root_state, DiagnosticEvidenceState::Observed);
    assert_eq!(snapshot.scan.status, FileOccupationScanStatus::Complete);
    assert_eq!(snapshot.scan.processes_scanned, 4);
    assert_eq!(snapshot.scan.handles_scanned, 6);
    assert_eq!(snapshot.scan.omitted_processes, 0);
    assert_eq!(snapshot.scan.omitted_handles, 0);
    assert_eq!(snapshot.locks.state, DiagnosticEvidenceState::Observed);
    assert_eq!(snapshot.locks.entries.len(), 2);

    let pids: Vec<u32> = snapshot.processes.iter().map(|p| p.identity.pid).collect();
    assert_eq!(pids, vec![1, 100, 200, 300]);

    let editor = &snapshot.processes[1];
    assert_eq!(editor.identity.start_token, Some(7_000));
    assert_eq!(editor.identity.process_name.as_deref(), Some("editor"));
    assert_eq!(
        editor.identity.live_key().map(|key| key.start_token()),
        Some(7_000)
    );
    assert_eq!(editor.mount.relation(), MountNamespaceRelation::Host);
    assert_eq!(editor.mount.root_path.as_deref(), Some("/"));
    assert_eq!(editor.mount.root_fs_type.as_deref(), Some("ext4"));
    let fds: Vec<Option<u32>> = editor.handles.iter().map(|h| h.handle.fd()).collect();
    assert_eq!(
        fds,
        vec![Some(3), Some(4), Some(5), Some(6), Some(7)],
        "handles are sorted by fd"
    );
    assert!(editor.handles[1].ghost);
    assert_eq!(
        editor.handles[1].normalized_path.as_deref(),
        Some("/data/removed.log")
    );
    assert_eq!(editor.handles[3].kind, OccupationTargetKind::Device);

    let container = &snapshot.processes[2];
    assert_eq!(container.mount.relation(), MountNamespaceRelation::Isolated);
    assert_eq!(
        container.mount.root_path.as_deref(),
        Some("/var/lib/container/merged")
    );
    assert_eq!(container.mount.root_fs_type.as_deref(), Some("overlay"));
    assert_eq!(container.mount.relation(), MountNamespaceRelation::Isolated);

    let vanished = &snapshot.processes[3];
    assert_eq!(vanished.state, DiagnosticEvidenceState::MissingObservation);
    assert!(vanished.handles.is_empty());

    let lookup = snapshot.lookup_path("/data/shared.log", OccupationPathScope::Exact, 10);
    assert_eq!(lookup.matches.len(), 2);
    assert_eq!(
        lookup.availability,
        FileOccupationQueryAvailability::Partial
    );
    assert_eq!(
        lookup.availability,
        FileOccupationQueryAvailability::Partial
    );
    assert_eq!(lookup.evidence, DiagnosticEvidenceState::MissingObservation);
    assert!(!lookup.is_confirmed_no_match());
    assert_eq!(
        lookup
            .matches
            .iter()
            .map(|m| m.process.pid)
            .collect::<Vec<_>>(),
        vec![100, 200]
    );
    assert_eq!(
        lookup.matches[0].mount.relation(),
        MountNamespaceRelation::Host
    );
    assert_eq!(
        lookup.matches[1].mount.relation(),
        MountNamespaceRelation::Isolated
    );
    assert_eq!(lookup.matches[0].locks.len(), 1);
    assert_eq!(lookup.matches[0].locks[0].lock_id, "1");
    assert_eq!(lookup.matches[1].locks.len(), 1);
    assert_eq!(lookup.matches[1].locks[0].lock_id, "2");
    assert_eq!(lookup.matches[1].locks[0].status, FileLockStatus::Blocked);
    assert!(lookup.failures.contains(&FileOccupationFailure {
        source: FileOccupationFailureSource::Process {
            identity: OccupationProcessIdentity::new(300, Some(9_000), Some("vanished".to_owned())),
        },
        state: DiagnosticEvidenceState::MissingObservation,
    }));

    let subtree = snapshot.lookup_path("/data", OccupationPathScope::DirectorySubtree, 10);
    assert_eq!(subtree.total_matched, 5);
    assert!(
        subtree
            .matches
            .iter()
            .all(|m| m.normalized_path.starts_with("/data"))
    );
    let ghost = subtree
        .matches
        .iter()
        .find(|m| m.ghost)
        .expect("deleted handle matched");
    assert_eq!(ghost.process.pid, 100);
    assert_eq!(ghost.handle.fd(), Some(4));
    assert_eq!(ghost.normalized_path, "/data/removed.log");
    assert_eq!(ghost.raw_target, "/data/removed.log (deleted)");

    let all_live =
        snapshot.reverse_lookup(&query("/data", OccupationPathScope::DirectorySubtree, 10));
    assert_eq!(all_live.total_matched, 5);
    let mut live_query = query("/data", OccupationPathScope::DirectorySubtree, 10);
    live_query.include_ghosts = false;
    let live_only = snapshot.reverse_lookup(&live_query);
    assert_eq!(live_only.total_matched, 4);
    assert!(live_only.matches.iter().all(|m| !m.ghost));

    let spaced = snapshot.lookup_path("/data/my app.txt", OccupationPathScope::Exact, 10);
    assert_eq!(spaced.total_matched, 1);
    assert_eq!(spaced.matches[0].handle.fd(), Some(5));

    let ghost_audit = snapshot.ghost_audit(10);
    assert_eq!(ghost_audit.total_matched, 1);
    assert_eq!(ghost_audit.matches[0].process.pid, 100);
    assert!(ghost_audit.matches[0].ghost);

    let mut isolated_query = query("/data/shared.log", OccupationPathScope::Exact, 10);
    isolated_query.mount_namespace_inode = Some(4_026_532_000);
    let isolated = snapshot.reverse_lookup(&isolated_query);
    assert_eq!(isolated.total_matched, 1);
    assert_eq!(isolated.matches[0].process.pid, 200);
    assert_eq!(
        isolated.matches[0].mount.relation(),
        MountNamespaceRelation::Isolated
    );

    let absent = snapshot.lookup_path("/data/absent", OccupationPathScope::Exact, 10);
    assert!(absent.matches.is_empty());
    assert_eq!(
        absent.availability,
        FileOccupationQueryAvailability::Partial
    );
    assert!(!absent.is_confirmed_no_match());

    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn scanner_enforces_process_handle_path_bounds_cancel_and_timeout() {
    let root = fixture_root("bounds");
    std::fs::write(root.join("locks"), "").expect("write empty locks");
    create_process(
        &root,
        10,
        "a",
        100,
        &[(1, "/p/one"), (2, "/p/two"), (3, "/p/three")],
    );
    create_process(&root, 11, "b", 200, &[(1, "/p/one")]);
    create_process(&root, 12, "c", 300, &[(1, "/p/one")]);

    let cancel = FileOccupationCancelToken::new();
    let process_bounded = scan_file_occupation_from_proc_root(
        &root,
        1_000,
        FileOccupationScanBounds {
            max_processes: 2,
            ..FileOccupationScanBounds::default()
        },
        &cancel,
    );
    assert_eq!(
        process_bounded.scan.status,
        FileOccupationScanStatus::Truncated
    );
    assert_eq!(process_bounded.scan.omitted_processes, 1);
    assert_eq!(process_bounded.scan.processes_scanned, 2);
    assert_eq!(
        process_bounded
            .processes
            .iter()
            .map(|p| p.identity.pid)
            .collect::<Vec<_>>(),
        vec![10, 11]
    );
    let omitted_result = process_bounded.lookup_path("/p/one", OccupationPathScope::Exact, 10);
    assert_eq!(omitted_result.matches.len(), 2);
    assert_eq!(
        omitted_result.availability,
        FileOccupationQueryAvailability::Partial
    );
    assert!(!omitted_result.is_confirmed_no_match());

    let handle_bounded = scan_file_occupation_from_proc_root(
        &root,
        1_000,
        FileOccupationScanBounds {
            max_handles_per_process: 2,
            ..FileOccupationScanBounds::default()
        },
        &cancel,
    );
    assert_eq!(
        handle_bounded.scan.status,
        FileOccupationScanStatus::Truncated
    );
    assert_eq!(handle_bounded.scan.omitted_handles, 1);
    assert_eq!(handle_bounded.scan.handles_scanned, 4);
    let process10 = &handle_bounded.processes[0];
    assert_eq!(
        process10
            .handles
            .iter()
            .map(|h| h.handle.fd())
            .collect::<Vec<_>>(),
        vec![Some(1), Some(2)]
    );
    assert_eq!(process10.omitted_handles, 1);
    let missed_handle = handle_bounded.lookup_path("/p/three", OccupationPathScope::Exact, 10);
    assert!(missed_handle.matches.is_empty());
    assert_eq!(
        missed_handle.availability,
        FileOccupationQueryAvailability::Partial
    );
    assert!(!missed_handle.is_confirmed_no_match());

    let path_bounded = scan_file_occupation_from_proc_root(
        &root,
        1_000,
        FileOccupationScanBounds {
            max_path_chars: 4,
            ..FileOccupationScanBounds::default()
        },
        &cancel,
    );
    assert_eq!(
        path_bounded.scan.status,
        FileOccupationScanStatus::Truncated
    );
    assert_eq!(path_bounded.scan.truncated_paths, 5);
    let truncated_handle = &path_bounded.processes[0].handles[0];
    assert_eq!(
        truncated_handle.state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(truncated_handle.raw_target, None);
    assert_eq!(truncated_handle.normalized_path, None);
    let long_path_result = path_bounded.lookup_path("/p/one", OccupationPathScope::Exact, 10);
    assert!(long_path_result.matches.is_empty());
    assert_eq!(
        long_path_result.availability,
        FileOccupationQueryAvailability::Partial
    );
    assert!(!long_path_result.is_confirmed_no_match());
    assert!(long_path_result.failures.iter().any(|failure| {
        matches!(failure.source, FileOccupationFailureSource::Handle { .. })
            && failure.state == DiagnosticEvidenceState::MissingObservation
    }));

    let cancelled_token = FileOccupationCancelToken::new();
    cancelled_token.cancel();
    let cancelled = scan_file_occupation_from_proc_root(
        &root,
        1_000,
        FileOccupationScanBounds::default(),
        &cancelled_token,
    );
    assert_eq!(cancelled.scan.status, FileOccupationScanStatus::Cancelled);
    assert!(cancelled.processes.is_empty());
    let cancelled_result = cancelled.lookup_path("/p/one", OccupationPathScope::Exact, 10);
    assert_eq!(
        cancelled_result.availability,
        FileOccupationQueryAvailability::Unavailable
    );
    assert!(!cancelled_result.is_confirmed_no_match());

    let timed_out = scan_file_occupation_from_proc_root(
        &root,
        1_000,
        FileOccupationScanBounds {
            timeout_ms: 0,
            ..FileOccupationScanBounds::default()
        },
        &cancel,
    );
    assert_eq!(timed_out.scan.status, FileOccupationScanStatus::TimedOut);
    assert!(timed_out.processes.is_empty());
    let timeout_result = timed_out.lookup_path("/p/one", OccupationPathScope::Exact, 10);
    assert_eq!(
        timeout_result.availability,
        FileOccupationQueryAvailability::Unavailable
    );
    assert_eq!(
        timeout_result.evidence,
        DiagnosticEvidenceState::ExternalBlocked
    );
    assert!(!timeout_result.is_confirmed_no_match());

    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn scanner_reports_missing_locks_and_missing_root_without_empty_success() {
    let root = fixture_root("missing");
    create_process(&root, 10, "a", 100, &[(1, "/p/one")]);
    let cancel = FileOccupationCancelToken::new();
    let snapshot = scan_file_occupation_from_proc_root(
        &root,
        1_000,
        FileOccupationScanBounds::default(),
        &cancel,
    );
    assert_eq!(
        snapshot.locks.state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(snapshot.scan.status, FileOccupationScanStatus::Complete);
    let result = snapshot.lookup_path("/p/absent", OccupationPathScope::Exact, 10);
    assert!(result.matches.is_empty());
    assert_eq!(
        result.availability,
        FileOccupationQueryAvailability::Partial
    );
    assert!(!result.is_confirmed_no_match());
    assert!(result.failures.iter().any(|failure| {
        failure.source == FileOccupationFailureSource::Locks
            && failure.state == DiagnosticEvidenceState::MissingObservation
    }));

    let missing_root = root.join("does-not-exist");
    let missing = scan_file_occupation_from_proc_root(
        &missing_root,
        1_000,
        FileOccupationScanBounds::default(),
        &cancel,
    );
    assert_eq!(
        missing.scan.root_state,
        DiagnosticEvidenceState::MissingObservation
    );
    let missing_result = missing.lookup_path("/p/one", OccupationPathScope::Exact, 10);
    assert_eq!(
        missing_result.availability,
        FileOccupationQueryAvailability::Unavailable
    );
    assert!(!missing_result.is_confirmed_no_match());

    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(target_os = "linux")]
#[test]
fn live_proc_scanner_stays_bounded_read_only_and_typed() {
    let cancel = FileOccupationCancelToken::new();
    let snapshot = scan_live_file_occupation(
        1_000,
        FileOccupationScanBounds {
            max_processes: 16,
            max_handles_per_process: 64,
            max_path_chars: 4_096,
            timeout_ms: 2_000,
        },
        &cancel,
    );
    assert!(snapshot.scan.performed);
    assert_eq!(snapshot.scan.root_state, DiagnosticEvidenceState::Observed);
    assert!(snapshot.scan.processes_scanned > 0);
    assert!(snapshot.scan.processes_scanned <= 16);
    let result = snapshot.lookup_path("/dev/null", OccupationPathScope::Exact, 16);
    assert_eq!(result.limit_applied, 16);
    assert!(result.matches.len() <= 16);
    assert!(matches!(
        result.availability,
        FileOccupationQueryAvailability::Complete
            | FileOccupationQueryAvailability::Partial
            | FileOccupationQueryAvailability::Unavailable
    ));
    if result.matches.is_empty() && result.availability == FileOccupationQueryAvailability::Complete
    {
        assert!(result.is_confirmed_no_match());
    }
    assert!(
        result
            .matches
            .iter()
            .all(|m| m.normalized_path == "/dev/null" && !m.ghost)
    );
}
