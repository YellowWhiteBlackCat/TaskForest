# taskmanager-nsh-tui

## Role

`taskforest-nt` is TaskForest's NSH terminal product. It runs a Rust NSH
component on the official `nsh-platform-tui` backend. It does not start
GPUI and is the sole terminal product binary.

From the workspace root:

```bash
# Interactive demo, no collector or host actions
cargo run --locked -p taskmanager-nsh-tui -- --demo
# Live monitor in a real terminal
cargo run --locked -p taskmanager-nsh-tui
# Reproducible text frame, also works with redirected output
cargo run --locked -p taskmanager-nsh-tui -- --snapshot 80 24
```

## Boundary

The [shared NSH surface](../taskmanager-nsh-surface/README.md) owns
`Session`, the projected rows, action requests, shared NSH chrome and chart
components, and bounded text and hit planning. The NSH desktop and terminal products use the same demo, shell,
live app-host and snapshot renderer. This crate owns the cell-scale NSH
root, input bindings and terminal lifetime. Ratatui supplies the grid;
Crossterm supplies input and terminal modes. The official NSH `AppView` and
`run_app` own painting, input dispatch, resize and idle deadlines.
The UI drains a live session once a second, not on every draw.

## Contract and verification

Both stdin and stdout must be terminals for interactive use. Linux does
not require a Wayland session. Raw mode, mouse capture, bracketed paste,
focus reporting and the alternate screen are scoped to the interactive
run. On Unix, SIGTERM requests the same cleanup as a normal quit and
exits with status 143 after restoration. This requires a responsive
terminal loop; crashes and SIGKILL cannot guarantee restoration.
Set `NO_COLOR=1` for monochrome output. The host resolves its terminal
profile once at startup: `TERM`, `COLORTERM` and `NO_COLOR` decide the color
depth the frame is painted at, and a dumb terminal, a non-UTF-8 locale or
`TM_TUI_GLYPHS=ascii` selects the ASCII cell repertoire, which replaces every
non-ASCII cell with a one-cell ASCII substitute. Mouse capture is on by
default; `TM_TUI_MOUSE=off` leaves the terminal's native pointer selection
untouched and drops pointer events. The shared CLI's
`--snapshot [W H]` is the demo body rather than an ANSI recording of the
interactive tab and command bars.

| Input | Behavior |
| --- | --- |
| Alt+1…7, Tab / Shift+Tab | Performance, Apps, Services, System, Startup, Users, History. Click a tab to select it. On System, Tab / Shift+Tab traverse the shared section and action choices; use Alt+1…7 to change pages. |
| ← / → on Performance · CPU | Move the shared chart cursor across measured CPU samples; the selected value, sample position and measured timestamp appear in the chart row. A gap remains a dash. |
| ↑ / ↓, wheel, Home / End | Select a row, device or System section. Click a listed item to select it. |
| 1–8 on Performance | Select the corresponding visible Performance sidebar device. The current shared row order is authoritative. |
| PgUp / PgDn | Page through a list or scroll the details document. Device and System headings stay fixed. |
| / or Ctrl+F | Search Apps, Services or Startup. Enter keeps the query, Esc clears it. Bracketed paste inserts text, not commands. |
| s / Shift+S | Cycle or reverse sort on Apps, Services, Startup and Users. |
| t on Apps | Switch between the default category tree and the flat table. ← / → or Enter browse a branch; Tab still switches page. A category is never a process action target. |
| C (Shift+C) on Apps | Choose visible columns with Tab/Enter or click. Left/Right moves the focused movable column; hiding a column does not discard its position. Esc returns to the table. |
| b on Startup | Open the shared boot report when evidence exists. Scroll to inspect elapsed timing, missing measurements and any comparable baseline. |
| F1 or ? | Open the shared Help and About. Use Tab/Enter or click to open an item; use ↑/↓ or PgUp/PgDn to scroll the document. F1 preserves a search; ? types into an active search. |
| F2 | Open the shared Settings panel. Tab moves focus, Enter selects, and Esc returns to the page. |
| F4 in Settings or Apps | Open Saved Views. Use ↑/↓ and Enter to restore a preset, F2 to save, and Delete to remove your own presets. F5 requests a clipboard write; F6 arms one JSON paste. Esc cancels before you paste. |
| f | Cycle the status filter on Apps, Services or Startup. |
| m, Shift+↑ / Shift+↓ | Toggle the focused mark or extend the process selection by keyboard. Ctrl/Cmd-click or Shift-click does the same with the mouse. |
| Enter | Open process properties or service details; on Performance or System advance to the next device or section. In properties, Left/Right or Tab/Shift+Tab choose Overview, Performance, Command or Insights. |
| ↑ / ↓ / Home / End and Enter on Performance disk usage rows | Focus the first visible Scan/Cancel/Drill action on entry, move between stable directory rows, then submit the focused owner-validated action. |
| 1…8, [ / ], r in Properties Insights | Choose a process-insight facet, page through its accepted rows, or refresh the frozen target. PgUp/PgDn scroll within the current page. |
| Esc | Close a detail panel or cancel a pending action. |
| g | Cycle available chart metrics on a selected GPU. |
| e on a GPU Performance page | Enable, disable, reauthorize or recheck the typed per-engine GPU lane. |
| i on a disk with SMART evidence | Open the current disk's read-only SMART report. |
| t on a disk with SMART evidence | Arm the shared short SMART self-test confirmation; no provider command is submitted until you explicitly confirm it. |
| 1–4 / w on System Dashboard | Select the shared 1m/5m/15m/60m chart window directly, or cycle it. |
| c on System Hardware | Copy the complete shared Hardware report through the terminal's write-only OSC52 clipboard port. |
| r on Performance | Enter read-only replay when continuous history is connected. Use 1/2/3 or w to switch windows, f/F5 to reread persisted data, or Esc/r to return to the same live device. |
| 1/2/3, w, f/F5, PgUp / PgDn in History | Select the 1h/24h/7d range, cycle or refresh it, or page through accepted rows when history is enabled. |
| F5 | Request a refresh. In service details, Tab/Enter, click, or a visible shortcut activates the corresponding shared log control. |
| p | Pause rendering and the shared telemetry refresh policy; the footer shows PAUSED and the newest buffered frame is applied on resume. |
| F (Shift+F) on Apps | Follow the selected process across refresh and sort resets by its stable identity. |
| F7 | Cycle Balanced, Detail and Compact layout presets. Detail adds a selected-process sidebar with shared row facts (Threads, FDs) and typed unavailable facets (module, environment, memory map/VMA); the sidebar drops as a whole when the viewport is too narrow. |
| F8 | Open the shared parity workbench. Select a capability and open the file-occupation reverse lookup or port/connection browser; typed unavailable states stay visible. |
| k on Apps | Open the existing action review at the permitted signal group; the shared typed confirmation gate still requires an explicit confirm or cancel. |
| Event center | Open from the System Dashboard's alert summary. Filter or mark events read; clearing in-memory events requires a separate review. |
| F9, Delete | F9 opens the selected target's action review. Delete goes directly to the end-task confirmation on Apps. |
| q, Ctrl+C | Quit outside text editing and pending confirmations; Ctrl+C always exits, including from an input. |

The Apps, Services, Startup and Users action menus use a single
footer selector for a visible, identified target. Use ← / → to choose
and Enter to request the action. The shell opens a separate confirmation
for destructive or batch requests that require one. **y** or the explicit
confirmation button works only when the entire frozen prompt fits.
Esc cancels without discarding the current filter or selection.
A shortened label cannot be used to submit an action.

Process actions and service lifecycle actions come from the shared NSH
projection. The shared affinity editor applies only to an observed CPU mask
for the exact process. Permitted Linux signals go through a separate review
of one frozen identity. Confirmed effects use the existing shell and
app-host ports, not the terminal.

Explicit Copy requests use the terminal emulator's write-only OSC52
clipboard. Not all terminals and multiplexers accept it; a completed
write reports **requested**, never verified success. TaskForest does not
read back the clipboard, and demo mode never writes to the real one.
To import saved-view JSON, paste it into the focused field yourself.
Opening the import field does not request clipboard access.

While the first complete telemetry frame is pending, the title explains
a delay after five seconds. After fifteen seconds, F5 on Performance
retries the dashboard collection without reporting partial observations
as current values. Other inventory pages keep their own refresh targets.

Small screens progressively omit labels, secondary hints and columns.
This is not a graphical window capture: charts use compact text and
history glyphs from the shared chart slots. Detached windows, desktop
settings and OS tray integration are not terminal features. Help identifies
Run Task as unavailable in this host. Local terminal shortcuts can take
precedence over Alt or mouse modifiers.

```bash
cargo nextest run --locked -p taskmanager-nsh-tui -p taskmanager-nsh-surface -j 4
cargo tree --locked -p taskmanager-nsh-tui --edges no-dev
```

The in-memory tests mount the production NSH component and route actual
terminal events on a Ratatui test backend. They require neither a
compositor nor a controlling terminal.

## Module map

- `src/capture.rs`: opt-in painted-frame receipt and demo cursor/page selection used by the private capture runner.
- `src/profile.rs`: the terminal profile this host paints under — color depth, glyph repertoire and the ASCII cell pass.
- `src/main.rs`, `src/lib.rs`, `src/transport.rs`: product entry, [CLI handlers](../taskmanager-cli/docs/MODES_AND_HANDLERS.md), terminal installation, restoration and event translation.
- `src/root.rs`: session, signals, viewport budgeting and stable row hit keys.
- `src/root/parity.rs`: cell host adapters for the shared parity workbench, file-occupation and port-browser panels.
- `src/root/chrome.rs`: localized route tabs, controlled search input, hints and confirmation key.
- `src/root/controls.rs` (`controls/` lookup, navigation, sidebar and interaction lanes), `src/root/menu.rs`: page navigation, detail scrolling and action review.
- `src/root/grid.rs`: the cell grid the host composes into — band budgets, presentation presets and the inspector header.
- `src/root/layout.rs`, `src/root/details.rs`: bounded layout presets, pause-frame gating and the selected-process detail sidebar.
- `src/root/chrome.rs`, `src/root/saved_views.rs`, `src/root/system.rs`: shared chrome, Saved Views and write-only System Hardware copy over the shared owner projection.
- `src/root/history.rs`, `src/root/performance.rs`, `src/root/lookup.rs`, `src/root/navigation.rs`, `src/root/special_line.rs`: range keys, digit keys, row/cursor lookups and special-line rendering.
- `src/clipboard.rs`: write-only OSC52 clipboard port.
- Terminal interaction tests under `tests/gui` run on an in-memory backend.
