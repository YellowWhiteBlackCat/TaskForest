use super::*;
use taskforest_core::core::process_telemetry::UdsPeerLink;
use taskmanager_application::i18n::{Language, more_rows_label, with_language};

fn link(local_fd: u32, local_inode: u64) -> UdsPeerLink {
    UdsPeerLink {
        local_fd,
        local_inode,
        local_endpoint: None,
        peer_inode: Some(local_inode + 100_000),
        peer_endpoint: None,
        peer_pid: Some(4300 + local_fd),
        peer_comm: Some("peer".to_owned()),
    }
}

#[test]
fn uds_peer_summary_and_rows_render_endpoints_and_partner_process() {
    with_language(Language::En, || {
        assert_eq!(uds_peer_summary(&[]), None);
        assert!(uds_peer_rows(&[]).is_empty());
        let links = vec![
            UdsPeerLink {
                local_fd: 32,
                local_inode: 48_061,
                local_endpoint: None,
                peer_inode: Some(62_049),
                peer_endpoint: Some("/run/user/1000/bus".to_owned()),
                peer_pid: Some(2_008),
                peer_comm: Some("dbus-broker".to_owned()),
            },
            UdsPeerLink {
                local_fd: 9,
                local_inode: 10_000,
                local_endpoint: Some("/tmp/client.sock".to_owned()),
                peer_inode: Some(20_000),
                peer_endpoint: None,
                peer_pid: None,
                peer_comm: None,
            },
        ];
        assert_eq!(uds_peer_summary(&links).as_deref(), Some("UDS peers · 2"));
        assert_eq!(
            uds_peer_rows(&links),
            vec![
                "fd 32 socket:[48061] → /run/user/1000/bus · pid 2008 (dbus-broker) · inode 48061"
                    .to_owned(),
                "fd 9 /tmp/client.sock → socket:[20000] · — · inode 10000".to_owned(),
            ]
        );
    });
}

#[test]
fn uds_peer_rows_bound_display_and_report_hidden_links() {
    with_language(Language::En, || {
        let links: Vec<_> = (0..6)
            .map(|index| link(4 + index, 1_000 + u64::from(index)))
            .collect();
        let rows = uds_peer_rows(&links);
        assert_eq!(rows.len(), MAX_DISPLAYED_UDS_PEER_LINKS + 1);
        assert_eq!(rows[MAX_DISPLAYED_UDS_PEER_LINKS], more_rows_label(2));
        assert_eq!(uds_peer_summary(&links).as_deref(), Some("UDS peers · 6"));
    });
}
