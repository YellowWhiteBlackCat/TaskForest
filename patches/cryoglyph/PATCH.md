# cryoglyph 0.1.0 — panic-safety floor

This is a **manifest-only** patch. `src/` is byte-identical to the crates.io
0.1.0 release; the only change is the `lru` lower bound.

## Why

`RUSTSEC-2026-0253` (memory corruption in `LruCache::pop()`: use-after-free /
double-free) is patched only in `lru >= 0.18.2`. Upstream `cryoglyph 0.1.0`
pins `lru = "0.16"`, so a `[patch] lru` entry cannot satisfy it: Cargo
requires the replacement to match the declared semver range.

Upstream `master` already moved to `lru 0.18.2`, but no release or tag exists
yet. Delete this directory once a published `cryoglyph` carries the fix.

## Scope

`Cargo.toml` (and `Cargo.toml.orig`) set `lru = { version = "0.18.2",
default-features = false }`. No public API, rendering behavior, or feature set
changes.

## Removal trigger

A published `cryoglyph` release whose manifest requires `lru >= 0.18.2`.
That release also moves `wgpu` 27 -> 30 and switches the cosmic-text fork, so
it needs its own upgrade review rather than a drop-in swap.
