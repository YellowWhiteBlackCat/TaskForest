# taskmanager-perf-ioctl

## Role

Audited Linux syscall boundary for constrained Intel GPU/PMU telemetry and
process I/O priority (ADR-022): `perf_event_open` plus `ioprio_get(2)` and
`ioprio_set(2)`.

## Boundary

The crate owns raw syscall arguments, ABI size checks, fd lifetime, bounded
reads, packed I/O-priority validation and kernel error mapping. Its public API
exposes typed samples/errors and safe syscall wrappers; no raw pointer, handle
or platform policy crosses the boundary.

## Contract and verification

Permission denial, missing PMU, driver mismatch, counter reset and recovery are
normal typed outcomes. Run boundary unit tests, dependency firewall and Miri;
real privileged PMU success still requires a target-machine receipt.

The boundary's SUCCESS path is proven on an unprivileged host through the
`test-support` seam `GpuEngineCounter::open_software_cpu_clock_for_current_thread`:
it drives the same audited `perf_event_open` → `ioctl` → read chain against
the software PMU, which an ordinary process may open for itself
(`exclude_kernel` keeps it out of kernel-mode sampling). The GPU PMU success
path itself still needs the privileged target-machine receipt — the seam
proves the boundary mechanics, never the uncore-PMU access.

## Module map

```text
src/lib.rs    perf_event_open ABI (#[repr(C)]) → typed per-engine usage;
              Linux ioprio_get/ioprio_set safe wrappers;
              pure constant ABI face (Miri gate, fuzz-exempt)
```

## Docs

- [`docs/AUDIT_NOTES.md`](docs/AUDIT_NOTES.md) — boundary ownership, typed outcomes and
  verification.
- [ADR-022](../../adr/022-audited-perf-boundary-crate.md) — audited perf boundary.
