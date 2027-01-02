# ADR-070: Service and startup dangerous actions with undoable audit

Status: proposed (pre-implementation contract; no delete, recovery-policy, or
rollback implementation exists yet)

## Context

`OPS-0915` extends TaskForest's existing service and startup management with
dangerous actions: service restart, recovery policy change, start type change,
and service deletion; startup-item deletion and disabled/invalid marking; and
scheduled-task disable/delete through `PLAT-0905`. These operations can break
boot, security services, network access, or recovery paths. They must be
explicit, permission-gated, backed up where possible, audited, and reversible
when the platform allows; deletion must never be the default and errors must
never be swallowed or "fixed" by automatic reinstall.

The shared action, confirmation, backup, audit, and rollback vocabulary belongs
in application/core; platform adapters perform only the exact scoped operation.
Existing TaskForest service start/stop/start-type support does not yet provide
delete, recovery policy, invalid marking, or undoable audit; this ADR is the
pre-implementation contract for those additions.

## Decision

1. **Typed dangerous-action model.** Each request names the action kind,
   exact target identity (service name plus platform configuration identity;
   startup item exact path/owner/scope; scheduled task path/name via
   `PLAT-0905`), permission requirement, confirmation level, prior-state backup
   reference, and expected outcome. Unsupported platform/action pairs return
   typed `Unsupported`; missing privilege returns typed `PermissionDenied`.
2. **Confirmation and permission gates.** Restart, start-type change, recovery
   policy change, disabled marking, and scheduled-task disable require explicit
   confirmation showing target and impact. Deletion of a service, startup item,
   or scheduled task requires a second explicit typed confirmation and warns
   when no reliable backup exists. Destructive actions are never the default;
   disable/stop or reversible changes are offered first. Privileged execution
   uses the per-feature OS-native gate (ADR-023/035), never a blanket elevated
   mode or shell.
3. **Backup and restore suggestion.** Before a mutation, capture the readable
   prior configuration/recovery/startup state as a backup record and show a
   concrete restore suggestion/command to the user. If the platform cannot
   provide a reliable backup, say so explicitly before confirmation rather than
   promising undo. Undo/restore itself is confirmed and audited; it never
   runs silently.
4. **Undoable audit.** Append an audit record for every attempt and result:
   time, target identity, action, pre-change state digest/backup reference,
   confirmation outcome, permission result, post-change state, typed outcome,
   and rollback availability. Records exclude secrets and sensitive host detail
   and are bounded/retained per the audit policy. Failed actions remain visible;
   there is no auto-reinstall, auto-repair, or retry storm.
5. **No shell, no silent fallback, no fabricated success.** Platform adapters
   call fixed OS service/task/startup interfaces or a fixed-operation helper;
   no command shell or arbitrary command line is involved. Post-change state
   is verified; partial failure is typed per target, and errors are surfaced to
   the user rather than swallowed or converted to success.

## Threat model / trust boundary

- **Assets:** system boot availability, security/network services, persistence
  entries, audit integrity, and user data/configuration.
- **Adversaries and failure modes:** accidental destructive clicks, bulk or
  confused-deputy privileged actions, target replacement/TOCTOU between read
  and write, command injection through service names/paths, forged or missing
  audit, false success from swallowed errors, and irreversible deletion without
  warning.
- **Boundary:** the application is unprivileged and only reads inventory by
  default. Mutating OS service/startup/task state crosses a per-feature typed
  authorization boundary with the exact operation and target revalidated by
  the privileged adapter; no arbitrary command, script, or file replacement is
  delegated to it.

## Required safeguards

- Explicit confirmation before every mutation; second typed confirmation for
  delete; never default to delete; prefer disable/reversible operation.
- Per-feature permission gate and OS-native elevation only; no silent
  privilege escalation and no background elevated service.
- Prior-state backup/capture and restore suggestion before mutation; honest
  typed "no backup" state where unavailable; verified rollback action.
- Exact target identity validation and pre/post revalidation; reject bounded
  malformed names/paths; no shell or command-string interpretation.
- Typed outcomes for success, partial failure, cancellation, permission denied,
  unsupported platform/action, not found, and state-changed; errors not swallowed.
- No automatic reinstall/re-create of deleted services or entries; no retry
  storms; failed rollback is surfaced and audited.
- Append-only-style audit with before/after references, redaction, and rollback
  availability; scheduled-task operations consume `PLAT-0905` contracts.
- Support matrix for Linux/Windows/macOS with typed `Unsupported` gaps instead
  of fabricated action availability.

## Explicit non-goals

- Batch/mass destructive actions, unattended scheduled deletion, or auto-delete
  of critical services.
- Auto-reinstalling, auto-repairing, or silently recreating removed entries.
- Replacing service binaries, editing registry/INI files through raw shell
  commands, or exposing arbitrary shell/script execution.
- Bypassing OS ACL/UAC or granting blanket administrator/root access.
- Hiding failed operations, rolling back without confirmation, or claiming
  successful mutation without post-change verification.

## Consequences and rollback

This ADR is a contract only; no dangerous-action implementation exists yet.
Every future mutation must be individually confirmable, auditable, and
reversible where the platform supplies a backup; otherwise the user is warned
before confirmation and no automatic repair is attempted. Disabling the
dangerous-action feature leaves read-only service/startup views intact and
makes no OS changes. Rollback restores captured state or surfaces a typed
failure with the recorded rollback guidance.

## Verification obligations

- Fixture tests cover confirmation/second-confirmation, default-not-delete,
  backup capture, rollback fidelity, partial failure, permission denial, cancel,
  typed `Unsupported`, and no-auto-reinstall behavior.
- Tests prove no shell/interpreter path and bounded target validation; audit
  tests prove pre/post state, redaction, and visible failures.
- Platform adapter tests cover exact target revalidation and state-changed /
  not-found outcomes; scheduled-task tests depend on `PLAT-0905` fixtures.
- NSH/TUI headless tests prove shared confirmation/audit projection without
  local mutation logic; real-machine receipts, if later required, are separate
  and never fabricated.
