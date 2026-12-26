# ADR-065: NSH fifth frontend, GPUI hosts NSH

Status: accepted, amended by ADR-066 (NSH is the only desktop product;
the GPUI product is removed and GPUI remains the NSH host)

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
- Two GPUI lineages exist in-tree: the shipped product compiles against
  gpui-pre through GPUI Kit, while `nsh-platform-gpui` compiles against
  gpui-fast. Types do not cross lineages, so NSH cannot embed into the
  current gpui-pre window. GPUI Kit 0.13.0 pins gpui-pre 0.3.16 — the
  same snapshot family gpui-fast 0.1.22 pins
  (`gpui-pre-shared-string =0.3.16`) — so one lockfile resolves both
  lineages after the upgrade.

## Decision

1. **Fifth product, ADR-051 additive path.** `taskmanager-nsh` /
   `taskforest-n` / `TaskForestN` is a product crate with its own binary
   over the shared `taskmanager-cli` harness: `publish = false`,
   workspace lints, `#![forbid(unsafe_code)]`, `run_gui` only
   (`snapshot_text`/`capture_window` absent, honestly unsupported).
2. **GPUI serves NSH.** The host backend is `nsh-platform-gpui` pinned
   exactly (`=0.11.0`, same-day-release pin precedent of Iced's 0.14.0)
   with `default-features = false`: no JS engine, webview, dev server,
   updater, sound, or video feature compiles in — the root is a
   pure-Rust NSH component. The gpui-fast application owns window and
   lifecycle; NSH core owns components, layout, and reactivity.
3. **Workspace GPUI stack aligns.** `gpui-kit` 0.12.0 → 0.13.0
   (gpui-pre 0.3.16) lands in the same change; its three `open_window`
   call sites migrate to spawned tasks. The gpui-pre product is frozen
   (no new surface work) and is deleted by hard cutover once NSH passes
   the parity audit and release-matrix acceptance — no dual-stack
   maintenance meanwhile.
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
   projections; blocking collection runs on NSH blocking threads;
   unavailable data is never fabricated as zero.

## Consequences

- The closure gate gains a gpui-fast category: the NSH closure must
  carry the gpui-fast/nsh chain and must not reach the gpui-pre
  lineage, sibling products, or JS/webview runtime parts.
- Release packaging is unchanged until acceptance; desktop/MSi/bundle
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
