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
fn sysvipc_msg_table_parses_depth_bytes_and_kernel_pid_honesty() {
    let text = "key msqid perms cbytes qnum lspid lrpid uid gid cuid cgid stime rtime ctime\n\
         1515870817 917504 600 512 2 4242 0 1000 1000 1000 1000 0 0 0\n\
         0 983040 644 0 0 0 0 0 0 0 0 0 0 0\n\
         malformed row\n";
    let queues = parse_sysvipc_msg_table(text);
    assert_eq!(queues.len(), 2, "malformed rows never fabricate queues");
    assert_eq!(queues[0].id, 917_504);
    assert_eq!(queues[0].depth, 2);
    assert_eq!(queues[0].bytes, 512);
    assert_eq!(queues[0].last_sender_pid, Some(4242));
    assert_eq!(
        queues[0].last_receiver_pid, None,
        "kernel pid 0 records no pid"
    );
    assert_eq!(queues[0].creator_uid, 1000);
    assert_eq!(queues[1].last_sender_pid, None);
}

#[test]
fn msg_queue_collection_reads_limits_and_posix_names_from_fake_roots() {
    let root = crate::test_support::repo_temp_dir().join("msg-queues-proc");
    let mqueue_root = crate::test_support::repo_temp_dir().join("msg-queues-mqueue");
    std::fs::create_dir_all(root.join("sys/kernel")).expect("create fake kernel dir");
    std::fs::write(root.join("sys/kernel/msgmni"), "32000\n").expect("write msgmni");
    std::fs::write(root.join("sys/kernel/msgmnb"), "16384\n").expect("write msgmnb");
    std::fs::write(root.join("sys/kernel/msgmax"), "8192\n").expect("write msgmax");
    std::fs::create_dir_all(&mqueue_root).expect("create fake mqueue dir");
    std::fs::write(mqueue_root.join("telemetry-events"), "").expect("write posix queue");
    std::fs::write(mqueue_root.join("audio-queue"), "").expect("write posix queue");

    let inventory = collect_msg_queues(&root, &mqueue_root);

    assert!(
        inventory.sysv.is_empty(),
        "absent sysvipc table stays empty"
    );
    assert_eq!(inventory.max_queues, Some(32_000));
    assert_eq!(inventory.max_bytes, Some(16_384));
    assert_eq!(inventory.max_msg_bytes, Some(8192));
    assert_eq!(
        inventory.posix_names,
        ["audio-queue", "telemetry-events"],
        "POSIX names enumerate sorted from the mqueue root"
    );
}

#[test]
fn sysvipc_sem_table_parses_sets_with_counts_and_creators() {
    let text = "key semid perms nsems uid gid cuid cgid otime ctime\n\
         1515872016 917504 600 3 1000 1000 1000 1000 0 0\n\
         malformed row\n";
    let sets = parse_sysvipc_sem_table(text);
    assert_eq!(sets.len(), 1, "malformed rows never fabricate sets");
    assert_eq!(sets[0].id, 917_504);
    assert_eq!(sets[0].count, 3);
    assert_eq!(sets[0].creator_uid, 1000);
}

#[test]
fn semaphore_collection_reads_posix_names_from_shm_root() {
    let root = crate::test_support::repo_temp_dir().join("semaphores-proc");
    let shm_root = crate::test_support::repo_temp_dir().join("semaphores-shm");
    std::fs::create_dir_all(&shm_root).expect("create fake shm root");
    std::fs::write(shm_root.join("sem.telemetry-lock"), "").expect("write posix sem");
    std::fs::write(shm_root.join("sem.audio-gate"), "").expect("write posix sem");
    std::fs::write(shm_root.join("unrelated-segment"), "").expect("write non-sem file");

    let inventory = collect_semaphores(&root, &shm_root);

    assert!(
        inventory.sysv.is_empty(),
        "absent sysvipc table stays empty"
    );
    assert_eq!(
        inventory.posix_names,
        ["audio-gate", "telemetry-lock"],
        "only sem.* entries enumerate, sorted"
    );
}

#[test]
fn file_lock_table_parses_types_modes_ranges_and_eof() {
    let text = "1: POSIX ADVISORY WRITE 4242 00:23:20391520 0 EOF\n\
         2: FLOCK ADVISORY READ 7777 00:2a:1048576 4096 8191\n\
         3: OFD POSX WRITE 0 00:23:99 10 20\n\
         malformed row\n";
    let locks = parse_file_locks(text);
    assert_eq!(locks.len(), 3, "malformed rows never fabricate locks");
    // Sorted by (pid, device_inode, start): pid 0 OFD first.
    assert_eq!(locks[0].lock_type, "OFD");
    assert_eq!(locks[0].pid, 0);
    assert_eq!(locks[0].end, Some(20));
    assert_eq!(locks[1].lock_type, "POSIX");
    assert_eq!(locks[1].mode, "WRITE");
    assert_eq!(locks[1].device_inode, "00:23:20391520");
    assert_eq!(locks[1].start, 0);
    assert_eq!(locks[1].end, None, "kernel EOF stays the open-ended marker");
    assert_eq!(locks[2].lock_type, "FLOCK");
    assert_eq!(locks[2].end, Some(8191));
}

#[test]
fn file_lock_collection_reads_a_fake_proc_root() {
    let root = crate::test_support::repo_temp_dir().join("file-locks-proc");
    std::fs::create_dir_all(&root).expect("create fake proc root");
    std::fs::write(
        root.join("locks"),
        "1: POSIX ADVISORY WRITE 4242 00:23:1 0 EOF\n",
    )
    .expect("write locks table");
    let locks = collect_file_locks(&root);
    assert_eq!(locks.len(), 1);
    assert_eq!(locks[0].pid, 4242);
    assert!(
        collect_file_locks(&root.join("missing")).is_empty(),
        "absent tables stay uncollected"
    );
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
