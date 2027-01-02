# taskmanager-socket-control

## Role

The one safe-Rust authority for exact Linux controlled TCP teardown
(ADR-071 / DIAG-0904): shared procfs process-identity and socket-inode
parsers, kernel `sock_diag` exact four-tuple lookup, and a cookie-pinned
`SOCK_DESTROY`. Both the unprivileged Linux adapter (direct attempt) and the
pkexec socket-control helper call the same implementation so tuple encoding,
identity revalidation, and error classification cannot drift.

## Boundary

Safe Rust only (`#![forbid(unsafe_code)]`, netlink I/O through `nix`). The
crate never accepts a PID or address without a validated
`TcpDisconnectCommand`; it re-reads `/proc/<pid>/stat` (twice, before and after
the fd ownership scan), `/proc/<pid>/fd` inode ownership, and the live kernel
`inet_diag` exact tuple before sending one destroy request that reuses the
kernel `inet_diag_sockid` verbatim. Permission denial is returned as
`FailureKind::PermissionDenied` for the caller to route through the
per-feature escalation gate; it never escalates by itself.

## Contract and verification

Headless tests prove procfs parser edge cases and the live loopback socket
revalidation path (including typed `PermissionDenied` on an unprivileged
`SOCK_DESTROY`). The Linux provider revalidates the command against a fresh
bounded inventory snapshot before calling [`disconnect_tcp`].

## Module map

```text
src/lib.rs     crate contract and platform-independent exports
src/procfs.rs  shared /proc stat start-token and socket-inode parsers
src/linux.rs   netlink SOCK_DIAG/SOCK_DESTROY and exact live revalidation
```

## Docs

- [ADR-071](../../adr/071-scoped-local-control-actions.md) — controlled TCP
  disconnect contract, confirmation, audit and platform boundaries.
