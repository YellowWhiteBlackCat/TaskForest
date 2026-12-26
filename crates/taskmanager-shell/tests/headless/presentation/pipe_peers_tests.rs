use super::*;
use taskforest_core::core::process_telemetry::{PipeEndpointRole, PipePeerLink};
use taskmanager_application::i18n::{Language, more_rows_label, with_language};

fn link(local_fd: u32, peer_pid: u32, peer_fd: u32) -> PipePeerLink {
    PipePeerLink {
        inode: 525_252,
        local_fd,
        local_role: PipeEndpointRole::Write,
        peer_pid,
        peer_fd,
        peer_role: PipeEndpointRole::Read,
    }
}

#[test]
fn pipe_peer_summary_and_rows_render_roles_and_inode() {
    with_language(Language::En, || {
        assert_eq!(pipe_peer_summary(&[]), None);
        assert!(pipe_peer_rows(&[]).is_empty());

        let links = vec![
            PipePeerLink {
                inode: 525_252,
                local_fd: 4,
                local_role: PipeEndpointRole::Write,
                peer_pid: 4301,
                peer_fd: 5,
                peer_role: PipeEndpointRole::Read,
            },
            PipePeerLink {
                inode: 777_777,
                local_fd: 7,
                local_role: PipeEndpointRole::ReadWrite,
                peer_pid: 4402,
                peer_fd: 9,
                peer_role: PipeEndpointRole::Unknown,
            },
        ];
        assert_eq!(pipe_peer_summary(&links).as_deref(), Some("Pipe peers · 2"));
        assert_eq!(
            pipe_peer_rows(&links),
            vec![
                "fd 4 [write] → pid 4301 fd 5 [read] · inode 525252",
                "fd 7 [read/write] → pid 4402 fd 9 [unknown] · inode 777777",
            ]
        );
    });
}

#[test]
fn pipe_peer_rows_bound_display_and_report_hidden_links() {
    with_language(Language::En, || {
        let links: Vec<_> = (0..6)
            .map(|index| link(4 + index, 4300 + index, 5 + index))
            .collect();
        let rows = pipe_peer_rows(&links);
        assert_eq!(rows.len(), MAX_DISPLAYED_PIPE_PEER_LINKS + 1);
        assert_eq!(rows[MAX_DISPLAYED_PIPE_PEER_LINKS], more_rows_label(2));
        assert_eq!(pipe_peer_summary(&links).as_deref(), Some("Pipe peers · 6"));
    });
}
