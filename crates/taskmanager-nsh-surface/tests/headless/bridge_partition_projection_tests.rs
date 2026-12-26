// test-intent: behavior
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::metrics::{
    DiskMetrics, DiskPartition, DiskPartitionScalarObservations, DiskScalarObservations,
    ScalarObservation,
};
use taskforest_core::core::{DeviceGeneration, DeviceState};
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_application::{AppAction, AppPage};
use taskmanager_shell::fixture::health::seed_shell_health;
use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
use taskmanager_shell::presentation::missing_value;

use crate::bridge::{Session, SystemGroup, SystemRow, ViewModel};
use crate::snapshot::body_rows_at;

const GIB: u64 = 1024 * 1024 * 1024;
const AT: u64 = 1_700_000_000_000;

fn observed(name: &str, mount: &str, total: u64, used: u64, free: u64) -> DiskPartition {
    let mut partition = DiskPartition::new(name);
    partition.mount_point = mount.to_owned();
    partition.fs_type = "ext4".to_owned();
    partition.device_state = DeviceState::healthy(AT);
    partition.apply_scalar_observations(DiskPartitionScalarObservations {
        capacity_bytes: ScalarObservation::available(total * GIB, AT),
        used_bytes: ScalarObservation::available(used * GIB, AT),
        free_bytes: ScalarObservation::available(free * GIB, AT),
    });
    partition
}

fn without_usage(name: &str, mount: &str, failure: FailureKind) -> DiskPartition {
    let mut partition = DiskPartition::new(name);
    partition.mount_point = mount.to_owned();
    // The block device can be healthy while the mount provider denies usage.
    partition.device_state = DeviceState::healthy(AT);
    partition.apply_scalar_observations(DiskPartitionScalarObservations {
        capacity_bytes: ScalarObservation::available(100 * GIB, AT),
        used_bytes: ScalarObservation::unavailable(failure),
        free_bytes: ScalarObservation::unavailable(failure),
    });
    partition
}

fn disk(
    id: &str,
    mount: &str,
    capacity: u64,
    available: u64,
    partitions: Vec<DiskPartition>,
) -> DiskMetrics {
    let mut disk = DiskMetrics::new("/dev/fixture");
    disk.device_id = id.to_owned();
    disk.device_generation = DeviceGeneration::INITIAL;
    disk.device_state = DeviceState::healthy(AT);
    disk.mount_point = mount.to_owned();
    disk.apply_scalar_observations(DiskScalarObservations {
        capacity_bytes: ScalarObservation::available(capacity * GIB, AT),
        available_bytes: ScalarObservation::available(available * GIB, AT),
        ..Default::default()
    });
    disk.partitions = partitions;
    disk.project_partition_lifecycle();
    disk
}

fn publish(session: &mut Session, disks: Vec<DiskMetrics>) {
    let mut snapshot = session
        .shell
        .projection()
        .snapshot
        .clone()
        .expect("fixture frame");
    snapshot.disks = disks;
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Snapshot(Box::new(Some(snapshot))),
    );
}

fn selected_page(session: &mut Session, id: &str) -> ViewModel {
    session.act(AppAction::SelectPage(AppPage::Performance));
    session.select_device(&format!("disk:{id}"));
    session.view_model()
}

fn health_space<'a>(view: &'a ViewModel, mount: &str) -> &'a str {
    let prefix = format!("{mount} · ");
    view.system_health
        .iter()
        .filter(|group| {
            group
                .title
                .as_ref()
                .is_some_and(|title| title.starts_with(&prefix))
        })
        .flat_map(|group| &group.rows)
        .find_map(|row| match row {
            SystemRow::Fact { label, value, .. } if label == t("health.space") => {
                Some(value.as_str())
            }
            _ => None,
        })
        .expect("filesystem space row")
}

#[test]
fn partition_space_agrees_between_performance_and_system_health() {
    let mut session = Session::demo();
    seed_shell_health(&mut session.shell);
    let physical = disk(
        "whole",
        "/",
        900,
        150,
        vec![
            observed("nvme0n1p2", "/", 100, 40, 60),
            observed("sdb1", "/srv/archive", 120, 30, 90),
        ],
    );
    // A mount-scoped row is still available when a provider publishes no
    // children, as it does for logical volumes on macOS.
    let leaf = disk("mounted-volume", "/media/backup", 200, 120, Vec::new());
    publish(&mut session, vec![physical, leaf]);

    let performance = selected_page(&mut session, "whole");
    assert!(
        performance
            .disk_partition_lines
            .iter()
            .any(|row| row.contains("60.0 GiB") && row.contains("40%"))
    );
    assert!(
        performance
            .disk_partition_lines
            .iter()
            .any(|row| row.contains("90.0 GiB") && row.contains("25%"))
    );
    assert!(
        performance
            .disk_partition_lines
            .iter()
            .any(|row| row.contains("[█████░░░░░░░]")),
        "measured usage keeps its shared fill-bar projection",
    );
    session.act(AppAction::SelectPage(AppPage::System));
    session.set_system_section(SystemPageSection::Health);
    let health = session.view_model();
    assert_eq!(
        health_space(&health, "/"),
        format!("40% · 60.0 GiB {}", t("health.free"))
    );
    assert_eq!(
        health_space(&health, "/srv/archive"),
        format!("25% · 90.0 GiB {}", t("health.free"))
    );
    assert_eq!(
        health_space(&health, "/media/backup"),
        format!("40% · 120.0 GiB {}", t("health.free"))
    );
}

#[test]
fn partition_permission_failure_is_not_reported_as_unmounted_or_fabricated_usage() {
    let mut session = Session::demo();
    let physical = disk(
        "fixture",
        "/",
        200,
        50,
        vec![
            without_usage("mount-unknown", "", FailureKind::PermissionDenied),
            without_usage("known-unmounted", "", FailureKind::Unsupported),
            without_usage("denied-mount", "/restricted", FailureKind::PermissionDenied),
        ],
    );
    publish(&mut session, vec![physical]);
    let view = selected_page(&mut session, "fixture");
    let summary = t("disk.unmounted_summary").replace("{names}", "known-unmounted");
    assert!(
        view.disk_partition_lines.contains(&summary),
        "only the proved unmounted child belongs in the summary: {:?}",
        view.disk_partition_lines,
    );
    assert_eq!(
        view.disk_partition_lines
            .iter()
            .filter(|line| line.as_str() == t("device.permission_denied"))
            .count(),
        2,
        "both known and unknown mount paths preserve the denied usage reason",
    );
    assert!(!view.disk_partition_lines.join("\n").contains('%'));
}

#[test]
fn partition_document_bounds_mounts_and_stays_with_the_selected_device() {
    let mut session = Session::demo();
    let mut first = Vec::new();
    for index in 1..=7 {
        first.push(observed(
            &format!("fixture-part-{index}"),
            &format!("/mnt/volume-{index}"),
            100,
            index,
            100 - index,
        ));
    }
    // Identical kernel disk names do not make these the same physical device.
    let a = disk("first", "/mnt/volume-1", 800, 300, first);
    let b = disk(
        "second",
        "/other-mount",
        100,
        80,
        vec![observed("fixture-part-1", "/other-mount", 100, 20, 80)],
    );
    publish(&mut session, vec![a, b]);
    let view = selected_page(&mut session, "first");
    let lines = &view.disk_partition_lines;
    let order: Vec<_> = (1..=4)
        .map(|index| {
            let mount = format!("/mnt/volume-{index}");
            lines
                .iter()
                .position(|line| line.contains(&mount))
                .unwrap_or_else(|| panic!("missing {mount}: {lines:?}"))
        })
        .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]));
    let more = t("disk.partitions_more").replace("{count}", "3");
    assert!(lines.contains(&more));
    assert!(
        !lines.join("\n").contains("/mnt/volume-5"),
        "the bounded panel must not paint an unbounded partition table"
    );
    let summary_reachable = (0..64).any(|offset| {
        body_rows_at(&view, 80, 22, offset)
            .0
            .iter()
            .any(|row| row.text.contains(&more))
    });
    assert!(
        summary_reachable,
        "the bounded partition summary must remain reachable in the shared document"
    );
    let other = selected_page(&mut session, "second");
    assert!(
        other
            .disk_partition_lines
            .join("\n")
            .contains("/other-mount")
    );
    assert!(
        !other
            .disk_partition_lines
            .join("\n")
            .contains("/mnt/volume")
    );
    assert!(
        !body_rows_at(&other, 80, 22, usize::MAX)
            .0
            .iter()
            .any(|row| row.text.contains("/mnt/volume"))
    );
}

#[test]
fn partition_mount_path_is_not_abbreviated_as_a_device_node() {
    let mut session = Session::demo();
    publish(
        &mut session,
        vec![disk(
            "fixture",
            "/dev/data",
            300,
            180,
            vec![observed("fixture-part", "/dev/data", 300, 120, 180)],
        )],
    );
    let view = selected_page(&mut session, "fixture");
    assert!(
        view.disk_partition_lines
            .iter()
            .any(|line| line.contains(" · /dev/data · ext4")),
        "a mounted filesystem path is not a block-device label: {:?}",
        view.disk_partition_lines,
    );
}

#[test]
fn partition_capacity_is_withheld_when_the_mount_is_ambiguous_or_unmeasured() {
    let mut session = Session::demo();
    seed_shell_health(&mut session.shell);
    let a = disk(
        "first",
        "/",
        900,
        400,
        vec![
            observed("nvme0n1p2", "/", 100, 40, 60),
            without_usage("archive", "/srv/archive", FailureKind::PermissionDenied),
        ],
    );
    let b = disk(
        "second",
        "/",
        500,
        200,
        vec![observed("other-part", "/", 500, 300, 200)],
    );
    publish(&mut session, vec![a, b]);
    session.act(AppAction::SelectPage(AppPage::System));
    session.set_system_section(SystemPageSection::Health);
    let view = session.view_model();
    assert_eq!(health_space(&view, "/"), missing_value());
    assert_eq!(
        health_space(&view, "/srv/archive"),
        t("device.permission_denied")
    );
}

#[test]
fn partition_usage_preserves_a_measured_zero_but_not_a_zero_denominator() {
    let mut session = Session::demo();
    publish(
        &mut session,
        vec![disk(
            "fixture",
            "/fresh",
            100,
            100,
            vec![
                observed("empty", "/fresh", 100, 0, 100),
                observed("unknown", "/pending", 0, 0, 0),
            ],
        )],
    );
    let view = selected_page(&mut session, "fixture");
    assert_eq!(view.disk_partition_lines.len(), 4);
    assert!(view.disk_partition_lines[1].contains(" · 0% · ["));
    assert!(view.disk_partition_lines[1].ends_with("░]"));
    assert_eq!(view.disk_partition_lines[3], t("disk.usage_unavailable"));
}

#[test]
fn health_surface_renders_space_and_inode_depletion_countdowns() {
    use taskmanager_application::i18n::{Language, with_language};

    with_language(Language::En, || {
        let mut session = Session::demo();
        seed_shell_health(&mut session.shell);
        session.act(AppAction::SelectPage(AppPage::System));
        session.set_system_section(SystemPageSection::Health);
        let view = session.view_model();
        let group_for = |mount: &str| {
            let prefix = format!("{mount} · ");
            view.system_health
                .iter()
                .find(|group| {
                    group
                        .title
                        .as_ref()
                        .is_some_and(|title| title.starts_with(&prefix))
                })
                .expect("filesystem health group")
        };
        let fact = |group: &SystemGroup, label: &str| -> Option<String> {
            group.rows.iter().find_map(|row| match row {
                SystemRow::Fact {
                    label: row_label,
                    value,
                    ..
                } if row_label == label => Some(value.clone()),
                _ => None,
            })
        };
        let root = group_for("/");
        assert!(
            fact(root, t("health.space_countdown"))
                .is_some_and(|value| value.contains("12d 03h") && value.contains("2.0 GiB/h")),
            "the root filesystem projects a space countdown from two ordered samples"
        );
        assert!(
            fact(root, t("health.inode_countdown")).is_none(),
            "an unobserved inode axis adds no fabricated countdown"
        );

        let archive = group_for("/srv/archive");
        assert!(
            fact(archive, t("health.inode_countdown"))
                .is_some_and(|value| value.contains("3d 04h") && value.contains("1000.0/h")),
            "the archive filesystem projects an inode countdown independently"
        );
        assert!(
            fact(archive, t("health.space_countdown")).is_none(),
            "an unmeasured partition space axis adds no fabricated countdown"
        );
    });
}
