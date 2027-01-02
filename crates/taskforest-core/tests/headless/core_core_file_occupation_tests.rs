//! Behavior tests for file-occupation reverse lookup, ghost audit, typed
//! partial results, bounds, deterministic ordering, and serialization.

use super::*;

fn handle_obs(
    fd: u32,
    raw: &str,
    normalized: Option<&str>,
    ghost: bool,
    kind: OccupationTargetKind,
) -> FileHandleObservation {
    FileHandleObservation {
        handle: OccupationHandle::FileDescriptor(fd),
        state: DiagnosticEvidenceState::Observed,
        raw_target: Some(raw.to_owned()),
        normalized_path: normalized.map(str::to_owned),
        ghost,
        kind,
    }
}

fn process_obs(
    pid: u32,
    start_token: Option<u64>,
    name: Option<&str>,
    namespace_inode: Option<u64>,
    host_namespace_inode: Option<u64>,
    handles: Vec<FileHandleObservation>,
) -> ProcessFileObservation {
    ProcessFileObservation {
        identity: OccupationProcessIdentity::new(pid, start_token, name.map(str::to_owned)),
        mount: ProcessMountView {
            namespace_inode,
            host_namespace_inode,
            root_path: None,
            root_fs_type: None,
        },
        state: DiagnosticEvidenceState::Observed,
        handles,
        omitted_handles: 0,
    }
}

fn summary(processes: &[ProcessFileObservation]) -> FileOccupationScanSummary {
    FileOccupationScanSummary {
        performed: true,
        root_state: DiagnosticEvidenceState::Observed,
        status: FileOccupationScanStatus::Complete,
        processes_scanned: processes.len(),
        handles_scanned: processes.iter().map(|p| p.handles.len()).sum(),
        omitted_processes: 0,
        omitted_handles: 0,
        truncated_paths: 0,
    }
}

fn lock_entry(pid: Option<u32>, id: &str, mode: &str, status: FileLockStatus) -> FileLockEntry {
    FileLockEntry {
        lock_id: id.to_owned(),
        lock_type: "POSIX".to_owned(),
        class: "ADVISORY".to_owned(),
        mode: mode.to_owned(),
        status,
        pid,
        device: "08:01".to_owned(),
        inode: 42,
        start: 0,
        end: None,
    }
}

fn query(path: &str, scope: OccupationPathScope, limit: usize) -> FileOccupationQuery {
    FileOccupationQuery {
        path: path.to_owned(),
        scope,
        mount_namespace_inode: None,
        include_ghosts: true,
        limit,
    }
}

fn complete_snapshot(
    processes: Vec<ProcessFileObservation>,
    locks: Vec<FileLockEntry>,
) -> FileOccupationSnapshot {
    let scan = summary(&processes);
    FileOccupationSnapshot {
        observed_at_ms: Some(1_000),
        processes,
        locks: FileLockInventory {
            state: DiagnosticEvidenceState::Observed,
            entries: locks,
        },
        scan,
    }
}

fn path_obs(pid: u32, token: u64, fd: u32, path: &str) -> ProcessFileObservation {
    process_obs(
        pid,
        Some(token),
        Some("worker"),
        Some(42),
        Some(42),
        vec![handle_obs(
            fd,
            path,
            normalize_occupation_path(path).as_deref(),
            path.ends_with(" (deleted)"),
            OccupationTargetKind::Path,
        )],
    )
}

#[test]
fn reverse_lookup_matches_files_directories_and_normalizes_paths() {
    let locks = vec![
        lock_entry(Some(100), "1", "WRITE", FileLockStatus::Held),
        lock_entry(Some(100), "2", "READ", FileLockStatus::Blocked),
        lock_entry(None, "3", "WRITE", FileLockStatus::Held),
    ];
    let processes = vec![
        path_obs(100, 7_000, 7, "/var/log/app.log"),
        path_obs(200, 8_000, 5, "/var/log/app.log (deleted)"),
        process_obs(
            300,
            None,
            Some("init"),
            Some(42),
            Some(42),
            vec![handle_obs(
                1,
                "/var/log/app.log",
                Some("/var/log/app.log"),
                false,
                OccupationTargetKind::Path,
            )],
        ),
        path_obs(400, 9_000, 2, "/var/log2/other.log"),
        path_obs(500, 9_500, 3, "/var/log/archive/old.log"),
    ];
    let snapshot = complete_snapshot(processes, locks);

    let exact = snapshot.lookup_path("/var//log/./app.log/", OccupationPathScope::Exact, 10);
    assert_eq!(exact.total_matched, 3);
    assert_eq!(exact.matches.len(), 3);
    assert!(!exact.truncated);
    assert_eq!(
        exact.availability,
        FileOccupationQueryAvailability::Complete
    );
    assert_eq!(exact.evidence, DiagnosticEvidenceState::Observed);
    assert!(exact.failures.is_empty());
    assert!(!exact.is_confirmed_no_match());

    let order: Vec<(u32, u32, bool)> = exact
        .matches
        .iter()
        .map(|m| (m.process.pid, m.handle.fd().expect("fd handle"), m.ghost))
        .collect();
    assert_eq!(
        order,
        vec![(100, 7, false), (300, 1, false), (200, 5, true)]
    );

    let live_match = &exact.matches[0];
    assert_eq!(live_match.process.process_name.as_deref(), Some("worker"));
    assert_eq!(
        live_match.process.live_key().map(|key| key.start_token()),
        Some(7_000)
    );
    assert_eq!(live_match.raw_target, "/var/log/app.log");
    assert_eq!(live_match.normalized_path, "/var/log/app.log");
    assert_eq!(live_match.kind, OccupationTargetKind::Path);
    assert_eq!(live_match.locks.len(), 2);
    assert!(live_match.locks.iter().all(|lock| lock.pid == Some(100)));
    assert_eq!(live_match.locks[0].mode, "WRITE");
    assert!(
        live_match
            .locks
            .iter()
            .any(|lock| lock.status == FileLockStatus::Blocked)
    );
    assert_eq!(exact.matches[1].process.live_key(), None);
    assert!(exact.matches[1].process.live_key().is_none());
    assert!(exact.matches[2].ghost);
    assert!(exact.matches[2].locks.is_empty());

    // A query path carrying the deleted marker still matches the original path.
    let deleted_query =
        snapshot.lookup_path("/var/log/app.log (deleted)", OccupationPathScope::Exact, 10);
    assert_eq!(deleted_query.total_matched, 3);

    let without_ghosts =
        snapshot.reverse_lookup(&query("/var/log/app.log", OccupationPathScope::Exact, 10));
    assert_eq!(without_ghosts.total_matched, 3);
    let mut no_ghost_query = query("/var/log/app.log", OccupationPathScope::Exact, 10);
    no_ghost_query.include_ghosts = false;
    let filtered = snapshot.reverse_lookup(&no_ghost_query);
    assert_eq!(filtered.total_matched, 2);
    assert!(filtered.matches.iter().all(|m| !m.ghost));

    // Directory subtree stops at a path-component boundary.
    let subtree = snapshot.lookup_path("/var/log", OccupationPathScope::DirectorySubtree, 10);
    assert_eq!(subtree.total_matched, 4);
    assert!(
        subtree
            .matches
            .iter()
            .all(|m| m.normalized_path.starts_with("/var/log"))
    );
    assert!(!subtree.matches.iter().any(|m| m.process.pid == 400));

    let root = snapshot.lookup_path("/", OccupationPathScope::DirectorySubtree, 10);
    assert_eq!(root.total_matched, 5);
}

#[test]
fn ghost_audit_finds_deleted_but_held_files_only() {
    let processes = vec![
        path_obs(100, 7_000, 7, "/var/log/live.log"),
        path_obs(200, 8_000, 5, "/var/log/removed.log (deleted)"),
        process_obs(
            300,
            Some(9_000),
            Some("sock"),
            Some(42),
            Some(42),
            vec![FileHandleObservation {
                handle: OccupationHandle::FileDescriptor(4),
                state: DiagnosticEvidenceState::Observed,
                raw_target: Some("socket:[1234]".to_owned()),
                normalized_path: None,
                ghost: false,
                kind: OccupationTargetKind::Socket,
            }],
        ),
    ];
    let snapshot = complete_snapshot(processes, Vec::new());
    let audit = snapshot.ghost_audit(10);
    assert_eq!(
        audit.availability,
        FileOccupationQueryAvailability::Complete
    );
    assert_eq!(audit.total_matched, 1);
    assert_eq!(audit.matches[0].process.pid, 200);
    assert_eq!(audit.matches[0].normalized_path, "/var/log/removed.log");
    assert_eq!(
        audit.matches[0].raw_target,
        "/var/log/removed.log (deleted)"
    );
    assert!(audit.matches[0].ghost);
    assert!(!audit.is_confirmed_no_match());
}

#[test]
fn mount_namespace_views_distinguish_host_and_isolated_holders() {
    let mut isolated = path_obs(200, 8_000, 5, "/data/shared.db");
    isolated.mount.namespace_inode = Some(99);
    isolated.mount.host_namespace_inode = Some(42);
    isolated.mount.root_path = Some("/var/lib/container/merged".to_owned());
    isolated.mount.root_fs_type = Some("overlay".to_owned());
    let unknown = process_obs(
        300,
        Some(9_000),
        Some("unknown"),
        None,
        Some(42),
        vec![handle_obs(
            2,
            "/data/shared.db",
            Some("/data/shared.db"),
            false,
            OccupationTargetKind::Path,
        )],
    );
    let snapshot = complete_snapshot(
        vec![
            path_obs(100, 7_000, 7, "/data/shared.db"),
            isolated,
            unknown,
        ],
        Vec::new(),
    );

    let all = snapshot.lookup_path("/data/shared.db", OccupationPathScope::Exact, 10);
    assert_eq!(all.total_matched, 3);
    let relations: Vec<(u32, MountNamespaceRelation)> = all
        .matches
        .iter()
        .map(|m| (m.process.pid, m.mount.relation()))
        .collect();
    assert_eq!(
        relations,
        vec![
            (100, MountNamespaceRelation::Host),
            (200, MountNamespaceRelation::Isolated),
            (300, MountNamespaceRelation::Unknown),
        ]
    );
    assert_eq!(
        all.matches[1].mount.relation(),
        MountNamespaceRelation::Isolated
    );
    assert_eq!(
        all.matches[2].mount.relation(),
        MountNamespaceRelation::Unknown
    );
    assert_eq!(
        all.matches[1].mount.root_path.as_deref(),
        Some("/var/lib/container/merged")
    );

    let mut isolated_query = query("/data/shared.db", OccupationPathScope::Exact, 10);
    isolated_query.mount_namespace_inode = Some(99);
    let isolated_only = snapshot.reverse_lookup(&isolated_query);
    assert_eq!(isolated_only.total_matched, 1);
    assert_eq!(isolated_only.matches[0].process.pid, 200);
    assert_eq!(
        isolated_only.availability,
        FileOccupationQueryAvailability::Complete
    );

    let mut absent_query = query("/data/shared.db", OccupationPathScope::Exact, 10);
    absent_query.mount_namespace_inode = Some(1234);
    let absent_namespace = snapshot.reverse_lookup(&absent_query);
    assert_eq!(absent_namespace.total_matched, 0);
    assert!(absent_namespace.is_confirmed_no_match());
}

#[test]
fn permission_denied_process_and_handle_failures_produce_partial_results() {
    let mut denied_process =
        process_obs(200, None, Some("root-only"), Some(42), Some(42), Vec::new());
    denied_process.state = DiagnosticEvidenceState::PermissionDenied;
    let denied_handle_process = process_obs(
        300,
        Some(9_000),
        Some("mixed"),
        Some(42),
        Some(42),
        vec![
            handle_obs(
                4,
                "/data/a.bin",
                Some("/data/a.bin"),
                false,
                OccupationTargetKind::Path,
            ),
            FileHandleObservation {
                handle: OccupationHandle::FileDescriptor(9),
                state: DiagnosticEvidenceState::PermissionDenied,
                raw_target: None,
                normalized_path: None,
                ghost: false,
                kind: OccupationTargetKind::Other,
            },
        ],
    );
    let snapshot = complete_snapshot(
        vec![
            path_obs(100, 7_000, 3, "/data/a.bin"),
            denied_process,
            denied_handle_process,
        ],
        Vec::new(),
    );

    let hit = snapshot.lookup_path("/data/a.bin", OccupationPathScope::Exact, 10);
    assert_eq!(hit.matches.len(), 2);
    assert_eq!(hit.availability, FileOccupationQueryAvailability::Partial);
    assert_eq!(hit.evidence, DiagnosticEvidenceState::PermissionDenied);
    assert!(!hit.is_confirmed_no_match());
    assert!(hit.failures.contains(&FileOccupationFailure {
        source: FileOccupationFailureSource::Process {
            identity: OccupationProcessIdentity::new(200, None, Some("root-only".to_owned())),
        },
        state: DiagnosticEvidenceState::PermissionDenied,
    }));
    assert!(hit.failures.contains(&FileOccupationFailure {
        source: FileOccupationFailureSource::Handle {
            identity: OccupationProcessIdentity::new(300, Some(9_000), Some("mixed".to_owned())),
            handle: OccupationHandle::FileDescriptor(9),
        },
        state: DiagnosticEvidenceState::PermissionDenied,
    }));

    let miss = snapshot.lookup_path("/data/absent.bin", OccupationPathScope::Exact, 10);
    assert!(miss.matches.is_empty());
    assert_eq!(miss.availability, FileOccupationQueryAvailability::Partial);
    assert!(!miss.is_confirmed_no_match());
    assert_eq!(miss.failures.len(), 2);

    let all_denied = complete_snapshot(
        vec![{
            let mut process = process_obs(10, None, None, None, None, Vec::new());
            process.state = DiagnosticEvidenceState::PermissionDenied;
            process
        }],
        Vec::new(),
    );
    let unavailable = all_denied.lookup_path("/data/a.bin", OccupationPathScope::Exact, 10);
    assert_eq!(
        unavailable.availability,
        FileOccupationQueryAvailability::Unavailable
    );
    assert_eq!(
        unavailable.evidence,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert!(!unavailable.is_confirmed_no_match());
}

#[test]
fn confirmed_no_match_requires_a_fully_observed_scan() {
    let unscanned = FileOccupationSnapshot::default();
    let result = unscanned.lookup_path("/tmp/absent", OccupationPathScope::Exact, 10);
    assert!(result.matches.is_empty());
    assert_eq!(
        result.availability,
        FileOccupationQueryAvailability::Unavailable
    );
    assert_eq!(result.evidence, DiagnosticEvidenceState::MissingObservation);
    assert!(!result.is_confirmed_no_match());
    assert!(result.failures.iter().any(|failure| {
        failure.source == FileOccupationFailureSource::Scan
            && failure.state == DiagnosticEvidenceState::MissingObservation
    }));

    let empty_observed = complete_snapshot(Vec::new(), Vec::new());
    let confirmed = empty_observed.lookup_path("/tmp/absent", OccupationPathScope::Exact, 10);
    assert!(confirmed.matches.is_empty());
    assert_eq!(
        confirmed.availability,
        FileOccupationQueryAvailability::Complete
    );
    assert_eq!(confirmed.evidence, DiagnosticEvidenceState::Observed);
    assert!(confirmed.failures.is_empty());
    assert!(confirmed.is_confirmed_no_match());

    // A truncated scan with one observed process stays partial and never
    // claims confirmed no-match.
    let mut truncated = complete_snapshot(vec![path_obs(100, 7_000, 3, "/data/other")], Vec::new());
    truncated.scan.status = FileOccupationScanStatus::Truncated;
    truncated.scan.omitted_processes = 5;
    let partial = truncated.lookup_path("/data/absent", OccupationPathScope::Exact, 10);
    assert!(partial.matches.is_empty());
    assert_eq!(
        partial.availability,
        FileOccupationQueryAvailability::Partial
    );
    assert_eq!(
        partial.evidence,
        DiagnosticEvidenceState::MissingObservation
    );
    assert!(!partial.is_confirmed_no_match());
    assert!(partial.failures.iter().any(|failure| {
        failure.source == FileOccupationFailureSource::Scan
            && failure.state == DiagnosticEvidenceState::MissingObservation
    }));

    // A timed-out scan surfaces ExternalBlocked.
    let mut timed_out = complete_snapshot(vec![path_obs(100, 7_000, 3, "/data/other")], Vec::new());
    timed_out.scan.status = FileOccupationScanStatus::TimedOut;
    let timeout = timed_out.lookup_path("/data/absent", OccupationPathScope::Exact, 10);
    assert_eq!(
        timeout.availability,
        FileOccupationQueryAvailability::Partial
    );
    assert_eq!(timeout.evidence, DiagnosticEvidenceState::ExternalBlocked);
    assert!(timeout.failures.iter().any(|failure| {
        failure.source == FileOccupationFailureSource::Scan
            && failure.state == DiagnosticEvidenceState::ExternalBlocked
    }));

    // Cancelled before observing any process is unavailable, not a no-match.
    let mut cancelled = complete_snapshot(Vec::new(), Vec::new());
    cancelled.scan.status = FileOccupationScanStatus::Cancelled;
    let cancelled_result = cancelled.lookup_path("/tmp/absent", OccupationPathScope::Exact, 10);
    assert_eq!(
        cancelled_result.availability,
        FileOccupationQueryAvailability::Unavailable
    );
    assert!(!cancelled_result.is_confirmed_no_match());
}

#[test]
fn query_limits_truncate_deterministically_and_bounds_clamp() {
    let snapshot = complete_snapshot(
        vec![
            path_obs(100, 7_000, 9, "/data/file"),
            path_obs(100, 7_000, 2, "/data/file"),
            path_obs(50, 5_000, 8, "/data/file"),
        ],
        Vec::new(),
    );
    let limited = snapshot.lookup_path("/data/file", OccupationPathScope::Exact, 2);
    assert_eq!(limited.total_matched, 3);
    assert_eq!(limited.matches.len(), 2);
    assert!(limited.truncated);
    assert_eq!(limited.limit_applied, 2);
    assert_eq!(
        limited.availability,
        FileOccupationQueryAvailability::Complete
    );
    let order: Vec<(u32, u32)> = limited
        .matches
        .iter()
        .map(|m| (m.process.pid, m.handle.fd().expect("fd")))
        .collect();
    assert_eq!(order, vec![(50, 8), (100, 2)]);

    let query = query("/data/file", OccupationPathScope::Exact, usize::MAX);
    assert_eq!(query.effective_limit(), MAX_FILE_OCCUPATION_QUERY_LIMIT);

    let hardened = FileOccupationScanBounds {
        max_processes: 0,
        max_handles_per_process: usize::MAX,
        max_path_chars: 0,
        timeout_ms: u64::MAX,
    }
    .hardened();
    assert_eq!(hardened.max_processes, 1);
    assert_eq!(
        hardened.max_handles_per_process,
        MAX_FILE_OCCUPATION_MAX_HANDLES_PER_PROCESS
    );
    assert_eq!(hardened.max_path_chars, 1);
    assert_eq!(hardened.timeout_ms, MAX_FILE_OCCUPATION_TIMEOUT_MS);

    let token = FileOccupationCancelToken::new();
    assert!(!token.is_cancelled());
    let clone = token.clone();
    token.cancel();
    assert!(clone.is_cancelled());
}

#[test]
fn path_normalization_and_deleted_suffix_helpers_are_pure_and_safe() {
    assert_eq!(split_deleted_suffix("/tmp/a (deleted)"), ("/tmp/a", true));
    assert_eq!(split_deleted_suffix("/tmp/a"), ("/tmp/a", false));
    assert_eq!(split_deleted_suffix(" (deleted)"), ("", true));
    assert_eq!(
        normalize_occupation_path("/a//b/./c/../d/").as_deref(),
        Some("/a/b/d")
    );
    assert_eq!(normalize_occupation_path("/").as_deref(), Some("/"));
    assert_eq!(
        normalize_occupation_path("/tmp/my app.log (deleted)").as_deref(),
        Some("/tmp/my app.log")
    );
    assert_eq!(
        normalize_occupation_path("a/b/../c").as_deref(),
        Some("a/c")
    );
    assert_eq!(normalize_occupation_path("../a").as_deref(), Some("../a"));
    assert_eq!(normalize_occupation_path("/..").as_deref(), Some("/"));
    assert_eq!(normalize_occupation_path(""), None);
    assert_eq!(normalize_occupation_path(" (deleted)"), None);
    assert_eq!(normalize_occupation_path("/a\0b"), None);
    let matches = |candidate: &str, query: &str, scope: OccupationPathScope| {
        let Some(candidate) = normalize_occupation_path(candidate) else {
            return false;
        };
        let Some(query) = normalize_occupation_path(query) else {
            return false;
        };
        matches_normalized(&candidate, &query, scope)
    };
    assert!(matches(
        "/var/log/app.log (deleted)",
        "/var/log/./app.log",
        OccupationPathScope::Exact
    ));
    assert!(matches(
        "/var/log/sub/file",
        "/var/log",
        OccupationPathScope::DirectorySubtree
    ));
    assert!(!matches(
        "/var/log2/file",
        "/var/log",
        OccupationPathScope::DirectorySubtree
    ));
    assert!(!matches(
        "/var/log/file",
        "/var/log",
        OccupationPathScope::Exact
    ));
    assert!(matches(
        "/anything",
        "/",
        OccupationPathScope::DirectorySubtree
    ));
}

#[test]
fn snapshot_and_query_results_round_trip_through_json() {
    let snapshot = complete_snapshot(
        vec![path_obs(100, 7_000, 3, "/data/file (deleted)")],
        vec![lock_entry(Some(100), "1", "WRITE", FileLockStatus::Held)],
    );
    let encoded = serde_json::to_string(&snapshot).expect("snapshot serializes");
    let decoded: FileOccupationSnapshot =
        serde_json::from_str(&encoded).expect("snapshot deserializes");
    assert_eq!(decoded, snapshot);

    let result = snapshot.lookup_path("/data/file", OccupationPathScope::Exact, 10);
    let encoded_result = serde_json::to_string(&result).expect("result serializes");
    let decoded_result: FileOccupationQueryResult =
        serde_json::from_str(&encoded_result).expect("result deserializes");
    assert_eq!(decoded_result, result);
    assert_eq!(decoded_result.matches[0].handle.fd(), Some(3));
    assert!(decoded_result.matches[0].ghost);
    let value: serde_json::Value =
        serde_json::from_str(&encoded_result).expect("result is valid json");
    assert_eq!(value["availability"], "complete");
    assert_eq!(value["evidence"], "observed");
}
