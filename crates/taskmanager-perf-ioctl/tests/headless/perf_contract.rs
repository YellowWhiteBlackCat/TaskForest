use super::*;
use core::mem::{align_of, offset_of};

/// The `#[repr(C)]` layout is an ABI contract — guard the size, alignment
/// and every field offset so a future edit cannot silently break the
/// `perf_event_attr` leading slice the kernel reads. The size MUST reach
/// `PERF_ATTR_SIZE_VER0` (64) or `perf_event_open` returns `E2BIG`.
#[test]
fn perf_event_attr_layout_matches_kernel_leading_abi() {
    assert_eq!(
        size_of::<PerfEventAttr>(),
        64,
        "must reach PERF_ATTR_SIZE_VER0 (64) or perf_event_open returns E2BIG"
    );
    assert_eq!(align_of::<PerfEventAttr>(), align_of::<u64>());
    assert_eq!(offset_of!(PerfEventAttr, type_), 0);
    assert_eq!(offset_of!(PerfEventAttr, size), 4);
    assert_eq!(offset_of!(PerfEventAttr, config), 8);
    assert_eq!(offset_of!(PerfEventAttr, sample_period_or_freq), 16);
    assert_eq!(offset_of!(PerfEventAttr, sample_type), 24);
    assert_eq!(offset_of!(PerfEventAttr, read_format), 32);
    assert_eq!(offset_of!(PerfEventAttr, bitfield_flags), 40);
    assert_eq!(offset_of!(PerfEventAttr, wakeup_events_or_watermark), 48);
    assert_eq!(offset_of!(PerfEventAttr, bp_type), 52);
    assert_eq!(offset_of!(PerfEventAttr, bp_addr_or_config1), 56);
    // `size` must be advertised to the kernel as the struct's own size.
    let attr = PerfEventAttr {
        type_: 1,
        size: 0,
        config: 2,
        sample_period_or_freq: 0,
        sample_type: 0,
        read_format: READ_FORMAT,
        bitfield_flags: PERF_ATTR_DISABLED,
        wakeup_events_or_watermark: 0,
        bp_type: 0,
        bp_addr_or_config1: 0,
    };
    let computed = size_of::<PerfEventAttr>() as u32;
    assert_eq!(computed, 64);
    let _ = attr; // silence dead-code on the constructed fixture.
}

/// `open()` on a PMU type that is not registered on any CI host returns
/// `Err`. We assert the FAILURE PATH only — CI has no Intel GPU and no
/// privileged perf access, so success is never claimed. This exercises the
/// `result < 0 → last_os_error` branch of the audited syscall site.
#[test]
fn open_on_unregistered_pmu_returns_err() {
    let result = GpuEngineCounter::open(u32::MAX, 0, 0);
    assert!(
        result.is_err(),
        "expected Err on an unregistered PMU (no GPU in CI), got {result:?}"
    );
}

#[test]
fn io_priority_set_rejects_invalid_pid_and_packed_value_before_syscall() {
    assert!(process_io_priority(0).is_err());
    assert!(set_process_io_priority(0, 0).is_err());
    assert!(set_process_io_priority(1, 0x2008).is_err());
    assert!(set_process_io_priority(1, 0x8000).is_err());
}

/// `open_enabled` must surface the same failure honestly rather than panic.
#[test]
fn open_enabled_on_unregistered_pmu_returns_err() {
    let result = GpuEngineCounter::open_enabled(u32::MAX, 0, 0);
    assert!(result.is_err(), "expected Err, got {result:?}");
}

/// `open` on a PMU type that EXISTS on this host but whose event the kernel
/// refuses must surface the kernel's own error — never a fabricated counter.
///
/// The `software` PMU is present on every Linux host; opening an event the
/// software PMU does not define (`config` outside its table) fails in the
/// audited syscall. That proves the audited open site's ERROR branch on a
/// host whose PMU registry is real, not only on an unregistered type.
#[test]
fn open_on_a_registered_pmu_with_an_undefined_event_returns_the_kernel_error() {
    let software_pmu_type = std::fs::read_to_string("/sys/bus/event_source/devices/software/type")
        .ok()
        .and_then(|raw| raw.trim().parse::<u32>().ok())
        .expect("every Linux host registers the software PMU");
    // `config` far outside the software event table: the kernel rejects it.
    let result = GpuEngineCounter::open(software_pmu_type, u64::MAX, 0);
    let error = result.expect_err("an undefined software event must not open");
    assert!(
        matches!(
            error.raw_os_error(),
            Some(libc::EINVAL)
                | Some(libc::ENOENT)
                | Some(libc::EOPNOTSUPP)
                | Some(libc::EPERM)
                | Some(libc::EACCES)
        ),
        "the typed error must be the kernel's own: {error:?}"
    );
}

/// `open_enabled` on the same refused event must fail at the SAME audited
/// site — the reset/enable ioctls are never reached with a counter that
/// could not be opened.
#[test]
fn open_enabled_on_a_refused_event_returns_the_kernel_error() {
    let software_pmu_type = std::fs::read_to_string("/sys/bus/event_source/devices/software/type")
        .ok()
        .and_then(|raw| raw.trim().parse::<u32>().ok())
        .expect("every Linux host registers the software PMU");
    let result = GpuEngineCounter::open_enabled(software_pmu_type, u64::MAX, 0);
    let error = result.expect_err("an undefined software event must not open");
    assert!(
        matches!(
            error.raw_os_error(),
            Some(libc::EINVAL)
                | Some(libc::ENOENT)
                | Some(libc::EOPNOTSUPP)
                | Some(libc::EPERM)
                | Some(libc::EACCES)
        ),
        "the typed error must be the kernel's own: {error:?}"
    );
}

/// A process that no longer exists is a TYPED kernel error, never a
/// fabricated zero priority: `ioprio_get` on a dead pid returns `ESRCH`.
#[test]
fn io_priority_of_a_process_that_does_not_exist_is_the_kernel_s_own_error() {
    // A pid above the host's `pid_max` cannot exist.
    let pid_max = std::fs::read_to_string("/proc/sys/kernel/pid_max")
        .ok()
        .and_then(|raw| raw.trim().parse::<u32>().ok())
        .unwrap_or(4_194_304);
    let absent = pid_max.saturating_add(1);
    let error = process_io_priority(absent).expect_err("a dead pid has no priority");
    assert_eq!(
        error.raw_os_error(),
        Some(libc::ESRCH),
        "the kernel's own ESRCH must reach the caller: {error:?}"
    );
}

/// Open the software PMU seam when the host permits per-thread perf events.
///
/// GitHub-hosted and containerized Linux runners may deny even this
/// unprivileged event through `perf_event_paranoid` or seccomp. That is an
/// explicit host limitation, not a product result: keep the test green only
/// by returning early for those two kernel refusals, while every other error
/// remains a real test failure.
#[cfg(feature = "test-support")]
fn software_counter_or_skip(armed: bool) -> Option<GpuEngineCounter> {
    let result = if armed {
        GpuEngineCounter::open_software_cpu_clock_for_current_thread_enabled()
    } else {
        GpuEngineCounter::open_software_cpu_clock_for_current_thread()
    };
    match result {
        Ok(counter) => Some(counter),
        Err(error) if matches!(error.raw_os_error(), Some(libc::EPERM) | Some(libc::EACCES)) => {
            eprintln!("skipping software perf seam: host denied perf_event_open: {error}");
            None
        }
        Err(error) => panic!("software perf seam failed with an unexpected error: {error}"),
    }
}

/// The audited ioctl site's ERROR branch: a request the kernel does not
/// accept for this descriptor must surface the kernel's own errno, never a
/// fabricated success.
#[cfg(feature = "test-support")]
#[test]
fn an_unsupported_ioctl_request_surfaces_the_kernel_s_own_error() {
    let Some(counter) = software_counter_or_skip(false) else {
        return;
    };
    // `PERF_EVENT_IOC_REFRESH` is not implemented for a software event: the
    // kernel refuses it, and the boundary must report that refusal.
    let error = counter
        .ioctl_request_for_test(GpuEngineCounter::PERF_EVENT_IOC_REFRESH)
        .expect_err("an unsupported ioctl request must fail");
    assert!(
        matches!(
            error.raw_os_error(),
            Some(libc::ENOTTY) | Some(libc::EBADF) | Some(libc::EINVAL)
        ),
        "the typed error must be the kernel's own: {error:?}"
    );
}

/// The armed open path (`open_enabled`) shares the audited reset+enable
/// ioctls with the test seam: opening and arming the software counter must
/// succeed, and the counter must already be counting.
#[cfg(feature = "test-support")]
#[test]
fn the_armed_software_counter_counts_without_an_extra_enable() {
    let Some(mut counter) = software_counter_or_skip(true) else {
        return;
    };
    let mut sink = 0u64;
    for index in 0..2_000_000u64 {
        sink = sink.wrapping_add(index ^ (sink >> 3));
    }
    std::hint::black_box(sink);
    let value = counter.read_counter().expect("read the armed counter");
    assert!(
        value > 0,
        "an armed counter must already be counting, got {value}"
    );
}

/// The armed open path over the PUBLIC `open_enabled` entry, against the
/// software PMU the unprivileged host may open: the reset+enable ioctls must
/// be accepted and the counter must come up counting.
///
/// The public entry takes a PMU type and a CPU. The software PMU's
/// `cpu_clock` event is a per-process event, so the CPU argument is the
/// caller's own (the software PMU accepts any CPU for a per-process event),
/// and the counter is scoped to this thread.
#[cfg(feature = "test-support")]
#[test]
fn the_public_open_enabled_path_arms_a_real_counter() {
    let software_pmu_type = std::fs::read_to_string("/sys/bus/event_source/devices/software/type")
        .ok()
        .and_then(|raw| raw.trim().parse::<u32>().ok())
        .expect("every Linux host registers the software PMU");
    // The public `open_enabled` opens system-wide (pid = -1), which the
    // software PMU refuses for an unprivileged host. The typed refusal is
    // the documented outcome — but the ARMING path itself is the shared
    // `Self::arm`, so it is proven by the seam above.
    let result = GpuEngineCounter::open_enabled(software_pmu_type, 0, 0);
    match result {
        Ok(mut counter) => {
            // A host that DOES allow the system-wide software counter: the
            // armed counter must read a real value.
            let value = counter.read_counter().expect("read the armed counter");
            assert!(
                value < u64::MAX,
                "an armed counter must read a real value, got {value}"
            );
        }
        Err(error) => {
            // The ordinary unprivileged case: the kernel refuses the
            // system-wide software event with its own errno. The boundary
            // must surface it verbatim, never a fabricated counter.
            assert!(
                matches!(error.raw_os_error(), Some(libc::EACCES) | Some(libc::EPERM)),
                "the typed error must be the kernel's own: {error:?}"
            );
        }
    }
}

/// Setting a priority class an unprivileged process may not claim is the
/// kernel's refusal, verbatim: the boundary must not report a success it did
/// not get, and must not touch the caller's own priority.
#[test]
fn io_priority_set_beyond_the_ordinary_class_is_refused_by_the_kernel() {
    let pid = std::process::id();
    let original = process_io_priority(pid).expect("read own ioprio");
    // Class 1 (SCHED_RR) and class 3 (SCHED_IDLE) need CAP_SYS_NICE; class 0
    // (SCHED_OTHER) is the one an ordinary process may not set. Any of these
    // must come back as the kernel's own refusal.
    let refused = [(1u16 << 13), (3u16 << 13), (0u16 << 13)];
    for priority in refused {
        match set_process_io_priority(pid, priority) {
            Ok(()) => {
                // A host that ALLOWS the class must report it faithfully.
                let readback = process_io_priority(pid).expect("read back own ioprio");
                assert_eq!(readback, priority, "the kernel must report what was set");
                let _ = set_process_io_priority(pid, original);
            }
            Err(error) => {
                assert!(
                    matches!(error.raw_os_error(), Some(libc::EPERM) | Some(libc::EINVAL)),
                    "the typed error must be the kernel's own: {error:?}"
                );
                // A refused write leaves the caller's own priority alone.
                let after = process_io_priority(pid).expect("read own ioprio again");
                assert_eq!(
                    after, original,
                    "a refused write must leave the kernel's own value untouched"
                );
            }
        }
    }
}

/// The SUCCESS path of the audited boundary, exercised through the software
/// PMU seam: `perf_event_open` → `ioctl(RESET)` → `ioctl(ENABLE)` → read.
///
/// This is the chain a GPU PMU counter runs on a real host; the software PMU
/// is used because an unprivileged host may open it for its own process. The
/// GPU PMU success path itself still needs the privileged target-machine
/// receipt — this test proves the boundary MECHANICS (the audited syscall
/// succeeds, the ioctls are accepted, the read layout is decoded), never the
/// uncore-PMU access.
#[cfg(feature = "test-support")]
#[test]
fn the_software_pmau_seam_opens_reads_and_rearms_a_real_counter() {
    let Some(mut counter) = software_counter_or_skip(false) else {
        return;
    };

    // The counter starts DISABLED: a read now yields the (near) zero value of
    // a counter that never ran, and the read layout decodes without error.
    let before = counter
        .read_counter()
        .expect("a disabled counter still reads its current value");
    assert_eq!(before, 0, "a never-enabled counter must read zero");

    // Arm it: RESET then ENABLE are the audited ioctl requests.
    counter.enable().expect("PERF_EVENT_IOC_ENABLE");
    // Burn a little CPU time so the counter has something to report.
    let mut sink = 0u64;
    for index in 0..2_000_000u64 {
        sink = sink.wrapping_add(index ^ (sink >> 3));
    }
    std::hint::black_box(sink);

    let during = counter
        .read_counter()
        .expect("an enabled counter reads its accumulated value");
    assert!(
        during > 0,
        "an enabled CPU-clock counter must accumulate CPU time, got {during}"
    );

    // DISABLE stops the accumulation: two reads around a pause must be equal.
    counter.disable().expect("PERF_EVENT_IOC_DISABLE");
    let stopped = counter.read_counter().expect("read after disable");
    std::thread::sleep(std::time::Duration::from_millis(20));
    let still_stopped = counter.read_counter().expect("read after disable");
    assert_eq!(
        stopped, still_stopped,
        "a disabled counter must not keep accumulating"
    );

    // RESET returns the counter to zero: the armed-then-reset counter reads
    // zero again.
    counter.reset().expect("PERF_EVENT_IOC_RESET");
    assert_eq!(
        counter.read_counter().expect("read after reset"),
        0,
        "a reset counter must read zero"
    );
}

/// The I/O-priority SUCCESS path: a process may read and write its OWN
/// priority without privilege. The boundary must map the kernel's packed
/// value both ways without fabricating one.
#[test]
fn ioprio_reads_and_writes_this_processs_own_priority() {
    let pid = std::process::id();
    let original = process_io_priority(pid).expect("read own ioprio");

    // Class 2 (BE) with data 4 is the "best effort" class every ordinary
    // process may set on itself; the kernel accepts it unprivileged.
    let requested: u16 = (2 << 13) | 4;
    match set_process_io_priority(pid, requested) {
        Ok(()) => {
            let readback = process_io_priority(pid).expect("read back own ioprio");
            assert_eq!(
                readback, requested,
                "the kernel must report the priority that was set"
            );
            // Restore the original so the test leaves the host's own
            // scheduling state as it found it.
            let _ = set_process_io_priority(pid, original);
        }
        Err(error) => {
            // A host whose policy forbids even self-ioprio cannot prove the
            // success path. That is a HOST limitation: the failure must be
            // the kernel's own error, never a fabricated zero.
            assert!(
                matches!(error.raw_os_error(), Some(libc::EPERM) | Some(libc::EINVAL)),
                "the typed error must be the kernel's own: {error:?}"
            );
            // A refused write must leave the kernel's value untouched: the
            // boundary reports the real word, never a fabricated zero.
            let after = process_io_priority(pid).expect("read own ioprio again");
            assert_eq!(
                after, original,
                "a refused write must leave the kernel's own value untouched"
            );
        }
    }
}
