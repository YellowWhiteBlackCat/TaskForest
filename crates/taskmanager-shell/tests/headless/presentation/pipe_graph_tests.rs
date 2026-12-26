use super::*;
use taskforest_core::core::process_telemetry::{PipeEndpointRole, PipePeerLink};
use taskmanager_application::i18n::{Language, with_language};

fn link(
    inode: u64,
    local_fd: u32,
    local_role: PipeEndpointRole,
    peer_pid: u32,
    peer_fd: u32,
    peer_role: PipeEndpointRole,
) -> PipePeerLink {
    PipePeerLink {
        inode,
        local_fd,
        local_role,
        peer_pid,
        peer_fd,
        peer_role,
    }
}

#[test]
fn pipe_graph_summary_and_rows_render_directed_edges() {
    with_language(Language::En, || {
        let links = vec![
            link(
                525_252,
                19,
                PipeEndpointRole::Write,
                4301,
                5,
                PipeEndpointRole::Read,
            ),
            link(
                636_363,
                20,
                PipeEndpointRole::Read,
                4402,
                9,
                PipeEndpointRole::Write,
            ),
        ];
        assert_eq!(
            pipe_graph_summary(Some(4242), &links).as_deref(),
            Some("Pipe graph: 2 edges · 3 processes")
        );
        assert_eq!(
            pipe_graph_rows(Some(4242), &links),
            vec![
                "pid 4242 fd 19 [write] → pid 4301 fd 5 [read] · inode 525252".to_owned(),
                "pid 4402 fd 9 [write] → pid 4242 fd 20 [read] · inode 636363".to_owned(),
            ]
        );
    });
}

#[test]
fn pipe_graph_omits_ambiguous_or_unobserved_links() {
    with_language(Language::En, || {
        assert_eq!(pipe_graph_summary(Some(4242), &[]), None);
        assert!(pipe_graph_rows(Some(4242), &[]).is_empty());
        let ambiguous = vec![link(
            1,
            1,
            PipeEndpointRole::ReadWrite,
            9,
            2,
            PipeEndpointRole::ReadWrite,
        )];
        assert_eq!(pipe_graph_summary(Some(4242), &ambiguous), None);
        assert!(pipe_graph_rows(Some(4242), &ambiguous).is_empty());
    });
}

#[test]
fn pipe_graph_follows_language_and_bounds_rows() {
    let links: Vec<PipePeerLink> = (0..7)
        .map(|index| {
            link(
                index + 1,
                10 + index as u32,
                PipeEndpointRole::Write,
                500 + index as u32,
                20 + index as u32,
                PipeEndpointRole::Read,
            )
        })
        .collect();
    with_language(Language::Zh, || {
        assert_eq!(
            pipe_graph_summary(Some(4242), &links).as_deref(),
            Some("管道图: 7 边 · 8 进程")
        );
        assert_eq!(
            pipe_graph_rows(Some(4242), &links),
            vec![
                "pid 4242 fd 10 [写] → pid 500 fd 20 [读] · inode 1".to_owned(),
                "pid 4242 fd 11 [写] → pid 501 fd 21 [读] · inode 2".to_owned(),
                "pid 4242 fd 12 [写] → pid 502 fd 22 [读] · inode 3".to_owned(),
                "pid 4242 fd 13 [写] → pid 503 fd 23 [读] · inode 4".to_owned(),
                "… 另有 3 项".to_owned(),
            ]
        );
    });
}
