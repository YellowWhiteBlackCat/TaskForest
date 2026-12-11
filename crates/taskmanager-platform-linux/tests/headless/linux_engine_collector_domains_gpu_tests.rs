use super::*;

#[test]
fn gpu_client_scan_enumerates_drm_fds_with_fdinfo_attribution() {
    let root = crate::test_support::repo_temp_dir().join("gpu-clients-proc");
    for (pid, comm, with_fdinfo) in [
        (4242_u32, "telemetry-main", true),
        (7777, "other-daemon", false),
    ] {
        let pid_dir = root.join(pid.to_string());
        let fd_dir = pid_dir.join("fd");
        std::fs::create_dir_all(&fd_dir).expect("create fake fd dir");
        std::os::unix::fs::symlink("/dev/dri/renderD128", fd_dir.join("5"))
            .expect("create fake dri fd symlink");
        std::fs::write(pid_dir.join("comm"), format!("{comm}\n")).expect("write fake comm");
        if with_fdinfo {
            let fdinfo_dir = pid_dir.join("fdinfo");
            std::fs::create_dir_all(&fdinfo_dir).expect("create fake fdinfo dir");
            std::fs::write(
                fdinfo_dir.join("5"),
                "pos:\t0\nflags:\t02000002\ndrm-client-id:\t7\ndrm-engine-render:\t42\n\
                 drm-vram-memory:\t268435456\n",
            )
            .expect("write fake fdinfo");
        }
    }
    // A non-DRM fd must never become a GPU client row.
    std::os::unix::fs::symlink("/dev/null", root.join("4242/fd/0")).expect("create null fd");

    let clients = collect_gpu_clients(&root);

    assert_eq!(
        clients.len(),
        2,
        "only DRM device fds enumerate: {clients:?}"
    );
    assert_eq!(clients[0].pid, 4242);
    assert_eq!(clients[0].process_name.as_deref(), Some("telemetry-main"));
    assert_eq!(clients[0].device.as_deref(), Some("/dev/dri/renderD128"));
    assert_eq!(clients[0].client_id.as_deref(), Some("7"));
    assert_eq!(clients[0].memory_bytes, Some(268_435_456));
    assert_eq!(clients[1].pid, 7777);
    assert_eq!(
        clients[1].client_id, None,
        "unreadable fdinfo stays honestly absent"
    );
    assert_eq!(clients[1].memory_bytes, None);
}

#[test]
fn gpu_reset_scan_reads_kernel_counters_per_card() {
    let root = crate::test_support::repo_temp_dir().join("gpu-resets-sys");
    let card0 = root.join("class/drm/card0/device");
    std::fs::create_dir_all(&card0).expect("create fake card0 device dir");
    std::fs::write(card0.join("reset_count"), "2\n").expect("write amdgpu reset_count");
    std::fs::write(card0.join("gpu_reset_count"), "2\n").expect("write gpu_reset_count");
    let card1 = root.join("class/drm/card1/device");
    std::fs::create_dir_all(&card1).expect("create fake card1 device dir");
    std::fs::write(
        card1.join("error"),
        "i915 error state\nReset count: 7\nEpoch: 1\n",
    )
    .expect("write i915 error file");
    // Connector dirs and counter-less cards contribute nothing.
    std::fs::create_dir_all(root.join("class/drm/card0-DP-1/device"))
        .expect("create connector dir");
    std::fs::write(root.join("class/drm/card0-DP-1/device/reset_count"), "9\n")
        .expect("write connector reset_count");

    let readouts = collect_gpu_resets(&root);

    assert_eq!(
        readouts
            .iter()
            .map(|r| (r.device.as_str(), r.source.as_str(), r.count))
            .collect::<Vec<_>>(),
        [
            ("card0", "gpu_reset_count", 2),
            ("card0", "reset_count", 2),
            ("card1", "error", 7),
        ],
        "connector dirs are skipped and i915 error reset count is read"
    );
}

#[test]
fn gpu_link_scan_reads_pcie_speed_and_width_verbatim() {
    let root = crate::test_support::repo_temp_dir().join("gpu-links-sys");
    let card0 = root.join("class/drm/card0/device");
    std::fs::create_dir_all(&card0).expect("create fake card0 device dir");
    std::fs::write(card0.join("current_link_speed"), "16.0 GT/s PCIe\n").expect("write link speed");
    std::fs::write(card0.join("current_link_width"), "x16\n").expect("write link width");
    std::fs::write(card0.join("max_link_speed"), "16.0 GT/s PCIe\n").expect("write max speed");
    std::fs::write(card0.join("max_link_width"), "x16\n").expect("write max width");
    let card1 = root.join("class/drm/card1/device");
    std::fs::create_dir_all(&card1).expect("create fake card1 device dir");
    std::fs::write(card1.join("current_link_width"), "x8\n").expect("write width only");
    std::fs::write(card1.join("max_link_width"), "x16\n").expect("write max width only");
    let card2 = root.join("class/drm/card2/device");
    std::fs::create_dir_all(&card2).expect("create fake card2 device dir");

    let links = collect_gpu_links(&root);

    assert_eq!(
        links.len(),
        2,
        "cards without link files contribute no readout"
    );
    assert_eq!(links[0].device, "card0");
    assert_eq!(links[0].link_speed.as_deref(), Some("16.0 GT/s PCIe"));
    assert_eq!(links[0].link_width.as_deref(), Some("x16"));
    assert_eq!(links[1].device, "card1");
    assert_eq!(
        links[1].link_speed, None,
        "unexposed speed stays honestly absent"
    );
    assert_eq!(links[1].link_width.as_deref(), Some("x8"));
    assert_eq!(links[0].max_link_speed.as_deref(), Some("16.0 GT/s PCIe"));
    assert_eq!(links[0].max_link_width.as_deref(), Some("x16"));
    assert_eq!(links[1].max_link_speed, None);
    assert_eq!(links[1].max_link_width.as_deref(), Some("x16"));
}
