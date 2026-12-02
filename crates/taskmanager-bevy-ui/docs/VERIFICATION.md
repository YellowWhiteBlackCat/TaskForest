# Verification

Commands (see also the README Contract section):

```bash
cargo check --locked -p taskmanager-bevy-ui --tests
bash scripts/accept-bevy-interactions.sh
cargo clippy --locked -p taskmanager-bevy-ui --tests
bash scripts/quality/bevy-optical-gpu-gate.sh   # discovers and runs the ignored GPU proof; writes a fail-closed receipt
python3 scripts/quality/bevy_optical_capability_guard.py
python3 scripts/quality/bevy_bsn_guard.py --mode enforce   # 100% Scene law
python3 scripts/quality/bevy_rem_guard.py --mode enforce   # rem sizing axis
python3 scripts/quality/bevy_world_access_guard.py         # resource access scope
bash scripts/capture-bevy.sh                               # real pixels, live Wayland
```

The capture validator is fail-closed on app_id, PID/window identity, PNG,
markers, source provenance and current worktree.

## Verification Hierarchy

Testing follows a strict three-tier verification contract:

1. **Pure Headless ECS Seams (`tests/headless/`)**:
   Runs on `MinimalPlugins` without window or GPU. Verifies projection folding
   (`drain.rs`), command routing and input normalization (`input.rs`), destructive
   gate state machines (`confirmation.rs`), popovers and outside-press forwarding
   (`menu_popover_tests.rs`), palette token resolution, and semantic accessibility
   trees (`semantic.rs` AccessKit projection). Fast, deterministic, and isolated.
2. **Headless Layout & Sizing Seams**:
   Verifies Taffy layout, responsive breakpoints, scroll areas, and edge
   protection without an OS window (e.g. `scroll_and_motion_parity.rs`). Uses
   `UiPlugin` + `TextPlugin` + `WindowPlugin { primary_window: None, .. }` +
   headless primary window/camera entity. Asserts measured node geometry
   (`ComputedNode::size` and `UiGlobalTransform`) while pinning time step
   via `TimeUpdateStrategy::ManualDuration(Duration::from_millis(16))` to prevent
   wall-clock race conditions.
   The window composition also proves camera ownership here: the interactive
   shell resolves to `PresentationCamera`, the isolated backdrop tree resolves
   to `BackdropCaptureCamera`, and offscreen target dimensions/DPI follow the
   primary window without changing the page tree. Invalidation tests verify
   the offscreen camera stays dormant without a live optical surface, renders
   exactly one frame per lower-composite change (fold, resize, palette, route)
   when a surface exists, and stops rendering once mirrored. Glass binding tests verify
   uniform projection, invalid placement, material attachment and typed
   fallback. Attachment does not prove GPU readiness. The capture camera
   remains inactive while the capability is unsupported.
   `tests/headless/optical_fallback.rs` proves the degraded surfaces: the
   binding carries the theme's material, and the painted ink/geometry differ
   per kind — Painted keeps the tier fill/edge/sheen, Opaque flattens the
   fill and drops the sheen, and Frosted attaches a material whose uniform
   keeps the blur but zeroes refraction, dispersion, rim and grain.
   `tests/headless/focus_continuity.rs` proves one behaviour test per
   interactive control family: a rebuild replaces the entity, the stable
   identity is asserted on the replacement, and the same key lands a second
   time; disabling the restore makes every family fail. The real Settings
   page rebuild is proved in `tests/headless/focus_visible.rs`.
3. **Real Window Wayland Capture (`scripts/capture-bevy.sh`)**:
   Executes the real `taskforest-b` binary inside a nested private Wayland
   compositor (KWin + Niri). Provides authoritative pixel, DPI, font
   rasterization, and compositor presentation evidence under fail-closed gates.
   The `process-context-menu(-compact)` rows open the real Applications action
   menu, and their readiness gate refuses to emit a frame unless the whole
   glass card is inside the window — a popover that flips past an edge and
   clips its first verbs cannot be recorded as a passing capture.
   The `performance`/`perf-cpu*` rows likewise wait for the Cores card's
   measured reveal: a grid body that does not yet show its whole measured
   content is a card header above an empty grid. A group the shared rung does
   not admit — a compact window, or another device's detail view — owns no
   pixels and gates nothing.

## Testing Disciplines & Anti-False-Pass Rules

- **Never Fabricate Final State**: Tests must inject events at official entry
  points (`KeyboardInput` via `MessageWriter`, or `PointerPress` for picking).
  Never insert "already confirmed", "task ended", or "connected" components
  directly into the World to make a test pass.
- **Respect Lifecycle & Deferred Boundaries**:
  - `Commands::spawn`, entity despawn, and `commands().trigger(...)` resolve at
    ApplyDeferred boundaries. Always step `app.update()` (often two updates for
    dependent reactions) before asserting queries or observer effects.
  - Never call `world.flush()` as a shortcut to force immediate state; flushing
    alters production scheduling semantics.
  - Use `run_system_once` only for narrow, one-shot input injection (such as
    writing into `MessageWriter<KeyboardInput>`). Never chain `run_system_once`
    to test continuous systems with `Local`, change detection, or timer state.
- **Explicit Time Control**: Any test exercising animations, easing curves,
  motion progress, or timer-dependent UI (e.g. alerts or toast fading) must
  inject `TimeUpdateStrategy::ManualDuration`. Never rely on wall-clock time
  (`std::time::Instant`).
- **Scene Mount Readiness**: Scene entities do not exist during declaration.
  Assert mount completion using Bevy 0.20's bottom-up `Ready` event, never by
  polling for incremental component additions.
- **Hit-Testing & Picking Pass-Through**: When testing button clicks or popover
  outside-clicks, ensure child nodes (icons, text) carry `Pickable::IGNORE` so
  pointer events reach the intended interactive surface.

The opt-in GPU test requires a working adapter and is run through
`bevy-optical-gpu-gate.sh`, never through an ad-hoc ignored-test command. It
renders the production WESL and material against a controlled lower scene and
checks blur, edge refraction, dispersion, specular, grain, opacity, rounded
clipping, sharp foreground and a changed background. It captures only final
output targets and prints `optical-gpu receipt:` with the adapter identity,
operation set and proven limits. The gate writes
`target/optical-gpu-evidence/receipt.json`; `PROVEN` requires hardware, while
`NO_ADAPTER` and `SOFTWARE_ADAPTER` are explicitly recorded as `PAINTED`.
`TM_OPTICAL_GPU_GATE=1` rejects both degraded states. The capability itself
is derived from the live `RenderAdapterInfo` in
`src/glass/optical/capability.rs`, not from a palette constant. High-contrast,
headless, software-adapter and no-adapter compositions fail closed to typed
fallbacks. The proof now covers TWO simultaneous optical layers: the offscreen chain
camera republishes the first layer's own optical output and the GPU test
asserts that chain target differs from the flat painted backdrop and that a
nested-only output differs from the chain itself, so
`OPTICAL_GLASS_MAX_NESTED_LAYERS = 2` and the receipt records
`nesting_layers_proven=true` on a hardware adapter. A surface deeper than
that still fails closed to a typed fallback. See
[`docs/NESTED_OPTICAL_CHAIN.md`](NESTED_OPTICAL_CHAIN.md): the depth
resolver is headlessly proved, the chain is GPU-measured, and the standard
`applications-card-lane-optical-menu` hardware capture waits for the actual
depth-1 production menu material. Its compact companion proves layout only
when `hardware_wesl_capture=0`; that Painted fallback is not optical evidence.

The pixel proof also verifies the authored dispersion boundary: a zero value
must leave a neutral backdrop achromatic, while enabled dispersion separates
the sampled edge channels. For shipped-window evidence,
`TM_BEVY_CAPTURE_HARDWARE_WESL=1 scripts/capture-bevy.sh` requires the current
hardware receipt, and capture readiness waits for an attached production
material on the target glass surface before it accepts a frame.

Check the shared workspace resolution keeps `bevy_app`/`bevy_ecs` at one 0.20
version across this crate and `taskmanager-platform-runtime`
(`cargo tree -p taskmanager-bevy-ui -d`).

## Frame performance evidence

Visual capture is not a performance benchmark: `scripts/capture-bevy.sh`
defaults to the debug profile, and the private KWin/Niri host may present
through a software compositor. A release performance receipt must opt in
explicitly:

```bash
TM_BEVY_CAPTURE_PROFILE=release \
TM_BEVY_CAPTURE_FRAME_TIMING=1 \
TM_BEVY_CAPTURE_FRAME_TIMING_ROW=perf-cpu-normal \
TM_BEVY_CAPTURE_REQUIRE_FRAME_PERFORMANCE=1 \
TM_BEVY_CAPTURE_HARDWARE_WESL=1 \
TM_BEVY_CAPTURE_HARDWARE_COMPOSITOR=1 \
TM_BEVY_CAPTURE_SCENARIOS=perf-cpu-normal \
bash scripts/capture-bevy.sh
```

The harness waits for the requested number of post-warmup frames (default
120), writes `frame-performance.json`, and binds it to the run UUID, source
manifest, binary SHA-256, build profile, hardware-WESL flag and hardware
compositor flag. Frame timing is scoped to the named matrix row (default
`perf-cpu-normal`), so a full visual matrix does not pay the sampling cost
on every row.
`scripts/quality/bevy_frame_performance.py --require-pass` fails closed on
insufficient samples, interval/execution budget violations, any stutter, or
missing provenance, including a non-hardware compositor. A hardware adapter
log alone is not a performance pass.
