# bevy_clipboard 0.20.1 — Wayland-only system clipboard

This patch keeps Linux on `wl-clipboard-rs` instead of `arboard`.

## Why

Upstream `bevy_clipboard 0.20.1` selects `arboard` for every Unix target.
`arboard 3.7.0` depends on `x11rb` **unconditionally** (not optional), and no
`arboard` feature removes it; `wayland-data-control` only *adds*
`wl-clipboard-rs`. The product is Wayland-only (ADR-051 / frontend dependency
closure gate), so the upstream feature set is unusable as-is.

Disabling `system_clipboard` would remove X11 but degrade the clipboard to an
in-process buffer, which is not a system clipboard. That is not acceptable.

## Scope

- `src/linux.rs` adds a `WaylandClipboard` backed by `wl_clipboard_rs::copy` /
  `paste`.
- `src/lib.rs` routes Linux `set_text` / `fetch_text` through it, and returns
  `ClipboardNotSupported` for image paths (the product never calls
  `fetch_image` / `set_image`).
- `Cargo.toml` drops the Linux `arboard` edge and adds `wl-clipboard-rs`.

Text clipboard behavior on Windows/macOS is upstream and unchanged.

## Removal trigger

An upstream release that makes `arboard`'s X11 backend optional (or selects a
Wayland-native backend on Linux) and still exposes the same public
`Clipboard` API.
