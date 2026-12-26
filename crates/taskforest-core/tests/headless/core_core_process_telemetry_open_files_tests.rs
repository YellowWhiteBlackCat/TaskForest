use super::*;

#[test]
fn open_file_item_alias_is_identical_to_entry() {
    let item = OpenFileItem::new(1, OpenFileKind::File, Some("/etc/hosts".into()), false);
    assert_eq!(item.fd, 1);
    assert!(item.is_regular_file());
}

#[test]
fn classification_helpers_identify_sockets() {
    let entry = OpenFileEntry::new(
        3,
        OpenFileKind::Socket,
        Some("socket:[12345]".into()),
        false,
    );
    assert!(entry.is_socket());
    assert!(!entry.is_pipe());
    assert!(!entry.is_eventfd());
    assert!(!entry.is_regular_file());
    assert_eq!(entry.resolved_kind(), OpenFileKind::Socket);

    // Even with OpenFileKind::Other, target heuristic identifies socket
    let fallback = OpenFileEntry::new(4, OpenFileKind::Other, Some("socket:[999]".into()), false);
    assert!(fallback.is_socket());
    assert_eq!(fallback.resolved_kind(), OpenFileKind::Socket);
}

#[test]
fn classification_helpers_identify_pipes() {
    let entry = OpenFileEntry::new(4, OpenFileKind::Pipe, Some("pipe:[67890]".into()), false);
    assert!(entry.is_pipe());
    assert!(!entry.is_socket());
    assert!(!entry.is_eventfd());
    assert!(!entry.is_regular_file());
    assert_eq!(entry.resolved_kind(), OpenFileKind::Pipe);

    // Anonymous FIFO target heuristic
    let fifo = OpenFileEntry::new(5, OpenFileKind::Other, Some("FIFO:[123]".into()), false);
    assert!(fifo.is_pipe());
    assert_eq!(fifo.resolved_kind(), OpenFileKind::Pipe);
}

#[test]
fn classification_helpers_identify_eventfds() {
    // Direct classification
    let entry = OpenFileEntry::new(
        5,
        OpenFileKind::Eventfd,
        Some("anon_inode:[eventfd]".into()),
        false,
    );
    assert!(entry.is_eventfd());
    assert!(!entry.is_socket());
    assert!(!entry.is_pipe());
    assert!(!entry.is_regular_file());
    assert_eq!(entry.resolved_kind(), OpenFileKind::Eventfd);

    // Linux procfs coarse OpenFileKind::Other with anon_inode:[eventfd] target
    let linux_style = OpenFileEntry::new(
        6,
        OpenFileKind::Other,
        Some("anon_inode:[eventfd]".into()),
        false,
    );
    assert!(linux_style.is_eventfd());
    assert!(!linux_style.is_socket());
    assert!(!linux_style.is_pipe());
    assert!(!linux_style.is_regular_file());
    assert_eq!(linux_style.resolved_kind(), OpenFileKind::Eventfd);

    // anon_inode:eventfd variant
    let linux_colon = OpenFileEntry::new(
        7,
        OpenFileKind::Other,
        Some("anon_inode:eventfd".into()),
        false,
    );
    assert!(linux_colon.is_eventfd());
    assert_eq!(linux_colon.resolved_kind(), OpenFileKind::Eventfd);
}

#[test]
fn classification_helpers_identify_regular_files() {
    let entry = OpenFileEntry::new(
        0,
        OpenFileKind::File,
        Some("/var/log/app.log".into()),
        false,
    );
    assert!(entry.is_regular_file());
    assert!(entry.is_file());
    assert!(!entry.is_socket());
    assert!(!entry.is_pipe());
    assert!(!entry.is_eventfd());
    assert_eq!(entry.resolved_kind(), OpenFileKind::File);

    // Unlinked/deleted regular file
    let deleted = OpenFileEntry::new(
        1,
        OpenFileKind::File,
        Some("/tmp/deleted.txt (deleted)".into()),
        true,
    );
    assert!(deleted.is_regular_file());
    assert!(deleted.deleted);

    // Unreadable file descriptor (target: None)
    let unreadable = OpenFileEntry::new(2, OpenFileKind::File, None, false);
    assert!(unreadable.is_regular_file());
    assert_eq!(unreadable.target_or("[unreadable]"), "[unreadable]");
}

#[test]
fn open_file_kind_display_and_helpers() {
    assert_eq!(OpenFileKind::Socket.as_str(), "socket");
    assert_eq!(OpenFileKind::Socket.to_string(), "socket");
    assert!(OpenFileKind::Socket.is_socket());
    assert!(OpenFileKind::Pipe.is_pipe());
    assert!(OpenFileKind::Eventfd.is_eventfd());
    assert!(OpenFileKind::File.is_regular_file());
    assert!(OpenFileKind::File.is_file());
    assert!(OpenFileKind::Directory.is_directory());
    assert!(OpenFileKind::Device.is_device());
    assert!(OpenFileKind::Epoll.is_epoll());
    assert!(OpenFileKind::Signalfd.is_signalfd());
    assert!(OpenFileKind::Timerfd.is_timerfd());
    assert!(OpenFileKind::Pidfd.is_pidfd());
    assert!(OpenFileKind::Memfd.is_memfd());
    assert!(OpenFileKind::Other.is_other());
}

#[test]
fn device_node_classification_distinguishes_gpu_acceleration_and_virtualization() {
    assert_eq!(
        classify_device_node_target("/dev/dri/card0"),
        Some(DeviceNodeClass::Gpu)
    );
    assert_eq!(
        classify_device_node_target("/dev/nvidia0"),
        Some(DeviceNodeClass::Gpu)
    );
    assert_eq!(
        classify_device_node_target("/dev/dri/renderD128"),
        Some(DeviceNodeClass::Acceleration)
    );
    assert_eq!(
        classify_device_node_target("/dev/accel/accel0"),
        Some(DeviceNodeClass::Acceleration)
    );
    assert_eq!(
        classify_device_node_target("/dev/kvm"),
        Some(DeviceNodeClass::Virtualization)
    );
    assert_eq!(
        classify_device_node_target("/dev/vfio/vfio-1"),
        Some(DeviceNodeClass::Virtualization)
    );
    assert_eq!(
        classify_device_node_target("/dev/sd1"),
        Some(DeviceNodeClass::Storage)
    );
    assert_eq!(
        classify_device_node_target("/dev/null"),
        Some(DeviceNodeClass::Other)
    );
    // Pseudo-filesystems mounted under /dev are not device nodes.
    assert!(!is_device_node_target("/dev/shm/posix-semaphore"));
    assert_eq!(classify_device_node_target("/dev/shm/posix"), None);
    // Non-device targets never classify.
    assert_eq!(classify_device_node_target("/etc/hosts"), None);
    assert_eq!(classify_device_node_target("socket:[1]"), None);

    // A descriptor with a device-node target resolves to Device and carries the
    // class, even when the coarse platform kind is still File.
    let entry = OpenFileEntry::new(
        5,
        OpenFileKind::File,
        Some("/dev/dri/renderD128".into()),
        false,
    );
    assert!(entry.is_device());
    assert_eq!(entry.resolved_kind(), OpenFileKind::Device);
    assert_eq!(entry.device_class(), Some(DeviceNodeClass::Acceleration));

    // A device descriptor without a readable target keeps its Device kind and
    // reports no class instead of a guessed value.
    let unreadable_device = OpenFileEntry::new(6, OpenFileKind::Device, None, false);
    assert!(unreadable_device.is_device());
    assert_eq!(unreadable_device.device_class(), None);
}

/// Every device-node class has a STABLE machine name, and each class answers
/// exactly one of the three hardware predicates.
///
/// The vocabulary is a wire contract: a frontend matches on these names, so
/// a class that reported another's name would mislabel the device.
#[test]
fn device_node_class_names_are_stable_and_the_predicates_are_exclusive() {
    use crate::core::process_telemetry::DeviceNodeClass;

    let vocabulary = [
        (DeviceNodeClass::Gpu, "gpu"),
        (DeviceNodeClass::Acceleration, "acceleration"),
        (DeviceNodeClass::Virtualization, "virtualization"),
        (DeviceNodeClass::Input, "input"),
        (DeviceNodeClass::Storage, "storage"),
        (DeviceNodeClass::Tty, "tty"),
        (DeviceNodeClass::Sound, "sound"),
        (DeviceNodeClass::Network, "network"),
        (DeviceNodeClass::Other, "other"),
    ];

    for (class, name) in vocabulary {
        assert_eq!(class.as_str(), name, "the class name must be stable");
        // Every name is distinct: two classes sharing a name would make the
        // wire vocabulary ambiguous.
        assert_eq!(
            vocabulary
                .iter()
                .filter(|(_, other)| *other == name)
                .count(),
            1,
            "the name {name} must belong to exactly one class"
        );
    }

    // Each hardware predicate matches exactly ONE class, and the three
    // predicates never overlap.
    for class in [
        DeviceNodeClass::Gpu,
        DeviceNodeClass::Acceleration,
        DeviceNodeClass::Virtualization,
    ] {
        let predicates = [
            class.is_gpu(),
            class.is_acceleration(),
            class.is_virtualization(),
        ];
        assert_eq!(
            predicates.iter().filter(|value| **value).count(),
            1,
            "{class:?} must satisfy exactly one hardware predicate"
        );
    }

    // A class outside the hardware trio satisfies none of them.
    for class in [
        DeviceNodeClass::Input,
        DeviceNodeClass::Storage,
        DeviceNodeClass::Tty,
        DeviceNodeClass::Sound,
        DeviceNodeClass::Network,
        DeviceNodeClass::Other,
    ] {
        assert!(!class.is_gpu());
        assert!(!class.is_acceleration());
        assert!(!class.is_virtualization());
    }
}

/// Every alternative of the device-node class chains is reached IN ISOLATION:
/// a target that matches exactly one branch must classify as that branch.
///
/// A chain `a || b || c` is only equivalent to `a && b && c` when every
/// alternative is true at the same time — which never happens for distinct
/// device paths. Testing each alternative alone is therefore what makes a
/// `||` -> `&&` mutation observable; a test that only ever exercises the
/// first branch lets every `&&` in the chain pass.
#[test]
fn device_node_classification_reaches_each_chain_alternative_in_isolation() {
    use crate::core::process_telemetry::{DeviceNodeClass, classify_device_node_target};

    let cases: &[(&str, DeviceNodeClass)] = &[
        // GPU: every branch of the first chain, alone.
        ("/dev/dri/card0", DeviceNodeClass::Gpu),
        ("/dev/dri/by-path/0000:00.0-card", DeviceNodeClass::Gpu),
        ("/dev/nvidia0", DeviceNodeClass::Gpu),
        ("/dev/kfd", DeviceNodeClass::Gpu),
        // Acceleration.
        ("/dev/dri/renderD128", DeviceNodeClass::Acceleration),
        (
            "/dev/dri/by-path/0000:00.0-render",
            DeviceNodeClass::Acceleration,
        ),
        ("/dev/accel/accel0", DeviceNodeClass::Acceleration),
        // Virtualization.
        ("/dev/kvm", DeviceNodeClass::Virtualization),
        ("/dev/vfio/vfio-1", DeviceNodeClass::Virtualization),
        ("/dev/vhost-net", DeviceNodeClass::Virtualization),
        ("/dev/xen/xen0", DeviceNodeClass::Virtualization),
        // Input.
        ("/dev/input/event0", DeviceNodeClass::Input),
        ("/dev/uinput", DeviceNodeClass::Input),
        // Sound.
        ("/dev/snd/control0", DeviceNodeClass::Sound),
        // Network.
        ("/dev/net/tun", DeviceNodeClass::Network),
        // Tty.
        ("/dev/tty", DeviceNodeClass::Tty),
        ("/dev/pts/3", DeviceNodeClass::Tty),
        ("/dev/console", DeviceNodeClass::Tty),
        ("/dev/ptmx", DeviceNodeClass::Tty),
        // Storage: each of the twelve alternatives alone.
        ("/dev/sd1", DeviceNodeClass::Storage),
        ("/dev/nvme0", DeviceNodeClass::Storage),
        ("/dev/vda", DeviceNodeClass::Storage),
        ("/dev/loop0", DeviceNodeClass::Storage),
        ("/dev/dm-0", DeviceNodeClass::Storage),
        ("/dev/mapper/root", DeviceNodeClass::Storage),
        ("/dev/md0", DeviceNodeClass::Storage),
        ("/dev/mmcblk0", DeviceNodeClass::Storage),
        ("/dev/sr0", DeviceNodeClass::Storage),
        ("/dev/hda", DeviceNodeClass::Storage),
        ("/dev/xvda", DeviceNodeClass::Storage),
        ("/dev/disk/by-id/nvme-disk", DeviceNodeClass::Storage),
    ];

    for (target, expected) in cases {
        assert_eq!(
            classify_device_node_target(target),
            Some(*expected),
            "target {target} must reach the {expected:?} branch on its own"
        );
    }

    // A path that matches NONE of the alternatives stays unclassified as Other,
    // never silently claimed as one of the specific classes.
    assert_eq!(
        classify_device_node_target("/dev/random"),
        Some(DeviceNodeClass::Other)
    );
}
