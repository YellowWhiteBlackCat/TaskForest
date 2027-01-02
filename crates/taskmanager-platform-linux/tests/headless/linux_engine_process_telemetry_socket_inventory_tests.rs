//! Behavior tests for the Linux bounded socket-inventory scanner (DIAG-0904).

use super::*;
use taskforest_core::core::device_state::DeviceStatus;
use taskforest_core::{
    ConnectionEndpoint, DeviceState, PortQuery, PortQueryAvailability, PortQueryResult,
    SocketInventoryScanBounds,
};
use taskmanager_socket_control::parse_socket_inode_target;

const TCP_HEADER: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";
const UDP_HEADER: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops\n";
const UNIX_HEADER: &str = "Num       RefCount Protocol Flags    Type St Inode Path\n";

fn fixture_root(name: &str) -> std::path::PathBuf {
    let root = crate::test_support::repo_temp_dir().join(format!("socket-inventory-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("net")).expect("create fixture root");
    root
}

/// Fixture procfs that stores fd link targets as regular-file text. The
/// repository checkout can live on a filesystem that cannot store a colon in
/// a symlink target (`socket:[inode]`); the live lane still exercises real
/// procfs `read_link` through `RealProcFs`.
struct FixtureProcFs;

impl ProcFs for FixtureProcFs {
    fn read_to_string(&self, path: &Path) -> std::io::Result<String> {
        std::fs::read_to_string(path)
    }

    fn read_dir(&self, path: &Path) -> std::io::Result<Vec<std::path::PathBuf>> {
        std::fs::read_dir(path)?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect()
    }

    fn read_link(&self, path: &Path) -> std::io::Result<std::path::PathBuf> {
        std::fs::read_to_string(path).map(std::path::PathBuf::from)
    }
}

fn scan_fixture(
    root: &Path,
    now_ms: u64,
    bounds: SocketInventoryScanBounds,
) -> PortBrowserSnapshot {
    scan_socket_inventory_with(&FixtureProcFs, root, now_ms, bounds)
}

fn write_tables(net_dir: &Path, tcp: &str, udp: &str, unix: &str) {
    std::fs::create_dir_all(net_dir).expect("create net dir");
    std::fs::write(net_dir.join("tcp"), tcp).expect("write tcp");
    std::fs::write(net_dir.join("tcp6"), TCP_HEADER).expect("write tcp6");
    std::fs::write(net_dir.join("udp"), udp).expect("write udp");
    std::fs::write(net_dir.join("udp6"), UDP_HEADER).expect("write udp6");
    std::fs::write(net_dir.join("unix"), unix).expect("write unix");
}

fn write_process(root: &Path, pid: u32, comm: &str, token: u64, inodes: &[u64]) {
    let dir = root.join(pid.to_string());
    std::fs::create_dir_all(dir.join("fd")).expect("create fd dir");
    let stat = format!("{pid} ({comm}) S {} {token}", "0 ".repeat(18));
    std::fs::write(dir.join("stat"), stat).expect("write stat");
    for (fd, inode) in inodes.iter().enumerate() {
        std::fs::write(
            dir.join("fd").join((fd + 3).to_string()),
            format!("socket:[{inode}]"),
        )
        .expect("write socket fd target");
    }
}

fn healthy_fixture(name: &str) -> std::path::PathBuf {
    let root = fixture_root(name);
    let tcp = format!(
        "{TCP_HEADER}{}",
        concat!(
            "0: 00000000:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 111 1 0000000000000000 100 0 0 10 0\n",
            "1: 0100007F:9C40 0A00000A:C350 01 00001000:00000400 00:00000000 00000000  1000        0 222 1 0000000000000000 100 0 0 10 0\n",
            "2: 00000000:2382 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 555 1 0000000000000000 100 0 0 10 0\n",
        )
    );
    let udp = format!(
        "{UDP_HEADER}0: 00000000:14E9 00000000:0000 07 00000000:00000000 00:00000000 00000000  1000        0 444 2 0000000000000000 0\n",
    );
    let unix =
        format!("{UNIX_HEADER}00000000: 00000002 00000000 00010000 0001 01 666 /run/web.sock\n",);
    write_tables(&root.join("net"), &tcp, &udp, &unix);
    write_process(&root, 100, "web", 7_000, &[111, 222, 666]);
    write_process(&root, 200, "worker", 8_000, &[444]);
    write_process(&root, 400, "idle", 9_000, &[]);
    // Process 500 owns a socket in its own network namespace; the host table
    // has no row for inode 777, so the scanner falls back to <pid>/net.
    write_process(&root, 500, "netns-app", 10_000, &[777]);
    let ns_tcp = format!(
        "{TCP_HEADER}0: 0100007F:9C41 0A00000A:01BB 01 00000000:00000000 00:00000000 00000000  1000        0 777 1 0000000000000000 100 0 0 10 0\n",
    );
    write_tables(&root.join("500/net"), &ns_tcp, UDP_HEADER, UNIX_HEADER);
    root
}

fn query_port(snapshot: &PortBrowserSnapshot, port: u16) -> PortQueryResult {
    snapshot.lookup_by_port(port, 32)
}

#[test]
fn socket_link_parser_is_strict() {
    assert_eq!(parse_socket_inode_target("socket:[123]"), Some(123));
    assert_eq!(parse_socket_inode_target("pipe:[123]"), None);
    assert_eq!(parse_socket_inode_target("socket:[bad]"), None);
}

#[test]
fn scanner_builds_owned_process_rows_host_listeners_and_netns_fallback() {
    let root = healthy_fixture("healthy");
    let snapshot = scan_fixture(&root, 1_000, SocketInventoryScanBounds::default());
    assert_eq!(snapshot.observed_at_ms, Some(1_000));
    assert_eq!(snapshot.processes.len(), 4);
    let pids: Vec<u32> = snapshot
        .processes
        .iter()
        .map(|process| process.identity.pid)
        .collect();
    assert_eq!(pids, vec![100, 200, 400, 500]);
    let web = &snapshot.processes[0];
    assert_eq!(web.process_name.as_deref(), Some("web"));
    assert_eq!(web.identity.start_token, 7_000);
    assert_eq!(web.network.state, DeviceState::healthy(1_000));
    assert_eq!(web.network.connections.len(), 3);
    assert_eq!(web.network.connections[0].state, ConnectionState::Listen);
    assert_eq!(
        web.network.connections[1]
            .provider_key
            .as_ref()
            .and_then(|key| key.as_numeric()),
        Some(222)
    );
    assert_eq!(web.network.connections[1].send_queue_bytes, Some(0x1000));
    assert_eq!(web.network.connections[1].recv_queue_bytes, Some(0x400));
    assert_eq!(
        web.network.connections[2].transport,
        ConnectionTransport::Local
    );
    assert_eq!(
        web.network.connections[2].local,
        ConnectionEndpoint::local("/run/web.sock")
    );

    let netns = &snapshot.processes[3];
    assert_eq!(netns.network.state, DeviceState::healthy(1_000));
    assert_eq!(netns.network.connections.len(), 1);
    assert_eq!(
        netns.network.connections[0].local.as_socket_addr(),
        Some("127.0.0.1:40001".parse().unwrap())
    );

    let host = snapshot.host_listeners.as_ref().expect("host inventory");
    assert_eq!(host.state, DeviceState::healthy(1_000));
    assert_eq!(host.listeners.len(), 3);
    assert_eq!(host.listeners[0].pid, Some(100));
    assert_eq!(host.listeners[0].process_name.as_deref(), Some("web"));
    assert_eq!(host.listeners[1].pid, None);
    assert_eq!(host.listeners[1].process_name, None);
    assert_eq!(host.listeners[2].pid, Some(200));

    let web_result = query_port(&snapshot, 8_080);
    assert_eq!(web_result.availability, PortQueryAvailability::Complete);
    assert_eq!(web_result.rows.len(), 1);
    assert_eq!(web_result.rows[0].owner.pid(), Some(100));
    assert!(web_result.rows[0].owner.is_exact());
    assert_eq!(web_result.failures.len(), 0);

    let orphan_result = query_port(&snapshot, 9_090);
    assert_eq!(orphan_result.availability, PortQueryAvailability::Complete);
    assert_eq!(orphan_result.rows.len(), 1);
    assert_eq!(orphan_result.rows[0].owner.pid(), None);
    assert!(!orphan_result.rows[0].owner.is_exact());

    let unix_result = snapshot.lookup_by_address(
        taskforest_core::PortAddressQuery::LocalPath("/run/web.sock".to_owned()),
        32,
    );
    assert_eq!(unix_result.rows.len(), 1);
    assert_eq!(unix_result.rows[0].owner.pid(), Some(100));
    assert_eq!(
        snapshot.query(&PortQuery::new()).availability,
        PortQueryAvailability::Complete
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn scanner_keeps_unreadable_process_sources_typed_partial() {
    let root = fixture_root("partial");
    write_tables(&root.join("net"), TCP_HEADER, UDP_HEADER, UNIX_HEADER);
    write_process(&root, 100, "web", 7_000, &[]);
    // PID 300 has a stat file but no fd directory: typed failure, never empty success.
    let dir = root.join("300");
    std::fs::create_dir_all(&dir).expect("create partial pid");
    std::fs::write(
        dir.join("stat"),
        format!("300 (locked) S {} 9", "0 ".repeat(18)),
    )
    .expect("write stat");
    let snapshot = scan_fixture(&root, 2_000, SocketInventoryScanBounds::default());
    let locked = snapshot
        .processes
        .iter()
        .find(|process| process.identity.pid == 300)
        .expect("unreadable process retained");
    assert_ne!(locked.network.state.status, DeviceStatus::Healthy);
    let result = query_port(&snapshot, 1);
    assert_eq!(result.availability, PortQueryAvailability::Partial);
    assert!(result.is_partial());
    assert_eq!(result.failures.len(), 1);
    assert!(!result.is_confirmed_no_match());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn scanner_bounds_downgrade_availability_instead_of_claiming_complete() {
    let root = healthy_fixture("bounded");
    let snapshot = scan_fixture(
        &root,
        3_000,
        SocketInventoryScanBounds {
            max_processes: 1,
            max_sockets: 10,
            timeout_ms: 2_000,
        },
    );
    assert_eq!(snapshot.processes.len(), 1);
    assert_eq!(
        snapshot.processes[0].network.state,
        DeviceState::healthy(3_000)
    );
    assert_eq!(snapshot.processes[0].network.connections.len(), 3);
    let host = snapshot.host_listeners.as_ref().expect("host inventory");
    assert_ne!(host.state.status, DeviceStatus::Healthy);
    let result = query_port(&snapshot, 8_080);
    assert_eq!(result.availability, PortQueryAvailability::Partial);
    assert!(!result.is_confirmed_no_match());
    let _ = std::fs::remove_dir_all(&root);

    // A socket-row bound below the first process's row count leaves no
    // readable source; the query must stay unavailable, never complete.
    let root = healthy_fixture("socket-bounded");
    let snapshot = scan_fixture(
        &root,
        3_500,
        SocketInventoryScanBounds {
            max_processes: 4,
            max_sockets: 1,
            timeout_ms: 2_000,
        },
    );
    assert_eq!(snapshot.processes.len(), 4);
    let host = snapshot.host_listeners.as_ref().expect("host inventory");
    assert_ne!(host.state.status, DeviceStatus::Healthy);
    assert!(host.listeners.is_empty());
    let result = query_port(&snapshot, 8_080);
    assert_ne!(result.availability, PortQueryAvailability::Complete);
    assert!(!result.is_confirmed_no_match());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn scanner_keeps_an_unreadable_unix_table_typed_partial() {
    let root = fixture_root("unix-missing");
    let tcp = format!(
        "{TCP_HEADER}{}",
        concat!(
            "0: 00000000:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 111 1 0000000000000000 100 0 0 10 0\n",
        )
    );
    write_tables(&root.join("net"), &tcp, UDP_HEADER, UNIX_HEADER);
    std::fs::remove_file(root.join("net").join("unix")).expect("remove unix table");
    write_process(&root, 100, "web", 7_000, &[111]);
    let snapshot = scan_fixture(&root, 2_500, SocketInventoryScanBounds::default());
    let host = snapshot.host_listeners.as_ref().expect("host inventory");
    assert_ne!(
        host.state.status,
        DeviceStatus::Healthy,
        "an unreadable unix socket table is a failed consulted source"
    );
    let result = query_port(&snapshot, 1);
    assert_eq!(result.availability, PortQueryAvailability::Partial);
    assert!(!result.is_confirmed_no_match());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn scanner_reports_unreadable_proc_root_as_unavailable() {
    let root = fixture_root("missing-root");
    std::fs::remove_dir_all(&root).expect("remove root");
    let snapshot = scan_fixture(&root, 4_000, SocketInventoryScanBounds::default());
    assert!(snapshot.processes.is_empty());
    let host = snapshot.host_listeners.as_ref().expect("host inventory");
    assert_ne!(host.state.status, DeviceStatus::Healthy);
    let result = query_port(&snapshot, 80);
    assert_eq!(result.availability, PortQueryAvailability::Unavailable);
    assert!(!result.is_confirmed_no_match());
}
