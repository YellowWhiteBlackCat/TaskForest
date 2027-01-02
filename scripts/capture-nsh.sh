#!/usr/bin/env bash
# Capture real screenshots of TaskForest-N (`taskforest-n --demo`) inside a
# private, headless Wayland compositor pair (virtual kwin_wayland + nested
# niri) using niri's built-in `screenshot-window` IPC action.
#
# Usage:
#   bash scripts/capture-nsh.sh [--bin <path>] [--out <dir>] [--only a,b] [--no-build]
#                                [--size WxH] [--scale S]
#
# Every run owns a short private XDG_RUNTIME_DIR under /tmp (for SUN_LEN),
# a private D-Bus session (no portal/tray/IME leak), and cleans up every child
# PID on exit. Output lands in target/nsh-evidence/runs/<uuid>/ by default.

set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ "${TM_CAPTURE_SUPERVISED:-0}" != 1 || "${TM_CAPTURE_SUPERVISOR_TOKEN:-}" != "${TM_CAPTURE_RUN_UUID:-}" ]]; then
    exec timeout --kill-after=10s 30m python3 "$REPO/scripts/capture_supervisor.py" \
        --repo-root "$REPO" --frontend nsh -- bash "$0" "$@"
fi
APP_ID="io.github.YellowWhiteBlackCat.TaskForestN"
BIN="$REPO/target/debug/taskforest-n"
RUN_ID="${TM_CAPTURE_RUN_UUID:?}"
OUT_DIR="${TM_CAPTURE_RUN_ROOT:?}"
ONLY=""
NO_BUILD=0
WIN_W="${TM_CAPTURE_WIDTH:-1280}"
WIN_H="${TM_CAPTURE_HEIGHT:-860}"
WIN_SCALE="${TM_CAPTURE_SCALE:-1.0}"

CUSTOM_OUT=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --bin) BIN="$2"; shift 2 ;;
        --out) OUT_DIR="$2"; CUSTOM_OUT=1; shift 2 ;;
        --only) ONLY="$2"; shift 2 ;;
        --size)
            WIN_W="${2%x*}"
            WIN_H="${2#*x}"
            shift 2
            ;;
        --scale)
            WIN_SCALE="$2"
            shift 2
            ;;
        --no-build) NO_BUILD=1; shift ;;
        -h|--help)
            sed -n '2,12p' "$0"
            exit 0
            ;;
        *)
            echo "unknown arg: $1" >&2
            exit 2
            ;;
    esac
done

PHYS_W="$(awk -v w="$WIN_W" -v s="$WIN_SCALE" 'BEGIN { printf "%d", (w * s) + 0.5 }')"
PHYS_H="$(awk -v h="$WIN_H" -v s="$WIN_SCALE" 'BEGIN { printf "%d", (h * s) + 0.5 }')"

for tool in niri kwin_wayland dbus-run-session git jq file sha256sum timeout; do
    command -v "$tool" >/dev/null 2>&1 || {
        echo "missing required tool: $tool" >&2
        exit 2
    }
done
command -v python3 >/dev/null 2>&1 || {
    echo "missing required Python interpreter" >&2
    exit 2
}

if [[ "$NO_BUILD" -eq 0 ]]; then
    echo "capture-nsh: building taskforest-n..."
    cargo build --locked -p taskmanager-nsh --bin taskforest-n -j 4
fi

[[ -x "$BIN" ]] || {
    echo "capture-nsh: executable not found: $BIN" >&2
    exit 2
}

mkdir -p "$OUT_DIR"
BIN_SHA="$(sha256sum "$BIN" | awk '{print $1}')"
GIT_HEAD="$(git -C "$REPO" rev-parse --short=12 HEAD)"
if [[ -n "$(git -C "$REPO" status --porcelain)" ]]; then
    WORKTREE_STATE=dirty
else
    WORKTREE_STATE=clean
fi
SOURCE_MANIFEST="$OUT_DIR/nsh-source-manifest.sha256"
PYTHONDONTWRITEBYTECODE=1 timeout --kill-after=5s 300s python3 \
    "$REPO/scripts/frontend_source_manifest.py" \
    --frontend nsh --repo-root "$REPO" --output "$SOURCE_MANIFEST" >/dev/null
SOURCE_MANIFEST_SHA256="$(sha256sum "$SOURCE_MANIFEST" | awk '{print $1}')"
MANIFEST="$OUT_DIR/manifest.tsv"
printf 'name\tpage\tdevice\tpanel\tmode\tstatus\tsize\tbytes\tsha256\n' >"$MANIFEST"

PRIV_RT="$(mktemp -d "${TM_CAPTURE_RUNTIME_ROOT:?}/s-XXXXXX")"
export PRIV_RT

cleanup() {
    if [[ "${TM_CAPTURE_KEEP_RUNTIME:-0}" == "1" ]]; then
        echo "capture-nsh: kept private runtime at $PRIV_RT" >&2
    else
        rm -rf "$PRIV_RT"
    fi
}
trap cleanup EXIT

should_run() {
    local name="$1"
    [[ -z "$ONLY" ]] && return 0
    [[ ",$ONLY," == *",$name,"* ]]
}

# Scenarios: name|page|device|panel|mode
SCENARIOS=(
    "01-applications|applications|||dark"
    "02-performance-cpu|performance|cpu||dark"
    "03-performance-memory|performance|memory||dark"
    "04-performance-disk|performance|disk||dark"
    "05-performance-network|performance|network||dark"
    "06-performance-gpu|performance|gpu||dark"
    "07-system|system|||dark"
    "08-services|services|||dark"
    "09-startup|startup|||dark"
    "10-users|users|||dark"
    "11-app-history|app-history|||dark"
    "12-settings|applications||settings|dark"
    "13-alerts|applications||alerts|dark"
    "14-health|applications||health|dark"
    "15-containers|applications||containers|dark"
    "16-saved-views|applications||saved-views|dark"
    "17-performance-cpu-light|performance|cpu||light"
    "18-svg-preview|performance|cpu|svg-preview|dark"
    "19-process-properties|applications||properties|dark"
    "20-service-details|services||service-details|dark"
    "21-command-identity|applications||command-identity|dark"
    "22-io-priority|applications||io-priority|dark"
    "23-io-priority-properties|applications||io-priority-properties|dark"
    "24-device-node-handles|applications||device-handles|dark"
    "25-thread-pool-workers|applications||threads|dark"
    "26-memory-smaps-rollup|applications||memory-maps|dark"
    "27-kernel-event-notifiers|applications||open-files|dark"
    "28-epoll-subscriptions|applications||open-files|dark"
    "29-mount-namespace-root|applications||isolation|dark"
    "30-thread-scheduling-nice-affinity|applications||threads|dark"
    "31-memory-dirty-page-pressure|applications||memory-maps|dark"
    "32-context-switch-triggers|applications||threads|dark"
    "33-futex-contention|applications||threads|dark"
    "34-cpu-slice-heatmap|applications||threads|dark"
    "35-thread-local-storage|applications||threads|dark"
    "36-thread-churn-warning|applications||threads|dark"
    "37-compiler-hardening|applications||isolation|dark"
    "38-code-injection-detection|applications||memory-maps|dark"
    "39-application-protocol-inference|applications||network|dark"
    "40-privilege-anomaly|applications||isolation|dark"
    "41-shared-memory-audit|performance|memory||dark"
    "42-allocator-inference|applications||memory-maps|dark"
    "43-orphan-socket-leak|applications||network|dark"
    "44-storage-io-stall|performance|disk||dark"
    "45-softirq-saturation|performance|cpu||dark"
    "46-process-cgroup-limits|applications||resource-limits|dark"
    "47-shared-segment-cross-audit|performance|memory||dark"
    "48-sleep-inhibit-locks|performance|cpu||dark"
    "49-usb-runtime-pm|performance|cpu||dark"
    "50-display-backlight|performance|cpu||dark"
    "51-process-wakeup-frequency|applications||threads|dark"
    "52-energy-impact-score|applications||threads|dark"
    "53-storage-depletion|system||storage-depletion|dark"
    "54-vma-snapshot-diff|applications||memory-maps|dark"
    "55-app-history-table|app-history||app-history-table|dark"
    "56-mutex-contention-profiler|applications||threads|dark"
    "57-socket-connection-audit|applications||network|dark"
    "58-pipe-peer-pid-lookup|applications||pipe-peers|dark"
    "59-malicious-connection-detection|applications||network|dark"
    "60-dynamic-tracing-gate|applications||isolation|dark"
    "61-orphan-ipc-reclamation|performance|memory||dark"
    "62-numa-thrashing-alert|performance|cpu|numa-thrashing|dark"
    "63-pipe-graph-visualization|applications||pipe-graph|dark"
    "64-filesystem-lock-latency|performance|disk||dark"
    "65-uds-peer-association|applications||uds-peers|dark"
    "66-raid-pool-topology|system||storage-pools|dark"
    "67-memory-string-probe|applications||memory-probe|dark"
    "68-variable-speed-replay|performance|cpu|variable-speed-replay|dark"
    "69-process-custom-label|applications||process-label|dark"
    "70-event-timeline-bookmarks|performance|cpu|history-bookmarks|dark"
    "71-system-snapshot-diff|app-history||snapshot-diff|dark"
    "72-leaderboard-rank-evolution|app-history||leaderboard-evolution|dark"
)

capture_one() {
    local name="$1" page="$2" device="$3" panel="$4" mode="$5"
    local sc_dir="$PRIV_RT/$name"
    local xdg_dir="$sc_dir/rt"
    local shot_dir="$sc_dir/shots"
    local marker="$sc_dir/marker.txt"
    local niri_cfg="$sc_dir/niri.kdl"
    local kwin_log="$sc_dir/kwin.log"
    local niri_log="$sc_dir/niri.log"
    local app_log="$sc_dir/app.log"
    local virt_sock="tf-virt-$$"
    local out_png="$OUT_DIR/$name.png"

    mkdir -p "$xdg_dir" "$shot_dir"
    chmod 700 "$xdg_dir"

    cat >"$niri_cfg" <<EOF
hotkey-overlay {
    skip-at-startup
}

screenshot-path "$shot_dir/%Y-%m-%d_%H-%M-%S.png"

layout {
    gaps 0
    struts {
        left 0
        right 0
        top 0
        bottom 0
    }
}

window-rule {
    match app-id="$APP_ID"
    open-floating false
    open-fullscreen true
}

output "WL-1" {
    mode "${PHYS_W}x${PHYS_H}@60.000"
    scale ${WIN_SCALE}
}
EOF

    local rc=0
    dbus-run-session --config-file="$REPO/scripts/private-session.conf" -- bash -euo pipefail -c '
        export XDG_RUNTIME_DIR="$1"
        export LIBGL_ALWAYS_SOFTWARE="${TM_CAPTURE_LIBGL_ALWAYS_SOFTWARE:-1}"
        export WLR_RENDERER_ALLOW_SOFTWARE=1
        export RUST_LOG="${RUST_LOG:-warn}"
        local_virt_sock="$2"
        niri_cfg="$3"
        shot_dir="$4"
        kwin_log="$5"
        niri_log="$6"
        app_log="$7"
        bin="$8"
        app_id="$9"
        win_w="${10}"
        win_h="${11}"
        # Physical pixels; the niri logical viewport is win_w/win_h / scale.

        marker="${12}"
        page="${13}"
        device="${14}"
        panel="${15}"
        mode="${16}"
        out_png="${17}"

        kwin_pid=""
        niri_pid=""
        app_pid=""
        action_pid=""
        cleanup_inner() {
            [[ -n "$action_pid" ]] && kill "$action_pid" 2>/dev/null || true
            [[ -n "$app_pid" ]] && kill "$app_pid" 2>/dev/null || true
            [[ -n "$niri_pid" ]] && kill "$niri_pid" 2>/dev/null || true
            [[ -n "$kwin_pid" ]] && kill "$kwin_pid" 2>/dev/null || true
            wait 2>/dev/null || true
        }
        trap cleanup_inner EXIT

        kwin_wayland --virtual --width "$win_w" --height "$win_h" \
            --no-lockscreen --no-global-shortcuts --no-kactivities \
            --socket "$local_virt_sock" >"$kwin_log" 2>&1 &
        kwin_pid=$!

        # Allow 30 s for compositor/socket startup under transient host load.
        for _ in $(seq 1 300); do
            [[ -S "$XDG_RUNTIME_DIR/$local_virt_sock" ]] && break
            sleep 0.1
        done
        [[ -S "$XDG_RUNTIME_DIR/$local_virt_sock" ]] || { echo "kwin socket timeout" >&2; exit 10; }

        WAYLAND_DISPLAY="$local_virt_sock" niri --config "$niri_cfg" >"$niri_log" 2>&1 &
        niri_pid=$!

        niri_sock=""
        niri_wl=""
        # Allow 30 s for the nested compositor to publish its sockets.
        for _ in $(seq 1 300); do
            niri_sock="$(find "$XDG_RUNTIME_DIR" -maxdepth 1 -name "niri.*" -type s -print -quit 2>/dev/null || true)"
            niri_wl="$(find "$XDG_RUNTIME_DIR" -maxdepth 1 -name "wayland-*" -type s ! -name "$local_virt_sock" -print -quit 2>/dev/null || true)"
            if [[ -n "$niri_sock" && -n "$niri_wl" ]]; then
                break
            fi
            sleep 0.1
        done
        [[ -n "$niri_sock" && -n "$niri_wl" ]] || { echo "niri socket timeout" >&2; exit 11; }
        niri_wl="$(basename "$niri_wl")"

        # The theme owner exposes its own environment overrides (TM_SKIN,
        # TM_SKIN_HC): they let a capture prove the high-contrast axis on the
        # real surface, read exactly as the shipping app reads them.
        while [[ -n "${TM_CAPTURE_APP_ENV:-}" ]]; do
            env_pair="${TM_CAPTURE_APP_ENV%%;*}"
            TM_CAPTURE_APP_ENV="${TM_CAPTURE_APP_ENV#*;}"
            [[ -n "$env_pair" ]] || continue
            export "${env_pair?}"
        done

        WAYLAND_DISPLAY="$niri_wl" \
        NIRI_SOCKET="$niri_sock" \
        TM_NSH_CAPTURE_MARKER_FILE="$marker" \
        TM_NSH_CAPTURE_PAGE="$page" \
        TM_NSH_CAPTURE_DEVICE="$device" \
        TM_NSH_CAPTURE_PANEL="$panel" \
        TM_NSH_CAPTURE_MODE="$mode" \
        TM_NSH_CAPTURE_UI_SIZE="${TM_NSH_CAPTURE_UI_SIZE:-}" \
        "$bin" --demo >"$app_log" 2>&1 &
        app_pid=$!

        for _ in $(seq 1 300); do
            if [[ -f "$marker" ]]; then
                break
            fi
            if ! kill -0 "$app_pid" 2>/dev/null; then
                echo "app exited early" >&2
                cat "$app_log" >&2 || true
                exit 12
            fi
            sleep 0.1
        done
        [[ -f "$marker" ]] || { echo "marker timeout" >&2; exit 13; }

        win_id=""
        for _ in $(seq 1 300); do
            win_id="$(NIRI_SOCKET="$niri_sock" niri msg -j windows 2>/dev/null \
                | jq -r --arg aid "$app_id" --argjson pid "$app_pid" \
                    ".[] | select(.pid == \$pid or .app_id == \$aid) | .id" \
                | head -n 1 || true)"
            [[ -n "$win_id" ]] && break
            if ! kill -0 "$app_pid" 2>/dev/null; then
                echo "app exited before window mapped" >&2
                cat "$app_log" >&2 || true
                exit 14
            fi
            sleep 0.1
        done
        [[ -n "$win_id" ]] || { echo "window id timeout" >&2; exit 15; }

        # Allow initial frame presentation, SVG rasterization, and layout settle inside niri.
        sleep 4

        # Optional interaction evidence: a host script runs with the private
        # session WAYLAND_DISPLAY/NIRI_SOCKET (for wdotool), while this loop
        # records numbered frames for assembly into a short video.
        if [[ -n "${TM_CAPTURE_ACTION_SCRIPT:-}" ]]; then
            WAYLAND_DISPLAY="$niri_wl" NIRI_SOCKET="$niri_sock" \
                bash "$TM_CAPTURE_ACTION_SCRIPT" \
                >"$(dirname "$out_png")/$(basename "$out_png" .png)-action.log" 2>&1 &
            action_pid=$!
        fi

        frame_count="${TM_CAPTURE_FRAME_COUNT:-0}"
        frame_interval_ms="${TM_CAPTURE_FRAME_INTERVAL_MS:-120}"
        if [[ "$frame_count" -gt 0 ]]; then
            out_dir="$(dirname "$out_png")"
            stem="$(basename "$out_png" .png)"
            for i in $(seq 1 "$frame_count"); do
                rm -f "$shot_dir"/*.png
                NIRI_SOCKET="$niri_sock" niri msg action screenshot-window --id "$win_id" >/dev/null
                shot=""
                for _ in $(seq 1 100); do
                    shot="$(find "$shot_dir" -maxdepth 1 -type f -name "*.png" -print -quit 2>/dev/null || true)"
                    [[ -n "$shot" && -s "$shot" ]] && break
                    sleep 0.05
                done
                [[ -n "$shot" ]] || { echo "frame $i screenshot timeout" >&2; exit 16; }
                cp "$shot" "$out_dir/$stem-frame-$(printf "%03d" "$i").png"
                sleep "$(printf "%d.%03d" "$((frame_interval_ms / 1000))" "$((frame_interval_ms % 1000))")"
            done
            if [[ -n "$action_pid" ]]; then
                kill "$action_pid" 2>/dev/null || true
                wait "$action_pid" 2>/dev/null || true
                action_pid=""
            fi
            cp "$out_dir/$stem-frame-$(printf "%03d" "$frame_count").png" "$out_png"
        else
            NIRI_SOCKET="$niri_sock" niri msg action screenshot-window --id "$win_id" >/dev/null

            shot=""
            prev_size=-1
            for _ in $(seq 1 100); do
                shot="$(find "$shot_dir" -maxdepth 1 -type f -name "*.png" -print -quit 2>/dev/null || true)"
                if [[ -n "$shot" ]]; then
                    sz="$(stat -c %s "$shot")"
                    if [[ "$sz" -gt 8192 && "$sz" -eq "$prev_size" ]]; then
                        break
                    fi
                    prev_size="$sz"
                fi
                sleep 0.1
            done
            [[ -n "$shot" && -s "$shot" ]] || { echo "screenshot timeout" >&2; exit 16; }

            cp "$shot" "$out_png"
            if [[ -n "$action_pid" ]]; then
                kill "$action_pid" 2>/dev/null || true
                wait "$action_pid" 2>/dev/null || true
                action_pid=""
            fi
        fi
    ' -- \
        "$xdg_dir" "$virt_sock" "$niri_cfg" "$shot_dir" \
        "$kwin_log" "$niri_log" "$app_log" \
        "$BIN" "$APP_ID" "$PHYS_W" "$PHYS_H" \
        "$marker" "$page" "$device" "$panel" "$mode" "$out_png" || rc=$?

    if [[ "$rc" -eq 0 && -s "$out_png" ]]; then
        local info size sha
        info="$(file -b "$out_png")"
        size="$(stat -c %s "$out_png")"
        sha="$(sha256sum "$out_png" | awk '{print $1}')"
        printf '%s\t%s\t%s\t%s\t%s\tPASS\t%s\t%s\t%s\n' \
            "$name" "$page" "$device" "$panel" "$mode" "$info" "$size" "$sha" >>"$MANIFEST"
        echo "PASS $name ($size bytes) -> $out_png"
    else
        echo "FAIL $name (rc=$rc)" >&2
        [[ -s "$app_log" ]] && { echo "--- app.log ($name) ---" >&2; tail -n 20 "$app_log" >&2; }
        [[ -s "$niri_log" ]] && { echo "--- niri.log ($name) ---" >&2; tail -n 20 "$niri_log" >&2; }
        [[ -s "$kwin_log" ]] && { echo "--- kwin.log ($name) ---" >&2; tail -n 20 "$kwin_log" >&2; }
        printf '%s\t%s\t%s\t%s\t%s\tFAIL(%d)\t-\t0\t-\n' \
            "$name" "$page" "$device" "$panel" "$mode" "$rc" >>"$MANIFEST"
        return 1
    fi
}

FAILS=0
CAPTURED=0
for entry in "${SCENARIOS[@]}"; do
    IFS='|' read -r name page device panel mode <<<"$entry"
    should_run "$name" || continue
    CAPTURED=$((CAPTURED + 1))
    if ! capture_one "$name" "$page" "$device" "$panel" "$mode"; then
        FAILS=$((FAILS + 1))
    fi
done

if command -v magick >/dev/null 2>&1 && [[ "$CAPTURED" -gt 1 ]]; then
    pngs=()
    for f in "$OUT_DIR"/*.png; do
        [[ -f "$f" ]] && [[ "$(basename "$f")" != "contact-sheet.png" ]] && pngs+=("$f")
    done
    if [[ "${#pngs[@]}" -gt 1 ]]; then
        magick montage "${pngs[@]}" -tile 4x -geometry 420x+8+8 -background '#181a1f' \
            "$OUT_DIR/contact-sheet.png" || true
    fi
fi

if [[ "$CUSTOM_OUT" -eq 1 ]]; then
    RUN_METADATA_ROOT="$(cd "$OUT_DIR" && pwd)"
else
    RUN_METADATA_ROOT="${OUT_DIR#"$REPO/"}"
fi
cat >"$OUT_DIR/metadata.txt" <<EOF
run_id=$RUN_ID
run_uuid=$RUN_ID
frontend=nsh
run_root=$RUN_METADATA_ROOT
runtime_root=${TM_CAPTURE_RUNTIME_ROOT:-}
supervisor_pid=${TM_CAPTURE_SUPERVISOR_PID:-}
cgroup_path=${TM_CAPTURE_CGROUP_PATH:-}
captured_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)
git_head=$GIT_HEAD
worktree=$WORKTREE_STATE
source_scope=nsh
source_manifest_sha256=$SOURCE_MANIFEST_SHA256
bin=$BIN
bin_sha256=$BIN_SHA
captured=$CAPTURED
failures=$FAILS
command=bash scripts/capture-nsh.sh
EOF

if [[ "$CAPTURED" -eq 0 ]]; then
    echo 'No matching NSH scenarios' >&2
    exit 2
fi

RECEIPT="$OUT_DIR/nsh-capture-validation.json"
PYTHONDONTWRITEBYTECODE=1 timeout --kill-after=5s 300s python3 \
    "$REPO/scripts/validate_nsh_evidence.py" \
    --repo-root "$REPO" --run-root "$OUT_DIR" \
    --metadata "$OUT_DIR/metadata.txt" \
    --source-manifest "$SOURCE_MANIFEST" \
    --receipt "$RECEIPT" --current-worktree

if [[ "$CUSTOM_OUT" -eq 0 ]]; then
    PYTHONDONTWRITEBYTECODE=1 timeout --kill-after=5s 300s python3 \
        "$REPO/scripts/capture_publish.py" \
        --repo-root "$REPO" --frontend nsh --run-root "$OUT_DIR" --run-uuid "$RUN_ID"
else
    echo "capture-nsh: custom output is validated but not published -> $OUT_DIR"
fi
echo "capture-nsh: $CAPTURED scenario(s), $FAILS failure(s) -> $OUT_DIR"
exit "$((FAILS > 0))"
