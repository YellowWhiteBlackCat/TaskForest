# taskmanager-nsh

## Role

NSH frontend product for TaskForest's shared application layer
(`taskforest-n`, ADR-065). The GPUI host serves NSH: `nsh-platform-gpui`
provides the GPUI Fast window and draws the NSH root component this crate
owns. The root holds one shared-shell session (`ShellApp` + app-host
platform client): a one-second tick drains platform batches on NSH
blocking threads and binds the folded projection to signals. It never
reads OS sources directly; live data arrives only through the
`taskmanager-app-host` composition seam.

```bash
cargo run --locked -p taskmanager-nsh                # live snapshot summary
cargo run --locked -p taskmanager-nsh -- --demo      # no host I/O
cargo nextest run --locked -p taskmanager-nsh -j 4
```

## Boundary

The root surfaces six shared-shell pages: Applications (scrollable live
process rows with CPU sparklines, click selection, and a selected-row
detail panel), Performance (CPU/memory stats with timeline sparklines),
Services, Startup, Users, and System. A search input writes the active
page-owned query through the shell's `set_*_query` seams, and keyboard
input routes through the same `handle_local_key`/`handle_local_char`
entry points every frontend feeds (arrows, Alt+digit pages, Ctrl+F
search, `s` sort cycle). Destructive actions run through the shared
gated confirmation flow: the root dialog bar projects the shell's
`pending_confirmation` (end task, service control, startup toggle,
session control, process batch, SMART self-test) with the shared
catalog copy keys, and Confirm is the sole path to a platform
effect; services/startup rows are clickable with Stop/Restart and
Enable/Disable actions, and Applications carries an End task action
for the selected row. Frontend-local bars (System Information, App
history status, Settings with language/skin/history toggles, Alerts,
and the shared-shell ProcessProperties surface with folded owner
details rows and insight-facet status) project the same owner facts
the NSH surfaces consume; an empty history/alert state stays an
honest status line, never fabricated rows.
Run Task submits through the shell-ui action lane and the platform
command-launch port (the sole execution path), and CPU affinity
reads/writes use the shell's typed affinity request sessions. Batches fold through
`ShellApp::apply_platform_batch` exactly like the TUI seam; unavailable
facts stay absent from the view model, never fabricated as zero. Demo
mode seeds the shell fixture and performs no host I/O. Design tokens
are never forked: the theme binding projects `taskmanager-theme`
palettes onto NSH tokens, copy resolves through
`taskmanager_application::i18n`, and identity constants come from
`taskmanager-assets::product`.

## Contract and verification

Shared boundaries are defined in `../../docs/ARCH.md`; the host-serves-NSH
decision, backend selection, and feature policy live in
`../../adr/065-nsh-frontend-gpui-host.md`. The crate is safe Rust
(`#![forbid(unsafe_code)]`), ships no `ui-*` feature, and enters the shared
CLI harness as values only (ADR-066).

### NSH offline regression matrix (NSH-0702)

The GPUI host serves NSH through `nsh-platform-gpui` / `gpui-fast`; there is
no second GPUI product. Headless evidence only; real-device capture parity is
the separate manual ledger `RECV-0703` and never blocks this matrix. Re-run:

```bash
cargo nextest run --locked -p taskmanager-nsh -p taskmanager-ui-contract -j 4
cargo nextest run --locked -p taskmanager-nsh-tui -j 4
```

| Surface | NSH behavior tests | Shared contract counterparts |
| --- | --- | --- |
| Applications + properties | `processes_view` rows, properties facets | `bridge_census_tests.rs`, `bridge_tests.rs` |
| Performance (per device) | `perf_views`, CPU/GPU/memory details | `bridge_sidebar_tests.rs`, `bridge_census_tests.rs` |
| Services + log feed | services rows, log stream gates | `bridge_census_tests.rs`, `bridge_pages_tests.rs` |
| Startup + boot timeline | `startup_view`, `boot_evidence` deltas | `bridge_pages_tests.rs` (filter, waterfall, baseline deltas) |
| Users | users six-column census | `bridge_pages_tests.rs` |
| System (Dashboard/Hardware/Health) | `system_view` sections/tiles/inventory, dashboard panels | `bridge_pages_tests.rs`, `bridge_hardware_tests.rs`, `bridge_sidebar_tests.rs` |
| Dashboard panels (alerts/events/saved views) | `dashboard/panels.rs` | `bridge_pages_tests.rs` (rules, events center, saved views) |

Snapshot of record (Stage 89, headless only): `taskmanager-nsh` 169/169
green and `taskmanager-ui-contract` 207/207 green. Real-device capture parity
stays the separate manual ledger `RECV-0703`; nothing in this matrix claims
it. The three migrated window-open sites stay spawned tasks (Stage 0); a
synchronous `window()`/`open_window` call there is a regression this matrix
exists to catch.

## Module map

```text
src/main.rs            taskforest-n binary shim
src/lib.rs             product entry (`run_cli`) and GPUI-host launch
src/feature_coverage.rs feature-coverage declaration
src/functional.rs      CORE-04 functional-intent declaration
src/root.rs            NSH root component (pages, tick loop, lists)
src/root/bars.rs       dialog/about/alerts/properties action bars
src/root/bars/         per-page action bars (alert events/rules, columns,
                       hardware copy, inventory, proc menu/status, properties,
                       saved views, service details, startup, users)
src/root/charts.rs     Performance canvases and detached chart window
src/root/charts/       chart lane modules (dashboard, mini_grid, paint, plot,
                       replay, window)
src/root/chrome.rs     GPUI host adapter for the shared NSH chrome
src/root/content.rs    bounded body slot and route content owners
src/root/frame.rs      one frame budget for the desktop shell
src/root/keyboard.rs   desktop keymap registration before editors/controls
src/root/page_text.rs  System page text bodies (dashboard/health)
src/root/rows.rs       Applications flex rows (owner column widths)
src/root/run_bars.rs   Run Task and CPU-affinity bars
src/root/settings_bar.rs Settings axes over the owner snapshot
src/root/sidebar.rs    Performance device sidebar and width drag
src/root/sort_header.rs column headers, sort clicks, drag handles
src/root/table.rs      horizontally scrolling 16-column table band
```

Session, view-model and bridge projections live in the shared
[`taskmanager-nsh-surface`](../taskmanager-nsh-surface/README.md) crate.

## Known gaps

- Text-rendering modes are bound and persisted (owner config tokens →
  NSH `FontSmoothing` style at launch), but the 0.9 GPUI backend never
  reads `font_smoothing` and exposes no `TextRenderingMode` hook to Rust
  roots, so subpixel/grayscale selection is honored by GPUI from the
  same config while this host still paints with the platform default.
  The settings bar says so via the owner unavailable-mode copy instead
  of claiming an effect. Density binds row leading, motion binds
  dialog animation, and interface size binds the root text size.
- Feature coverage is declared in `src/feature_coverage.rs` (225 features:
  120 `Ported`, 93 `Divergent`, 12 `Unsupported` as of Stage 89). A feature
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
  Three systematic sweeps (owner-data token greps, spec-field presence,
  provider-semantics checks) found no remaining `Divergent`/`Unsupported`
  feature with a bindable owner data lane — each promotion above was
  locked by a dedicated-surface test before its declaration moved.
  Sidebar device icons bind the owner SVG assets; their tint follows the
  backend's `currentColor` handling, which headless rendering cannot
  visually verify.
- Release packaging is part of the N/T matrix after ADR-066: the Linux
  desktop/metainfo files, DEB/RPM builders
  (`packaging/debian/build-deb-nsh.sh`, `packaging/rpm/taskforest-n.spec`),
  install-manifest rows, Windows MSI, macOS app bundle, and AppImage all
  target `N`; TUI remains terminal-only.

## Docs

- [ADR-065](../../adr/065-nsh-frontend-gpui-host.md) — NSH Tier-1
  successor decision, GPUI-host backend choice, and feature policy.
- [ARCH](../../docs/ARCH.md) — shared frontend boundaries.
