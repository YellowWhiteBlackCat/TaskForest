# Icon materialization

`IconId` (the toolkit-neutral semantic identity) lives in
[`taskmanager-ui-contract`](../../taskmanager-ui-contract); the embedded
tintable SVG assets live in [`taskmanager-assets`](../../taskmanager-assets).
This crate owns the semantic mapping in between:

- [`path`](../src/path.rs) — resolve an `IconId` to its embedded SVG asset
  path.
- [`asset_bytes`](../src/path.rs) — retrieve the embedded SVG bytes for an
  `IconId`.

Toolkit rendering adapters are product-owned (ADR-066):

| Product surface | Materialization |
|---|---|
| NSH | GPUI host materializes the SVG/image assets |
| TUI | terminal status glyphs from the same semantic `IconId`; text glyphs never fake unavailable icons |

No `gpui-component` types are used or re-exported anywhere.

## Verification

The registry is neutral unconditionally — the dependency table names no
toolkit. Verify every `IconId` has an asset/fallback and that color comes
from the consumer theme; product rules live in
[`UI_COMPONENT_ARCHITECTURE`](../../../docs/UI_COMPONENT_ARCHITECTURE.md).

```bash
cargo nextest run -p taskmanager-icons -j 4
```
