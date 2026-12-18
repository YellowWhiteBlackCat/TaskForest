# ADR-066: Two product surfaces — NSH desktop and TUI

Status: accepted (supersedes ADR-028, ADR-046, and ADR-051; amends
ADR-065)

## Context

TaskForest v0.6.1 was the last successful release carrying four frontend
products: GPUI (`taskforest-g`), Iced (`taskforest-i`), TUI
(`taskforest-t`), and Bevy (`taskforest-b`). The release is preserved in
the private `TaskForest-v0.6.1-archive` repository at commit
`e47df0ca02c32a6a949793dc174034d15b2bada8`.

ADR-065 already made NSH the Tier-1 successor and froze the gpui-pre
product pending a parity hard cutover. Maintaining Iced, Bevy, and a
second GPUI product in parallel adds independent renderer stacks,
capture matrices, packaging lanes, dependency floors, and visual
acceptance work without a corresponding user base: the v0.6.1 release
assets recorded six to seven downloads per UI.

The owner has chosen the hard cutover now: GPUI is only the NSH host,
and the repository carries exactly two product surfaces — NSH desktop
and TUI terminal.

## Decision

1. **Two products, two binaries.** The only product crates are
   `taskmanager-nsh` (`taskforest-n`) and `taskmanager-nsh-tui`
   (`taskforest-nt`). NSH is the desktop reference surface; TUI is the
   terminal surface for headless, SSH, container, and recovery use.
2. **GPUI is a host, not a product.** `nsh-platform-gpui` remains the
   NSH window/rendering host. The `taskmanager-gpui` product crate,
   `taskforest-g`, and the owned `taskmanager-ui` GPUI component layer
   are deleted. No GPUI product binary or desktop identity remains.
3. **Hard cutover, no compatibility layer.** Delete `taskmanager-iced`,
   `taskmanager-bevy-ui`, `taskmanager-gpui`, `taskmanager-ui`, their
   binaries, packaging files, CI jobs, capture scripts, parity rows,
   tests, docs, roadmap entries, and dependency pins in the same change.
   Do not add deprecated aliases, feature gates, dual-stack state, or a
   migration wait-list.
4. **Contract vocabulary is NSH/TUI only.** `FrontendShape` has exactly
   two variants. NSH owns the reference functional decisions; TUI owns
   the terminal decisions. The shared `taskmanager-ui-contract`,
   `taskmanager-shell`, `taskmanager-theme`, `taskmanager-icons`, and
   `taskmanager-assets` remain the single authorities.
5. **Release matrix.** The release matrix carries `TaskForest-N` and
   `TaskForest-T` artifacts. v0.6.1 is the final release for
   `TaskForest-G`, `TaskForest-I`, and `TaskForest-B`; their source and
   complete history remain recoverable from the private v0.6.1 archive.
6. **Dependency contraction.** Remove the product-only `gpui`,
   `gpui-platform`, `iced`, `bevy`, `zhuge-ui-kit-iced`, and
   `zhuge-ui-kit-bevy` dependency edges, their patches, and their
   capture/quality lanes. Keep the external NSH host chain
   (`nsh-platform-gpui` / `gpui-fast`) and the platform crates needed by
   NSH and TUI.

## Consequences

- The desktop roadmap is NSH parity and release-matrix acceptance
  (`NSH-0701` / `NSH-0702`), not parallel toolkit parity.
- TUI remains the only non-GUI recovery surface; NSH and its GPUI host
  share a rendering family, so Iced/Bevy are no longer independent GUI
  fallbacks.
- CI, packaging, capture, dependency, and documentation surfaces shrink
  to the two remaining products.
- The v0.6.1 private archive is the recovery point for the removed
  frontends. It is not a second implementation API and must not be
  imported by the current tree.

## Verification

- `cargo check`/`cargo nextest` for `taskmanager-nsh`,
  `taskmanager-nsh-tui`, and the shared crates.
- The repository quick gate, including the frontend-identity,
  dependency-closure, packaging, and documentation guards.
- Packaging dry runs for the NSH and TUI lanes.
