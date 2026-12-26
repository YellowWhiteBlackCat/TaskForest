use super::*;

fn region(
    start: u64,
    end: u64,
    writable: bool,
    executable: bool,
    shared: bool,
    pathname: Option<&str>,
) -> MemoryRegion {
    MemoryRegion {
        start,
        end,
        readable: true,
        writable,
        executable,
        shared,
        file_offset: 0,
        inode: 0,
        pathname: pathname.map(ToOwned::to_owned),
    }
}

#[test]
fn allocator_inference_uses_layout_signatures_only() {
    assert_eq!(
        infer_userspace_allocator(&[]),
        None,
        "an empty inventory yields no inferred allocator"
    );
    let clean = [
        region(0x1000, 0x2000, false, true, false, Some("/opt/app/bin")),
        region(0x3000, 0x4000, true, false, true, Some("/dev/shm/seg")),
    ];
    assert_eq!(
        infer_userspace_allocator(&clean),
        None,
        "file code and shared mappings carry no heap signature"
    );
    let brk = [
        region(0x1000, 0x2000, false, true, false, Some("/opt/app/bin")),
        region(0x2000, 0x20_2000, true, false, false, Some("[heap]")),
        region(
            0x30_0000,
            0x50_0000,
            true,
            false,
            true,
            Some("/dev/shm/seg"),
        ),
    ];
    let inference = infer_userspace_allocator(&brk).expect("brk heap signature infers");
    assert_eq!(inference.runtimes, vec![AllocatorRuntime::SystemBrk]);
    assert_eq!(inference.arena_regions, 1);
    assert_eq!(inference.heap_bytes, 0x20_0000);
    assert_eq!(inference.fragmentation_pct, Some(0.0));
}

#[test]
fn allocator_inference_names_mapped_libraries_and_dispersion() {
    let regions = [
        region(
            0x1000,
            0x2000,
            false,
            true,
            false,
            Some("/usr/lib/libjemalloc.so.2"),
        ),
        region(0x10_0000, 0x40_0000, true, false, false, None),
        region(
            0x50_0000,
            0x51_0000,
            false,
            true,
            false,
            Some("/usr/lib/libmimalloc.so.2"),
        ),
        region(0x100_0000, 0x110_0000, true, false, false, None),
        region(0x120_0000, 0x130_0000, true, false, false, None),
        region(0x140_0000, 0x141_0000, true, true, false, None),
    ];
    let inference = infer_userspace_allocator(&regions).expect("mapped allocator and arenas infer");
    assert_eq!(
        inference.runtimes,
        vec![AllocatorRuntime::Jemalloc, AllocatorRuntime::Mimalloc],
        "mapped allocator libraries name the runtimes in vocabulary order"
    );
    assert_eq!(
        inference.arena_regions, 3,
        "private anonymous rw regions count as arenas; executable ones are excluded"
    );
    assert_eq!(inference.heap_bytes, 5 * 1024 * 1024);
    assert_eq!(
        inference.fragmentation_pct,
        Some(40.0),
        "size dispersion is 1 - largest/total over arena bytes"
    );
    for (path, runtime) in [
        (
            "/usr/lib/libtcmalloc_minimal.so.4",
            AllocatorRuntime::Tcmalloc,
        ),
        ("/usr/lib/libscudo.so", AllocatorRuntime::Scudo),
        ("/usr/lib/libmimalloc.so", AllocatorRuntime::Mimalloc),
    ] {
        let only_library = [region(0x1000, 0x2000, false, true, false, Some(path))];
        assert_eq!(
            infer_userspace_allocator(&only_library)
                .expect("library signature infers")
                .runtimes,
            vec![runtime]
        );
    }
}

/// Every allocator runtime has a STABLE machine name. The names are a wire
/// contract that frontends match on, so each runtime must own its own name
/// and no two may share one.
#[test]
fn allocator_runtime_names_are_stable_and_distinct() {
    use crate::core::process_telemetry::AllocatorRuntime;

    let vocabulary = [
        (AllocatorRuntime::SystemBrk, "system_brk"),
        (AllocatorRuntime::Jemalloc, "jemalloc"),
        (AllocatorRuntime::Tcmalloc, "tcmalloc"),
        (AllocatorRuntime::Mimalloc, "mimalloc"),
        (AllocatorRuntime::Scudo, "scudo"),
    ];

    for (runtime, name) in vocabulary {
        assert_eq!(runtime.as_str(), name, "the runtime name must be stable");
        assert_eq!(
            vocabulary
                .iter()
                .filter(|(_, other)| *other == name)
                .count(),
            1,
            "the name {name} must belong to exactly one runtime"
        );
    }
}
