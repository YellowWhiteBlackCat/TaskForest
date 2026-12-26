use super::*;
use taskforest_core::core::device_state::DeviceState;

#[test]
fn classify_covers_socket_pipe_anon_and_paths() {
    assert_eq!(
        classify_open_file_target("socket:[4242]"),
        OpenFileKind::Socket
    );
    assert_eq!(
        classify_open_file_target("pipe:[12345]"),
        OpenFileKind::Pipe
    );
    assert_eq!(
        classify_open_file_target("anon_inode:eventfd"),
        OpenFileKind::Other
    );
    assert_eq!(classify_open_file_target("/dev/null"), OpenFileKind::Device);
    assert_eq!(
        classify_open_file_target("/dev/dri/renderD128"),
        OpenFileKind::Device
    );
    assert_eq!(
        classify_open_file_target("/dev/shm/not-a-device"),
        OpenFileKind::File,
        "pseudo-filesystems under /dev are not device nodes"
    );
    assert_eq!(
        classify_open_file_target("/home/<user>/logs/app.log"),
        OpenFileKind::File
    );
    assert_eq!(
        classify_open_file_target("/run/taskmanager.sock"),
        OpenFileKind::File
    );
    assert_eq!(classify_open_file_target(""), OpenFileKind::File);
}

#[cfg(target_os = "linux")]
#[test]
fn collect_from_proc_dir_classifies_each_descriptor_and_preserves_order() {
    use std::os::unix::fs::symlink;
    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-open-files-{}", std::process::id()));
    let fd_dir = root.join("fd");
    std::fs::create_dir_all(&fd_dir).expect("create fd fixture");
    // Deliberately create descriptors out of fd order to prove sorting.
    symlink("/var/log/app.log", fd_dir.join("7")).expect("ln file");
    symlink("socket:[4242]", fd_dir.join("3")).expect("ln socket");
    symlink("pipe:[12345]", fd_dir.join("4")).expect("ln pipe");
    symlink("anon_inode:eventfd", fd_dir.join("10")).expect("ln anon");

    let facet = collect_open_files_from_proc_dir(&root, 1_000);

    assert_eq!(facet.state, DeviceState::healthy(1_000));
    assert_eq!(facet.unreadable_count, 0);
    let fds: Vec<u32> = facet.entries.iter().map(|entry| entry.fd).collect();
    assert_eq!(fds, vec![3, 4, 7, 10], "entries are sorted by fd");
    assert_eq!(facet.entries[0].kind, OpenFileKind::Socket);
    assert_eq!(facet.entries[1].kind, OpenFileKind::Pipe);
    assert_eq!(facet.entries[2].kind, OpenFileKind::File);
    assert_eq!(facet.entries[2].target.as_deref(), Some("/var/log/app.log"));
    assert_eq!(facet.entries[3].kind, OpenFileKind::Other);

    // A missing fd directory (vanished process) is a typed Stale state.
    std::fs::remove_dir_all(&root).expect("remove fixture");
    let stale = collect_open_files_from_proc_dir(&root, 2_000);
    assert_eq!(stale.state.status, DeviceStatus::Stale);
    assert!(stale.entries.is_empty());
}

#[test]
fn kernel_notifier_kind_recognizes_only_anonymous_notification_inodes() {
    assert_eq!(
        kernel_notifier_kind("anon_inode:[eventfd]"),
        Some(KernelNotifierKind::Eventfd)
    );
    assert_eq!(
        kernel_notifier_kind("anon_inode:[signalfd]"),
        Some(KernelNotifierKind::Signalfd)
    );
    assert_eq!(
        kernel_notifier_kind("anon_inode:[timerfd]"),
        Some(KernelNotifierKind::Timerfd)
    );
    assert_eq!(kernel_notifier_kind("anon_inode:[eventpoll]"), None);
    assert_eq!(kernel_notifier_kind("/var/log/app.log"), None);
    assert_eq!(kernel_notifier_kind("socket:[1]"), None);
}

#[cfg(target_os = "linux")]
#[test]
fn collect_reads_eventfd_signalfd_and_timerfd_notifier_fdinfo() {
    use std::os::unix::fs::symlink;
    let root = crate::test_support::repo_temp_dir().join(format!(
        "taskmanager-open-files-notifiers-{}",
        std::process::id()
    ));
    let fd_dir = root.join("fd");
    let fdinfo_dir = root.join("fdinfo");
    std::fs::create_dir_all(&fd_dir).expect("create fd fixture");
    std::fs::create_dir_all(&fdinfo_dir).expect("create fdinfo fixture");
    symlink("anon_inode:[eventfd]", fd_dir.join("15")).expect("ln eventfd");
    symlink("anon_inode:[signalfd]", fd_dir.join("16")).expect("ln signalfd");
    symlink("anon_inode:[timerfd]", fd_dir.join("17")).expect("ln timerfd");
    std::fs::write(
        fdinfo_dir.join("15"),
        "pos:\t0\nflags:\t02\neventfd-count:               ff\n\
         eventfd-id: 319\neventfd-semaphore: 1\n",
    )
    .expect("write eventfd fdinfo");
    std::fs::write(
        fdinfo_dir.join("16"),
        "pos:\t0\nflags:\t02\nsigmask:\t0000000000000001\n",
    )
    .expect("write signalfd fdinfo");
    std::fs::write(
        fdinfo_dir.join("17"),
        "pos:\t0\nflags:\t02\nclockid: 1\nticks: 42\n",
    )
    .expect("write timerfd fdinfo");

    let facet = collect_open_files_from_proc_dir(&root, 2_000);
    assert_eq!(facet.notifiers.len(), 3);
    assert_eq!(
        facet.notifiers[0],
        KernelEventNotifier {
            fd: 15,
            kind: KernelNotifierKind::Eventfd,
            eventfd_count: Some(255),
            eventfd_semaphore: Some(true),
            signal_mask: None,
            timer_clock_id: None,
        }
    );
    assert_eq!(
        facet.notifiers[1],
        KernelEventNotifier {
            fd: 16,
            kind: KernelNotifierKind::Signalfd,
            eventfd_count: None,
            eventfd_semaphore: None,
            signal_mask: Some(1),
            timer_clock_id: None,
        }
    );
    assert_eq!(
        facet.notifiers[2],
        KernelEventNotifier {
            fd: 17,
            kind: KernelNotifierKind::Timerfd,
            eventfd_count: None,
            eventfd_semaphore: None,
            signal_mask: None,
            timer_clock_id: Some(1),
        }
    );

    // A missing fdinfo file still reports the notifier binding with every
    // counter absent instead of inventing values.
    std::fs::remove_file(fdinfo_dir.join("17")).expect("remove timerfd fdinfo");
    let facet = collect_open_files_from_proc_dir(&root, 3_000);
    assert_eq!(
        facet.notifiers[2],
        KernelEventNotifier {
            fd: 17,
            kind: KernelNotifierKind::Timerfd,
            eventfd_count: None,
            eventfd_semaphore: None,
            signal_mask: None,
            timer_clock_id: None,
        }
    );
    std::fs::remove_dir_all(&root).expect("remove fixture");
}

#[cfg(target_os = "linux")]
#[test]
fn collect_reads_epoll_subscriptions_from_fdinfo() {
    use std::os::unix::fs::symlink;
    let root = crate::test_support::repo_temp_dir().join(format!(
        "taskmanager-open-files-epoll-{}",
        std::process::id()
    ));
    let fd_dir = root.join("fd");
    let fdinfo_dir = root.join("fdinfo");
    std::fs::create_dir_all(&fd_dir).expect("create fd fixture");
    std::fs::create_dir_all(&fdinfo_dir).expect("create fdinfo fixture");
    symlink("anon_inode:[eventpoll]", fd_dir.join("18")).expect("ln eventpoll");
    std::fs::write(
        fdinfo_dir.join("18"),
        "pos:\t0\nflags:\t02\nmnt_id:\t21\nino:\t1093\n\
         tfd:\t\t3\nevents:\t19\ndata:\t\t3\npos:0 ino:a7e0e60 sdev:12\n\
         tfd:\t\t7\nevents:\t4\ndata:\t\t-\npos:0 ino:b8f1f70 sdev:12\n",
    )
    .expect("write eventpoll fdinfo");

    let facet = collect_open_files_from_proc_dir(&root, 2_000);
    assert_eq!(facet.epoll_subscriptions.len(), 2);
    assert_eq!(
        facet.epoll_subscriptions[0],
        EpollSubscription {
            epoll_fd: 18,
            watched_fd: 3,
            events: 0x19,
            data: Some(3),
        }
    );
    assert_eq!(
        facet.epoll_subscriptions[1],
        EpollSubscription {
            epoll_fd: 18,
            watched_fd: 7,
            events: 0x4,
            data: None,
        }
    );

    // A missing fdinfo file yields no subscriptions rather than fabricated
    // watches, and a non-epoll descriptor yields none as well.
    std::fs::remove_file(fdinfo_dir.join("18")).expect("remove eventpoll fdinfo");
    let facet = collect_open_files_from_proc_dir(&root, 3_000);
    assert!(facet.epoll_subscriptions.is_empty());
    assert_eq!(facet.entries.len(), 1, "the descriptor itself stays listed");
    assert!(is_epoll_target("anon_inode:[eventpoll]"));
    assert!(!is_epoll_target("anon_inode:[eventfd]"));
    assert!(!is_epoll_target("/var/log/app.log"));
    std::fs::remove_dir_all(&root).expect("remove fixture");
}

#[test]
fn memfd_seals_parser_reads_the_fdinfo_mask() {
    assert_eq!(
        parse_memfd_seals("pos: 0\nflags: 0100002\nseals: 0x7\n"),
        Some(0x7)
    );
    assert_eq!(parse_memfd_seals("seals:\t0xf\n"), Some(0xf));
    assert_eq!(
        parse_memfd_seals("pos: 0\n"),
        None,
        "no seals line stays uncollected"
    );
    assert_eq!(parse_memfd_seals("seals: nope\n"), None);
}

#[cfg(target_os = "linux")]
#[test]
fn collect_resolves_cross_process_pipe_peer_pids_and_roles() {
    use std::os::unix::fs::symlink;
    let root = crate::test_support::repo_temp_dir().join(format!(
        "taskmanager-open-files-pipe-peers-{}",
        std::process::id()
    ));
    let proc_root = root.join("proc");
    let target = proc_root.join("4242");
    let peer = proc_root.join("4301");
    for dir in [&target, &peer] {
        std::fs::create_dir_all(dir.join("fd")).expect("create fd dir");
        std::fs::create_dir_all(dir.join("fdinfo")).expect("create fdinfo dir");
    }
    symlink("pipe:[525252]", target.join("fd/4")).expect("ln target write pipe");
    symlink("pipe:[999999]", target.join("fd/7")).expect("ln target unmatched pipe");
    symlink("pipe:[525252]", peer.join("fd/5")).expect("ln peer read pipe");
    symlink("pipe:[525252]", peer.join("fd/6")).expect("ln peer write pipe");
    symlink("socket:[525252]", peer.join("fd/8")).expect("ln peer socket");
    std::fs::write(target.join("fdinfo/4"), "pos:\t0\nflags:\t02000001\n")
        .expect("write target write flags");
    std::fs::write(peer.join("fdinfo/5"), "pos:\t0\nflags:\t02000000\n")
        .expect("write peer read flags");
    std::fs::write(peer.join("fdinfo/6"), "pos:\t0\nflags:\t02000001\n")
        .expect("write peer write flags");

    let facet = collect_open_files_from_proc_dir(&target, 3_000);
    assert_eq!(facet.entries.len(), 2);
    assert_eq!(facet.pipe_peer_links.len(), 2);
    assert_eq!(
        facet.pipe_peer_links[0],
        PipePeerLink {
            inode: 525_252,
            local_fd: 4,
            local_role: PipeEndpointRole::Write,
            peer_pid: 4301,
            peer_fd: 5,
            peer_role: PipeEndpointRole::Read,
        }
    );
    assert_eq!(
        facet.pipe_peer_links[1],
        PipePeerLink {
            inode: 525_252,
            local_fd: 4,
            local_role: PipeEndpointRole::Write,
            peer_pid: 4301,
            peer_fd: 6,
            peer_role: PipeEndpointRole::Write,
        }
    );

    // Removing peer fdinfo leaves the role typed Unknown rather than guessing.
    std::fs::remove_file(peer.join("fdinfo/5")).expect("remove peer fdinfo");
    let unknown_role = collect_open_files_from_proc_dir(&target, 4_000);
    assert_eq!(
        unknown_role.pipe_peer_links[0].peer_role,
        PipeEndpointRole::Unknown
    );
    std::fs::remove_dir_all(&root).expect("remove fixture");
}

#[test]
#[ignore = "host-dependent: creates a live Unix socket pair and reads ss socket diagnostics"]
fn live_unix_socket_pair_resolves_peer_via_collected_open_files() {
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;

    let (left, right) = UnixStream::pair().expect("create Unix socket pair");
    let local_fd = left.as_raw_fd() as u32;
    let proc_dir = std::path::Path::new("/proc").join(std::process::id().to_string());
    let facet = collect_open_files_from_proc_dir(&proc_dir, 5_000);
    let link = facet
        .uds_peer_links
        .iter()
        .find(|link| link.local_fd == local_fd)
        .expect("live socket fd resolves to its peer endpoint");
    assert!(link.peer_inode.is_some(), "peer inode is observed by ss");
    assert_eq!(link.peer_pid, Some(std::process::id()));
    assert!(
        link.peer_comm
            .as_deref()
            .is_some_and(|comm| !comm.is_empty()),
        "ss reports the peer command name when readable"
    );
    drop((left, right));
}
