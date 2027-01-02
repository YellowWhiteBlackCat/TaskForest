# ADR-069: Windows system-entry replacement, global hotkey, and controlled launch/restart

Status: proposed (pre-implementation contract; no Windows entry integration or
launch flow exists yet)

## Context

`PLAT-0906` adds Windows Task Manager entry replacement (responding to
Ctrl+Shift+Esc), a global show/hide hotkey, "run new task", and Explorer
restart. These are sensitive to the user's session, persistence, and launch
integrity: replacing the Task Manager entry can hijack an OS recovery path,
global hotkeys can conflict or be abused, "run new task" can become an
unsandboxed shell if argument parsing is loose, and restarting Explorer by a
stale PID can hit the wrong process or destabilize the desktop.

The parity plan requires a reversible opt-in design: explicit consent, exact
object identity, typed confirmation, audit and rollback, no silent registry
writes, and no shell interpreter. Shared command, confirmation, and audit
models belong in application/core; Windows execution stays behind the platform
boundary under ADR-023/035, and no implementation is claimed by this ADR.

## Decision

1. **Opt-in, reversible, default off.** Entry replacement, the global hotkey,
   and new-task launching are separate opt-in capabilities with explicit user
   consent; none is enabled by default, update, or installer default. The UI
   exposes current state, restores the original Task Manager entry, and offers
   a temporary "open original Task Manager" path even while replacement is on.
   Uninstall/disable restores the recorded pre-change state.
2. **Task Manager entry replacement is explicit and rollback-recorded.** The
   implementation may modify the OS-supported entry-replacement location only
   after consent, using an exact key/value identity, verifying the prior value
   and writing a rollback record before the change. Partial or failed writes
   must roll back and return a typed error; no silent registry write and no
   persistent background helper service are allowed.
3. **Global hotkey lifecycle is owned and conflict-typed.** Registration occurs
   only while the opt-in is enabled and releases on disable/exit. Conflicts
   with another application return a typed registration failure; no low-level
   keyboard hook, key logger, or silent hotkey takeover is permitted.
4. **Run new task is argv-bounded and never a shell.** The launch request is an
   exact executable path plus a bounded argument vector and explicit working
   directory; no command interpreter or shell-string expansion (`cmd.exe /c`,
   PowerShell, shell pipelines, or redirection) is used. Length, count, and
   encoding are validated. Elevation, when the platform requires it, is an
   explicit per-action OS-native prompt with typed `PermissionDenied` on
   denial; cancellation is typed, and failed launches are not retried silently.
5. **Explorer restart is confirmation-gated on exact identity.** Restart uses
   the platform's controlled restart mechanism where available and otherwise
   targets the verified system Explorer process with frozen identity (PID plus
   start time/token revalidated immediately before action). Identity mismatch
   or PID reuse fails closed. The user confirms the action; failures return
   typed outcomes and no arbitrary process kill is exposed.
6. **Audit every mutation/action.** Entry changes, hotkey state changes,
   launches (with argument digest/size, not secrets), elevation requests, and
   Explorer restarts record time, target identity, action, outcome, and
   rollback availability. Shared command/confirmation/audit types are consumed
   by NSH/TUI; the action adapter is bounded and panic-free.

## Threat model / trust boundary

- **Assets:** OS recovery/rescue path integrity (Task Manager entry), user
  session and desktop stability, process launch integrity, privilege state,
  and rollback/audit history.
- **Adversaries and failure modes:** a local low-privilege process tampering
  with config or entry values; command/argument injection into new-task launch;
  stale PID or replaced Explorer process; hotkey conflicts or hijacking; a
  partial rollback leaving the original entry hijacked; privilege prompt
  phishing or silent elevation; swallowed errors reported as success.
- **Boundary:** the application remains unprivileged. Any Windows entry write
  or elevated launch crosses a per-feature OS-native authorization boundary
  (ADR-023/035) with a fixed typed request; no raw shell, script, or arbitrary
  registry command is passed to a helper. Explorer restart is limited to the
  verified system shell object, not arbitrary processes.

## Required safeguards

- Default off; explicit consent per capability; visible enable/disable state
  and immediate release of hotkey/listeners on disable.
- Recorded prior state and rollback record before any entry change; verify
  post-write state; roll back on partial failure; keep a temporary path to
  open the original Task Manager.
- Exact target identity and pre-action revalidation (PID + start time/token)
  for Explorer restart; fail closed on mismatch/PID reuse.
- Bounded argv/path validation with no shell/interpreter expansion; long or
  malformed requests rejected typed; working directory explicit.
- Typed confirmation before entry replacement, launch with elevation, and
  Explorer restart; cancellation and denial are distinct typed outcomes.
- Exact per-feature permission gate and OS-native elevation only; never grant
  blanket admin rights or run a background elevated service.
- Audit events with target identity, action, outcome, and rollback reference,
  excluding secrets; no swallowed errors and no silent retry loop.
- Reversible uninstall/disable that restores the original entry, removes any
  registered startup/helper artifacts, and reports rollback failures honestly.

## Explicit non-goals

- Silent or automatic registry changes, Task Manager replacement by default, or
  preventing the user from restoring/opening the original Task Manager.
- Replacing the Windows shell, injecting into processes, keyboard hooks/key
  loggers, or debugging another process.
- Unsandboxed shell/terminal launch or command-string interpretation for "run
  new task".
- Arbitrary process termination, killing Explorer trees outside the controlled
  restart, or restarting unrelated system processes.
- Bypassing UAC, installing an elevated background service, or claiming success
  when OS state was not verified.

## Consequences and rollback

This ADR defines the contract only; no entry replacement, hotkey, launch, or
restart code exists yet. Disabling or uninstalling the feature restores the
saved Task Manager entry, releases the hotkey, removes registered artifacts,
and leaves normal TaskForest operation intact. A failed entry write or failed
restore produces a typed error and preserves the rollback record; rollback is
audited. Shared application contracts keep NSH/TUI bindings free of Win32
policy.

## Verification obligations

- Fixture tests cover prior-state capture, registry/restore rollback, partial
  write failure, and uninstall cleanup without touching real host registry
  state in tests.
- Permission-denied, cancelled, elevation-denied, and post-write verification
  failure tests assert typed outcomes and no swallowed errors.
- Command/argument injection and boundary tests assert no shell interpreter and
  bounded argv/path handling; launch audit tests verify redaction.
- Explorer restart tests cover exact identity revalidation, stale PID/PID-reuse
  failure, confirmation, and typed unsupported/permission-denied paths.
- Real Windows entry/hotkey/restart receipts are collected only after
  implementation as separate manual evidence; none are fabricated here.
