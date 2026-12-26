use crate::core::process_telemetry::{
    MAX_PIPE_GRAPH_EDGES, PipeCommunicationGraph, PipeEndpointRole, PipeGraphEdge,
    PipeGraphEndpoint, PipePeerLink, pipe_communication_graph,
};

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
fn graph_maps_writers_to_readers_in_both_local_and_peer_directions() {
    let links = vec![
        link(
            100,
            19,
            PipeEndpointRole::Write,
            4301,
            5,
            PipeEndpointRole::Read,
        ),
        link(
            90,
            20,
            PipeEndpointRole::Read,
            4402,
            9,
            PipeEndpointRole::Write,
        ),
        link(
            80,
            1,
            PipeEndpointRole::ReadWrite,
            4403,
            2,
            PipeEndpointRole::Read,
        ),
    ];
    let graph = pipe_communication_graph(Some(4242), &links);
    assert_eq!(graph.truncated_count, 0);
    assert_eq!(graph.process_count(), 4);
    assert_eq!(
        graph.edges,
        vec![
            PipeGraphEdge {
                inode: 80,
                writer: PipeGraphEndpoint {
                    pid: Some(4242),
                    fd: 1,
                },
                reader: PipeGraphEndpoint {
                    pid: Some(4403),
                    fd: 2,
                },
            },
            PipeGraphEdge {
                inode: 90,
                writer: PipeGraphEndpoint {
                    pid: Some(4402),
                    fd: 9,
                },
                reader: PipeGraphEndpoint {
                    pid: Some(4242),
                    fd: 20,
                },
            },
            PipeGraphEdge {
                inode: 100,
                writer: PipeGraphEndpoint {
                    pid: Some(4242),
                    fd: 19,
                },
                reader: PipeGraphEndpoint {
                    pid: Some(4301),
                    fd: 5,
                },
            },
        ]
    );
    let local_less = pipe_communication_graph(None, &links);
    assert_eq!(local_less.edges[0].writer.pid, None);
    assert_eq!(local_less.process_count(), 3);
}

#[test]
fn ambiguous_or_unknown_roles_contribute_no_edge() {
    let links = vec![
        link(
            1,
            1,
            PipeEndpointRole::ReadWrite,
            99,
            2,
            PipeEndpointRole::ReadWrite,
        ),
        link(
            2,
            1,
            PipeEndpointRole::Unknown,
            99,
            2,
            PipeEndpointRole::Read,
        ),
        link(3, 1, PipeEndpointRole::Read, 99, 2, PipeEndpointRole::Read),
    ];
    let graph = pipe_communication_graph(Some(4242), &links);
    assert!(graph.is_empty());
    assert_eq!(graph, PipeCommunicationGraph::default());
}

#[test]
fn graph_deduplicates_edges_and_reports_the_bounded_remainder() {
    let duplicate = link(7, 1, PipeEndpointRole::Write, 2, 3, PipeEndpointRole::Read);
    let graph = pipe_communication_graph(Some(1), &[duplicate, duplicate]);
    assert_eq!(graph.edges.len(), 1);
    assert_eq!(graph.truncated_count, 0);

    let links: Vec<PipePeerLink> = (0..(MAX_PIPE_GRAPH_EDGES as u64 + 4))
        .map(|index| {
            link(
                index + 1,
                1,
                PipeEndpointRole::Write,
                2,
                3,
                PipeEndpointRole::Read,
            )
        })
        .collect();
    let graph = pipe_communication_graph(Some(1), &links);
    assert_eq!(graph.edges.len(), MAX_PIPE_GRAPH_EDGES);
    assert_eq!(graph.truncated_count, 4);
    assert!(!graph.is_empty());
}
