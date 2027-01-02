# taskmanager-socket-control-helper

## Role

One-shot privileged helper for exactly one identity-checked controlled TCP
disconnect per native authorization invocation (ADR-071 / DIAG-0904).

## Boundary

It accepts only the fixed seven-argument form
`<pid> <start-token> <local-ip> <local-port> <remote-ip> <remote-port> <state>`,
freezes a `TcpDisconnectCommand` through the shared core contract, and calls
the shared `taskmanager-socket-control` authority to revalidate process
identity, socket inode ownership, and the live kernel four-tuple before one
cookie-pinned `SOCK_DESTROY`. It exposes no shell, batch disconnect, arbitrary
path, or generic root API, and emits one typed JSON result with a closed
failure vocabulary.

## Contract and verification

Invalid arguments, identity races, vanished sockets, unsupported states,
permission denial, and operation failures stay distinguishable as typed exit
codes and JSON outcomes. Packaging, policy-annotation, and manifest guards are
separate from live installed-authorization receipts.

## Module map

```text
src/main.rs   fixed-argv parse, frozen command, typed JSON envelope
```

## Docs

- [ADR-071](../../adr/071-scoped-local-control-actions.md) — controlled TCP
  disconnect contract and escalation boundary.
- [ADR-023](../../adr/023-per-feature-privilege-escalation-framework.md) — the
  per-feature polkit helper/policy model.
