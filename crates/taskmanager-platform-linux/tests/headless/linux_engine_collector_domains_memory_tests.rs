use super::*;

#[test]
fn sysvipc_shm_table_parses_segments_with_kernel_pid_honesty() {
    let text = "key shmid perms size cpid lpid nattch\n\
         305419896 327681 600 4194304 4242 0 2\n\
         0 327682 644 1048576 0 7777 0\n\
         malformed row\n";
    let segments = parse_sysv_shm_table(text);
    assert_eq!(segments.len(), 2, "malformed rows never fabricate segments");
    assert_eq!(segments[0].id, 327_681);
    assert_eq!(segments[0].creator_pid, Some(4242));
    assert_eq!(segments[0].last_pid, None, "kernel pid 0 records no pid");
    assert_eq!(segments[0].attached_count, 2);
    assert_eq!(segments[1].creator_pid, None);
    assert_eq!(segments[1].last_pid, Some(7777));
}

#[test]
fn fd_pool_parser_reads_allocated_unused_and_maximum() {
    assert_eq!(
        parse_fd_pool("16477\t0\t2097152\n"),
        Some(FdPoolReadout {
            allocated: 16_477,
            unused: 0,
            max: 2_097_152,
        })
    );
    assert_eq!(
        parse_fd_pool("16477 0\n"),
        None,
        "short tables stay uncollected"
    );
    assert_eq!(parse_fd_pool("nope 0 1\n"), None);
    assert_eq!(parse_fd_pool(""), None);
}

#[test]
fn fd_pool_collector_reads_a_fake_proc_root() {
    let root = crate::test_support::repo_temp_dir().join("fd-pool-proc");
    std::fs::create_dir_all(root.join("sys/fs")).expect("create fake proc sysfs");
    std::fs::write(root.join("sys/fs/file-nr"), "2048 16 65536\n").expect("write file-nr");
    assert_eq!(
        collect_fd_pool(&root),
        Some(FdPoolReadout {
            allocated: 2048,
            unused: 16,
            max: 65_536,
        })
    );
    assert_eq!(
        collect_fd_pool(&root.join("missing")),
        None,
        "absent tables stay uncollected, never a zero pool"
    );
}
