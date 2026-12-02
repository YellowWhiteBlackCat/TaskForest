#!/usr/bin/env bash
# Capture the current taskforest-b build in a private nested Wayland/Niri
# compositor. The app id, PID and Niri window id are matched exactly;
# focused-window or stale PNG capture is not accepted. By default Niri is
# hosted by a private virtual KWin framebuffer, so the operator's desktop is
# not disturbed; visible compositor mode is rejected by the acceptance path.
set -euo pipefail
export LC_ALL=C

REPO="$(cd "$(dirname "$0")/.." && pwd)"
if [ "${TM_CAPTURE_SUPERVISED:-0}" != "1" ] \
    || [ "${TM_CAPTURE_SUPERVISOR_TOKEN:-}" != "${TM_CAPTURE_RUN_UUID:-}" ]; then
    command -v python3 >/dev/null 2>&1 \
        || { printf 'capture requires the supervisor interpreter\n' >&2; exit 2; }
    command -v timeout >/dev/null 2>&1 \
        || { printf 'capture requires timeout for supervisor lifetime bounding\n' >&2; exit 2; }
    exec timeout --kill-after=10s "${TM_CAPTURE_SUPERVISOR_LIFETIME:-30m}" python3 \
        "$REPO/scripts/capture_supervisor.py" \
        --repo-root "$REPO" --frontend bevy -- bash "$0" "$@"
fi
CAPTURE_RUN_UUID="${TM_CAPTURE_RUN_UUID:-}"
CAPTURE_RUN_ROOT="${TM_CAPTURE_RUN_ROOT:-}"
CAPTURE_RUNTIME_ROOT="${TM_CAPTURE_RUNTIME_ROOT:-}"
if [ -z "$CAPTURE_RUN_UUID" ] || [ -z "$CAPTURE_RUN_ROOT" ] || [ -z "$CAPTURE_RUNTIME_ROOT" ]; then
    printf 'capture must be started by the private supervisor\n' >&2
    exit 2
fi

if [ "${TM_CAPTURE_NIRI_BACKGROUND:-1}" = "1" ] \
    && [ "${TM_CAPTURE_PRIVATE_DBUS:-0}" != "1" ]; then
    command -v dbus-run-session >/dev/null 2>&1 \
        || { printf 'background Bevy capture requires dbus-run-session\n' >&2; exit 2; }
    private_session_config="$(cd "$(dirname "$0")" && pwd)/private-session.conf"
    TM_CAPTURE_PRIVATE_DBUS=1 exec dbus-run-session \
        --config-file="$private_session_config" -- bash "$0" "$@"
fi

cd "$REPO"
MATRIX="${TM_CAPTURE_BEVY_MATRIX:-$REPO/scripts/capture_bevy_scenarios.tsv}"
APP_ID="io.github.YellowWhiteBlackCat.TaskForestB"
RUN_ID="$CAPTURE_RUN_UUID"
RUN_DIR="$CAPTURE_RUN_ROOT"
RUN_RELATIVE="${RUN_DIR#"$REPO/"}"
APP="$RUN_DIR/bin/taskforest-b"
SOURCE_MANIFEST="$RUN_DIR/source-manifest.sha256"
CONF="$RUN_DIR/niri.kdl"
mkdir -p "$RUN_DIR"

die() { printf 'Bevy Wayland capture: FAIL: %s\n' "$1" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "required command unavailable: $1"; }

for command in cargo niri jq file setsid timeout sha256sum ps; do need "$command"; done
[ -n "${WAYLAND_DISPLAY:-}" ] || die 'WAYLAND_DISPLAY is not set'
[ -n "${XDG_RUNTIME_DIR:-}" ] || die 'XDG_RUNTIME_DIR is not set'
[ -s "$MATRIX" ] || die "missing capture matrix: $MATRIX"
CAPTURE_NIRI_BACKGROUND="${TM_CAPTURE_NIRI_BACKGROUND:-1}"
case "$CAPTURE_NIRI_BACKGROUND" in
    1) ;;
    0) die 'visible Bevy capture is disabled; use the private background route' ;;
    *) die 'TM_CAPTURE_NIRI_BACKGROUND must be 1' ;;
esac
# The nested Niri (and the virtual KWin framebuffer hosting it) is bounded by a
# wall-clock `timeout`. The default fits the prior smaller matrix, but the full
# Bevy matrix is 230 scenarios and can exceed it on a software-rendering host;
# the bound stays overridable so a complete single-invocation run is possible
# without editing the script.
CAPTURE_NIRI_LIFETIME="${TM_CAPTURE_NIRI_LIFETIME:-20m}"
case "$CAPTURE_NIRI_LIFETIME" in
    '' | *[!0-9smh]*) die "TM_CAPTURE_NIRI_LIFETIME must be a timeout duration: $CAPTURE_NIRI_LIFETIME" ;;
esac
if [ "$CAPTURE_NIRI_BACKGROUND" -eq 1 ]; then
    need kwin_wayland
fi
if [ "$CAPTURE_NIRI_BACKGROUND" -eq 1 ]; then
    case "${DBUS_SESSION_BUS_ADDRESS:-}" in
        unix:path=/tmp/dbus-*,guid=*) ;;
        *) die 'background Bevy capture requires the private-session D-Bus address' ;;
    esac
fi
DBUS_ADDRESS_SHA256="$(printf '%s' "${DBUS_SESSION_BUS_ADDRESS:-}" | sha256sum | cut -d' ' -f1)"
case "$DBUS_ADDRESS_SHA256" in
    [0-9a-f][0-9a-f][0-9a-f][0-9a-f]*) ;;
    *) die 'private D-Bus address hash could not be recorded' ;;
esac
# A hardware WESL launch is opt-in: the default private KWin/Niri harness
# forces software GL and therefore proves bounds/content only. Do not set
# TM_BEVY_CAPTURE_HARDWARE_WESL unless the host exposes a real Vulkan
# adapter to the nested compositor AND the standard GPU gate has produced a
# fresh PROVEN receipt under target/optical-gpu-evidence/receipt.json.
CAPTURE_HARDWARE_WESL="${TM_BEVY_CAPTURE_HARDWARE_WESL:-0}"
case "$CAPTURE_HARDWARE_WESL" in
    0 | 1) ;;
    *) die 'TM_BEVY_CAPTURE_HARDWARE_WESL must be 0 or 1' ;;
esac
CAPTURE_HARDWARE_COMPOSITOR="${TM_BEVY_CAPTURE_HARDWARE_COMPOSITOR:-0}"
case "$CAPTURE_HARDWARE_COMPOSITOR" in
    0 | 1) ;;
    *) die 'TM_BEVY_CAPTURE_HARDWARE_COMPOSITOR must be 0 or 1' ;;
esac
CAPTURE_FRAME_TIMING="${TM_BEVY_CAPTURE_FRAME_TIMING:-0}"
case "$CAPTURE_FRAME_TIMING" in
    0 | 1) ;;
    *) die 'TM_BEVY_CAPTURE_FRAME_TIMING must be 0 or 1' ;;
esac
CAPTURE_FRAME_TIMING_ROW="${TM_BEVY_CAPTURE_FRAME_TIMING_ROW:-perf-cpu-normal}"
[ -n "$CAPTURE_FRAME_TIMING_ROW" ] \
    || die 'TM_BEVY_CAPTURE_FRAME_TIMING_ROW must name one capture matrix row'
CAPTURE_CONTINUOUS_FRAME_TIMING="${TM_BEVY_CAPTURE_CONTINUOUS_FRAME_TIMING:-0}"
case "$CAPTURE_CONTINUOUS_FRAME_TIMING" in
    0 | 1) ;;
    *) die 'TM_BEVY_CAPTURE_CONTINUOUS_FRAME_TIMING must be 0 or 1' ;;
esac
if [ "$CAPTURE_FRAME_TIMING" -eq 1 ] \
    && [ -z "${TM_BEVY_CAPTURE_CONTINUOUS_FRAME_TIMING+x}" ]; then
    CAPTURE_CONTINUOUS_FRAME_TIMING=1
fi
CAPTURE_REQUIRE_FRAME_PERFORMANCE="${TM_BEVY_CAPTURE_REQUIRE_FRAME_PERFORMANCE:-0}"
case "$CAPTURE_REQUIRE_FRAME_PERFORMANCE" in
    0 | 1) ;;
    *) die 'TM_BEVY_CAPTURE_REQUIRE_FRAME_PERFORMANCE must be 0 or 1' ;;
esac
CAPTURE_PROFILE="${TM_BEVY_CAPTURE_PROFILE:-debug}"
case "$CAPTURE_PROFILE" in
    debug | release) ;;
    *) die 'TM_BEVY_CAPTURE_PROFILE must be debug or release' ;;
esac
FRAME_TIMING_BUDGET_MS="${TM_FRAME_TIMING_BUDGET_MS:-16}"
FRAME_TIMING_MIN_SAMPLES="${TM_FRAME_TIMING_MIN_SAMPLES:-120}"
case "$FRAME_TIMING_BUDGET_MS" in
    ''|*[!0-9.]*) die "TM_FRAME_TIMING_BUDGET_MS must be a positive number" ;;
esac
case "$FRAME_TIMING_MIN_SAMPLES" in
    ''|*[!0-9]*) die "TM_FRAME_TIMING_MIN_SAMPLES must be a positive integer" ;;
esac
if [ "$CAPTURE_REQUIRE_FRAME_PERFORMANCE" -eq 1 ] && [ "$CAPTURE_PROFILE" != release ]; then
    die 'required frame performance evidence must use TM_BEVY_CAPTURE_PROFILE=release'
fi
if [ "$CAPTURE_REQUIRE_FRAME_PERFORMANCE" -eq 1 ] && [ "$CAPTURE_FRAME_TIMING" -ne 1 ]; then
    die 'required frame performance evidence must set TM_BEVY_CAPTURE_FRAME_TIMING=1'
fi
if [ "$CAPTURE_REQUIRE_FRAME_PERFORMANCE" -eq 1 ] && [ "$CAPTURE_HARDWARE_WESL" -ne 1 ]; then
    die 'required frame performance evidence must set TM_BEVY_CAPTURE_HARDWARE_WESL=1'
fi
if [ "$CAPTURE_REQUIRE_FRAME_PERFORMANCE" -eq 1 ] && [ "$CAPTURE_HARDWARE_COMPOSITOR" -ne 1 ]; then
    die 'required frame performance evidence must set TM_BEVY_CAPTURE_HARDWARE_COMPOSITOR=1'
fi
if [ "$CAPTURE_REQUIRE_FRAME_PERFORMANCE" -eq 1 ] && [ "$CAPTURE_CONTINUOUS_FRAME_TIMING" -ne 1 ]; then
    die 'required frame performance evidence must use continuous timing'
fi
[ "$FRAME_TIMING_MIN_SAMPLES" -gt 0 ] \
    || die "TM_FRAME_TIMING_MIN_SAMPLES must be a positive integer"
FRAME_TIMING_WAIT_SECONDS="${TM_BEVY_CAPTURE_FRAME_WAIT_SECONDS:-45}"
case "$FRAME_TIMING_WAIT_SECONDS" in
    ''|*[!0-9]*) die "TM_BEVY_CAPTURE_FRAME_WAIT_SECONDS must be a positive integer" ;;
esac
[ "$FRAME_TIMING_WAIT_SECONDS" -gt 0 ] \
    || die "TM_BEVY_CAPTURE_FRAME_WAIT_SECONDS must be a positive integer"
if [ "$CAPTURE_HARDWARE_WESL" -eq 1 ]; then
    GPU_RECEIPT="$REPO/target/optical-gpu-evidence/receipt.json"
    [ -s "$GPU_RECEIPT" ] || die 'hardware WESL capture requires a fresh optical GPU receipt'
    timeout --kill-after=2s 30s python3 "$REPO/scripts/quality/bevy_optical_capability_guard.py" \
        --repo-root "$REPO" --require-fresh \
        || die 'hardware WESL capture requires a fresh PROVEN optical GPU receipt'
fi
HOST_XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR"
HOST_WAYLAND_DISPLAY="$WAYLAND_DISPLAY"
HOST_GL_ENV=(LIBGL_ALWAYS_SOFTWARE=1)
if [ "$CAPTURE_HARDWARE_COMPOSITOR" -eq 1 ]; then
    HOST_GL_ENV=()
fi

git status --short >"$RUN_DIR/git-status.txt"
git diff --binary HEAD >"$RUN_DIR/worktree.diff"
git rev-parse HEAD >"$RUN_DIR/git-head.txt"
rustc -V >"$RUN_DIR/rust.txt"
PYTHONDONTWRITEBYTECODE=1 timeout 60s python3 scripts/frontend_source_manifest.py \
    --frontend bevy --repo-root "$REPO" --output "$SOURCE_MANIFEST"
# Lock policy follows the caller (dev-phase fallback: TM_CARGO_LOCK empty
# runs unlocked while a sibling line holds the shared lock mid-write).
LOCK_ARGS=(--locked)
if [[ -n "${TM_CARGO_LOCK+x}" && -z "$TM_CARGO_LOCK" ]]; then
    LOCK_ARGS=()
fi
BUILD_ARGS=(build "${LOCK_ARGS[@]}" -p taskmanager-bevy-ui --bin taskforest-b)
if [ "$CAPTURE_PROFILE" = release ]; then
    BUILD_ARGS+=(--release)
fi
timeout --kill-after=10s 20m python3 scripts/capture_build.py \
    --repo-root "$REPO" --source "$REPO/target/$CAPTURE_PROFILE/taskforest-b" \
    --destination "$APP" -- cargo "${BUILD_ARGS[@]}"
BINARY_SHA256="$(sha256sum "$APP" | cut -d' ' -f1)"
SOURCE_MANIFEST_SHA256="$(sha256sum "$SOURCE_MANIFEST" | cut -d' ' -f1)"

# Keep Niri's IPC and Wayland socket paths below Linux's sockaddr_un limit even
# when the checkout itself lives under a long mounted workspace path.
RUNTIME_DIR="$CAPTURE_RUNTIME_ROOT/niri"
mkdir -p "$RUNTIME_DIR" "$RUNTIME_DIR/config" "$RUNTIME_DIR/data" \
    "$RUNTIME_DIR/cache" "$RUNTIME_DIR/state" "$RUN_DIR/bin"
chmod 700 "$RUNTIME_DIR"
NIRI_PID=""
NIRI_PGID=""
KWIN_PID=""
KWIN_PGID=""
KWIN_RUNTIME=""
KWIN_ROOT=""
KWIN_SOCKET=""
KWIN_DISPLAY=""
NIRI_PARENT_WAYLAND="$HOST_WAYLAND_DISPLAY"

process_group() {
    local pid="$1"
    ps -o pgid= -p "$pid" 2>/dev/null | tr -d '[:space:]'
}

terminate_owned() {
    local pid="$1" pgid="$2"
    [ -n "$pid" ] || return 0
    if [[ "$pgid" =~ ^[0-9]+$ ]] && [ "$pgid" = "$pid" ]; then
        kill -TERM -- "-$pgid" 2>/dev/null || true
    else
        kill -TERM "$pid" 2>/dev/null || true
    fi
    for _ in $(seq 1 20); do
        if [[ "$pgid" =~ ^[0-9]+$ ]] && [ "$pgid" = "$pid" ]; then
            kill -0 -- "-$pgid" 2>/dev/null || break
        else
            kill -0 "$pid" 2>/dev/null || break
        fi
        sleep 0.1
    done
    if [[ "$pgid" =~ ^[0-9]+$ ]] && [ "$pgid" = "$pid" ]; then
        kill -0 -- "-$pgid" 2>/dev/null && kill -KILL -- "-$pgid" 2>/dev/null || true
    elif kill -0 "$pid" 2>/dev/null; then
        kill -KILL "$pid" 2>/dev/null || true
    fi
    wait "$pid" 2>/dev/null || true
}

cleanup() {
    if [ -n "$NIRI_PID" ] && kill -0 "$NIRI_PID" 2>/dev/null; then
        kill "$NIRI_PID" 2>/dev/null || true
        wait "$NIRI_PID" 2>/dev/null || true
    fi
    terminate_owned "$KWIN_PID" "$KWIN_PGID"
    if [ -n "$KWIN_ROOT" ] && [ -d "$KWIN_ROOT" ]; then
        case "$KWIN_ROOT" in
            "$CAPTURE_RUNTIME_ROOT/kwin") rm -rf -- "$KWIN_ROOT" ;;
            *) printf 'cleanup refused unexpected KWin root: %s\n' "$KWIN_ROOT" >&2 ;;
        esac
    fi
    rm -rf "$RUNTIME_DIR"
}
trap cleanup EXIT

cat >"$CONF" <<KDL
screenshot-path "$RUNTIME_DIR/shot-%Y-%m-%d-%H-%M-%S.png"
hotkey-overlay {
    skip-at-startup
}
output "winit" {
    scale 1
}
window-rule {
    match app-id="$APP_ID"
    open-floating true
}
KDL
timeout 10s niri validate --config "$CONF"

start_capture_host() {
    if [ "$CAPTURE_NIRI_BACKGROUND" -eq 0 ]; then
        return 0
    fi
    # Keep the socket path below Linux's sockaddr_un limit even when the
    # checkout itself lives under a long mounted workspace path.
    KWIN_ROOT="$CAPTURE_RUNTIME_ROOT/kwin"
    KWIN_RUNTIME="$KWIN_ROOT/runtime"
    KWIN_SOCKET="wayland-${CAPTURE_RUN_UUID%%-*}"
    mkdir -p "$KWIN_ROOT/config" "$KWIN_ROOT/data" "$KWIN_ROOT/cache" \
        "$KWIN_ROOT/state" "$KWIN_RUNTIME"
    KWIN_DISPLAY="$KWIN_RUNTIME/$KWIN_SOCKET"
    chmod 700 "$KWIN_RUNTIME"
    XDG_RUNTIME_DIR="$KWIN_RUNTIME" XDG_CONFIG_HOME="$KWIN_ROOT/config" \
        XDG_DATA_HOME="$KWIN_ROOT/data" XDG_CACHE_HOME="$KWIN_ROOT/cache" \
        XDG_STATE_HOME="$KWIN_ROOT/state" WAYLAND_DISPLAY= DISPLAY= \
        env "${HOST_GL_ENV[@]}" QT_QPA_PLATFORM=wayland \
        setsid timeout --foreground --kill-after=10s "$CAPTURE_NIRI_LIFETIME" \
        kwin_wayland --virtual --socket="$KWIN_SOCKET" --width=1920 --height=1080 \
        --scale=1 --no-global-shortcuts --no-lockscreen \
        >"$RUN_DIR/kwin-wayland.log" 2>&1 &
    KWIN_PID=$!
    KWIN_PGID=""
    for _ in $(seq 1 40); do
        KWIN_PGID="$(process_group "$KWIN_PID")"
        [ "$KWIN_PGID" = "$KWIN_PID" ] && break
        sleep 0.1
    done
    [ "$KWIN_PGID" = "$KWIN_PID" ] || die 'virtual KWin did not obtain a private process group'
    for _ in $(seq 1 40); do
        [ -S "$KWIN_DISPLAY" ] && break
        sleep 0.2
    done
    if ! kill -0 "$KWIN_PID" 2>/dev/null || [ ! -S "$KWIN_DISPLAY" ]; then
        tail -20 "$RUN_DIR/kwin-wayland.log" >&2 || true
        die 'virtual KWin did not start'
    fi
    NIRI_PARENT_WAYLAND="$KWIN_DISPLAY"
    printf 'background capture host: kwin-wayland --virtual (%s)\n' "$KWIN_DISPLAY"
}

start_capture_host

XDG_RUNTIME_DIR="$RUNTIME_DIR" XDG_CONFIG_HOME="$RUNTIME_DIR/config" \
    XDG_DATA_HOME="$RUNTIME_DIR/data" XDG_CACHE_HOME="$RUNTIME_DIR/cache" \
    XDG_STATE_HOME="$RUNTIME_DIR/state" WAYLAND_DISPLAY="$NIRI_PARENT_WAYLAND" \
    env "${HOST_GL_ENV[@]}" RUST_LOG=niri=info setsid timeout --foreground --kill-after=10s "$CAPTURE_NIRI_LIFETIME" \
    niri --config "$CONF" >"$RUN_DIR/niri.log" 2>&1 &
NIRI_PID=$!
NIRI_PGID="$(process_group "$NIRI_PID")"

SOCK=""; IPC=""
for _ in $(seq 1 80); do
    SOCK="$(find "$RUNTIME_DIR" -maxdepth 1 -type s -name 'wayland-[0-9]*' \
        -printf '%f\n' -quit 2>/dev/null || true)"
    if [ -z "$SOCK" ]; then
        SOCK="$(grep -oE 'wayland-[0-9]+' "$RUN_DIR/niri.log" | head -1 || true)"
    fi
    IPC="$(find "$RUNTIME_DIR" -maxdepth 1 -type s -name 'niri.*.sock' \
        -print -quit 2>/dev/null || true)"
    if [ -z "$IPC" ]; then
        IPC="$(grep -oE "$RUNTIME_DIR/niri\.[^ ]*\.sock" "$RUN_DIR/niri.log" | head -1 || true)"
    fi
    if [ -n "$SOCK" ] && [ -S "$RUNTIME_DIR/$SOCK" ] && [ -n "$IPC" ]; then break; fi
    sleep 0.2
done
if grep -q 'NoCompositor' "$RUN_DIR/niri.log" 2>/dev/null; then
    printf 'Bevy Wayland capture: SKIP: host Wayland socket has no compositor\n'
    printf '  evidence=%s/niri.log\n' "$RUN_DIR"
    exit 2
fi
[ -n "$SOCK" ] && [ -n "$IPC" ] || die 'nested Niri did not start'
NIRI_SOCKET="$IPC" timeout 10s niri msg -j outputs >"$RUN_DIR/niri-outputs.json"

FILTERED="$RUN_DIR/matrix.tsv"
if [ -n "${TM_BEVY_CAPTURE_SCENARIOS:-}" ]; then
    PUBLISH_CAPTURE=0
    awk -F '\t' -v wanted="$TM_BEVY_CAPTURE_SCENARIOS" \
        'BEGIN { split(wanted, a, ","); for (i in a) ok[a[i]]=1 } NR == 1 || ok[$1]' \
        "$MATRIX" >"$FILTERED"
else
    PUBLISH_CAPTURE=1
    cp "$MATRIX" "$FILTERED"
fi
COUNT="$(awk -F '\t' 'NR > 1 && $1 != "" { n++ } END { print n + 0 }' "$FILTERED")"
[ "$COUNT" -gt 0 ] || die 'capture matrix selection is empty'
if [ "$CAPTURE_FRAME_TIMING" -eq 1 ] \
    && ! awk -F '\t' -v row="$CAPTURE_FRAME_TIMING_ROW" \
        'NR > 1 && $1 == row { found=1 } END { exit !found }' "$FILTERED"; then
    die "frame timing row is not in the capture selection: $CAPTURE_FRAME_TIMING_ROW"
fi
CANONICAL_COUNT="$(awk -F '\t' 'NR > 1 && $1 != "" { n++ } END { print n + 0 }' "$MATRIX")"
if [ "$PUBLISH_CAPTURE" -eq 1 ] && [ "$COUNT" -ne "$CANONICAL_COUNT" ]; then
    printf 'refusing to publish incomplete matrix: captured=%s canonical=%s; evidence retained at %s\n' \
        "$COUNT" "$CANONICAL_COUNT" "$RUN_DIR" >&2
    exit 1
fi

# The explicit appearance dimension. The scenario table's trailing `skin`
# column uses the product's existing `TM_SKIN` token vocabulary
# (`<skin>-<light|dark>`), which this harness passes to the app; the rendered
# frame is read back through its mean luminance so the receipt records what was
# actually painted, not only what was requested, and the requested/rendered
# comparison is the measured `appearance_control` verdict. The matrix validator
# knows only the identity columns, so the harness projects them out for it
# below.
VALIDATOR_MATRIX="$RUN_DIR/matrix-validator.tsv"
VALIDATOR_MANIFEST="$RUN_DIR/manifest-validator.tsv"
APPEARANCE_RECEIPT="$RUN_DIR/appearance.tsv"
appearance_of() {
    local image="$1" luminance=""
    if command -v identify >/dev/null 2>&1; then
        luminance="$(identify -format \
            '%[fx:0.2126*mean.r+0.7152*mean.g+0.0722*mean.b]' \
            "$image" 2>/dev/null || true)"
    fi
    case "$luminance" in
        '') printf 'unknown' ;;
        *) awk -v value="$luminance" \
            'BEGIN { print (value + 0 >= 0.5) ? "light" : "dark" }' ;;
    esac
}

# The requested mode is the `TM_SKIN` token suffix. A mode the mean-luminance
# readback cannot distinguish (eye-forest) stays inconclusive rather than being
# forced into light/dark.
appearance_mode_of() {
    case "$1" in
        *-light) printf 'light' ;;
        *-dark) printf 'dark' ;;
        *) printf 'unknown' ;;
    esac
}

# The measured verdict for one frame: `honored` when the readback agrees with
# the requested mode, `ignored` when it disagrees, and `unknown` when either
# side is inconclusive. This claims only what the pixels support; the old
# hard-coded `ignored` is gone.
appearance_control_of() {
    local requested rendered
    requested="$(appearance_mode_of "$1")"
    rendered="$2"
    if [ "$rendered" = unknown ] || [ "$requested" = unknown ]; then
        printf 'unknown'
    elif [ "$requested" = "$rendered" ]; then
        printf 'honored'
    else
        printf 'ignored'
    fi
}

printf 'scenario\tpage\trequested_window\timage\tmarkers\twindows\taction\tapp_pid\twindow_id\twidth\theight\tbytes\tsha256\tstatus\tappearance\n' >"$RUN_DIR/manifest.tsv"
printf 'scenario\tskin\tappearance\tcontrol\n' >"$APPEARANCE_RECEIPT"

capture_one() {
    local name="$1" page="$2" window_size="$3" skin="$4"
    local timing_enabled=0 timing_continuous=0
    if [ "$CAPTURE_FRAME_TIMING" -eq 1 ] && [ "$name" = "$CAPTURE_FRAME_TIMING_ROW" ]; then
        timing_enabled=1
        timing_continuous="$CAPTURE_CONTINUOUS_FRAME_TIMING"
    fi
    local scenario_dir="$RUN_DIR/$name" log="$RUN_DIR/$name/app.log"
    local markers="$scenario_dir/markers.log" windows="$scenario_dir/windows.json"
    local action="$scenario_dir/action.log" image="$scenario_dir/image.png"
    local timing_sink="$scenario_dir/frame-timing.jsonl"
    local timing_snapshot="$scenario_dir/frame-timing-pre-capture.jsonl"
    local timing_receipt="$scenario_dir/frame-performance.json"
    mkdir -p "$scenario_dir"
    local width=0 height=0 bytes=0 hash=- status=failed app_pid="" window_id=""
    local rendered=unknown control=unknown
    local expected_width expected_height
    IFS=x read -r expected_width expected_height <<<"$window_size"
    if [[ "$page" == "history-replay" || "$page" == "application-history-replay" ]]; then
        mkdir -p "$RUNTIME_DIR/config/taskmanager"
        printf '{"history_persistence":true}\n' >"$RUNTIME_DIR/config/taskmanager/config.json"
        local history_kind=system
        [[ "$page" == "application-history-replay" ]] && history_kind=application
        timeout 60s python3 "$REPO/scripts/capture_history_fixtures.py" \
            --directory "$RUNTIME_DIR/data/taskmanager/history" --kind "$history_kind"
    fi
    CAPTURE_GL_ENV=(LIBGL_ALWAYS_SOFTWARE=1)
    if [ "$CAPTURE_HARDWARE_WESL" -eq 1 ]; then
        CAPTURE_GL_ENV=(WGPU_BACKEND="${WGPU_BACKEND:-vulkan}")
    fi
    local -a timing_env=()
    if [ "$timing_enabled" -eq 1 ]; then
        timing_env=(
            TM_FRAME_TIMING_SINK="$timing_sink"
            TM_FRAME_TIMING_BUDGET_MS="$FRAME_TIMING_BUDGET_MS"
        )
    fi
    XDG_RUNTIME_DIR="$RUNTIME_DIR" XDG_CONFIG_HOME="$RUNTIME_DIR/config" \
        XDG_DATA_HOME="$RUNTIME_DIR/data" XDG_CACHE_HOME="$RUNTIME_DIR/cache" \
        XDG_STATE_HOME="$RUNTIME_DIR/state" WAYLAND_DISPLAY="$SOCK" \
        TM_BEVY_CAPTURE_PAGE="$page" TM_BEVY_WINDOW_SIZE="$window_size" \
        TM_SKIN="$skin" \
        TM_BEVY_CAPTURE_CONTINUOUS_FRAME_TIMING="$timing_continuous" \
        env "${CAPTURE_GL_ENV[@]}" "${timing_env[@]}" setsid "$APP" --demo >"$log" 2>&1 &
    app_pid=$!
    for _ in $(seq 1 300); do
        if grep -q "BEVY_CAPTURE_MARKER event=frame_ready mode=demo page=$page" "$log" 2>/dev/null \
            && grep -q "BEVY_CAPTURE_MARKER event=target_ready mode=demo page=$page" "$log" 2>/dev/null; then
            break
        fi
        kill -0 "$app_pid" 2>/dev/null || break
        sleep 0.1
    done
    grep 'BEVY_CAPTURE_MARKER' "$log" >"$markers" 2>/dev/null || true
    if ! grep -q "BEVY_CAPTURE_MARKER event=frame_ready mode=demo page=$page" "$markers" \
        || ! grep -q "BEVY_CAPTURE_MARKER event=target_ready mode=demo page=$page" "$markers"; then
        printf '  FAIL %-22s (painted readiness missing)\n' "$name" >&2
        kill "$app_pid" 2>/dev/null || true
        wait "$app_pid" 2>/dev/null || true
        return 1
    fi
    sleep "${TM_BEVY_CAPTURE_SETTLE_SECONDS:-0.5}"
    if [ "$timing_enabled" -eq 1 ]; then
        local warmup_lines
        local sample_deadline=$((SECONDS + FRAME_TIMING_WAIT_SECONDS))
        local samples=0
        warmup_lines="$(wc -l <"$timing_sink" 2>/dev/null || printf '0')"
        while :; do
            samples=0
            [ -s "$timing_sink" ] && samples="$(wc -l <"$timing_sink")"
            if [ $((samples - warmup_lines)) -ge "$FRAME_TIMING_MIN_SAMPLES" ]; then
                break
            fi
            if [ "$SECONDS" -ge "$sample_deadline" ] || ! kill -0 "$app_pid" 2>/dev/null; then
                break
            fi
            sleep 0.25
        done
        if [ ! -s "$timing_sink" ]; then
            printf '  FAIL %-22s (frame timing sink is empty)\n' "$name" >&2
            kill "$app_pid" 2>/dev/null || true
            wait "$app_pid" 2>/dev/null || true
            return 1
        fi
        if [ $((samples - warmup_lines)) -lt "$FRAME_TIMING_MIN_SAMPLES" ]; then
            printf '  FAIL %-22s (frame timing produced %s post-warmup samples in %ss; need %s)\n' \
                "$name" "$((samples - warmup_lines))" "$FRAME_TIMING_WAIT_SECONDS" \
                "$FRAME_TIMING_MIN_SAMPLES" >&2
            kill "$app_pid" 2>/dev/null || true
            wait "$app_pid" 2>/dev/null || true
            return 1
        fi
        local stutter_offset=0
        if [ "$warmup_lines" -gt 0 ]; then
            stutter_offset="$(sed -n "${warmup_lines}p" "$timing_sink" \
                | jq -r '.stutter_count // 0' 2>/dev/null || printf '0')"
        fi
        awk -v start="$warmup_lines" -v count="$FRAME_TIMING_MIN_SAMPLES" \
            'NR > start && NR <= start + count' "$timing_sink" >"$timing_snapshot"
        local performance_args=()
        if [ "$CAPTURE_REQUIRE_FRAME_PERFORMANCE" -eq 1 ]; then
            performance_args=(--require-pass)
        fi
        if ! timeout --kill-after=2s 20s python3 \
            "$REPO/scripts/quality/bevy_frame_performance.py" \
            --sink "$timing_snapshot" --output "$timing_receipt" \
            --minimum-samples "$FRAME_TIMING_MIN_SAMPLES" \
            --budget-ms "$FRAME_TIMING_BUDGET_MS" \
            --run-uuid "$RUN_ID" \
            --source-manifest "$SOURCE_MANIFEST" \
            --binary-sha256 "$BINARY_SHA256" \
            --build-profile "$CAPTURE_PROFILE" \
            --hardware-wesl "$CAPTURE_HARDWARE_WESL" \
            --hardware-compositor "$CAPTURE_HARDWARE_COMPOSITOR" \
            --stutter-count-offset "$stutter_offset" \
            "${performance_args[@]}" >>"$action" 2>&1; then
            printf '  FAIL %-22s (frame performance receipt)\n' "$name" >&2
            kill "$app_pid" 2>/dev/null || true
            wait "$app_pid" 2>/dev/null || true
            return 1
        fi
    fi
    window_id=""
    for _ in $(seq 1 60); do
        NIRI_SOCKET="$IPC" timeout 3s niri msg -j windows >"$windows" 2>/dev/null || true
        window_id="$(jq -r --arg app "$APP_ID" --arg pid "$app_pid" \
            '[.[] | select(.app_id == $app and ((.pid|tostring) == $pid))] | if length >= 1 then .[0].id else empty end' \
            "$windows" 2>/dev/null || true)"
        if [ -n "$window_id" ]; then
            break
        fi
        sleep 0.2
    done
    if [ -n "$window_id" ]; then
        printf 'window_id=%s\n' "$window_id" >"$action"
        printf 'action=screenshot-window --id %s --write-to-disk true --path %s\n' \
            "$window_id" "$image" >>"$action"
        for paint_attempt in $(seq 1 20); do
            rm -f "$image"
        if NIRI_SOCKET="$IPC" timeout 8s niri msg action screenshot-window \
            --id "$window_id" --write-to-disk true --path "$image" >>"$action" 2>&1; then
            # Niri acknowledges the action before the PNG writer has flushed
            # the file. Wait for a parseable PNG whose size has STOPPED
            # growing: a half-written PNG already carries the header, so
            # "is a PNG" alone can still race the writer and record a
            # truncated image (the receipt then contradicts the bytes on
            # disk and the evidence validator rejects the run).
            stable_bytes=""
            for _ in $(seq 1 50); do
                if [ -s "$image" ] && file "$image" | grep -q 'PNG image data'; then
                    current_bytes="$(stat -c%s "$image" 2>/dev/null || echo 0)"
                    if [ "$current_bytes" = "$stable_bytes" ]; then
                        break
                    fi
                    stable_bytes="$current_bytes"
                fi
                sleep 0.1
            done
            if [ -s "$image" ]; then
                read -r width height < <(file "$image" | sed -nE 's/.*PNG image data, ([0-9]+) x ([0-9]+).*/\1 \2/p')
                bytes="$(stat -c%s "$image" 2>/dev/null || echo 0)"
                hash="$(sha256sum "$image" | cut -d' ' -f1)"
                rendered="$(appearance_of "$image")"
                if [ "${width:-0}" -ge "$expected_width" ] && [ "${height:-0}" -ge "$expected_height" ] \
                    && timeout --kill-after=2s 10s python3 "$REPO/scripts/validate_bevy_matrix.py" --probe-content "$image" >>"$action" 2>&1; then
                    status=ok
                    break
                fi
            fi
        fi
            kill -0 "$app_pid" 2>/dev/null || break
            sleep 0.5
        done
    fi
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
        "$name" "$page" "$window_size" "$name/image.png" "$name/markers.log" \
        "$name/windows.json" "$name/action.log" "$app_pid" "$window_id" \
        "$width" "$height" "$bytes" "$hash" "$status" "$rendered" \
        >>"$RUN_DIR/manifest.tsv"
    control="$(appearance_control_of "$skin" "$rendered")"
    printf '%s\t%s\t%s\t%s\n' "$name" "$skin" "$rendered" "$control" \
        >>"$APPEARANCE_RECEIPT"
    kill "$app_pid" 2>/dev/null || true
    wait "$app_pid" 2>/dev/null || true
    [ "$status" = ok ]
}

failures=0
while IFS=$'\t' read -r name page window_size skin; do
    [ "$name" = name ] && continue
    [ -n "$name" ] || continue
    if capture_one "$name" "$page" "$window_size" "$skin"; then
        printf '  PASS %-22s\n' "$name"
    else
        printf '  FAIL %-22s (see %s)\n' "$name" "$RUN_DIR" >&2
        failures=$((failures + 1))
    fi
done <"$FILTERED"
[ "$failures" -eq 0 ] || die "$failures scenario(s) failed; evidence retained at $RUN_DIR"

# The validator owns the identity-column contract; the explicit appearance
# dimension stays in the reader-facing manifest.tsv/appearance.tsv and the
# projected copies keep the validator's exact field sets.
cut -f1-3 "$FILTERED" >"$VALIDATOR_MATRIX"
cut -f1-14 "$RUN_DIR/manifest.tsv" >"$VALIDATOR_MANIFEST"
APPEARANCE_REQUESTED="$(cut -f2 "$APPEARANCE_RECEIPT" | tail -n +2 | sort -u | paste -sd, -)"
APPEARANCE_RENDERED="$(cut -f3 "$APPEARANCE_RECEIPT" | tail -n +2 | sort -u | paste -sd, -)"
# Fold the per-frame verdicts into one measured control value. `honored` only
# when every measured frame agrees; `ignored` when at least one disagrees (the
# request was demonstrably not honoured); `unknown` when nothing disagrees but
# at least one frame is inconclusive. Never stronger than the rows support.
APPEARANCE_CONTROL="$(awk -F '\t' '
    NR > 1 {
        if ($4 == "honored") honored += 1
        else if ($4 == "ignored") ignored += 1
        else unknown += 1
    }
    END {
        if (honored + ignored + unknown == 0) print "unknown"
        else if (ignored > 0) print "ignored"
        else if (unknown > 0) print "unknown"
        else print "honored"
    }
' "$APPEARANCE_RECEIPT")"

CAPTURED_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
{
    printf 'run_id=%s\n' "$RUN_ID"
    printf 'run_uuid=%s\n' "$CAPTURE_RUN_UUID"
    printf 'frontend=bevy\n'
    printf 'run_root=%s\n' "$RUN_RELATIVE"
    printf 'runtime_root=%s\n' "$CAPTURE_RUNTIME_ROOT"
    printf 'supervisor_pid=%s\n' "${TM_CAPTURE_SUPERVISOR_PID:-}"
    printf 'cgroup_path=%s\n' "${TM_CAPTURE_CGROUP_PATH:-}"
    printf 'captured_at=%s\n' "$CAPTURED_AT"
    printf 'git_head=%s\n' "$(cat "$RUN_DIR/git-head.txt")"
    printf 'worktree_sha256=%s\n' "$(sha256sum "$RUN_DIR/git-status.txt" | cut -d' ' -f1)"
    printf 'rust=%s\n' "$(cat "$RUN_DIR/rust.txt")"
    printf 'binary=%s\n' "${APP#"$REPO/"}"
    printf 'binary_sha256=%s\n' "$BINARY_SHA256"
    printf 'binary_profile=%s\n' "$CAPTURE_PROFILE"
    printf 'app_id=%s\n' "$APP_ID"
    printf 'capture_backend=niri-screenshot-window-wayland\n'
    if [ "$CAPTURE_NIRI_BACKGROUND" -eq 1 ]; then
        printf 'niri_host=kwin-wayland-virtual\n'
    else
        printf 'niri_host=host-wayland-visible\n'
    fi
    printf 'niri_background=%s\n' "$CAPTURE_NIRI_BACKGROUND"
    printf 'dbus_isolation=private-session\n'
    printf 'dbus_address_sha256=%s\n' "$DBUS_ADDRESS_SHA256"
    printf 'matrix=scripts/capture_bevy_scenarios.tsv\n'
    printf 'scenario_count=%s\n' "$COUNT"
    printf 'source_scope=bevy\n'
    printf 'source_manifest_sha256=%s\n' "$SOURCE_MANIFEST_SHA256"
    printf 'appearance_requested=%s\n' "$APPEARANCE_REQUESTED"
    printf 'appearance_rendered=%s\n' "$APPEARANCE_RENDERED"
    printf 'appearance_control=%s\n' "$APPEARANCE_CONTROL"
    printf 'appearance_mechanism=bevy-demo-theme-honors-tm-skin-light-reference-default\n'
    printf 'appearance_receipt=%s\n' "${APPEARANCE_RECEIPT#"$REPO/"}"
    printf 'frame_timing=%s\n' "$CAPTURE_FRAME_TIMING"
    printf 'frame_timing_row=%s\n' "$CAPTURE_FRAME_TIMING_ROW"
    printf 'frame_timing_continuous=%s\n' "$CAPTURE_CONTINUOUS_FRAME_TIMING"
    printf 'frame_timing_scope=pre-capture-steady-state,%s\n' "$CAPTURE_FRAME_TIMING_ROW"
    printf 'frame_timing_budget_ms=%s\n' "$FRAME_TIMING_BUDGET_MS"
    printf 'frame_timing_minimum_samples=%s\n' "$FRAME_TIMING_MIN_SAMPLES"
    printf 'frame_timing_require_pass=%s\n' "$CAPTURE_REQUIRE_FRAME_PERFORMANCE"
    printf 'frame_timing_wait_seconds=%s\n' "$FRAME_TIMING_WAIT_SECONDS"
    printf 'hardware_wesl_capture=%s\n' "$CAPTURE_HARDWARE_WESL"
    printf 'hardware_compositor=%s\n' "$CAPTURE_HARDWARE_COMPOSITOR"
    printf 'optical_evidence_scope=target/\n'
    printf 'command=bash scripts/capture-bevy.sh\n'
} >"$RUN_DIR/metadata.txt"
# The validator fully decodes each PNG in Python; 30 seconds was sized for a
# single probe, not the 110-image parity batch. Keep the run finite with room
# for the complete receipt under the supervisor's 30-minute bound.
PYTHONDONTWRITEBYTECODE=1 timeout --kill-after=10s 900s python3 scripts/validate_bevy_matrix.py \
    --matrix "$VALIDATOR_MATRIX" --manifest "$VALIDATOR_MANIFEST" --run-dir "$RUN_DIR" \
    --metadata "$RUN_DIR/metadata.txt" --source-manifest "$SOURCE_MANIFEST" \
    --niri-outputs "$RUN_DIR/niri-outputs.json" --receipt "$RUN_DIR/bevy-capture-validation.json" \
    --repo-root "$REPO" --binary "$APP" --current-worktree

# Promote only a complete matrix to the ignored local latest pointer. The
# pointer carries a receipt that binds the run to its source manifest, so a
# reader can tell whether the published frames still match the live tree.
if [ "$PUBLISH_CAPTURE" -eq 1 ]; then
    PYTHONDONTWRITEBYTECODE=1 timeout --kill-after=5s 30s python3 scripts/capture_publish.py \
        --repo-root "$REPO" --frontend bevy --run-root "$RUN_DIR" --run-uuid "$RUN_ID"
else
    printf 'targeted capture accepted locally; durable matrix unchanged. Evidence: %s\n' "$RUN_DIR"
fi
printf 'Bevy Wayland capture: PASS -> %s\n' "$RUN_DIR"
