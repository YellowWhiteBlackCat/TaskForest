# Audit notes

This crate is the audited `perf_event_open` boundary (ADR-022); the
unsafe/ABI containment rules are the crate boundary in the README.

`src/lib.rs` carries the `perf_event_open` ABI (`#[repr(C)]`) mapped to typed
per-engine usage, plus the pure constant ABI face (Miri gate, fuzz-exempt).

Permission denial, missing PMU, driver mismatch, counter reset and recovery
are normal typed outcomes.

## Verification

Run boundary unit tests, dependency firewall and Miri; real privileged PMU
success still requires a target-machine receipt:

```bash
cargo nextest run -p taskmanager-perf-ioctl -j 4
```

The SUCCESS path needs the `test-support` seam, which opens the software
PMU's per-thread CPU-clock counter — the same audited
`perf_event_open` → `ioctl` → read chain the GPU PMU counter takes, on an
event an unprivileged host may open for itself:

```bash
cargo nextest run -p taskmanager-perf-ioctl --features test-support -j 4
```

The GPU PMU's own success path (an uncore `i915`/`xe` busy counter) still
needs `CAP_PERFMON` and the privileged target-machine receipt; the seam
never claims that access.
