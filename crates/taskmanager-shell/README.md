# taskmanager-shell

## Role

Renderer-neutral state machine shared by NSH (GPUI host) and TUI (ADR-027,
ADR-066): page, selection, filtering, sorting, effects and
`SystemProjectionStore`. Shell is the composition owner that folds correlated
telemetry into the single bounded `taskmanager-telemetry-store` live graph
authority.

## Boundary

Shell folds `PlatformEventBatch` into shared projections but owns no OS I/O,
NSH host Entity, Ratatui widget or native provider selection.
`src/app.rs` owns the per-track `SystemProjectionStore`; `src/app/batch_fold/`
folds platform batches through typed phases into shared projections.

## Contract and verification

Cross-crate ownership, batch order and lifecycle matrices are authoritative in
[`docs/STATE_OWNERSHIP.md`](../../docs/STATE_OWNERSHIP.md); this crate only
implements the shell-owned rows of that ledger.

The same projection must drive rendering, keyboard paging, command feedback and
accessibility summaries. Keep frame commit, stale/current semantics and source
notices typed. Frontends request quit with an explicit reason and only read
`should_quit()`; they render feedback through the read-only projection API.
Verify shell behavior independently of a compositor.

`src/accessibility_projection.rs` owns the renderer-neutral fold from the shell
projection into the common semantic component tree: status, CPU graph, bounded
process rows, absence semantics and their typed values. Frontends bind those
helpers and may append only their own root name, modal surfaces and structural
group rows.

## Module map

```text
src/app.rs                          SystemProjectionStore: one instance per frontend track
src/app/batch_fold/                 event folding: failure seed → domain systems → revision
│                                   → alert watermark → feedback
src/app/direct_track/               process inventory, sorting, selection (NSH host track)
src/app/process_rows/               cacheable category/tree structure and row identity
src/app/device_rows.rs              family-qualified device identities and row revisions
src/app/inventory_rows.rs           typed service/startup/session row identity and anchors
src/app/request_sessions.rs         per-track typed request-session instances
src/app/lifecycle.rs                ShellLifecycleState (quit and feedback)
src/app/effects.rs  effect_dispatch.rs     effect generation and dispatch
src/app/fixture_seed.rs             fixture facts enter through shell-owned reducers
src/app/confirmation_gates.rs       dangerous-action confirmation gates
src/app/process_control.rs  process_requests.rs  process action and request handling
src/app/frame.rs  input_mode.rs  selection.rs  search_input.rs
src/app/sorting.rs  sort_axis.rs    sort state and axis definitions
src/app/inventory_source.rs         inventory source selection
src/app/gpu_chart_metric.rs         GPU chart metric session state
src/app/npu_inventory.rs            NPU device inventory projection
src/app/platform_feedback.rs        platform-fold side-effect reducer
src/app/service_log.rs              service log feed lifecycle
src/app/session_control.rs          session control state
src/app/system_telemetry.rs         system telemetry fold
src/app/on_demand.rs  local_keys.rs  row_summary.rs
src/saved_views.rs  system_timeline.rs   saved view definitions and system timeline state
src/presentation.rs                 renderer-neutral presentation helpers
src/presentation/history_replay.rs  shared metric/device/core replay headings
src/presentation/diagnostic_workbench.rs  shared diagnostic projection row/status rendering
src/presentation/parity_workbench.rs      shared 0.9 parity projection rows and platform posture matrix
src/presentation/file_occupation.rs       shared file-occupation reverse-lookup rows and parity projection
src/presentation/port_browser.rs          shared port/connection browser query/topology rows and parity projection
├── cpu.rs  telemetry.rs  trend.rs  network.rs  storage.rs  process.rs
├── gpu_chart_metric.rs  gpu_engine_rows.rs  service_exit.rs
│                     constants.rs → MISSING_VALUE + ALERT_MARKER（告警标记的文本形式，唯一拼写）
│                     constants.rs → SUCCESS_MARKER（成功标记的文本形式，唯一拼写）
│                     smart.rs → SMART 读数装配（耐久 / 备用块 / 温度标签，两端共用，前端只调不写）
├── feedback.rs        shared transient-status text markers for projected StatusKind values
├── percent.rs           the absence-aware percent readouts (the shared dash)
├── memory.rs            the shared used-rate visibility floor
├── chart_slots.rs       the sample-window → pixel-slot grid (one owner for the charts)
├── smart_tool.rs        the shared SMART remediation projection (probe + install hint)
├── storage_health.rs    the partition ↔ filesystem health projection
src/viewmodel.rs                    product-first view-model projections
src/history.rs                      correlated outcomes → telemetry store mapping
src/input_dispatch.rs  keys.rs      keyboard dispatch and key definitions
src/process_filter.rs               process filter predicates
src/startup_filter.rs               Startup enabled-state filter vocabulary
src/startup_query.rs                Startup search predicate
src/memory.rs                       memory presentation helpers
src/fixture/ (cpu_topology dashboard_history inventory process_insights setup smbios_memory) deterministic demo/capture/test seam
```

## Docs

- [`docs/BATCH_FOLD.md`](docs/BATCH_FOLD.md) — typestate batch phases, fold ordering,
  feedback lifecycle and inventory failure seeding.
- [`docs/TRACK_OWNERSHIP.md`](docs/TRACK_OWNERSHIP.md) — per-frontend track lifecycles,
  capability snapshots, request sessions, store and alert authority.
- [`docs/PROCESS_ROWS.md`](docs/PROCESS_ROWS.md) — row identity, tree structure and
  process-control availability seams.
- [`docs/PRESENTATION.md`](docs/PRESENTATION.md) — saved views, presentation projections,
  privilege center, GPU chart metric session and the system timeline adapter.
- [`docs/SEMANTIC_ROWS.md`](docs/SEMANTIC_ROWS.md) — ordered shell-to-ui-contract adapter,
  row identity behavior, and typed process measurement handoff.
- [`docs/DEVICE_ROWS.md`](docs/DEVICE_ROWS.md) — family-qualified identity, lifecycle admission,
  generation, and row revision behavior.
- [`STATE_OWNERSHIP`](../../docs/STATE_OWNERSHIP.md) — cross-crate state ledger;
  [ADR-027](../../adr/027-renderer-independent-shell-state.md) — renderer-independent shell state.
