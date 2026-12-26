use super::*;

#[test]
fn parses_named_unnamed_connected_and_listening_unix_sockets() {
    let text = concat!(
        "u_str ESTAB  0 0 /run/user/1000/bus 62049 * 48061 users:((\"dbus-broker\",pid=2008,fd=155))\n",
        "u_str ESTAB  0 0 * 48061 * 62049 users:((\"ChatGPT\",pid=12361,fd=32))\n",
        "u_str LISTEN 0 4096 /run/polkit/agent-helper.socket 20616 * 0 users:((\"polkitd\",pid=1200,fd=5))\n",
        "u_str ESTAB  0 0 /tmp/opencode/uds space test.sock 18325676 * 18325675 users:((\"python3\",pid=1294,fd=5))\n",
        "u_dgr ESTAB  0 0 * 11072 * 11073\n",
    );
    let observations = parse_ss_unix_sockets(text);
    assert_eq!(observations.len(), 5);
    let by_inode = |inode: u64| {
        observations
            .iter()
            .find(|observation| observation.inode == inode)
            .expect("observed inode")
    };
    let bus = by_inode(62_049);
    assert_eq!(bus.endpoint.as_deref(), Some("/run/user/1000/bus"));
    assert_eq!(bus.peer_inode, Some(48_061));
    assert_eq!(bus.owner_pid, Some(2_008));
    assert_eq!(bus.owner_comm.as_deref(), Some("dbus-broker"));
    let client = by_inode(48_061);
    assert_eq!(client.endpoint, None);
    assert_eq!(client.peer_inode, Some(62_049));
    assert_eq!(client.owner_pid, Some(12_361));
    assert_eq!(client.owner_comm.as_deref(), Some("ChatGPT"));
    let listener = by_inode(20_616);
    assert_eq!(
        listener.endpoint.as_deref(),
        Some("/run/polkit/agent-helper.socket")
    );
    assert_eq!(listener.peer_inode, None, "a listener has no peer inode");
    let spaced = by_inode(18_325_676);
    assert_eq!(
        spaced.endpoint.as_deref(),
        Some("/tmp/opencode/uds space test.sock")
    );
    assert_eq!(spaced.peer_inode, Some(18_325_675));
    let datagram = by_inode(11_072);
    assert_eq!(datagram.peer_inode, Some(11_073));
    assert_eq!(datagram.owner_pid, None);
    assert_eq!(datagram.owner_comm, None);
}

#[test]
fn preserves_unnamed_peer_and_escaped_command_names() {
    let text = "u_str ESTAB 0 0 * 9001 * 9002 users:((\"my \\\"quoted\\\" app\",pid=42,fd=7))\n";
    let observations = parse_ss_unix_sockets(text);
    assert_eq!(observations.len(), 1);
    assert_eq!(observations[0].inode, 9_001);
    assert_eq!(observations[0].peer_inode, Some(9_002));
    assert_eq!(observations[0].endpoint, None);
    assert_eq!(observations[0].owner_pid, Some(42));
    assert_eq!(
        observations[0].owner_comm.as_deref(),
        Some("my \"quoted\" app")
    );
}

#[test]
fn malformed_and_non_unix_lines_are_skipped() {
    let text = concat!(
        "\n",
        "tcp ESTAB 0 0 127.0.0.1:8080 127.0.0.1:1 users:((\"x\",pid=1,fd=1))\n",
        "u_str ESTAB 0 0 * not_a_number * 123\n",
        "u_str STAB 0 0 * 123\n",
        "Netid State Recv-Q Send-Q Local Peer Process\n",
    );
    assert!(parse_ss_unix_sockets(text).is_empty());
}
