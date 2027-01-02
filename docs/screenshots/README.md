# Public screenshot policy

This directory intentionally contains no host captures.

Public screenshots may be committed only when they are generated from deterministic demo data and
have been reviewed for:

- usernames, email addresses, hostnames and user paths;
- SSIDs, IP/MAC addresses, socket paths and remote endpoints;
- process/application lists and window titles from the capture host;
- device serials, volume labels, boot identifiers and account-specific configuration;
- embedded EXIF or other image metadata.

Capture scripts may write local evidence here during development, but `.gitignore` excludes every
file in this directory except this policy. Accepted public product images should use a separate,
explicitly reviewed asset path in the future.

## Backend qualification

Nested Niri is the semantic compositor route for window ownership, output geometry and
layer-shell behavior. If its IPC socket is created but requests time out after a client maps,
record the run as `BLOCKED (compositor/backend)` and keep the local evidence; do not replace
accepted images with an older run.

Gamescope is an auxiliary route for a single app's real pixels and fixed-size responsive-layout
review. Its advertised layer-shell global is not sufficient evidence that layer surfaces are
composited or that desktop semantics match Niri. Until a dedicated, independently validated
layer-shell receipt exists, gamescope captures are not Layer-Shell acceptance evidence.

## Local review matrix

`scripts/evidence_review_matrix.py` renders a local HTML review grid over the existing
headless-compositor evidence: TUI frames from Alacritty on nested Niri/virtual KWin and NSH
windows from the private Wayland compositor pair. It writes `target/evidence-review/index.html`
and `matrix.json` with provenance hashes, `VALIDATED`/`CAPTURED`/`NOT-RUN` status, and per-cell
`proves`/`does_not_prove`. The output is local review evidence only; it must not be committed,
and the tool refuses any output path outside `target/` or `.private/`.

## Layered TUI capture sessions

`scripts/capture-tui-matrix.sh` keeps the single-frame `scripts/capture-tui.sh` isolation
contract, and layers the 204-row matrix so expensive work is shared per supervised session
while every row remains independently evidenced:

- L0 session: one `capture_supervisor.py` cgroup/watchdog, private D-Bus session, virtual
  `kwin_wayland --virtual`, nested Niri, and private runtime root per shard.
- L1 row: Alacritty + `taskforest-nt`, window/marker binding, `niri screenshot-window`,
  validator, publication, and row cleanup. Each row still owns a UUID run directory under
  `target/tui-evidence/runs/`.
- L2 provenance: the canonical TUI source manifest and prebuilt binary copy are prepared once
  per matrix run under `target/tui-evidence/matrices/<run>/` and re-verified against the live
  scope before each publication; each row still binds its own metadata, manifest copy,
  validation receipt, and `latest` publication.
- L3 shards: `--shards N` runs disjoint round-robin row subsets in independent supervised
  sessions; shards share only the read-only manifest/binary files.

Session ownership receipts live under `target/tui-evidence/sessions/runs/<session-uuid>/`;
each row metadata record binds both its own `run_uuid` and the owning `capture_session_uuid`.
Use `bash scripts/capture-tui-matrix.sh --list`, `--dry-run`, `--scenarios a,b`, and
`--shards N`; all artifacts stay local under `target/`.
