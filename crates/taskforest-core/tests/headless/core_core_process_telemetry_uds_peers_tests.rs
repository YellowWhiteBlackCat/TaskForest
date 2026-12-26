use crate::core::process_telemetry::{
    MAX_UDS_PEER_LINKS, UdsSocketDescriptor, UdsSocketObservation, resolve_uds_peer_links,
    socket_descriptor_inode,
};

fn observation(
    inode: u64,
    endpoint: Option<&str>,
    peer_inode: Option<u64>,
    owner_pid: Option<u32>,
    owner_comm: Option<&str>,
) -> UdsSocketObservation {
    UdsSocketObservation {
        inode,
        endpoint: endpoint.map(ToOwned::to_owned),
        peer_inode,
        peer_endpoint: None,
        owner_pid,
        owner_comm: owner_comm.map(ToOwned::to_owned),
    }
}

#[test]
fn resolves_local_descriptor_to_peer_endpoint_and_partner_process() {
    let observations = vec![
        observation(48_061, None, Some(62_049), Some(12_361), Some("ChatGPT")),
        observation(
            62_049,
            Some("/run/user/1000/bus"),
            Some(48_061),
            Some(2_008),
            Some("dbus-broker"),
        ),
    ];
    let links = resolve_uds_peer_links(
        &[UdsSocketDescriptor {
            fd: 32,
            inode: 48_061,
        }],
        &observations,
    );
    assert_eq!(links.len(), 1);
    assert_eq!(
        links[0],
        super::UdsPeerLink {
            local_fd: 32,
            local_inode: 48_061,
            local_endpoint: None,
            peer_inode: Some(62_049),
            peer_endpoint: Some("/run/user/1000/bus".to_owned()),
            peer_pid: Some(2_008),
            peer_comm: Some("dbus-broker".to_owned()),
        }
    );
}

#[test]
fn listening_or_unobserved_sockets_produce_no_peer_link() {
    let observations = vec![
        observation(
            20_616,
            Some("/run/polkit/agent-helper.socket"),
            None,
            Some(1_200),
            Some("polkitd"),
        ),
        observation(30_000, Some("/tmp/a"), Some(30_001), Some(1), Some("a")),
    ];
    let local = [
        UdsSocketDescriptor {
            fd: 3,
            inode: 20_616,
        },
        UdsSocketDescriptor {
            fd: 4,
            inode: 99_999,
        },
        UdsSocketDescriptor {
            fd: 5,
            inode: 30_000,
        },
    ];
    let links = resolve_uds_peer_links(&local, &observations);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].local_fd, 5);
    assert_eq!(links[0].peer_inode, Some(30_001));
    assert_eq!(links[0].peer_pid, None, "unobserved peer owner stays None");
    assert_eq!(links[0].peer_endpoint, None);
}

#[test]
fn direct_peer_endpoint_is_preserved_when_peer_observation_is_missing() {
    let observations = vec![UdsSocketObservation {
        inode: 100,
        endpoint: Some("/tmp/client".to_owned()),
        peer_inode: Some(200),
        peer_endpoint: Some("/tmp/server".to_owned()),
        owner_pid: Some(10),
        owner_comm: Some("client".to_owned()),
    }];
    let links = resolve_uds_peer_links(&[UdsSocketDescriptor { fd: 9, inode: 100 }], &observations);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].local_endpoint.as_deref(), Some("/tmp/client"));
    assert_eq!(links[0].peer_endpoint.as_deref(), Some("/tmp/server"));
    assert_eq!(links[0].peer_pid, None);
}

#[test]
fn links_are_sorted_deduplicated_and_bounded() {
    let observations: Vec<UdsSocketObservation> = (0..(MAX_UDS_PEER_LINKS as u64 + 10))
        .flat_map(|index| {
            let local_inode = 10_000 + index;
            let peer_inode = 20_000 + index;
            [
                observation(local_inode, None, Some(peer_inode), Some(1), Some("local")),
                observation(peer_inode, None, Some(local_inode), Some(2), Some("peer")),
            ]
        })
        .collect();
    let mut local: Vec<UdsSocketDescriptor> = (0..(MAX_UDS_PEER_LINKS as u64 + 10))
        .rev()
        .map(|index| UdsSocketDescriptor {
            fd: index as u32,
            inode: 10_000 + index,
        })
        .collect();
    local.push(local[0]);
    let links = resolve_uds_peer_links(&local, &observations);
    assert_eq!(links.len(), MAX_UDS_PEER_LINKS);
    assert!(links.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(links[0].local_fd, 0);
}

#[test]
fn socket_descriptor_inode_parses_only_socket_targets() {
    assert_eq!(socket_descriptor_inode("socket:[4242]"), Some(4_242));
    assert_eq!(
        socket_descriptor_inode("socket:[4242] (deleted)"),
        Some(4_242)
    );
    assert_eq!(socket_descriptor_inode("pipe:[4242]"), None);
    assert_eq!(socket_descriptor_inode("socket:[bad]"), None);
    assert_eq!(socket_descriptor_inode("/run/app.sock"), None);
}
