# Modes and frontend handlers

The six UI-neutral modes are listed in the README Role section; this doc owns
their contract detail.

## Honesty contract

The help text and the honest `unsupported` reporting belong to the CLI: a
product that does not carry a capability says so in typed form instead of
fabricating data. The JSON snapshot honesty contract — unavailable domains
serialize as typed null/discriminators, never a fabricated `0` — is proven
end-to-end by `tests/logic/main_tests.rs` against the real native runtime,
and the parser/renderer contracts by the `cli_*_tests` units mounted through
`#[path]`. Tracing is configured only for interactive launches. The `--json`
snapshot and `--snapshot WIDTH HEIGHT` demo frame each own stdout exclusively.

## Frontend handlers

A product crate supplies a `FrontendHandlers` value, not a UI feature or
a binary-name switch:

- `host: FrontendHost` describes the interactive transport. On Linux a live
  desktop launch requires Wayland unless explicitly headless. A terminal
  launch does not. A desktop's normal tracing stays on stdout; a terminal
  can send plain tracing to redirected stderr, never over the interactive
  screen.
- `run_gui` is the required interactive entry, including for terminals.
- `snapshot_text` optionally renders a bounded, headless demo text frame.
  This capability is independent of host type: both NSH hosts use the
  shared NSH projection, and the original TUI keeps its own renderer.
- `capture_window` optionally supplies the Windows GPUI self-capture path.

An absent optional handler remains unsupported. Supplying a snapshot
renderer does not bypass checks on the interactive desktop path.

## Verification

```bash
cargo nextest run -p taskmanager-cli -j 4
```
