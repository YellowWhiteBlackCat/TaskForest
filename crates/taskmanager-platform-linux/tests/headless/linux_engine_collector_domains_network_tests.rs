use super::*;
use taskforest_contract::{DeviceDiscovery, DeviceSourceSnapshot};
use taskforest_core::{
    DeviceId, DeviceState, FailureKind, ProviderId, SourceOutcome, SourceStatus,
    SystemObservationState,
};
use taskmanager_test_support::NetworkMetricsFixtureBuilder;

fn partial_network_snapshot(
    _networks: &Networks,
    _state: &mut NetworkCollectionState,
    _now: Instant,
    now_ms: u64,
) -> NetworkDomainSnapshot {
    let device_id = DeviceId::new("network:fixture");
    DeviceSourceSnapshot::from_discovery(
        vec![
            NetworkMetricsFixtureBuilder::new()
                .device_id(device_id.as_str().into())
                .device_state(DeviceState::healthy(now_ms))
                .interface_name("fixture0".into())
                .build(),
        ],
        ProviderId::borrowed("fixture.network.discovery"),
        DeviceDiscovery::Partial {
            discovered_devices: vec![device_id],
            failure: FailureKind::PermissionDenied,
        },
        vec![SourceStatus {
            provider: ProviderId::borrowed("fixture.network.counters"),
            outcome: SourceOutcome::Available,
            item_count: 1,
        }],
    )
}

#[test]
fn observe_preserves_partial_discovery_with_current_devices() {
    let mut collector =
        LinuxNetworkTelemetryCollector::with_domain_collector(partial_network_snapshot);

    let observation = collector.observe(Instant::now(), 77);

    assert_eq!(
        observation.state(),
        SystemObservationState::Partial {
            observed_at_ms: 77,
            failure: FailureKind::PermissionDenied,
        }
    );
    let metrics = observation
        .current_value()
        .expect("partial discovery still carries current discovered devices");
    assert_eq!(metrics.len(), 1);
    assert_eq!(metrics[0].device_id.as_ref(), "network:fixture");
    assert_eq!(metrics[0].interface_name.as_ref(), "fixture0");
    assert_eq!(observation.sources().len(), 2);
    assert!(
        observation
            .device_lifecycles()
            .contains_key(&DeviceId::new("network:fixture"))
    );
}

#[test]
fn listening_inventory_keeps_listeners_and_bound_udp_with_attributed_owners() {
    use std::path::Path;

    let root = crate::test_support::repo_temp_dir().join("listening-proc");
    let net_dir = root.join("net");
    std::fs::create_dir_all(&net_dir).expect("create fake proc net dir");
    // 1F90 = 8080 (two listeners), 0050 = 80 established (filtered),
    // 14E9 = 5353 bound UDP wildcard-remote, 0035 = 53 connected UDP (filtered).
    let tcp = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
         0: 00000000:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 111 1 0000000000000000 100 0 0 10 0\n\
         1: 00000000:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 333 1 0000000000000000 100 0 0 10 0\n\
         2: 0100007F:0050 0100007F:1F90 01 00000000:00000000 00:00000000 00000000  1000        0 222 1 0000000000000000 100 0 0 10 0\n";
    let udp = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops\n\
         0: 00000000:14E9 00000000:0000 07 00000000:00000000 00:00000000 00000000  1000        0 444 2 0000000000000000 0\n\
         1: 0100007F:0035 0100007F:0035 07 00000000:00000000 00:00000000 00000000  1000        0 555 2 0000000000000000 0\n";
    std::fs::write(net_dir.join("tcp"), tcp).expect("write fake tcp table");
    std::fs::write(net_dir.join("udp"), udp).expect("write fake udp table");
    for (pid, inode, comm) in [
        (4242_u32, 111_u64, "telemetry-main"),
        (7777, 333, "other-daemon"),
    ] {
        let pid_dir = root.join(pid.to_string());
        let fd_dir = pid_dir.join("fd");
        std::fs::create_dir_all(&fd_dir).expect("create fake fd dir");
        std::os::unix::fs::symlink(format!("socket:[{inode}]"), fd_dir.join("3"))
            .expect("create fake socket symlink");
        std::fs::write(pid_dir.join("comm"), format!("{comm}\n")).expect("write fake comm");
    }

    let sockets = collect_listening_sockets(Path::new(&root));

    assert_eq!(
        sockets.len(),
        3,
        "only listeners and bound UDP survive: {sockets:?}"
    );
    assert_eq!(sockets[0].pid, Some(4242));
    assert_eq!(sockets[0].process_name.as_deref(), Some("telemetry-main"));
    assert_eq!(sockets[1].pid, Some(7777));
    assert_eq!(sockets[1].process_name.as_deref(), Some("other-daemon"));
    assert_eq!(
        sockets[2].pid, None,
        "unattributed UDP stays honestly ownerless"
    );
    assert_eq!(sockets[2].process_name, None);
}
