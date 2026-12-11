#!/usr/bin/env bash
# local-gates.sh — simulate the CI gate set locally.
#
# GitHub Actions free quota is a finite budget, so the expensive and
# environment-dependent checks moved home. This script is the single entry
# point that reproduces them on this machine, tiered by cost:
#
#   quick      seconds-minutes: toolchain/platform preflight, fmt, dependency-floor,
#              python policy gates, test-runner policy, install-manager
#              smoke, line/doc/test-layout/source-inspection/bevy-bsn/bevy-rem/
#              headless side-effect guards, per-crate coverage gate self-test,
#              the CI/local command-parity and gate-wiring guards, and the
#              private A/B capture-isolation check when a host Wayland/KWin
#              session and writable user cgroup are available (or
#              TM_CAPTURE_ISOLATION_GATE=1 forces it), and the Bevy
#              optical-capability claim guard (quick; proof in standard).
#   standard   ~ the blocking Linux CI surface: quick + cargo deny + clippy +
#              production-config (each frontend product compiled WITHOUT the
#              dev-only `test-support`, under -D warnings — the native
#              portability jobs' product build, brought local) + the
#              nextest workspace split into core/logic/gui/perf layers
#              (failure attribution per layer; `--only nextest-core` gives a
#              bottom-up dev loop) + doctests + rustdoc + the nvidia fallback
#              matrix + release/package smoke + the public-API semver gate
#              (scripts/quality/semver-api-gate.sh; skipped when
#              cargo-semver-checks is not installed, blocking when it is) +
#              the diff-scoped P4
#              `parity-evidence` anchor resolver (facet manifest + unified
#              interaction matrix + feature evidence) + (with
#              --with-gui) the GPUI/Iced/TUI/Bevy headless interaction
#              acceptance through the unified S5 driver
#              (scripts/parity/accept-frontend-interactions.sh, which still
#              runs the legacy per-frontend gates) and fresh capture receipt
#              route.
#   extended   the expensive pass: llvm-cov with per-crate floors, mutation
#              testing of the core/application diff, Miri on the three
#              Linux-audited unsafe crates, fuzz-target build (+ runs on demand),
#              release bloat and bench trends vs docs/quality/*-trend.tsv.
#
# Every stage is bounded by an outer `timeout --kill-after=` deadline and
# the result is recorded per stage. The default is fail-fast: the first failed
# stage exits immediately; use `--keep-going` only when collecting a diagnostic
# batch. Scratch space lives under .agent-scratch/ beside the repo (same NVMe,
# never inside $repo: a scratch in the tree gets copied into its own copy by
# tools that snapshot sources — cargo-mutants — and nests recursively), is
# swept at startup for runs leaked by hard kills, and is removed on exit.
# Parallelism caps at CARGO_BUILD_JOBS (4) so interactive work is not starved.
#
# Usage:
#   scripts/quality/local-gates.sh [quick|standard|extended] [--with-gui]
#     [--with-fuzz-runs] [--skip-release] [--keep-going] [--only <stage>]
#     [--scope <all|core|bevy|gpui|iced|tui>]
#   No tier argument runs `quick`.
#
# --scope is the parallel-work isolation: a frontend line develops against
# "core + its dependency closure + its own crate" and never fails on another
# line's in-flight files. The package set is derived at runtime from
# `cargo tree` (the frontend crate's workspace closure), never hand-maintained.
# `all` (default) is the merge-owner surface: every workspace crate, plus the
# root acceptance layers and release smoke.
#
# Environment overrides:
#   JOBS=<n>                cargo/test parallelism (default 4)
#   STAGE_TIMEOUT=<sec>     per-stage deadline (default 3600)
#   QUICK_TIMEOUT=<sec>     quick-stage deadline (default 300)
#   SEMVER_TIMEOUT=<sec>    public-API semver gate deadline (default 1800); the
#                           gate rebuilds the workspace twice (current tree and
#                           baseline tree), so it cannot fit the quick budget
#   TM_SCRATCH_ROOT=<dir>   scratch root (default: .agent-scratch beside the
#                           repo; it must be outside the repository)
#   SKIP_INSTALL_MANAGER_SMOKE=1  defer that smoke until the release build
#                                 has produced its helper binaries
#   TM_CAPTURE_ISOLATION_GATE=auto|0|1  run the real private A/B capture test;
#                                 auto runs it only when Wayland/KWin and the
#                                 writable user cgroup preflight are ready;
#                                 1 fails closed when prerequisites are absent
#   TM_OPTICAL_GPU_GATE=auto|0|1  standard-tier Bevy production optical-GPU
#                                 proof: auto records NO_ADAPTER or a software
#                                 adapter as explicit Painted degradation;
#                                 1 fails closed unless hardware proves the WESL

set -u

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repo"

# A second gate owner would share the same log, cargo cache, and optical
# receipt, producing interleaved evidence and duplicate GPU work. Serialize
# invocations where flock exists; macOS keeps the historical unlocked path.
if command -v flock >/dev/null 2>&1; then
    gate_lock="${TMPDIR:-/tmp}/taskforest-local-gates-${UID:-0}.lock"
    exec 9>"$gate_lock"
    flock -n 9 || {
        echo "local-gates: another gate run already owns $gate_lock" >&2
        exit 2
    }
fi

export CARGO_BUILD_JOBS="${JOBS:-4}"
scratch_root="${TM_SCRATCH_ROOT:-$(dirname "$repo")/.agent-scratch}"
if ! mkdir -p "$scratch_root" 2>/dev/null || ! test -w "$scratch_root"; then
    scratch_root="/tmp/.agent-scratch"
    if ! mkdir -p "$scratch_root" 2>/dev/null || ! test -w "$scratch_root"; then
        echo "local-gates: scratch root '$scratch_root' is not writable;" \
            "set TM_SCRATCH_ROOT to a writable path OUTSIDE the repository" >&2
        exit 2
    fi
fi
# Reap runs leaked by hard kills; the EXIT trap cannot fire on SIGKILL.
find "$scratch_root" -maxdepth 1 -name 'local-gates-*' -mtime +2 -exec rm -rf {} + 2>/dev/null
export TMPDIR="$scratch_root/local-gates-$$-$(date +%s)/tmp"
scratch="${TMPDIR%/tmp}"
mkdir -p "$TMPDIR"

# Keep local Cargo invocations on the same pinned 1.100.0 toolchain and warning
# policy as CI. The repository's rust-version remains a compatibility floor;
# it is not the toolchain selected for the current gate run.
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-1.100.0}"
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-line-tables-only}"
rustflags="${RUSTFLAGS:-}"
if [[ "$rustflags" != *"-D warnings"* ]]; then
    rustflags="${rustflags:+$rustflags }-D warnings"
fi
if command -v mold >/dev/null 2>&1 && [[ "$rustflags" != *"-fuse-ld=mold"* ]]; then
    rustflags="${rustflags:+$rustflags }-C link-arg=-fuse-ld=mold"
fi
export RUSTFLAGS="$rustflags"

stage_timeout="${STAGE_TIMEOUT:-3600}"
quick_timeout="${QUICK_TIMEOUT:-300}"
# The public-API semver gate builds the workspace twice (the current tree and
# the baseline tree) and emits rustdoc JSON for every publishable crate, so
# it gets its own deadline instead of the quick tier's seconds-minutes one.
semver_timeout="${SEMVER_TIMEOUT:-1800}"
skip_install_manager_smoke="${SKIP_INSTALL_MANAGER_SMOKE:-0}"
case "$skip_install_manager_smoke" in
    0|1) ;;
    *)
        echo "SKIP_INSTALL_MANAGER_SMOKE must be 0 or 1" >&2
        exit 2
        ;;
esac
results_file="$scratch/results.tsv"
failures=0
stages_run=0
started_at="$(date +%s)"

record() {
    printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4" >>"$results_file"
}

run_stage() {
    local name="$1"
    local tier="$2"
    shift 2
    local deadline="$quick_timeout"
    [[ "$tier" != "quick" ]] && deadline="$stage_timeout"
    local started
    started="$(date +%s)"
    echo ""
    echo "=== $name ==="
    local rc=0
    if [[ "${1:-}" == "run_py" ]]; then
        # run_py is a shell function: it applies its own timeout, so an
        # external `timeout` wrapper cannot invoke it directly.
        shift
        run_py "$@" || rc=$?
    else
        timeout --kill-after=30s "$deadline" "$@" || rc=$?
    fi
    if [[ $rc -eq 0 ]]; then
        record "$name" "$tier" "PASS" "$(( $(date +%s) - started ))"
        echo "PASS $name"
    else
        record "$name" "$tier" "FAIL" "$(( $(date +%s) - started ))"
        echo "FAIL $name"
        failures=$((failures + 1))
        if [[ "$fail_fast" == "1" ]]; then
            echo "local-gates: fail-fast after $name (rc=$rc); use --keep-going for a diagnostic batch" >&2
            exit "$rc"
        fi
    fi
    stages_run=$((stages_run + 1))
}

run_py() {
    timeout --kill-after=10s "${PY_TIMEOUT:-300}" python3 "$@"
}

private_owned_census_ready() {
    local needed="$1"
    local tools="$repo/.private/tools"
    local siblings
    siblings="$(cd "$repo/.." && pwd)"
    local required
    for required in \
        "$tools/rust_scan.py" \
        "$tools/duplicate_funnel_core.py" \
        "$siblings/libs/zhuge-ui-kit/crates" \
        $needed; do
        if [[ ! -e "$required" ]]; then
            private_census_skip_reason="private owned census input absent ($required)"
            return 1
        fi
    done
    private_census_skip_reason=""
    return 0
}

private_census_ready() {
    private_owned_census_ready "$@"
}

run_private_census_stage() {
    local name="$1"
    shift
    local needed="$1"
    shift
    local ready=0 reason=""
    if private_census_ready "$needed"; then
        ready=1
    else
        reason="$private_census_skip_reason"
    fi
    if [[ "${TM_PRIVATE_CENSUS_GATE:-auto}" == "1" && "$ready" != "1" ]]; then
        echo "$name forced but $reason" >&2
        run_stage "$name" quick false
    elif [[ "$ready" == "1" && "${TM_PRIVATE_CENSUS_GATE:-auto}" != "0" ]]; then
        run_stage "$name" quick run_py "$@"
    else
        echo "SKIP $name (${reason:-TM_PRIVATE_CENSUS_GATE=0})"
        record "$name" quick SKIP 0
    fi
}

only="${ONLY_STAGE:-}"

maybe() {
    if [[ -n "$only" && "$only" != "$1" ]]; then
        echo "SKIP $1 (--only $only)"
        record "$1" "quick" "SKIP" 0
        return 1
    fi
    return 0
}

with_gui=0
with_fuzz_runs=0
skip_release=0
fail_fast=1
scope="${GATE_SCOPE:-all}"
[[ "${KEEP_GOING:-0}" == "1" ]] && fail_fast=0
tier="quick"
while [[ $# -gt 0 ]]; do
    case "$1" in
    quick | standard | extended) tier="$1" ;;
    --with-gui) with_gui=1 ;;
    --with-fuzz-runs) with_fuzz_runs=1 ;;
    --skip-release) skip_release=1 ;;
    --keep-going) fail_fast=0 ;;
    --only)
        shift
        ONLY_STAGE="$1"
        only="$1"
        ;;
    --scope)
        shift
        scope="${1:-}"
        ;;
    *)
        echo "unknown argument '$1'" >&2
        exit 2
        ;;
    esac
    shift
done

cleanup() {
    local rc=$?
    echo ""
    echo "=== local-gates summary ($tier, scope=$scope, $stages_run stages, $failures failed) ==="
    if [[ -f "$results_file" ]]; then
        column -t -s $'\t' "$results_file" 2>/dev/null || cat "$results_file"
    fi
    if [[ $failures -gt 0 ]]; then
        echo "local-gates: $failures stage(s) failed (took $(( $(date +%s) - started_at ))s)"
    else
        echo "local-gates: clean (took $(( $(date +%s) - started_at ))s)"
    fi
    rm -rf "$scratch"
    exit "$rc"
}
trap cleanup EXIT INT TERM

case "$tier" in
quick | standard | extended) ;;
*)
    echo "unknown tier '$tier' (quick|standard|extended)" >&2
    exit 2
    ;;
esac

# ---- scope resolution -------------------------------------------------
# A frontend scope is the frontend crate's forward workspace dependency
# closure ("core + the platform chain + that UI") derived from the lockfile —
# the same set the tier would compile for the crate, and never a hand-copy.
scope_roots_for() {
    case "$scope" in
    core) printf '%s\n' taskforest-core taskmanager-application taskmanager-shell ;;
    bevy) printf '%s\n' taskmanager-bevy-ui ;;
    gpui) printf '%s\n' taskmanager-gpui taskmanager-ui ;;
    iced) printf '%s\n' taskmanager-iced ;;
    tui) printf '%s\n' taskmanager-tui ;;
    esac
}

SCOPE_PKGS=()
if [[ "$scope" != "all" ]]; then
    case "$scope" in
    all | core | bevy | gpui | iced | tui) ;;
    *)
        echo "unknown scope '$scope' (all|core|bevy|gpui|iced|tui)" >&2
        exit 2
        ;;
    esac
    derived="$(scope_roots_for | while read -r root; do
        cargo tree --locked -e normal --prefix none -p "$root" 2>/dev/null |
            awk '{print $1}'
    done | sort -u | grep '^taskmanager-' || true)"
    if [[ -z "$derived" ]] && ! cargo metadata --locked --format-version 1 >/dev/null 2>&1; then
        # Lock churn mid-derivation: retry unlocked so the scope still gets
        # its full closure (dev-phase fallback; the probe below reports it).
        derived="$(scope_roots_for | while read -r root; do
            cargo tree -e normal --prefix none -p "$root" 2>/dev/null |
                awk '{print $1}'
        done | sort -u | grep '^taskmanager-' || true)"
    fi
    SCOPE_PKGS=($(printf '%s\n%s\n' "$derived" "$(scope_roots_for)" |
        sort -u | grep '^taskmanager-' || true))
    if [[ ${#SCOPE_PKGS[@]} -eq 0 ]]; then
        echo "scope '$scope' derived an empty package set; the lockfile may be stale" >&2
        exit 2
    fi
    echo "scope: $scope -> ${SCOPE_PKGS[*]}"
fi

scope_pkgs_args() {
    local pkg
    for pkg in "${SCOPE_PKGS[@]}"; do
        printf '%s\n' -p "$pkg"
    done
}

# Repo-wide stages that only make sense for the merge-owner surface: a scope
# records them as SKIP instead of failing on another line's in-flight work.
scope_skip() {
    [[ "$scope" != "all" ]] || return 0
    echo "SKIP $1 (scope=$scope: $2)"
    record "$1" "$3" "SKIP" 0
    return 1
}

# Cargo lock policy: --locked by repo law. The lock-consistency probe below
# may downgrade this run to unlocked (dev-phase fallback) when a sibling
# line keeps the shared lock mid-write; child scripts honor the same switch
# through TM_CARGO_LOCK (set-but-empty = unlocked, unset = --locked).
LOCK_ARGS=(--locked)


preflight() {
    local missing=0
    local command
    case "$(uname -s)" in
    Linux*) ;;
    *)
        echo "this gate entry is Linux-only (uname: $(uname -s)); on Windows use scripts/windows/local-gates.sh" >&2
        missing=1
        ;;
    esac
    for command in cargo rustc git timeout install mktemp stat; do
        if ! command -v "$command" >/dev/null 2>&1; then
            echo "required command is unavailable: $command" >&2
            missing=1
        fi
    done
    if ! timeout 5s python3 --version >/dev/null 2>&1; then
        echo "Python 3 interpreter is not runnable" >&2
        missing=1
    fi
    if command -v cargo >/dev/null 2>&1 && ! cargo fmt --version >/dev/null 2>&1; then
        echo "cargo fmt is unavailable (install the rustfmt component)" >&2
        missing=1
    fi
    printf 'toolchain: %s\n' "$(rustc -V 2>/dev/null || printf 'unavailable')"
    if [[ "$rustflags" == *"-fuse-ld=mold"* ]] && ! command -v mold >/dev/null 2>&1; then
        echo "note: RUSTFLAGS requests mold, but mold is not installed yet; compile stages must install it"
    elif command -v mold >/dev/null 2>&1; then
        echo "linker: mold (CI-compatible accelerator enabled)"
    else
        echo "note: mold is unavailable; using the platform default linker"
    fi
    return "$missing"
}

echo ""
echo "=== preflight ==="
if preflight; then
    record preflight quick PASS 0
    stages_run=$((stages_run + 1))
    echo "PASS preflight"
else
    record preflight quick FAIL 0
    stages_run=$((stages_run + 1))
    failures=1
    echo "FAIL preflight" >&2
    exit 2
fi

# ---- quick -----------------------------------------------------------
if maybe lock-consistency; then
    # A shared-workspace hazard: another line mid-dependency-change leaves
    # the lock inconsistent with some member manifest, which fails every
    # `--locked` cargo stage with an opaque lock error. Probe with a bounded
    # settle window (two consecutive consistent reads) so a short sibling
    # lock cycle is absorbed and a sustained one is reported with explicit
    # attribution instead of failing three stages in with an opaque error.
    lock_settled=0
    consistent_streak=0
    for _ in $(seq 1 6); do
        if cargo metadata --locked --format-version 1 >/dev/null 2>&1; then
            consistent_streak=$((consistent_streak + 1))
        else
            consistent_streak=0
        fi
        [ "$consistent_streak" -ge 2 ] && lock_settled=1 && break
        sleep 15
    done
    if [[ "$lock_settled" == "1" ]]; then
        run_stage lock-consistency quick true
    else
        # Dev-phase fallback (owner-approved): a sibling line keeps the
        # shared lock mid-write, so this run proceeds WITHOUT --locked
        # instead of failing on lock churn. Loud, never silent — the
        # summary records it as FALLBACK, and the merge-owner re-runs the
        # locked surface before merging.
        echo "lock stayed inconsistent through the settle window —" >&2
        echo "DEV-PHASE FALLBACK: cargo stages run UNLOCKED this run" >&2
        LOCK_ARGS=()
        export TM_CARGO_LOCK=""
        record lock-consistency quick FALLBACK 0
        stages_run=$((stages_run + 1))
    fi
fi

if maybe fmt; then
    if [[ "$scope" == "all" ]]; then
        run_stage fmt quick cargo fmt --all -- --check
    else
        # mapfile -t would be cleaner but is a bash 4 feature the Windows
        # mirror also relies on; a plain array assignment keeps both in step.
        SCOPE_FMT_ARGS=()
        for pkg in "${SCOPE_PKGS[@]}"; do
            SCOPE_FMT_ARGS+=(-p "$pkg")
        done
        run_stage fmt quick cargo fmt "${SCOPE_FMT_ARGS[@]}" -- --check
    fi
fi
if maybe safety-guard-self; then
    run_stage safety-guard-self quick run_py scripts/quality/automation_safety_guard.py --self-test
fi
if maybe safety-guard; then
    run_stage safety-guard quick run_py scripts/quality/automation_safety_guard.py
fi
if maybe test-runner-self; then
    run_stage test-runner-self quick run_py scripts/quality/test_runner_guard.py --self-test
fi
if maybe test-runner; then
    run_stage test-runner quick run_py scripts/quality/test_runner_guard.py
fi
if maybe public-repo-self; then
    run_stage public-repo-self quick run_py scripts/quality/public_repo_guard.py --self-test
fi
if maybe public-repo; then
    run_stage public-repo quick run_py scripts/quality/public_repo_guard.py
fi
if maybe install-manifest-self; then
    run_stage install-manifest-self quick run_py scripts/quality/system_install_manifest_guard.py --self-test
fi
if maybe install-manifest; then
    run_stage install-manifest quick run_py scripts/quality/system_install_manifest_guard.py
fi
if maybe capture-content-self; then
    run_stage capture-content-self quick run_py scripts/validate_bevy_matrix.py --self-test
fi
if maybe capture-build-self; then
    run_stage capture-build-self quick run_py scripts/capture_build.py --self-test
fi
if maybe iced-windows-capture-validator; then
    run_stage iced-windows-capture-validator quick run_py \
        scripts/quality/test_validate_iced_windows_capture.py
fi
if maybe iced-matrix-marker-validator; then
    run_stage iced-matrix-marker-validator quick run_py \
        scripts/quality/test_validate_iced_matrix.py
fi
if maybe visual-capture-coverage-self; then
    run_stage visual-capture-coverage-self quick run_py scripts/quality/visual_capture_coverage.py --self-test
fi
if maybe visual-capture-coverage; then
    run_stage visual-capture-coverage quick run_py scripts/quality/visual_capture_coverage.py --repo-root "$repo"
fi
if maybe bevy-optical-capability-self; then
    run_stage bevy-optical-capability-self quick run_py scripts/quality/bevy_optical_capability_guard.py --self-test
    run_stage bevy-frame-performance-self quick run_py scripts/quality/bevy_frame_performance.py --self-test
fi
if maybe bevy-optical-capability; then
    run_stage bevy-optical-capability quick run_py scripts/quality/bevy_optical_capability_guard.py --repo-root "$repo"
fi
if [[ "$skip_install_manager_smoke" == "1" ]]; then
    echo "SKIP install-manager-smoke (release helper build is owned by a later gate)"
    record install-manager-smoke quick SKIP 0
elif maybe install-manager-smoke; then
    if [[ "$tier" == "quick" && ! -x "$repo/target/release/taskmanager-privilege-helper" ]]; then
        echo "SKIP install-manager-smoke (release helper not built yet; run 'standard' or compile helper to enable)"
        record install-manager-smoke quick SKIP 0
    else
        run_stage install-manager-smoke quick timeout --kill-after=10s 30s scripts/test-system-install-manager.sh
    fi
fi
if maybe dependency-floor-self; then
    run_stage dependency-floor-self quick run_py scripts/quality/dependency_floor_guard.py --self-test
fi
if maybe dependency-floor; then
    run_stage dependency-floor quick run_py scripts/quality/dependency_floor_guard.py
fi
if maybe line-guard; then
    run_stage line-guard quick run_py scripts/quality/rust_line_guard.py --mode enforce
fi
if maybe rust-surface-guard-self; then
    run_stage rust-surface-guard-self quick run_py scripts/quality/rust_surface_guard.py --self-test
fi
if maybe rust-surface-guard; then
    if [[ "$scope" == "all" ]]; then
        run_stage rust-surface-guard quick run_py scripts/quality/rust_surface_guard.py --mode enforce
    else
        SCOPE_SURFACE_ARGS=()
        for pkg in "${SCOPE_PKGS[@]}"; do
            SCOPE_SURFACE_ARGS+=(--root "crates/$pkg/src" --root "crates/$pkg/tests")
        done
        run_stage rust-surface-guard quick run_py scripts/quality/rust_surface_guard.py --mode enforce "${SCOPE_SURFACE_ARGS[@]}"
    fi
fi
if maybe bevy-bsn-guard-self; then
    run_stage bevy-bsn-guard-self quick run_py scripts/quality/bevy_bsn_guard.py --self-test
fi
if maybe bevy-bsn-guard; then
    run_stage bevy-bsn-guard quick run_py scripts/quality/bevy_bsn_guard.py --mode enforce
fi
if maybe bevy-scene-gate; then
    # Bevy 场景律法（BSN 唯一构造 + rem 唯一 authored 长度）的执行器随共享包
    # zhuge-ui-kit 一起发布；此处是同一份文件的拷贝，台账记录其摘要，改动必须同步。
    run_stage bevy-scene-gate quick run_py scripts/quality/bevy_scene_gate.py \
        --root crates/taskmanager-bevy-ui/src \
        --baseline scripts/quality/bevy_scene_ratchet.json
fi
if maybe bevy-rem-guard-self; then
    run_stage bevy-rem-guard-self quick run_py scripts/quality/bevy_rem_guard.py --self-test
fi
if maybe bevy-rem-guard; then
    run_stage bevy-rem-guard quick run_py scripts/quality/bevy_rem_guard.py --mode enforce
fi
if maybe bevy-scene-gate-test; then
    run_stage bevy-scene-gate-test quick run_py scripts/quality/test_bevy_scene_gate.py
fi
if maybe bevy-guard-owner-binding; then
    run_stage bevy-guard-owner-binding quick run_py scripts/quality/test_bevy_guard_owner_binding.py
fi
if maybe gpui-px-gate-self; then
    run_stage gpui-px-gate-self quick run_py scripts/quality/gpui_px_gate.py --self-test
fi
if maybe gpui-px-gate; then
    # UIFRAME-152：GPUI / `taskmanager-ui` 生产树的 raw `px(<literal>)` 棘轮门。
    # 台账每条登记「文件 × 数值」组合 + 计数 + 类别 + 理由；新增/增长失败，
    # 存量还清必须收台账（失效即红）。
    run_stage gpui-px-gate quick run_py scripts/quality/gpui_px_gate.py \
        --root crates/taskmanager-gpui/src/gpui_app \
        --root crates/taskmanager-ui/src \
        --baseline scripts/quality/gpui_px_ratchet.json
fi
if maybe gpui-px-gate-test; then
    run_stage gpui-px-gate-test quick run_py scripts/quality/test_gpui_px_gate.py
fi
if maybe process-fixture-owner; then
    run_stage process-fixture-owner quick run_py scripts/quality/test_process_fixture_owner.py
fi
if maybe release-pin-parity; then
    run_stage release-pin-parity quick run_py scripts/quality/test_release_pin_parity.py
fi
if maybe semantic-tree-owner; then
    run_stage semantic-tree-owner quick run_py scripts/quality/test_semantic_tree_owner.py
fi
if maybe i18n-vocabulary-owner; then
    run_stage i18n-vocabulary-owner quick run_py scripts/quality/test_i18n_vocabulary_owner.py
fi
if maybe percent-readout-owner; then
    run_stage percent-readout-owner quick run_py scripts/quality/test_percent_readout_owner.py
fi
if maybe dashboard-metric-owner; then
    run_stage dashboard-metric-owner quick run_py scripts/quality/test_dashboard_metric_owner.py
fi
if maybe process-priority-owner; then
    run_stage process-priority-owner quick run_py scripts/quality/test_process_priority_owner.py
fi
if maybe quantity-family-owner; then
    run_stage quantity-family-owner quick run_py scripts/quality/test_quantity_family_owner.py
fi
if maybe device-visibility-owner; then
    run_stage device-visibility-owner quick run_py scripts/quality/test_device_visibility_owner.py
fi
if maybe card-width-owner; then
    run_stage card-width-owner quick run_py scripts/quality/test_card_width_owner.py
fi
if maybe iced-scroll-owner; then
    run_stage iced-scroll-owner quick run_py scripts/quality/test_iced_scroll_owner.py
fi
if maybe command-launch-owner; then
    run_stage command-launch-owner quick run_py scripts/quality/test_command_launch_owner.py
fi
if maybe failure-severity-owner; then
    run_stage failure-severity-owner quick run_py scripts/quality/test_failure_severity_owner.py
fi
if maybe threshold-band-mirror; then
    # A band that only SOME shapes spend (the 720x480 window floor: the GPUI
    # and Iced windows clamp to it, the terminal owns its viewport, Bevy takes
    # the compositor's size) has exactly one lawful address -- the threshold
    # registry, whose Absent/Own machinery is the only place that can say who
    # spends it. A copy in the shared vocabulary is a second authority: R136
    # found one that nothing read while the registry's own row was dead.
    run_stage threshold-band-mirror quick run_py scripts/quality/test_threshold_band_mirror.py
fi
if maybe alert-marker-owner; then
    # One codepoint was written nine times across four frontends, and three
    # of those sites also re-composed the same SMART readout around it -- one
    # through a second percent helper, two with the English word "warning"
    # inside source instead of the catalog. The marker's text form and the
    # three readouts that wear it each have one owner now; a frontend that
    # spells the glyph, or a catalog that stores it, owns a second address.
    run_stage alert-marker-owner quick run_py scripts/quality/test_alert_marker_owner.py
fi
if maybe control-failure-copy-owner; then
    # GPUI held two second authorities for one control failure: a
    # `control_error_detail` table identical to the owner, and a
    # `typed_failure_reason` table that disagreed with it on six of the nine
    # `FailureKind` variants -- four of them by hardcoding English detail
    # strings in source. The same file re-composed the notice template and
    # carried a frontend-local action vocabulary with three never-constructed
    # variants. One owner now composes the notice keyed on the neutral kind;
    # a frontend that re-spells the template, the reason, or the vocabulary
    # owns a copy that can drift.
    run_stage control-failure-copy-owner quick run_py scripts/quality/test_control_failure_copy_owner.py
fi
if maybe wired-tests; then
    run_stage wired-tests quick run_py scripts/quality/test_wired_tests.py
fi
if maybe chart-slot-owner; then
    run_stage chart-slot-owner quick run_py scripts/quality/test_chart_slot_owner.py
fi
if maybe input-modality-owner; then
    run_stage input-modality-owner quick run_py scripts/quality/test_input_modality_owner.py
fi
if maybe platform-axis-only; then
    run_stage platform-axis-only quick run_py scripts/quality/test_platform_axis_only.py
fi
if maybe band-arithmetic-gate; then
    # 带宽算术唯一律（最宽带只有一个 owner）的执行器随共享包 zhuge-ui-core 一起发布；
    # 此处是同一份文件的拷贝，台账记录其摘要，改动必须同步。
    run_stage band-arithmetic-gate quick run_py scripts/quality/band_arithmetic_gate.py \
        --root crates \
        --baseline scripts/quality/band_arithmetic_ratchet.json
fi
if maybe band-arithmetic-gate-self; then
    run_stage band-arithmetic-gate-self quick run_py scripts/quality/test_band_arithmetic_gate.py
fi
if maybe interval-normalization-gate; then
    # 区间归一化唯一律（进入单位区间的投影只有一个 owner）的执行器随共享包
    # zhuge-ui-core 一起发布；此处是同一份文件的拷贝，台账记录其摘要，改动必须同步。
    run_stage interval-normalization-gate quick run_py scripts/quality/interval_normalization_gate.py \
        --root crates \
        --baseline scripts/quality/interval_normalization_ratchet.json
fi
if maybe interval-normalization-gate-self; then
    run_stage interval-normalization-gate-self quick run_py scripts/quality/test_interval_normalization_gate.py
fi
if maybe scalar-mix-gate; then
    # 标量混合唯一律（`A + (B - A) * t` 只有一个 owner）的执行器随共享包 zhuge-ui-core
    # 一起发布；此处是同一份文件的拷贝，台账记录其摘要，改动必须同步。
    run_stage scalar-mix-gate quick run_py scripts/quality/scalar_mix_gate.py \
        --root crates \
        --baseline scripts/quality/scalar_mix_ratchet.json
fi
if maybe scalar-mix-gate-self; then
    run_stage scalar-mix-gate-self quick run_py scripts/quality/test_scalar_mix_gate.py
fi
if maybe easing-owner-gate; then
    # 缓动斜坡与 Bézier 求解唯一律（`smoothstep` 形状与「按进度解曲线参数」各只有一个 owner）
    # 的执行器随共享包 zhuge-ui-core 一起发布；此处是同一份文件的拷贝，台账记录其摘要，改动必须同步。
    run_stage easing-owner-gate quick run_py scripts/quality/easing_owner_gate.py \
        --root crates \
        --baseline scripts/quality/easing_owner_ratchet.json
fi
if maybe easing-owner-gate-self; then
    run_stage easing-owner-gate-self quick run_py scripts/quality/test_easing_owner_gate.py
fi
if maybe bevy-world-access-self; then
    run_stage bevy-world-access-self quick run_py scripts/quality/bevy_world_access_guard.py --self-test
fi
if maybe bevy-world-access; then
    run_stage bevy-world-access quick run_py scripts/quality/bevy_world_access_guard.py
fi
if maybe test-layout-self; then
    run_stage test-layout-self quick run_py scripts/quality/test_layout_guard.py --self-test
fi
if maybe test-layout-enforce; then
    if [[ "$scope" == "all" ]]; then
        run_stage test-layout-enforce quick run_py scripts/quality/test_layout_guard.py --mode enforce
    else
        SCOPE_CRATE_ARGS=()
        for pkg in "${SCOPE_PKGS[@]}"; do
            SCOPE_CRATE_ARGS+=(--crate "$pkg")
        done
        run_stage test-layout-enforce quick run_py scripts/quality/test_layout_guard.py --mode enforce "${SCOPE_CRATE_ARGS[@]}"
    fi
fi
if maybe presentation-resolution-self; then
    run_stage presentation-resolution-self quick run_py scripts/quality/presentation_resolution_guard.py --self-test
fi
if maybe presentation-resolution-verify; then
    # Standard tier: when a capture run publishes receipts, every frontend's
    # receipt must carry the shared presentation resolution (ADR-064). With no
    # published receipts there is nothing to verify; capture publish's own
    # self-test proves a fresh receipt satisfies this gate.
    if [[ -d target/capture-receipts ]]; then
        run_stage presentation-resolution-verify standard run_py \
            scripts/quality/presentation_resolution_guard.py --verify \
            --receipts target/capture-receipts
    else
        echo "SKIP presentation-resolution-verify (no published capture receipts)"
        record presentation-resolution-verify standard SKIP 0
    fi
fi
if maybe source-inspection-self; then
    run_stage source-inspection-self quick run_py scripts/quality/source_inspection_guard.py --self-test
fi
if maybe source-inspection-enforce; then
    run_stage source-inspection-enforce quick run_py scripts/quality/source_inspection_guard.py --mode enforce
fi
if maybe headless-side-effect-self; then
    run_stage headless-side-effect-self quick run_py scripts/quality/headless_side_effect_guard.py --self-test
fi
if maybe headless-side-effect-enforce; then
    run_stage headless-side-effect-enforce quick run_py scripts/quality/headless_side_effect_guard.py --mode enforce
fi
if maybe doc-guard; then
    run_stage doc-guard quick run_py scripts/quality/module_doc_guard.py --mode enforce
fi
if maybe doc-governance-self; then
    run_stage doc-governance-self quick run_py scripts/quality/doc_governance_guard.py --self-test
fi
if maybe doc-governance; then
    run_stage doc-governance quick run_py scripts/quality/doc_governance_guard.py
fi
if maybe telemetry-manifest-self; then
    run_stage telemetry-manifest-self quick run_py scripts/quality/telemetry_manifest_guard.py --self-test
fi
if maybe telemetry-manifest; then
    run_stage telemetry-manifest quick run_py scripts/quality/telemetry_manifest_guard.py
fi
if maybe coverage-gate-self; then
    run_stage coverage-gate-self quick run_py scripts/quality/per_crate_coverage_gate.py --self-test
fi
if maybe msi-payload-self; then
    run_stage msi-payload-self quick run_py scripts/quality/validate_msi_payload.py --self-test
fi
if maybe flatpak-manifest-self; then
    run_stage flatpak-manifest-self quick run_py scripts/quality/test_flatpak_manifest.py --self-test
fi
if maybe flatpak-manifest; then
    run_stage flatpak-manifest quick run_py scripts/quality/test_flatpak_manifest.py
fi
if maybe linux-sandbox-packaging-self; then
    run_stage linux-sandbox-packaging-self quick run_py scripts/quality/test_linux_sandbox_packaging.py --self-test
fi
if maybe linux-sandbox-packaging; then
    run_stage linux-sandbox-packaging quick run_py scripts/quality/test_linux_sandbox_packaging.py
fi
if maybe soak-stability-self; then
    run_stage soak-stability-self quick run_py scripts/quality/soak_stability_guard.py --self-test
fi
if maybe soak-stability; then
    run_stage soak-stability quick run_py scripts/quality/soak_stability_guard.py
fi
if maybe semver-scratch-self; then
    # A blocking gate silently becoming SKIP is the failure this stage exists
    # to catch: the quick tier cannot afford the double build, but it can and
    # must prove the scratch-selection order that keeps the standard-tier
    # semver gate from disappearing on a quota-capped /tmp.
    run_stage semver-scratch-self quick bash scripts/quality/semver_scratch.sh --self-test
fi
if maybe semver-major-bump-self; then
    # A major version bump makes cargo-semver-checks skip every lint. The
    # quick tier cannot rebuild the workspace, but it can prove the classifier
    # that lets the standard-tier gate separate a planned breaking release
    # from an unplanned minor/patch API break.
    run_stage semver-major-bump-self quick bash scripts/quality/semver-api-gate.sh --self-test
fi
if maybe capture-isolation-self; then
    run_stage capture-isolation-self quick run_py scripts/test_capture_isolation.py --self-test --repo-root "$repo"
fi
if maybe capture-isolation; then
    capture_isolation_gate="${TM_CAPTURE_ISOLATION_GATE:-auto}"
    case "$capture_isolation_gate" in
    auto|0|1) ;;
    *)
        echo "TM_CAPTURE_ISOLATION_GATE must be auto, 0, or 1" >&2
        run_stage capture-isolation quick false
        ;;
    esac
    capture_isolation_host_ready=1
    if [[ "$capture_isolation_gate" == "auto" ]]; then
        [[ -n "${WAYLAND_DISPLAY:-}" && -n "${XDG_RUNTIME_DIR:-}" ]] || capture_isolation_host_ready=0
        if [[ "$capture_isolation_host_ready" == "1" && ! -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]]; then
            capture_isolation_host_ready=0
        fi
        for command in dbus-run-session busctl qdbus6 kwin_wayland niri; do
            if ! command -v "$command" >/dev/null 2>&1; then
                capture_isolation_host_ready=0
                break
            fi
        done
        if [[ "$capture_isolation_host_ready" == "1" ]]; then
            capture_isolation_preflight_file="$scratch/capture-isolation-preflight.txt"
            timeout --kill-after=2s 10s python3 scripts/test_capture_isolation.py \
                --preflight --repo-root "$repo" >"$capture_isolation_preflight_file" 2>&1
            preflight_rc=$?
            sed -n '1,20p' "$capture_isolation_preflight_file"
            if [[ "$preflight_rc" == "3" ]]; then
                capture_isolation_host_ready=0
                capture_isolation_skip_reason="$(grep -m 1 '^capture isolation preflight: UNAVAILABLE:' "$capture_isolation_preflight_file" | sed 's/^capture isolation preflight: UNAVAILABLE: //')"
                [[ -n "$capture_isolation_skip_reason" ]] || capture_isolation_skip_reason="private capture preflight unavailable"
            elif [[ "$preflight_rc" != "0" ]]; then
                capture_isolation_host_ready=0
                run_stage capture-isolation-preflight quick false
            fi
        fi
    fi
    if [[ "$capture_isolation_gate" == "1" || ( "$capture_isolation_gate" == "auto" && "$capture_isolation_host_ready" == "1" ) ]]; then
        # The A/B pair itself is about a minute on a warm tree, but it starts
        # with one serial capture build, so the stage budget covers a cold
        # compile as well. Exit 3 is the script's "prerequisite disappeared
        # mid-flight" answer (a target directory that cannot build inside the
        # budget); it records SKIP, exactly as the preflight does — a host
        # condition must never be filed as a code failure.
        capture_isolation_started="$(date +%s)"
        capture_isolation_rc=0
        timeout --kill-after=10s "${CAPTURE_ISOLATION_TIMEOUT:-600}" python3 scripts/test_capture_isolation.py --repo-root "$repo" || capture_isolation_rc=$?
        capture_isolation_elapsed="$(( $(date +%s) - capture_isolation_started ))"
        if [[ "$capture_isolation_rc" -eq 0 ]]; then
            record capture-isolation quick PASS "$capture_isolation_elapsed"
            echo "PASS capture-isolation"
        elif [[ "$capture_isolation_rc" -eq 3 ]]; then
            record capture-isolation quick SKIP 0
            echo "SKIP capture-isolation (capture build prewarm unavailable this run)"
        else
            record capture-isolation quick FAIL "$capture_isolation_elapsed"
            echo "FAIL capture-isolation"
            failures=$((failures + 1))
            if [[ "$fail_fast" == "1" ]]; then
                echo "local-gates: fail-fast after capture-isolation (rc=$capture_isolation_rc); use --keep-going for a diagnostic batch" >&2
                exit "$capture_isolation_rc"
            fi
        fi
        stages_run=$((stages_run + 1))
    else
        reason="TM_CAPTURE_ISOLATION_GATE=$capture_isolation_gate"
        if [[ "$capture_isolation_gate" == "auto" ]]; then
            reason="$reason; ${capture_isolation_skip_reason:-no private Wayland/KWin/cgroup host}"
        fi
        echo "SKIP capture-isolation ($reason)"
        record capture-isolation quick SKIP 0
    fi
fi

if maybe parity-declaration-self; then
    # Declared surface decisions must not contradict the crate's own
    # implementation; the self-test proves this guard is not a rubber stamp.
    run_stage parity-declaration-self quick run_py scripts/quality/test_parity_declaration_consistency.py
fi
if maybe parity-declaration; then
    run_stage parity-declaration quick run_py scripts/quality/parity_declaration_consistency.py
fi
if maybe clippy-parity-self; then
    # CI's `lint` job and this script's clippy stage must not drift apart
    # again: the self-test proves the comparator goes red on a dropped `-W`
    # ratchet, ignores flag order/whitespace, and fails closed on a stage it
    # cannot parse.
    run_stage clippy-parity-self quick run_py scripts/quality/clippy_command_parity_guard.py --self-test
fi
if maybe clippy-parity; then
    run_stage clippy-parity quick run_py scripts/quality/clippy_command_parity_guard.py
fi
if maybe clippy-ratchet-self; then
    # clippy-parity proves both hosts still *carry* the ratchet flags; this guard
    # proves the `clippy.toml` ceiling they enforce has not been raised back. The
    # self-test proves it goes red on a raise and fails closed (exit 2) on a
    # missing key, a duplicate key or a non-integer value.
    run_stage clippy-ratchet-self quick run_py scripts/quality/clippy_ratchet_guard.py --self-test
fi
if maybe clippy-ratchet; then
    run_stage clippy-ratchet quick run_py scripts/quality/clippy_ratchet_guard.py
fi
if maybe allow-ceiling-self; then
    # The clippy ratchet guards the *thresholds*; this guard proves dead code is
    # scoped or gone rather than silenced. The self-test proves it goes red on a
    # new bare `dead_code`, on a raised per-kind count, on an unknown kind, and
    # that it fails closed (exit 2) on an attribute it cannot read.
    run_stage allow-ceiling-self quick run_py scripts/quality/allow_ceiling_guard.py --self-test
fi
if maybe allow-ceiling; then
    run_stage allow-ceiling quick run_py scripts/quality/allow_ceiling_guard.py
fi
if maybe inline-path-self; then
    # Owner types are imported at the module boundary, never spelled inline and
    # never aliased (`rust-surface-guard` owns the alias half). The self-test
    # proves this guard goes red on a new inline owner path.
    run_stage inline-path-self quick run_py scripts/quality/inline_path_guard.py --self-test
fi
if maybe inline-path; then
    run_stage inline-path quick run_py scripts/quality/inline_path_guard.py
fi
if maybe production-config-wiring-self; then
    # clippy-parity proves the clippy *command* is the same on both hosts; this
    # guard proves the production-config helper is still *wired into* both hosts
    # (CI's lint job and this script's standard production-config stage), so a
    # later refactor cannot delete or neutralise it in silence. The self-test
    # proves it goes red on a deleted/commented-out step and on a
    # `continue-on-error: true` step, and that it fails closed (exit 2) on a
    # file or job it cannot parse.
    run_stage production-config-wiring-self quick run_py scripts/quality/production_config_wiring_guard.py --self-test
fi
if maybe production-config-wiring; then
    run_stage production-config-wiring quick run_py scripts/quality/production_config_wiring_guard.py
fi
if maybe ui-route-table-self; then
    # The ui-evidence route's impact table is hand-maintained; this self-test
    # proves the guard goes red on a re-broadened dev-only test tree and on a
    # weakened ui-contract table, and fails closed (exit 2) on a route it
    # cannot parse.
    run_stage ui-route-table-self quick run_py scripts/quality/ui_evidence_route_guard.py --self-test
fi
if maybe ui-route-table; then
    # Pin the live classification: declaration/test layers and dev-only test
    # trees stay headless, paint-relevant inputs keep their real consumers,
    # and an unlisted ui-contract path stays fail-closed at all four.
    run_stage ui-route-table quick run_py scripts/quality/ui_evidence_route_guard.py
fi
if maybe scene-registry-self; then
    # The 55 audited scenes carry one reference behavior anchor each; the
    # self-test proves missing/extra/reordered rows and dangling anchors fail.
    run_stage scene-registry-self quick run_py scripts/quality/scene_registry_guard.py --self-test
fi
if maybe blueprint-scope-self; then
    # The 225-slot census (ADR-059) must keep every adopted row unique and every
    # unsupported row explicitly reasoned; the self-test proves damaged fixtures fail.
    run_stage blueprint-scope-self quick run_py scripts/quality/blueprint_scope_guard.py --self-test
fi
if maybe blueprint-scope; then
    # The committed 225-slot disposition table: 75 adopted, 150 unsupported.
    run_stage blueprint-scope quick run_py scripts/quality/blueprint_scope_guard.py
fi
if maybe funnel-adjudication-self; then
    # The two-product exact/near funnel measured a repository boundary that is
    # no longer owned here. Its decision table is preserved as private history;
    # a report derived from an out-of-scope product tree cannot gate this repo.
    record funnel-adjudication-self quick SKIP 0
    echo "SKIP funnel-adjudication-self (retired cross-product probe; out-of-scope repository)"
fi
if maybe numeric-fact-census; then
    # The three-repository float-fact census is retired with the out-of-scope
    # product. The kit's own TF+kit census remains a blocking CI gate.
    record numeric-fact-census quick SKIP 0
    echo "SKIP numeric-fact-census (retired cross-product probe; kit CI runs the owned census)"
fi
if maybe frontend-duplicate-adjudication; then
    # The four-frontend duplicate ruler must read the live funnel, not R89d's
    # static snapshot: an old hit disappearing from the tree is not a new
    # debt, and a genuinely new hit must be ruled before it lands.
    run_private_census_stage frontend-duplicate-adjudication \
        "$repo/.private/tools/frontend_duplicate_adjudication.py $repo/.private/tools/frontend_duplicate_funnel.py $repo/.private/evidence/frontend-duplicate-families.json" \
        "$repo/.private/tools/frontend_duplicate_adjudication.py"
fi
if maybe owner-import-shape; then
    # A qualified shared-kit path in executable code is a second owner
    # address. The public inline-path guard owns this rule for the only
    # in-scope product tree.
    record owner-import-shape quick SKIP 0
    echo "SKIP owner-import-shape (public inline-path owns the single in-scope tree)"
fi
if maybe owner-family-call-sites; then
    # R71's baseline included an out-of-scope product. New in-scope owner call
    # sites are covered by the public owner gates and the kit's census.
    record owner-family-call-sites quick SKIP 0
    echo "SKIP owner-family-call-sites (retired cross-product baseline; public owner gates apply)"
fi
if maybe background-compositor-guard; then
    # A private GUI launcher must never hand a bare Wayland socket to a
    # product: the nested Niri compositor has to resolve to an absolute
    # private display before any window can open.
    run_private_census_stage background-compositor-guard \
        "$repo/.private/tools/background_compositor.py $repo/.private/tools/background_compositor_guard.py $repo/.private/tools/sync_frame_capture_runner.py $repo/.private/tools/enterprise_soak_runner.py" \
        "$repo/.private/tools/background_compositor_guard.py" --self-test
fi
if maybe release-followup-plan-self; then
    # The completion verdict is a gate, not a receipt: it must re-derive from
    # git every run, and its self-test must bite. A round that claims "done"
    # because some file once said so is the same false green R145/R147
    # recorded for the census tools -- and the ledger is what keeps a
    # concurrent session's half-finished edits from being charged to this
    # round.
    run_private_census_stage release-followup-plan-self \
        "$repo/.private/tools/release_followup_plan.py $(ls "$repo"/.private/plans/*-round-commits.json 2>/dev/null | tail -1)" \
        "$repo/.private/tools/release_followup_plan.py" --self-test
fi
if maybe execution-audit-self; then
    # The execution audit reads the follow-up plan, the soak runner and the
    # roadmap together. Its self-test proves that a "ready" with no commit
    # integration evidence is rejected, so a fabricated completion claim
    # cannot survive a single quick gate.
    run_private_census_stage execution-audit-self \
        "$repo/.private/tools/enterprise_evidence_execution_audit.py $repo/.private/tools/release_followup_plan.py $repo/.private/tools/enterprise_soak_runner.py $(ls "$repo"/.private/plans/*-round-commits.json 2>/dev/null | tail -1)" \
        "$repo/.private/tools/enterprise_evidence_execution_audit.py" --self-test
fi
[[ "$tier" == "quick" ]] && exit "$((failures > 0))"

# ---- standard --------------------------------------------------------
if maybe semver-checks; then
    # The public-API semver gate (scripts/quality/semver-api-gate.sh) is the
    # one stage that separates "not available" from "failed": exit 2 means the
    # tool or the baseline is missing (a skippable local condition), every
    # other non-zero exit is a broken public API and must block. It runs in the
    # standard tier because it is part of the blocking CI surface and because
    # it rebuilds the workspace twice — the current tree and the baseline tree
    # — which cannot fit the quick tier's per-stage budget. Its own deadline
    # (SEMVER_TIMEOUT) bounds it.
    semver_started="$(date +%s)"
    semver_rc=0
    timeout --kill-after=30s "$semver_timeout" bash scripts/quality/semver-api-gate.sh || semver_rc=$?
    semver_elapsed="$(( $(date +%s) - semver_started ))"
    if [[ "$semver_rc" -eq 0 ]]; then
        record semver-checks standard PASS "$semver_elapsed"
        echo "PASS semver-checks"
    elif [[ "$semver_rc" -eq 2 ]]; then
        record semver-checks standard SKIP 0
        echo "SKIP semver-checks"
    else
        record semver-checks standard FAIL "$semver_elapsed"
        echo "FAIL semver-checks"
        failures=$((failures + 1))
        if [[ "$fail_fast" == "1" ]]; then
            echo "local-gates: fail-fast after semver-checks (rc=$semver_rc); use --keep-going for a diagnostic batch" >&2
            exit "$semver_rc"
        fi
    fi
    stages_run=$((stages_run + 1))
fi

# ---- standard --------------------------------------------------------
if maybe module-map-self; then
    run_stage module-map-self standard run_py scripts/quality/module_map_guard.py --self-test
fi
if maybe module-map; then
    run_stage module-map standard run_py scripts/quality/module_map_guard.py
fi
if maybe bevy-optical-gpu-self; then
    run_stage bevy-optical-gpu-self standard bash scripts/quality/bevy-optical-gpu-gate.sh --self-test
fi
if maybe bevy-optical-gpu; then
    run_stage bevy-optical-gpu standard bash scripts/quality/bevy-optical-gpu-gate.sh
fi
if maybe bevy-optical-capability-receipt; then
    run_stage bevy-optical-capability-receipt standard run_py \
        scripts/quality/bevy_optical_capability_guard.py --repo-root "$repo" --require-fresh
fi
if maybe ui-route; then
    # This diff-only route is intentionally first: a UI change without the
    # required headless/capture mode should fail before compiling the workspace.
    if scope_skip ui-route "merge-owner diff routing; a scope runs its own interaction gate below" standard; then
        if [[ "$with_gui" == "1" ]]; then
            run_stage ui-route standard bash scripts/quality/ui-evidence-route.sh --with-gui
        else
            run_stage ui-route standard bash scripts/quality/ui-evidence-route.sh
        fi
    fi
fi
if [[ "$with_gui" == "1" ]]; then
    if maybe ui-capture-route; then
        # Capture acceptance is also cheap to reject early because it only
        # checks the freshness of receipts; the capture itself remains explicit.
        run_stage ui-capture-route standard bash scripts/quality/ui-evidence-route.sh --with-gui --require-capture
    fi
fi
if maybe parity-evidence; then
    # P4 Layer B: every declared behavior anchor must still be discoverable by
    # `cargo nextest list`.  Discovery compiles test binaries, so this stage is
    # diff-scoped like ui-route: `--scope auto` short-circuits (no cargo) when
    # the diff since the merge-base with origin/main (else HEAD~1) touches no
    # evidence-relevant path, and a failed diff probe evaluates fail-closed.
    # When it does evaluate, dangling anchors fail closed while `pending` cells
    # are only counted and reported.  Out of scope the resolver prints
    # "PASS ... (skipped)" and the stage is green without discovering anything.
    #
    # Since W11-C the stage resolves both declaration sources: the facet
    # manifest and the unified S4 interaction matrix, so a renamed or deleted
    # interaction test is dangling here too.  The P5 feature table and its
    # sixth-column co-anchors are consumed by default (`--feature-evidence`
    # defaults to the committed file; use `-` when a row has no co-anchor),
    # so a renamed feature anchor or co-anchor is dangling in the same pass.
    # `--requirements` + `--require-requirement-coverage` make the per-frontend
    # P0-MC coverage a fail-closed 8/8 x 4 check: every frontend carries a real
    # success-path anchor for all eight requirements. Bevy's P0-MC-01/04 closed
    # with the Performance battery/fan-history and GPU metric-selector tests
    # (see scripts/parity/README.md). A new uncovered pair now fails the gate.
    if scope_skip parity-evidence "merge-owner evidence surface" standard; then
        run_stage parity-evidence standard timeout --kill-after=30s 900s python3 scripts/parity/resolve_frontend_evidence.py \
            --nextest --scope auto \
            --interaction-matrix scripts/parity/cross_frontend_matrix.tsv \
            --requirements scripts/interaction_requirements.tsv \
            --require-requirement-coverage \
            --report-json target/cross-frontend-evidence/parity-evidence/manifest-validation.json
    fi
fi
if maybe scene-registry; then
    # Exact scene set/order against the audit plus real nextest discovery.
    if scope_skip scene-registry "merge-owner scene evidence surface" standard; then
        run_stage scene-registry standard run_py scripts/quality/scene_registry_guard.py
    fi
fi
if maybe deny; then
    run_stage deny standard timeout --kill-after=30s 600 cargo deny check
fi
if maybe clippy; then
    # `test-support` stays DEV-only: it enables gpui's upstream test-support
    # (which hard-wires X11) so headless GPUI tests compile; production
    # builds never enable it (strict Wayland product policy).
    if [[ "$scope" == "all" ]]; then
        run_stage clippy standard cargo clippy "${LOCK_ARGS[@]}" --workspace --all-targets --features test-support -- \
            -D warnings -W clippy::cognitive_complexity -W clippy::too_many_lines
    else
        SCOPE_CLIPPY_ARGS=()
        while read -r arg; do SCOPE_CLIPPY_ARGS+=("$arg"); done < <(scope_pkgs_args)
        SCOPE_FEATURE_ARGS=()
        if [[ "$scope" == "gpui" ]]; then
            SCOPE_FEATURE_ARGS+=(--features test-support)
        fi
        run_stage clippy standard cargo clippy "${LOCK_ARGS[@]}" "${SCOPE_CLIPPY_ARGS[@]}" --all-targets "${SCOPE_FEATURE_ARGS[@]}" -- \
            -D warnings -W clippy::cognitive_complexity -W clippy::too_many_lines
    fi
fi
if maybe production-config; then
    # Production-config companion to the clippy stage above. The clippy stage —
    # like every nextest layer — enables `test-support`, so frontend code that
    # only compiles when that dev-only feature is OFF had no local gate at all;
    # a warning there (e.g. a binding used solely by a
    # `#[cfg(any(test, feature = "test-support"))]` debug selector) passed every
    # local stage and failed the native portability product build. Merge-owner
    # scope checks all four products; a scoped frontend line checks only its
    # own; scope=core has no product crate to check.
    production_config_frontends=(gpui iced tui bevy)
    case "$scope" in
    all) ;;
    gpui | iced | tui | bevy) production_config_frontends=("$scope") ;;
    core)
        production_config_frontends=()
        echo "SKIP production-config (scope=core: no frontend product crate)"
        record production-config standard SKIP 0
        ;;
    esac
    if [[ ${#production_config_frontends[@]} -gt 0 ]]; then
        run_stage production-config standard bash scripts/quality/production-config-check.sh \
            "${production_config_frontends[@]}"
    fi
fi
if maybe nextest-core; then
    # Unit tests across every workspace crate plus non-root integration
    # targets (platform contract proofs, adapter tests, ...). The root
    # integration binaries are partitioned into their own layers below so a
    # failing layer is attributable without re-running the whole suite.
    # nextest 0.9 exposes `-j` and `--test-threads` as aliases for the same
    # option; pass it once so the gate remains valid across the installed
    # runner instead of triggering a duplicate-argument parse failure.
    if [[ "$scope" == "all" ]]; then
        run_stage nextest-core standard cargo nextest run "${LOCK_ARGS[@]}" --workspace --all-targets --features test-support -j 4 --profile ci -E 'not (binary(throughput) or binary(logic) or binary(gui) or binary(performance))'
    else
        SCOPE_NEXTEST_ARGS=()
        while read -r arg; do SCOPE_NEXTEST_ARGS+=("$arg"); done < <(scope_pkgs_args)
        SCOPE_FEATURE_ARGS=()
        if [[ "$scope" == "gpui" ]]; then
            SCOPE_FEATURE_ARGS+=(--features test-support)
        fi
        run_stage nextest-core standard cargo nextest run "${LOCK_ARGS[@]}" "${SCOPE_NEXTEST_ARGS[@]}" --all-targets "${SCOPE_FEATURE_ARGS[@]}" -j 4 --profile ci -E 'not (binary(throughput) or binary(logic) or binary(gui) or binary(performance))'
    fi
fi
if maybe nextest-logic; then
    if scope_skip nextest-logic "root acceptance layer" standard; then
        run_stage nextest-logic standard cargo nextest run "${LOCK_ARGS[@]}" -p taskmanager-gates --test logic -j 4 --profile ci
    fi
fi
if maybe nextest-gui; then
    if scope_skip nextest-gui "root acceptance layer" standard; then
        run_stage nextest-gui standard cargo nextest run "${LOCK_ARGS[@]}" -p taskmanager-gpui --test gui --features test-support -j 4 --profile ci
    fi
fi
if maybe nextest-perf; then
    if scope_skip nextest-perf "root acceptance layer" standard; then
        run_stage nextest-perf standard cargo nextest run "${LOCK_ARGS[@]}" -p taskmanager-gates --test performance -j 4 --profile ci
    fi
fi
if maybe four-frontends-nextest; then
    run_stage four-frontends-nextest standard bash scripts/quality/four-frontends-nextest.sh
fi
if maybe live-smoke; then
    if scope_skip live-smoke "root acceptance layer" standard; then
        # One real-collector tick per supported platform (host-neutral invariants
        # only). Fixtures prove parsers; this stage proves the composition edge.
        run_stage live-smoke standard cargo nextest run "${LOCK_ARGS[@]}" -p taskmanager-gates --test logic -j 4 --profile ci -E 'test(live_smoke_)'
    fi
fi
if maybe doctests; then
    if [[ "$scope" == "all" ]]; then
        run_stage doctests standard cargo test "${LOCK_ARGS[@]}" --doc --workspace -j 4
    else
        SCOPE_DOC_ARGS=()
        while read -r arg; do SCOPE_DOC_ARGS+=("$arg"); done < <(scope_pkgs_args)
        run_stage doctests standard cargo test "${LOCK_ARGS[@]}" --doc "${SCOPE_DOC_ARGS[@]}" -j 4
    fi
fi
if maybe rustdoc; then
    if [[ "$scope" == "all" ]]; then
        run_stage rustdoc standard env RUSTDOCFLAGS="-D warnings" cargo doc "${LOCK_ARGS[@]}" --workspace --no-deps
    else
        SCOPE_RUSTDOC_ARGS=()
        while read -r arg; do SCOPE_RUSTDOC_ARGS+=("$arg"); done < <(scope_pkgs_args)
        run_stage rustdoc standard env RUSTDOCFLAGS="-D warnings" cargo doc "${LOCK_ARGS[@]}" "${SCOPE_RUSTDOC_ARGS[@]}" --no-deps
    fi
fi
if maybe nvidia-fallback; then
    if scope_skip nvidia-fallback "product fallback build" standard; then
        # ADR-051: the vendor matrix runs against the GPUI product only.
        run_stage nvidia-fallback standard cargo nextest run "${LOCK_ARGS[@]}" -p taskmanager-gpui --lib --features hardware-all,nvidia -j 4 --profile ci
    fi
fi
if maybe shape-tui; then
    if scope_skip shape-tui "product fallback build" standard; then
        run_stage shape-tui standard bash -c \
            'cargo check ${TM_CARGO_LOCK---locked} -p taskmanager-tui --all-targets --no-default-features && cargo nextest run ${TM_CARGO_LOCK---locked} -p taskmanager-tui --all-targets --no-default-features -j 4 --profile ci -E "not binary(throughput)"'
    fi
fi
if maybe shape-iced; then
    if scope_skip shape-iced "product fallback build" standard; then
        run_stage shape-iced standard bash -c \
            'cargo check ${TM_CARGO_LOCK---locked} -p taskmanager-iced --all-targets --no-default-features && cargo nextest run ${TM_CARGO_LOCK---locked} -p taskmanager-iced --all-targets --no-default-features -j 4 --profile ci -E "not binary(throughput)"'
    fi
fi
if [[ "$skip_release" == "1" ]]; then
    record release standard SKIP 0
elif scope_skip release "merge-owner release smoke" standard; then
    if maybe release; then
        # Reuse the same release/package smoke as the blocking Linux CI job.
        # PR-style LTO/codegen overrides keep this local gate fast; extended
        # bloat measurement rebuilds with the shipping profile below.
        run_stage release standard env PR_SMOKE_PROFILE=true scripts/quality/release-smoke.sh
    fi
fi
if [[ "$with_gui" == "1" ]]; then
    if maybe gpui-demo; then
        if [[ "$scope" == "all" || "$scope" == "gpui" ]]; then
            run_stage gpui-demo standard timeout --kill-after=10s 1800 bash scripts/accept-gpui-demo.sh --headless
        else
            scope_skip gpui-demo "GPUI product composition" standard
        fi
    fi
    if maybe gpui-interactions; then
        # S5 wiring (W23-B): the interaction stages run the unified driver
        # (scripts/parity/accept-frontend-interactions.sh), which invokes the
        # legacy per-frontend accept gate unchanged (still the authoritative
        # runner and receipt writer for that frontend), folds its fresh
        # receipts into the cross-frontend run manifest, and re-runs the
        # Layer B resolver over the unified declaration.  The legacy accept
        # scripts and per-frontend matrices stay committed as compatibility
        # assets until the owner opens the D6/S5 retirement window; the
        # Windows mirror still calls the legacy gate directly (outside this
        # line's boundary).
        run_stage gpui-interactions standard timeout --kill-after=10s 2400 \
            bash scripts/parity/accept-frontend-interactions.sh gpui --scope linux
    fi
    if maybe bevy-interactions; then
        # Fourth frontend's headless interaction matrix: same contract as the
        # gpui stage — the driver's Bevy adapter discovers every named test in
        # the lib target, then runs the complete target under the locked
        # workspace, and the legacy gate remains the runner.
        run_stage bevy-interactions standard timeout --kill-after=10s 1200 \
            bash scripts/parity/accept-frontend-interactions.sh bevy
    fi
    if maybe iced-interactions; then
        # Iced's interaction matrix is headless; the unified driver runs the
        # legacy Iced accept gate and folds the fresh receipts exactly like
        # the GPUI/Bevy stages.
        run_stage iced-interactions standard timeout --kill-after=10s 1800 \
            bash scripts/parity/accept-frontend-interactions.sh iced
    fi
    if maybe tui-interactions; then
        # TUI's interaction matrix is headless and discovery-backed; the same
        # driver runs the legacy TUI accept gate and folds the receipt.
        run_stage tui-interactions standard timeout --kill-after=10s 1200 \
            bash scripts/parity/accept-frontend-interactions.sh tui
    fi
elif [[ "$scope" == "bevy" ]]; then
    # The Bevy interaction gate is headless: a scoped Bevy line runs it on
    # every standard pass, not only --with-gui.
    if maybe bevy-interactions; then
        run_stage bevy-interactions standard timeout --kill-after=10s 1200 \
            bash scripts/parity/accept-frontend-interactions.sh bevy
    fi
elif [[ "$scope" == "iced" ]]; then
    if maybe iced-interactions; then
        run_stage iced-interactions standard timeout --kill-after=10s 1800 \
            bash scripts/parity/accept-frontend-interactions.sh iced
    fi
elif [[ "$scope" == "tui" ]]; then
    if maybe tui-interactions; then
        run_stage tui-interactions standard timeout --kill-after=10s 1200 \
            bash scripts/parity/accept-frontend-interactions.sh tui
    fi
fi

# GPUI demo composition is headless and does not need --with-gui. A scoped GPUI
# line therefore runs it on every standard pass; the merge-owner path gets the
# same check in addition to the complete workspace gates above.
if [[ "$with_gui" != "1" ]]; then
    if maybe gpui-demo; then
        if [[ "$scope" == "all" || "$scope" == "gpui" ]]; then
            run_stage gpui-demo standard timeout --kill-after=10s 1800 bash scripts/accept-gpui-demo.sh --headless
        else
            scope_skip gpui-demo "GPUI product composition" standard
        fi
    fi
fi

[[ "$tier" == "standard" ]] && exit "$((failures > 0))"

# ---- extended --------------------------------------------------------
if maybe coverage; then
    if scope_skip coverage "workspace-wide measurement" extended; then
        run_stage coverage extended bash -c \
            'cargo llvm-cov nextest ${TM_CARGO_LOCK---locked} --workspace --all-targets --features test-support --profile ci -j 4 -E "not binary(throughput)" --lcov --output-path target/lcov.info --fail-under-lines 71 && timeout --kill-after=10s 120 python3 scripts/quality/per_crate_coverage_gate.py --lcov target/lcov.info --check'
    fi
fi
if maybe mutants; then
    if scope_skip mutants "workspace-wide measurement" extended; then
        # Decision logic in core/application plus the Linux fixture parsers: all
        # three are the layers whose silent breakage the behavior gates must catch.
        run_stage mutants extended scripts/quality/mutants-in-diff.sh --packages taskforest-core,taskmanager-application,taskmanager-platform-linux --min-score 80
    fi
fi
if maybe miri; then
    if scope_skip miri "workspace-wide measurement" extended; then
        run_stage miri extended scripts/quality/miri-boundaries.sh
    fi
fi
if maybe fuzz-build; then
    if scope_skip fuzz-build "workspace-wide measurement" extended; then
        # cargo-fuzz 0.13.x rejects --manifest-path: each fuzz workspace is built
        # from its own directory (they are deliberately not workspace members).
        run_stage fuzz-build extended bash -c \
            'cd crates/taskmanager-afpacket/fuzz && cargo +nightly fuzz build && cd ../../taskmanager-platform-linux/fuzz && cargo +nightly fuzz build && cd ../../../crates/taskmanager-fd-bridge/fuzz && cargo +nightly fuzz build'
    fi
fi
if [[ "$with_fuzz_runs" == "1" ]]; then
    if maybe fuzz-run; then
        if scope_skip fuzz-run "workspace-wide measurement" extended; then
            run_stage fuzz-run extended bash -c \
                'cd crates/taskmanager-afpacket/fuzz && cargo +nightly fuzz run five_tuple -- -runs=2000000 -timeout=5 && cd ../../taskmanager-platform-linux/fuzz && cargo +nightly fuzz run proc_parsers -- -runs=2000000 -timeout=5 && cargo +nightly fuzz run mm_stat -- -runs=2000000 -timeout=5 && cd ../../../crates/taskmanager-fd-bridge/fuzz && cargo +nightly fuzz run scm_rights_walk -- -runs=2000000 -timeout=5'
        fi
    fi
fi
if maybe bloat; then
    if scope_skip bloat "workspace-wide measurement" extended; then
        run_stage bloat extended bash -c \
            'CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_STRIP=debuginfo timeout --kill-after=30s 3600 cargo build ${TM_CARGO_LOCK---locked} --release -j 4 -p taskmanager-gpui; scripts/quality/trend-gate.sh --metric bloat --current "$(stat -c %s target/release/taskforest-g 2>/dev/null || echo 0)" --trend docs/quality/bloat-trend.tsv --limit 5'
    fi
fi
if maybe benches; then
    if scope_skip benches "workspace-wide measurement" extended; then
        run_stage benches extended scripts/quality/bench-gate.sh
    fi
fi

exit "$((failures > 0))"
