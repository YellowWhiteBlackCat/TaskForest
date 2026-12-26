use super::*;

fn descriptor(pid: u32, fd: u32, inode: u64, role: PipeEndpointRole) -> PipeDescriptor {
    PipeDescriptor {
        pid,
        fd,
        inode,
        role,
    }
}

#[test]
fn pipe_inode_and_access_mode_parsers_are_strict() {
    assert_eq!(pipe_descriptor_inode("pipe:[525252]"), Some(525_252));
    assert_eq!(
        pipe_descriptor_inode("pipe:[77] (deleted)"),
        Some(77),
        "a deleted marker does not hide the inode"
    );
    assert_eq!(pipe_descriptor_inode("FIFO:[77]"), None);
    assert_eq!(pipe_descriptor_inode("socket:[77]"), None);
    assert_eq!(pipe_descriptor_inode("pipe:[not-a-number]"), None);
    assert_eq!(pipe_descriptor_inode("pipe:[]"), None);

    assert_eq!(
        pipe_endpoint_role_from_flags(0o0200_0000),
        PipeEndpointRole::Read
    );
    assert_eq!(
        pipe_endpoint_role_from_flags(0o0200_0001),
        PipeEndpointRole::Write
    );
    assert_eq!(
        pipe_endpoint_role_from_flags(0o0200_0002),
        PipeEndpointRole::ReadWrite
    );
    assert_eq!(
        pipe_endpoint_role_from_flags(0o0200_0003),
        PipeEndpointRole::Unknown
    );
}

#[test]
fn resolver_links_only_cross_process_holders_of_the_same_inode() {
    let holders = vec![
        descriptor(4242, 4, 525_252, PipeEndpointRole::Write),
        descriptor(4301, 5, 525_252, PipeEndpointRole::Read),
        descriptor(4301, 6, 525_252, PipeEndpointRole::Write),
        descriptor(4402, 9, 999_999, PipeEndpointRole::Read),
        descriptor(4242, 7, 777_777, PipeEndpointRole::Read),
    ];
    let links = resolve_pipe_peer_links(4242, &holders);
    assert_eq!(
        links,
        vec![
            PipePeerLink {
                inode: 525_252,
                local_fd: 4,
                local_role: PipeEndpointRole::Write,
                peer_pid: 4301,
                peer_fd: 5,
                peer_role: PipeEndpointRole::Read,
            },
            PipePeerLink {
                inode: 525_252,
                local_fd: 4,
                local_role: PipeEndpointRole::Write,
                peer_pid: 4301,
                peer_fd: 6,
                peer_role: PipeEndpointRole::Write,
            },
        ],
        "same-process descriptors and other inodes never become peer links"
    );
}

#[test]
fn resolver_returns_no_links_when_only_the_target_holds_the_pipe() {
    let holders = vec![
        descriptor(4242, 4, 525_252, PipeEndpointRole::Read),
        descriptor(4242, 5, 525_252, PipeEndpointRole::Write),
    ];
    assert!(resolve_pipe_peer_links(4242, &holders).is_empty());
    assert!(resolve_pipe_peer_links(9_999, &holders).is_empty());
}

#[test]
fn resolver_deduplicates_sorts_and_bounds_links() {
    let mut holders = vec![descriptor(4242, 9, 100, PipeEndpointRole::Read)];
    for peer_pid in (1..=200_u32).rev() {
        holders.push(descriptor(
            peer_pid,
            3,
            100,
            if peer_pid % 2 == 0 {
                PipeEndpointRole::Write
            } else {
                PipeEndpointRole::Read
            },
        ));
    }
    holders.push(descriptor(1, 3, 100, PipeEndpointRole::Read));
    let links = resolve_pipe_peer_links(4242, &holders);
    assert_eq!(links.len(), MAX_PIPE_PEER_LINKS);
    assert_eq!(links[0].peer_pid, 1);
    assert_eq!(links[1].peer_pid, 2);
    assert!(links.windows(2).all(|window| window[0] <= window[1]));
    assert_eq!(
        links.iter().filter(|link| link.peer_pid == 1).count(),
        1,
        "duplicate holder observations collapse to one link"
    );
}

#[test]
fn role_tokens_are_stable() {
    assert_eq!(PipeEndpointRole::Read.as_str(), "read");
    assert_eq!(PipeEndpointRole::Write.as_str(), "write");
    assert_eq!(PipeEndpointRole::ReadWrite.as_str(), "read_write");
    assert_eq!(PipeEndpointRole::Unknown.as_str(), "unknown");
}
