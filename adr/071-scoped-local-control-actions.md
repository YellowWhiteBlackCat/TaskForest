# ADR-071: Scoped local control actions — process automation, resource budgets, and TCP disconnect

Status: accepted — contract; controlled TCP disconnect (`DIAG-0904`) is
implemented for Linux (unprivileged `sock_diag` attempt plus the per-feature
polkit socket-control helper). Process automation (`DIAG-0906`) and resource
budgets (`DIAG-0907`) remain contract-only.

## Context

The 0.9.0 parity plan adds local control capabilities that were not covered by
the previous ADRs: `DIAG-0906` process automation rules (match by executable/
application identity and apply priority, affinity, efficiency/power preference,
I/O priority, or budget policy), `DIAG-0907` per-application resource budgets
(Linux cgroup v2 with user delegation; Windows Job Objects with exact process
tree/identity; macOS typed `Unsupported` or advisory only), and `DIAG-0904`
controlled TCP disconnect of a selected connection.

These are mutating or enforcement actions against processes/resources/network
state. They require a common trust boundary: default off, explicit consent,
dry-run preview, deterministic conflict precedence, exact process/connection
identity, audit and rollback/undo where possible, typed failures, no retry
storm, no silent privilege escalation, and no shell or arbitrary remote control.
This ADR records the contract those tasks must meet; Linux controlled TCP
disconnect is the first delivered slice.

## Decision

1. **Common default-off, explicit-consent model.** Automation rules, resource
   budgets, and TCP disconnect are disabled by default. Enabling a rule/budget
   requires explicit user consent and shows its scope; one-shot TCP disconnect
   requires an explicit user action. Manual user actions take precedence over
   automation, and no hidden persistent automation is created.
2. **Process automation rules (`DIAG-0906`).** Rules match exact executable
   path or application identity (never fuzzy display name) with optional
   user/session conditions. A dry-run reports every matched process and
   proposed action without mutating anything. Conflict precedence is
   deterministic and documented (for example: manual action, then more specific
   path+user rule, then broader rule; conflicting rules are reported in dry-run
   and audit rather than silently overriding). Enablement is required for
   startup execution; each run records an audit receipt and undo where the
   platform supports reversal, with typed failures and no automatic retry storm.
3. **Per-application resource budgets (`DIAG-0907`).** Budgets are typed
   (CPU quota/weight, memory ceiling, optional I/O weight) and applied only
   with explicit consent. Linux uses cgroup v2 under user delegation; when
   delegation/permission is unavailable the result is typed `PermissionDenied`
   or `Unsupported`, not an empty success. Windows uses a Job Object attached to
   the exact process tree with explicit identity/child-scope rules and typed
   partial/failure outcomes. macOS returns typed `Unsupported` or advisory
   readings only; no enforcement is claimed. The UI shows actual enforcement
   state, limit hits, and failure reasons; resources release on process exit or
   disable; no automatic kill/cleanup is performed.
4. **Controlled TCP disconnect (`DIAG-0904`).** Disconnect applies to one
   explicitly selected connection identified by participating process exact
   identity (start time/token, not only PID) plus the 4-tuple (protocol, local
   address/port, remote address/port) and observed state. Identity and tuple
   are revalidated immediately before action; mismatch fails closed as a typed
   state-changed error. Each action requires typed confirmation showing process
   and endpoints, records audit, and uses only platform-permitted mechanisms.
   Unsupported/permission-denied platforms return typed outcomes. There is no
   arbitrary handle closing on foreign processes (e.g. duplicated-handle close),
   no remote shell/command launch, and no bulk or automatic disconnect.
   The Linux delivery keeps one safe-Rust authority
   (`taskmanager-socket-control`) for procfs identity/inode parsing, kernel
   `sock_diag` exact lookup, and a cookie-pinned `SOCK_DESTROY`; the Linux
   provider revalidates against a fresh bounded inventory snapshot, attempts
   the unprivileged teardown directly, and crosses the per-feature polkit gate
   (`taskmanager-socket-control-helper`) only after typed `PermissionDenied`.
   Windows and macOS register no socket-control provider and remain typed
   absent until their own native mechanism and receipts exist.
5. **Typed failures, audit, and rollback.** All three capabilities surface
   distinct typed results (permission denied, unsupported, not found, changed,
   partially applied, cancelled, over-limit) and never fabricate success.
   Audit records include time, rule/budget/target identity, action, outcome,
   and rollback/undo availability without sensitive values. Rollback/undo
   restores the prior rule/limit or releases the enforcement object and is
   itself audited.

## Threat model / trust boundary

- **Assets:** process identity and stability, CPU/memory/IO fairness, network
  connection integrity, user configuration, privilege state, and audit trail.
- **Adversaries and failure modes:** fuzzy-name matching hitting the wrong
  process, PID reuse or stale connection tuples applying action to the wrong
  target, cgroup/Job Object scope errors limiting or killing the wrong tree,
  rule-conflict or retry storms, silent elevation through a helper, hidden
  persistent automation, and budget enforcement accidentally terminating
  processes.
- **Boundary:** the application is unprivileged; any enforcement or disconnect
  crossing an OS privilege boundary uses a per-feature typed helper/gate
  (ADR-023/035) with the exact identity and operation, never a generic shell or
  remote-control channel. Rust/TUI rendering consumes shared application
  contracts; no frontend directly mutates OS state.

## Required safeguards

- Default off; explicit consent per rule/budget/action; visible enable and
  disable state; dry-run before automation/budget activation.
- Deterministic conflict precedence with conflicts reported; manual action
  overrides automation; no hidden override.
- Exact target identity revalidation before mutation (process token/start time,
  process tree scope, TCP 4-tuple + owner); stale/mismatched targets fail closed.
- Typed confirmation for one-shot actions and destructive/disruptive budget or
  rule changes; cancellation and denial are typed.
- Linux cgroup v2 user-delegation checks with typed denial; Windows Job Object
  exact-tree/identity contract; macOS typed `Unsupported`/advisory only.
- No arbitrary handle close, no remote shell, no command execution, no bulk
  disconnect, no automatic kill or cleanup on limit by default.
- Bounded inputs/scans, typed failures, no retry storm, no silent privilege
  escalation, no background elevated service.
- Audit/undo records with redaction; release cgroup/Job resources on disable or
  process exit; failed rollback is surfaced honestly.

## Explicit non-goals

- Fuzzy process-name matching, hidden persistent rules, or automatic startup
  execution without explicit consent.
- Killing processes to enforce budgets by default, auto-cleaning processes, or
  claiming enforcement on macOS without a supported mechanism.
- Arbitrary remote process/connection termination, closing handles in other
  processes, remote shell/control, or network-wide disconnect.
- Silent elevation, kernel/driver bypass, or a generic privileged script
  runner.

## Consequences and rollback

Process automation and resource budgets remain contract-only. Controlled
TCP disconnect is delivered on Linux through the shared safe-Rust authority,
provider revalidation, typed confirmation gate, audit metadata, and the
per-feature helper/policy pair; Windows and macOS remain typed absent. All
controls remain opt-in, so rollback is disabling the rule/budget or removing
the action entry, which releases enforcement objects and leaves telemetry
collection unchanged. Where the platform lacks enforcement or permitted
disconnect, typed `Unsupported` or advisory behavior remains the honest current
state. Audit records remain available to explain past actions.

## Verification obligations

- Rule matching/conflict/dry-run/undo/failure/permission/restart fixtures; tests
  prove non-matching processes receive zero actions and only explicit consent
  enables execution.
- Budget tests cover cgroup-v2 delegation success/denial, Windows Job Object
  exact process tree/identity and failure cases, macOS typed `Unsupported`/
  advisory, exit/disable release, no-empty-success, and audit/rollback.
- TCP disconnect tests cover exact identity + 4-tuple matching, stale/changed
  rejection, confirmation, partial/unsupported/permission failures, no handle
  close, and no shell/interpreter launch.
- Audit tests verify redaction, outcome visibility, and absence of retry
  storms; NSH/TUI headless tests consume shared projections without local OS
  mutation logic.
