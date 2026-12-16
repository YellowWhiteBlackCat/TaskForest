# taskmanager-nsh

## Role

`taskforest-n` is the TaskForest NSH desktop host (ADR-065).
`nsh-platform-gpui` owns the GPUI Fast window, and NSH owns layout, input,
and reactivity. The separate [terminal host](../taskmanager-nsh-tui/README.md)
uses the same [session and projections](../taskmanager-nsh-surface/README.md)
without linking a window system.

```bash
cargo run --locked -j 4 -p taskmanager-nsh                 # live window
cargo run --locked -j 4 -p taskmanager-nsh -- --demo        # fixture window
cargo run --locked -j 4 -p taskmanager-nsh -- --snapshot 100 30
cargo nsh-test
```

The last rendering mode prints a deterministic **text frame**. It is not
a screenshot and does not require a display. On Linux, the first two
commands require a Wayland session.

## Boundary

- Applications renders one bounded page of the sorted, filtered projection.
  A frame contains up to 60 rows, not just the first 60 processes.
  Ctrl/Cmd-click toggles a selection, Shift-click selects a range and a
  right-click opens actions. Delete requires confirmation for the current
  selection, including a batch. Double-click or press
  Enter for Overview, Performance, Command and Insights. The pinned process
  identity, not its row number or PID alone, owns the details.
  Shift+Arrow extends the selection and Shift+F10 opens the same frozen
  process action inventory as right-click. The grouped view uses the
  same expandable application, container and process tree as the terminal;
  selecting a group never substitutes its first child for an action target.
  Its shared column chooser preserves order across hide/show and restart.
  Saved Views uses the same review, filtering, ordering and V1 transfer
  document as the terminal, with desktop clipboard access only on request.
  Desktop navigation defaults to
  the reference product's horizontal bar; it can switch to a sidebar.
- Performance binds the selected device, chart history, gaps and units to
  the shared session. Hover a chart for a sample; a detached chart stays
  attached to the original device generation. A delayed initial frame
  gets a notice after five seconds. After fifteen seconds Refresh (F5)
  on Performance retries the dashboard without inventing measurements.
- Services, Startup and Users resolve actions from the displayed identity.
  An accepted, correlated service-control success requests one refresh.
  Service Details is a read-only inspector scoped to the selected service.
  The shared log controls distinguish a one-shot refresh from following
  live entries, and preserve last known lines alongside a failed request.
  Copy and export use the installed output paths only; the demo does not
  read host logs or offer to transfer them.
  Startup's Boot details opens the same elapsed-time waterfall as the
  terminal's `b` inspector. A measured zero, an activation without a
  measured duration, and a unit without a reported activation are distinct.
  The app does not claim a previous boot comparison without comparable data.
  System binds the same Dashboard, Hardware and Health components as the
  terminal. Settings and the affinity editor also use one NSH renderer;
  only the host-admitted controls apply. App history
  mounts the same range, refresh and peak table as the terminal. A prior
  accepted window remains labelled while a new window loads.
- The keyboard router gives composition, the active editor and pending
  confirmations precedence over page shortcuts. A transient panel releases
  its session on replacement. Run Task, affinity, process and service
  actions go through the existing shell and app-host ports. The root does
  not collect platform data.
- The application owns copy, the theme owns tokens, and the assets crate
  owns product identity and fonts. The desktop root projects those values
  onto NSH controls.

## Contract and verification

`cargo nsh-test` exercises the shared session, both hosts and the cell
projection. The desktop tests mount `TaskForestRoot` in NSH Core, lay it
out at multiple sizes and dispatch events. This checks geometry and
interaction with an approximate text engine, not native pixels, IME
integration or window-manager behavior. Keep real-device checks separate
(`RECV-0703`).

For comparison with the original product, run:

```bash
cargo nextest run --locked -p taskmanager-gpui -p taskmanager-ui-contract -p taskmanager-ui -j 4
```

The census checks below live in the shared NSH crate's `tests/headless/`.

| Surface | GPUI pure builders / tests | NSH census counterparts |
| --- | --- | --- |
| Applications + properties | `processes_view` rows, properties facets | `bridge_census_tests.rs`, `bridge_tests.rs` |
| Performance (per device) | `perf_views`, CPU/GPU/memory details | `bridge_sidebar_tests.rs`, `bridge_census_tests.rs` |
| Services + log feed | services rows, log stream gates | `bridge_census_tests.rs`, `bridge_pages_tests.rs` |
| Startup + boot timeline | `startup_view`, `boot_evidence` deltas | `bridge_pages_tests.rs` (filter), `bridge_startup_boot_tests.rs` (comparisons), `startup_boot_mounted_tests.rs` (native NSH layout) |
| Users | users six-column census | `bridge_pages_tests.rs` |
| System (Dashboard/Hardware/Health) | `system_view` sections/tiles/inventory, dashboard panels | `bridge_pages_tests.rs`, `bridge_hardware_tests.rs`, `bridge_sidebar_tests.rs` |
| Dashboard panels (alerts/events/saved views) | `dashboard/panels.rs` | `bridge_pages_tests.rs` (rules, events center, saved views) |

## Module map

```text
src/main.rs            taskforest-n binary shim
src/lib.rs             product entry (`run_cli`) and GPUI-host launch
src/root.rs            NSH root component (pages, tick loop, lists)
src/root/bars.rs       dialog/about/alerts/properties action bars
src/root/bars/         per-page action bars (proc menu/status, alerts,
                       events, saved views, columns, services, startup,
                       system, users, hardware copy)
src/root/hardware_cards.rs graphical Hardware cards over the card view
src/root/page_text.rs  System page text bodies (dashboard/health)
src/root/run_bars.rs   Run Task and CPU-affinity bars
src/root/settings_bar.rs Settings axes over the owner snapshot
src/root/sidebar.rs    Performance device sidebar and width drag
src/root/charts.rs     Performance canvases and detached chart window
src/root/rows.rs       Applications flex rows (owner column widths)
src/root/sort_header.rs column headers, sort clicks, drag handles
src/root/table.rs      horizontally scrolling 16-column table band
src/root/frame.rs      bounded navigation, content and panel viewports
src/root/chrome.rs     navigation and global actions
src/root/content.rs    active page and panel composition
src/root/keyboard.rs   edit and shortcut routing
src/root/charts/       plots, pointer readings, device miniatures
src/feature_coverage.rs desktop-only support declarations
```

## Known gaps vs the GPUI product

- Text-rendering modes are bound and persisted (owner config tokens →
  NSH `FontSmoothing` style at launch), but the 0.9 GPUI backend never
  reads `font_smoothing` and exposes no `TextRenderingMode` hook to Rust
  roots, so subpixel/grayscale selection is honored by GPUI from the
  same config while this host still paints with the platform default.
  The settings bar says so via the owner unavailable-mode copy instead
  of claiming an effect. Density binds row leading, motion binds
  dialog animation, and interface size binds the root text size.
- Feature coverage is declared in `src/feature_coverage.rs` (225 features:
  120 `Ported`, 93 `Divergent`, 12 `Unsupported` desktop declaration only). A feature
  is `Ported` only when this crate renders the shared projection facet that
  backs it with matching semantics; a fact that reaches NSH only through a
  summary text projection stays `Divergent`; the twelve `Unsupported`
  features (`NpuInferenceTelemetry`, `HandleReversePathSearch`,
  `UnresponsiveAppDetection`, `DbusServiceTopology`, `DbusIntrospection`,
  `PipeDeadlockDiagnosis`, `PmuCounterAbstraction`,
  `SyscallDistributionProfiling`, `SlowSyscallTrap`, `CpuFlameGraph`,
  `TimeTravelScrubber`, `HistoryChartImageExport`) have no NSH surface yet.
  Those twelve declarations are the whole NSH `Missing` census: twelve
  features times the three platform axes are the 36 cells the platform
  gate's NSH ceiling records. A `Divergent` -> `Ported` promotion moves a
  cell from `Partial` to `Ready`; it never changes that ceiling.
  Sidebar device icons bind the owner SVG assets; their tint follows the
  backend's `currentColor` handling, which headless rendering cannot
  visually verify.
- Release packaging stays out of the matrix until ADR-065 acceptance:
  the Linux desktop/metainfo files, DEB/RPM builders
  (`packaging/debian/build-deb-nsh.sh`, `packaging/rpm/taskforest-n.spec`)
  and install-manifest rows are prepared and stage-verified, but no
  workflow matrix includes `N` yet; MSI/macOS/AppImage wiring follows
  at cutover acceptance.

## Docs

- [ADR-065](../../adr/065-nsh-frontend-gpui-host.md) — NSH Tier-1
  successor decision, GPUI-host backend choice, and feature policy.
- [ARCH](../../docs/ARCH.md) — shared frontend boundaries.
