# ADR-065: NSH desktop and terminal hosts

Status: accepted (amends ADR-051's four-product enumeration; freezes the
GPUI product pending the parity hard cutover)

## Context

- NSH 0.9.0 (2026-12-09) is the API-freeze release. Its rendering backends
  are per-OS native views for standalone apps (UIKit, Android views,
  AppKit, Win32/Direct2D, GTK 4 + Pango on Linux), GPUI (gpui-fast) for
  embedding in GPUI apps, HTML on the web, character cells in a terminal,
  and custom platforms built on the public engine API
  (`MountSink`/`TextEngine`/`EngineControl`).
- The Linux native backend (GTK 4 widgets, Pango text, GTK 4.14+) is
  rejected for this product: ARCH §1 mandates Wayland-only sessions with
  no X11 linkage (`libgdk` carries an X11 display), and a GTK system
  floor would enter the packaging matrix. The GPUI backend is the
  documented embedding shape and reuses the tri-platform GPU host the
  shipped GPUI product already packages.
- The original product used GPUI Kit on gpui-pre at the time of this
  decision. It now uses official `gpui` 0.3.0; `nsh-platform-gpui` uses
  `gpui-fast`. They remain separate binaries. Window and element types
  must not cross the backend boundary.

## Decision

1. **Fifth product, ADR-051 additive path.** `taskmanager-nsh` /
   `taskforest-n` / `TaskForestN` is a product crate with its own binary
   over the shared `taskmanager-cli` harness: `publish = false`,
   workspace lints, `#![forbid(unsafe_code)]`. The second NSH product,
   `taskmanager-nsh-tui` / `taskforest-nt`, follows that same contract.
   Both provide `snapshot_text` on the shared demo data; neither offers
   native `capture_window`.
2. **GPUI serves NSH.** The host backend is `nsh-platform-gpui` pinned
   exactly (`=0.9.0`, same-day-release pin precedent of Iced's 0.14.0)
   with `default-features = false`: no JS engine, webview, dev server,
   updater, sound, or video feature compiles in — the root is a
   pure-Rust NSH component. The gpui-fast application owns window and
   lifecycle; NSH core owns components, layout, and reactivity.
3. **Keep the reference product available.** The historical GPUI Kit
   upgrade (0.12.0 to 0.13.0) migrated the three `open_window` sites to
   spawned tasks. The subsequent move to official GPUI did not make the
   two window APIs interchangeable. Preserve the existing product as the
   comparison surface until NSH passes parity and release acceptance.
4. **Tier-1 succession, honest current state.** NSH is the Tier-1
   successor and first in development order. GPUI remains the shipped
   release surface until acceptance; NSH stays out of the release
   matrix (32 artifacts unchanged) while `PRODUCT_IDENTITY` reserves
   the `TaskForestN` / `taskforest-n` / `N` naming.
5. **Single-authority bindings (ADR-063).** `theme_binding` projects
   `taskmanager-theme` palettes onto NSH tokens — no NSH theme file or
   Tailwind palette fork; copy resolves through
   `taskmanager-application` i18n (NSH translations unused); fonts
   register from `taskmanager-assets` embedded bytes; icons bind
   `IconId`/assets when surfaces land. Identity constants live in
   `taskmanager-assets::product`.
6. **Recorded deviation.** gpui-fast-platform enables wayland+x11
   upstream, so the NSH closure links x11rb/libxkbcommon-x11 through
   the host layer — the sole exception to ARCH §1's no-X11-link rule.
   No X11 session support is claimed; Wayland remains the supported
   Linux session.
7. **Data firewall unchanged.** The root binds only app-host/application
   projections; collection stays behind the app-host client;
   unavailable data is never fabricated as zero.
8. **One surface, two hosts.** `taskmanager-nsh-surface` owns the NSH
   session, view model, theme binding and cell-frame projection. It links
   neither backend. The desktop keeps `nsh-platform-gpui`; the terminal
   selects `nsh-platform-tui =0.9.0` with `run-app` only. Ratatui supplies
   its cell grid and Crossterm transport. Neither product depends on a
   sibling product. The CLI uses the injected host type to check Wayland
   and route tracing, independently of headless text support.
9. **One component set.** The shared `ui` module defines the NSH navigation,
   search, status, confirmation, process-command and tree, performance
   cards and durable replay, System, settings, Help/About, process
   insights, application history, and affinity components mounted by
   both products. Applications opens on the canonical category tree;
   the same column selector serves both layouts. The inventories consume
   the same columns and anchored controls. Services uses a shared log
   inspector; the shell retains request correlation, availability and
   inventory refresh. Events and the read-only SMART inspector are also
   shared. Boot bands preserve observed offsets and distinguish
   unknown duration from zero. Hosts supply
   layout metrics and capability adapters (for example Canvas vs cell
   plots); they do not create separate action inventories or copy. The
   baseline for matching behavior and the visual hierarchy is the actual
   0.6.2 product source, not the headless frame. Deferred native checks
   live together under [RECV-0703](../todo/manual.md).

## Consequences

- Dependency gates check the shared, desktop and terminal closures
  independently. Only the desktop reaches GPUI Fast; the terminal has no
  GPUI or X11 edge. A text frame checks the shared projection, not desktop
  pixel parity. Desktop feature coverage does not certify the terminal.
- Release packaging is unchanged until acceptance; desktop/MSI/bundle
  conventions of the GPUI host carry over at cutover.
- Parity ledgers extend to NSH at acceptance. Until then its surface is
  exactly what its README declares: no parity claim is made for it.

## Implementation status

- Detached chart windows are real OS windows (NSH `window()` element
  through backend `DesktopCommand::OpenWindow`), not in-app dialogs.
- Column drag-resize binds NSH pointer events (`on_press_down` /
  `on_mouse_move` with `pressed_button`) to the shared
  `taskmanager-ui-contract` resize policy and persists owner config
  widths on release; preview never touches the config client.
- The host font catalog is enumerated once via `fontdb` (0.23, the
  backend lineage) into the owner `FontAvailability`; custom families
  resolve through the same policy as GPUI. No catalog, no custom pick:
  unobserved names still fail closed to System.
- Text-rendering tokens persist and bind to the NSH `FontSmoothing`
  style, but the 0.9 GPUI backend does not consume that style and
  offers Rust roots no `TextRenderingMode` hook — the one remaining
  backend-side gap, surfaced honestly in-product.
- Linux packaging artifacts for `N` are prepared and stage-verified
  (desktop/metainfo, DEB/RPM builders, manifest rows) but deliberately
  unwired from release workflows until acceptance.
