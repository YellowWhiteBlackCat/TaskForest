# taskmanager-nsh-surface

## Role

Shared NSH session and view models for
[`taskforest-n`](../taskmanager-nsh/README.md) and
[`taskforest-nt`](../taskmanager-nsh-tui/README.md). Each host owns one
engine-thread session. A bounded drain folds existing app-host batches
into `ShellApp`; no renderer polls the OS. Demo mode uses the canonical
shell fixture and does not start a platform client.

## Boundary

- This library has no binary, host event loop, GPUI window or terminal
  transport. Each executable injects its own host kind and callbacks into
  `taskmanager-cli`. Backend selection does not depend on text support.
- `ui` is the shared NSH component set, not a collection of screenshot
  strings. Both products mount its navigation, search, status, confirmation,
  process-command and tree, performance-card, System, settings,
  application-history, affinity and Saved Views components. Startup/users share the
  inventory columns and target/action vocabulary. The scene owner exposes
  the confirmation, inspection or page slot, never multiple live bodies.
  NSH drives one session tick and binds the same owner palette. The desktop
  resolves configurable font families; character widths are owned by the
  terminal. Both hosts use the same command identity and disclosure rules.
  Card elevation is owner-bound and host-shaped: a point surface floats on
  the theme's two-layer shadow under its fill sheen, while a character grid
  keeps the hairline edge and casts none (a blurred shadow would blank the
  neighbouring Cells).
- The shell owns state transitions, provider capability checks, pending
  confirmations and platform effects. The bridge only routes input,
  materializes bounded projections and owns transient presentation state.
- Anchors identify rendered rows even when sorting, filtering or a new
  batch changes the list. Untrusted or expired targets cannot fall back
  to whichever record now occupies a cursor. Unknown values remain
  missing, and chart gaps are not zero samples.
- Both `--snapshot` entry points render the same deterministic demo frame.
  The terminal also consumes its semantic row targets. Cell clipping counts
  visible columns and respects grapheme boundaries. Desktop rendering uses
  typed projections directly, not a parsed frame.

## Module map

```text
src/lib.rs             host-neutral modules
src/ui.rs + ui/       shared NSH component tree, mount policy and adapters
src/bridge/app_history.rs window, stored receipt and bounded table rows
src/bridge.rs          session (shell + platform client) and view model
src/bridge/actions.rs  bar actions, config intake, command submission
src/bridge/alert_events.rs alert-event center + read-through state
src/bridge/alert_rules.rs  alert-rules manager folds + shell edit seam
src/bridge/batch_history.rs completed batch folds + history export
src/bridge/cells.rs    process-row cell formatting and series tails
src/bridge/columns.rs  column band, width resolution, drag state
src/bridge/devices.rs  sidebar devices, selection, width/hover state
src/bridge/hardware_tiles.rs parameter tile rows; hardware_view.rs card view
src/bridge/health.rs   containers + filesystem/sensor health text
src/bridge/input.rs    keyboard + search input routing into the shell
src/bridge/notifications.rs desktop alert-notification drain + submit
src/bridge/overlay.rs  pending-confirmation copy projection
src/bridge/perf.rs     performance detail projections (perf/ per device)
src/bridge/projections.rs history/alerts/disk/list row builders, sparkline
src/bridge/properties.rs process-properties details folding
src/bridge/saved_views.rs saved process-view review, config edits and transfer leases
src/bridge/series.rs   chart series folds (GPU engines, histories)
src/bridge/service_details.rs service filter/details/log copy+export folds
src/bridge/settings_axes.rs settings axes (mode/contrast/units/graphs/privileges)
src/bridge/startup.rs  startup rows, boot waterfall + baseline deltas
src/bridge/system.rs   System sections (Dashboard/Hardware/Health) rows
src/bridge/users.rs    Users rows
src/bridge/viewmodel.rs per-tick ViewModel assembly from the store
src/bridge/workbench.rs parity workbench registry/projection view + actions
src/bridge/file_occupation.rs file-occupation reverse-lookup workflow state, actions and typed view
src/bridge/port_browser.rs port/connection browser workflow state, actions and typed view
src/ui/workbench.rs    parity workbench inspector shared component
src/ui/file_occupation.rs file-occupation workflow inspector shared component
src/ui/port_browser.rs port/connection browser workflow inspector shared component
src/theme_binding.rs   taskmanager-theme palette → NSH token binding
src/bridge/chart.rs    chart windows, device generations and units
src/bridge/inventory.rs filtered list selection and action anchors
src/bridge/panels.rs   panel ownership and request cleanup
src/bridge/process_table.rs process pagination, range selection and anchors
src/snapshot.rs        demo text and interactive terminal frames
src/snapshot/          bounded layout, clipping, targets and documents
src/text.rs            single-line normalization for provider fields
```

## Contract and verification

```bash
cargo nextest run --locked -p taskmanager-nsh-surface -j 4
cargo nsh-test
cargo nextest run --locked -p taskmanager-gates --test logic -j 4 -E 'test(frontend_dependency_closure_test::nsh)'
```

See [ADR-065](../../adr/065-nsh-frontend-gpui-host.md) and
[ARCH](../../docs/ARCH.md). Passing a shared projection test alone does
not certify a desktop control, a terminal binding or an OS capability.
