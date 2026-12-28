# Repository Strategic Charter
TaskForest is a Rust 2024 system monitor for Linux, Windows, and macOS. This file
defines repository-wide engineering boundaries; implementation detail belongs to
the lower document layers.
## Public documentation contract
- `README.md` is the human-facing product introduction; it is never navigation, index, or a route.
- `AGENTS.md` defines the mission, boundaries, invariants, and the project-map top, refined downward through `docs/`.
- `docs/` contains concise, size-capped current-state charters.
- `crates/README.md` is the crate project map linking every crate README.
  `crates/*/README.md` owns crate responsibilities, contracts, dependencies, and
  checks, and links that crate's `docs/` charters; root `docs/` keeps only
  cross-crate charters.
- `adr/` records current irreversible decisions.
- The TODO ledger and product roadmap are public in `todo/` and `plans/` (their sole authority;
  redact keys, accounts, and host-specific absolute paths before publication). Scores, dated
  receipts, host snapshots, and real captures remain private in ignored `.private/` storage.
## Mission and architecture
- Linux, Windows, and macOS share one typed product contract. NSH and TUI consume
  the same application projections; NSH (GPUI-hosted, ADR-066) is the desktop
  reference surface and TUI is the terminal/recovery surface. GPUI is only the
  NSH host; Iced, Bevy, and the independent GPUI product are historical v0.6.1
  surfaces preserved through [ADR-066](adr/066-two-surface-product-nsh-tui.md) and its
  archive link, not current products.
- Preserve the one-way flow: frontend → application → core/shell → platform runtime →
  app-host/native composition → OS.
- `core` owns typed facts and pure rules; `application` owns commands, reducers, and
  ports; platform crates own I/O; frontends render projections; composition selects
  adapters.
- One fact has one authority. A lower layer may expand an upper layer, never redefine it.
- Cross-crate forwarding facades and type re-exports are forbidden. Consumers import the
  actual owner module (`taskforest-core` or `taskforest-contract`); composition
  crates select adapters and expose behavior, not a second public address for shared types.
- Core evolution is a hard cutover: once a new typed contract is current, delete the old
  API, alias, wrapper, fallback, renderer state, fixture, demo/capture path, and caller in
  the same change. Do not add `deprecated`, compatibility facades, dual-stack state, or a
  migration wait-list. A private external-payload decoder may canonicalize an already
  published format at ingress, but that decoder is not an implementation API or a second
  semantic path.
- Import owner types with `use` at the module boundary. Do not introduce long qualified
  paths as a substitute for an import, especially after a core type migration.
## Non-negotiable invariants
- Business crates are safe Rust. `unsafe` exists only in the four audited boundary crates and crosses their APIs only as typed, owned values.
- Tri-platform parity & crates.io rule: Published libraries must be platform-neutral or fully tri-platform (Linux/Windows/macOS parity); only platform-suffixed crates specialize; publish namespaces reserve `taskforest-*`.
- The application is unprivileged by default. Escalation is per feature, OS-native, typed, and observable; unavailable data is never fabricated as zero or success.
- Frontends never read OS sources directly. Blocking collection stays off the UI thread; rendering and keyboard paths consume the same cached projection.
- Conditional compilation is a platform-axis mechanism only (ADR-051). Each of the two product surfaces is an independent product crate with its own binary over the shared `taskmanager-cli` harness; the workspace carries no `ui-*` features, and shared layers never gate code on a frontend identity.
- Use the owned theme/component layer, toolkit-neutral contracts, typed layout tokens, and the `foo.rs` + `foo/` module shape; do not add `foo/mod.rs`.
- Public UI resources have one authority (ADR-063): `locales/*.json` + `taskmanager-application::i18n` own all copy/language, `taskmanager-theme` owns all design tokens including the axis token codecs, the font collection, and the type size/weight ladders, and `IconId` + `taskmanager-icons` + `taskmanager-assets` own all icon semantics; frontends bind, never fork. No second dictionary, `Language`, key enum, palette, glyph set, saved-theme decoder, font family, or hand-numbered size/weight is permitted; gates reject new forks at zero tolerance.
- Windows telemetry, tests, and helpers never use PowerShell or another command interpreter.
- Production code is panic-free by gate. Tests prove behavior and side effects, not source text, vacuous assertions, or host-specific values.
- Public-repository checks reject private paths, live captures, personal email addresses, credentials, and host-specific absolute paths.
## Authority route
- Start at [docs/README.md](docs/README.md): task-type routing and document layering live there.
- Read [docs/ARCH.md](docs/ARCH.md), [docs/STATE_OWNERSHIP.md](docs/STATE_OWNERSHIP.md),
  [docs/STANDARDS.md](docs/STANDARDS.md), [docs/QUALITY_GATES.md](docs/QUALITY_GATES.md);
  house terminology is defined in [docs/GLOSSARY.md](docs/GLOSSARY.md).
- For shared UI package changes, follow [shared UI packages](docs/SHARED_UI_PACKAGES.md): extend the owner first and verify NSH/TUI consumers and version compatibility.
- For responsive or dense UI layout work, follow [docs/ELASTIC_LAYOUT_PLAYBOOK.md](docs/ELASTIC_LAYOUT_PLAYBOOK.md) and the affected UI/component charter before editing the renderer.
- Read [docs/PERMISSION_MODEL.md](docs/PERMISSION_MODEL.md), the affected crate README, and
  [ADRs](adr/README.md) by index — never top-to-bottom — before trust/platform changes.
## Working protocol
- Preserve unrelated work. Cargo uses `.tmp/`, shared `target/`, and at most four jobs. Every non-doctest test must use `cargo nextest run ... -j 4`; only an explicit `cargo test --doc ... -j 4` is allowed for doctests. The quick gate mechanically rejects every other non-doctest form.
- Routine work may proceed on `main` until the owner rescinds mainline mode.
- Before completion, run the quick gate, verify the Eight Closure Questions (STANDARDS.md § 8), and report pass/fail/skip with relevant evidence.
- Every visible layout change must complete the elastic-layout playbook: derive slot budgets, admit
  lower content as whole groups, protect bottom/right edges, and run headless bounds plus real capture.
- New or changed crates inherit the workspace lint table (`[lints] workspace = true`, ADR-056); only the
  four audited unsafe trust roots carry an explicit table, and any new lint exemption must use the
  scoped `cfg_attr(...)` form with a reason (bare `#[allow]`/`#[expect]` is a census violation).
  Public API changes to publishable crates must pass the `semver-checks` gate against its recorded
  baseline (QUALITY_GATES.md § 2).
- Keep commits focused. Never publish `.private/` material (the public `todo/` ledger and `plans/` roadmap excepted), generated host receipts, or live captures.
## Rust 测试运行器：nextest 唯一（机器门禁）
所有非 doctest Rust 测试必须使用 `cargo nextest run`，并遵守本机预算；普通 `cargo test` 禁止。
允许 nextest 内部的 `cargo test --no-run`，以及没有 nextest 等价物的 `cargo test --doc`。
`cargo check --test` / `cargo build --tests` 仅用于显式选包的编译验证；预算细则见
`~/.local/share/dev-cpu/rust_budget.py` 与 `~/.local/share/dev-cpu/test_rust_budget.py`。
