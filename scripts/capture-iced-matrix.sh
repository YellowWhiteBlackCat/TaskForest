#!/usr/bin/env bash
# Capture the Iced Performance matrix in one owned nested-Niri session.
#
# This is intentionally shaped like capture-niri.sh: build once, start one
# private compositor, launch one scenario at a time, bind each screenshot to
# its exact PID/app-id/window-id, and validate the complete receipt at the end.
# It never starts one compositor per device and never publishes partial Iced
# evidence into the public documentation tree. By default the nested Niri runs
# inside a private virtual KWin host, so the operator's desktop is untouched;
# visible compositor mode is rejected by the acceptance path.
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
if [ "${TM_CAPTURE_SUPERVISED:-0}" != "1" ] \
    || [ "${TM_CAPTURE_SUPERVISOR_TOKEN:-}" != "${TM_CAPTURE_RUN_UUID:-}" ]; then
    command -v python3 >/dev/null 2>&1 \
        || { printf 'capture requires the supervisor interpreter\n' >&2; exit 2; }
    command -v timeout >/dev/null 2>&1 \
        || { printf 'capture requires timeout for supervisor lifetime bounding\n' >&2; exit 2; }
    exec timeout --kill-after=10s 30m python3 "$REPO/scripts/capture_supervisor.py" \
        --repo-root "$REPO" --frontend iced -- bash "$0" "$@"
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
        || { printf 'background Iced capture requires dbus-run-session\n' >&2; exit 2; }
    private_session_config="$(cd "$(dirname "$0")" && pwd)/private-session.conf"
    TM_CAPTURE_PRIVATE_DBUS=1 exec dbus-run-session \
        --config-file="$private_session_config" -- bash "$0" "$@"
fi

cd "$REPO"
eval "$(scripts/agent-workdir.sh enter iced-capture-matrix)"
export RUSTC_WRAPPER=

APP="$CAPTURE_RUN_ROOT/bin/taskforest-i"
EVIDENCE_ROOT="$REPO/target/iced-evidence"
CANONICAL_MATRIX="$REPO/scripts/capture_iced_scenarios.tsv"
RUN_STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
GIT_HEAD="$(git rev-parse --short=12 HEAD 2>/dev/null || printf 'no-git')"
if [ -n "$(git status --porcelain 2>/dev/null)" ]; then
  WORKTREE_STATE=dirty
else
  WORKTREE_STATE=clean
fi
RUN_ID="$CAPTURE_RUN_UUID"
RUN_DIR="$CAPTURE_RUN_ROOT"
RUN_RELATIVE="${RUN_DIR#"$REPO/"}"
# Keep Niri's IPC and Wayland socket paths below Linux's sockaddr_un limit even
# when the checkout itself lives under a long mounted workspace path.
RUNTIME_DIR="$CAPTURE_RUNTIME_ROOT/niri"
CONF="$RUN_DIR/config.kdl"
METADATA="$RUN_DIR/iced-capture-metadata.txt"
SOURCE_MANIFEST="$RUN_DIR/iced-source-manifest.sha256"
NIRI_OUTPUTS="$RUN_DIR/niri-outputs.json"
MANIFEST="$RUN_DIR/iced-capture-manifest.tsv"
MATRIX_RECEIPT="$RUN_DIR/iced-capture-validation.json"
VALIDATOR_MATRIX="$RUN_DIR/iced-capture-matrix-validator.tsv"
VALIDATOR_MANIFEST="$RUN_DIR/iced-capture-manifest-validator.tsv"
APPEARANCE_RECEIPT="$RUN_DIR/appearance.tsv"
HOST_XDG="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
HOST_DISPLAY="$HOST_XDG/${WAYLAND_DISPLAY:-wayland-0}"
APP_ID="io.github.YellowWhiteBlackCat.TaskForestI"
CAPTURE_NIRI_BACKGROUND="${TM_CAPTURE_NIRI_BACKGROUND:-1}"
NIRI_PID=""
NIRI_PGID=""
APP_PID=""
APP_PGID=""
KWIN_PID=""
KWIN_PGID=""
KWIN_RUNTIME=""
KWIN_ROOT=""
KWIN_SOCKET=""
KWIN_DISPLAY=""
KWIN_RECEIVER_PID=""
NIRI_PARENT_WAYLAND="$HOST_DISPLAY"

mkdir -p "$RUN_DIR" "$RUNTIME_DIR/config" "$RUNTIME_DIR/data" \
  "$RUNTIME_DIR/cache" "$RUNTIME_DIR/state" "$RUN_DIR/bin"
chmod 700 "$RUNTIME_DIR"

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
  terminate_owned "$APP_PID" "$APP_PGID"
  terminate_owned "$NIRI_PID" "$NIRI_PGID"
  terminate_owned "$KWIN_RECEIVER_PID" ""
  terminate_owned "$KWIN_PID" "$KWIN_PGID"
  if [ -n "$KWIN_ROOT" ] && [ -d "$KWIN_ROOT" ]; then
    case "$KWIN_ROOT" in
      "$CAPTURE_RUNTIME_ROOT/kwin") rm -rf -- "$KWIN_ROOT" ;;
      *) printf 'cleanup refused unexpected KWin root: %s\n' "$KWIN_ROOT" >&2 ;;
    esac
  fi
  if [ -d "$RUNTIME_DIR" ]; then
    rm -rf -- "$RUNTIME_DIR"
  fi
  if [ -n "${TASKMGR_AGENT_LEASE:-}" ] && [ -d "$TASKMGR_AGENT_LEASE" ]; then
    rm -rf -- "$TASKMGR_AGENT_LEASE"
  fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

mkdir -p "$RUNTIME_DIR" "$RUN_DIR/bin"
chmod 700 "$RUNTIME_DIR"

for command in cargo file git jq niri qdbus6 rustc sha256sum setsid stat timeout; do
  command -v "$command" >/dev/null 2>&1 || {
    printf 'required capture command is unavailable: %s\n' "$command" >&2
    exit 2
  }
done
case "$CAPTURE_NIRI_BACKGROUND" in
  1) ;;
  0) printf 'visible Iced capture is disabled; use the private background route\n' >&2; exit 2 ;;
  *)
    printf 'TM_CAPTURE_NIRI_BACKGROUND must be 1: %s\n' \
      "$CAPTURE_NIRI_BACKGROUND" >&2
    exit 2
    ;;
esac
if [ "$CAPTURE_NIRI_BACKGROUND" -eq 1 ] \
  && ! command -v kwin_wayland >/dev/null 2>&1; then
  printf 'background Iced capture requires kwin_wayland --virtual; visible mode is disabled\n' >&2
  exit 2
fi
if [ "$CAPTURE_NIRI_BACKGROUND" -eq 1 ]; then
  case "${DBUS_SESSION_BUS_ADDRESS:-}" in
    unix:path=/tmp/dbus-*,guid=*) ;;
    *)
      printf 'background Iced capture requires the private-session D-Bus address\n' >&2
      exit 2
      ;;
  esac
fi
DBUS_ADDRESS_SHA256="$(printf '%s' "${DBUS_SESSION_BUS_ADDRESS:-}" | sha256sum | cut -d' ' -f1)"
case "$DBUS_ADDRESS_SHA256" in
  [0-9a-f][0-9a-f][0-9a-f][0-9a-f]*) ;;
  *) printf 'private D-Bus address hash could not be recorded\n' >&2; exit 2 ;;
esac

MATRIX="$CANONICAL_MATRIX"
CAPTURE_SCOPE=full-matrix
if [ -n "${TM_ICED_CAPTURE_SCENARIOS:-}" ]; then
  MATRIX="$RUN_DIR/capture-scenarios.tsv"
  awk -F '\t' -v list="$TM_ICED_CAPTURE_SCENARIOS" '
    BEGIN {
      count = split(list, names, ",")
      for (i = 1; i <= count; i++) wanted[names[i]] = 1
    }
    NR == 1 || wanted[$1] { print }
  ' "$CANONICAL_MATRIX" >"$MATRIX"
  [ "$(wc -l <"$MATRIX")" -gt 1 ] || {
    printf 'no Iced scenarios matched TM_ICED_CAPTURE_SCENARIOS=%s\n' \
      "$TM_ICED_CAPTURE_SCENARIOS" >&2
    exit 2
  }
  CAPTURE_SCOPE=targeted
elif [ -n "${TM_ICED_CAPTURE_DEVICES:-}" ]; then
  MATRIX="$RUN_DIR/capture-devices.tsv"
  awk -F '\t' -v list="$TM_ICED_CAPTURE_DEVICES" '
    BEGIN {
      count = split(list, names, ",")
      for (i = 1; i <= count; i++) wanted[names[i]] = 1
    }
    NR == 1 || wanted[$1] || wanted[$2] { print }
  ' "$CANONICAL_MATRIX" >"$MATRIX"
  [ "$(wc -l <"$MATRIX")" -gt 1 ] || {
    printf 'no Iced device scenarios matched TM_ICED_CAPTURE_DEVICES=%s\n' \
      "$TM_ICED_CAPTURE_DEVICES" >&2
    exit 2
  }
  CAPTURE_SCOPE=targeted
elif [ -n "${TM_ICED_CAPTURE_DEVICE:-}" ]; then
  MATRIX="$RUN_DIR/capture-device.tsv"
  awk -F '\t' -v wanted="$TM_ICED_CAPTURE_DEVICE" \
    'NR == 1 || $1 == wanted || $2 == wanted { print }' \
    "$CANONICAL_MATRIX" >"$MATRIX"
  [ "$(wc -l <"$MATRIX")" -gt 1 ] || {
    printf 'unsupported TM_ICED_CAPTURE_DEVICE=%s\n' \
      "$TM_ICED_CAPTURE_DEVICE" >&2
    exit 2
  }
  CAPTURE_SCOPE=targeted
elif [ -n "${TM_ICED_CAPTURE_SOURCE_FAILURE:-}" ]; then
  case "$TM_ICED_CAPTURE_SOURCE_FAILURE" in
    services|startup|users) ;;
    *)
      printf 'unsupported TM_ICED_CAPTURE_SOURCE_FAILURE=%s\n' \
        "$TM_ICED_CAPTURE_SOURCE_FAILURE" >&2
      exit 2
      ;;
  esac
  MATRIX="$RUN_DIR/capture-source-failure.tsv"
  {
    printf 'name\tdevice\twindow_size\tskin\n'
    printf 'source-%s\t%s\t1180x780\tgnome-dark\n' \
      "$TM_ICED_CAPTURE_SOURCE_FAILURE" "$TM_ICED_CAPTURE_SOURCE_FAILURE"
  } >"$MATRIX"
  CAPTURE_SCOPE=targeted-source-failure
fi

git status --short >"$RUN_DIR/git-status.txt"
git diff --binary HEAD >"$RUN_DIR/worktree.diff"
PYTHONDONTWRITEBYTECODE=1 timeout 60s python3 scripts/frontend_source_manifest.py \
  --frontend iced --repo-root "$REPO" --output "$SOURCE_MANIFEST"
SOURCE_MANIFEST_SHA256="$(sha256sum "$SOURCE_MANIFEST" | cut -d' ' -f1)"

MATRIX_COUNT="$(awk -F '\t' 'NR > 1 && $1 != "" { count += 1 } END { print count + 0 }' "$MATRIX")"
[ "$MATRIX_COUNT" -gt 0 ] || {
  printf 'Iced capture matrix is empty: %s\n' "$MATRIX" >&2
  exit 2
}

timeout --kill-after=10s 20m python3 scripts/capture_build.py \
  --repo-root "$REPO" --source "$REPO/target/debug/taskforest-i" \
  --destination "$APP" -- cargo build --locked --quiet \
  -p taskmanager-iced --bin taskforest-i
[ -x "$APP" ] || {
  printf 'Iced binary was not produced: %s\n' "$APP" >&2
  exit 1
}
BINARY_SHA256="$(sha256sum "$APP" | cut -d' ' -f1)"
APP_RELATIVE="${APP#"$REPO/"}"

CAPTURED_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
{
  printf 'run_id=%s\n' "$RUN_ID"
  printf 'run_uuid=%s\n' "$CAPTURE_RUN_UUID"
  printf 'frontend=iced\n'
  printf 'run_root=%s\n' "$RUN_RELATIVE"
  printf 'runtime_root=%s\n' "$CAPTURE_RUNTIME_ROOT"
  printf 'supervisor_pid=%s\n' "${TM_CAPTURE_SUPERVISOR_PID:-}"
  printf 'cgroup_path=%s\n' "${TM_CAPTURE_CGROUP_PATH:-}"
  printf 'captured_at=%s\n' "$CAPTURED_AT"
  printf 'git_head=%s\n' "$GIT_HEAD"
  printf 'worktree=%s\n' "$WORKTREE_STATE"
  printf 'rust=%s\n' "$(rustc -V)"
  printf 'niri=%s\n' "$(niri --version)"
  printf 'binary=%s\n' "$APP_RELATIVE"
  printf 'binary_sha256=%s\n' "$BINARY_SHA256"
  printf 'app_id=%s\n' "$APP_ID"
  printf 'capture_scope=%s\n' "$CAPTURE_SCOPE"
  printf 'matrix=scripts/capture_iced_scenarios.tsv\n'
  printf 'scenario_count=%s\n' "$MATRIX_COUNT"
  printf 'nested_output_logical=%s\n' 'pending'
  printf 'source_scope=iced\n'
  printf 'source_manifest_sha256=%s\n' "$SOURCE_MANIFEST_SHA256"
  if [ "$CAPTURE_NIRI_BACKGROUND" -eq 1 ]; then
    printf 'niri_host=kwin-wayland-virtual\n'
  else
    printf 'niri_host=host-wayland-visible\n'
  fi
  printf 'niri_background=%s\n' "$CAPTURE_NIRI_BACKGROUND"
  printf 'dbus_isolation=private-session\n'
  printf 'dbus_address_sha256=%s\n' "$DBUS_ADDRESS_SHA256"
  printf 'command=bash scripts/capture-iced.sh\n'
} >"$METADATA"
printf 'scenario\tdevice\trequested_window\timage\tmarkers\twindows\taction\tapp_pid\twindow_id\twidth\theight\tbytes\tsha256\tstatus\tappearance\n' >"$MANIFEST"
printf 'scenario\tskin\tappearance\tcontrol\n' >"$APPEARANCE_RECEIPT"

# The explicit appearance dimension. The scenario table's trailing `skin`
# column uses the product's existing `TM_SKIN` token vocabulary
# (`<skin>-<light|dark>`), which this harness passes to the app; the rendered
# frame is read back through its mean luminance so the receipt records what was
# actually painted, not only what was requested, and the requested/rendered
# comparison is the measured `appearance_control` verdict. The matrix validator
# knows only the identity columns, so the harness projects them out for it
# below.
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

  # Niri's nested winit backend is a host window. Put that backend inside a
  # private virtual KWin compositor so no capture window can steal focus or
  # paint over the operator's current desktop.
  # Keep the socket path below Linux's sockaddr_un limit even when the
  # checkout itself lives under a long mounted workspace path.
  KWIN_ROOT="$CAPTURE_RUNTIME_ROOT/kwin"
  KWIN_RUNTIME="$KWIN_ROOT/runtime"
  KWIN_SOCKET="wayland-${CAPTURE_RUN_UUID%%-*}"
  mkdir -p "$KWIN_ROOT/config" "$KWIN_ROOT/data" "$KWIN_ROOT/cache" \
    "$KWIN_ROOT/state" "$KWIN_RUNTIME"
  KWIN_DISPLAY="$KWIN_RUNTIME/$KWIN_SOCKET"
  chmod 700 "$KWIN_RUNTIME"
  local kwin_log="$RUN_DIR/kwin-wayland.log"
  XDG_RUNTIME_DIR="$KWIN_RUNTIME" XDG_CONFIG_HOME="$KWIN_ROOT/config" \
    XDG_DATA_HOME="$KWIN_ROOT/data" XDG_CACHE_HOME="$KWIN_ROOT/cache" \
    XDG_STATE_HOME="$KWIN_ROOT/state" WAYLAND_DISPLAY= DISPLAY= \
    LIBGL_ALWAYS_SOFTWARE=1 QT_QPA_PLATFORM=wayland \
    setsid timeout --foreground --kill-after=10s 20m \
    kwin_wayland --virtual --socket="$KWIN_SOCKET" --width=1920 --height=1080 \
      --scale=1 --no-global-shortcuts --no-lockscreen \
      &>"$kwin_log" & KWIN_PID=$!
  KWIN_PGID=""
  local i
  for i in $(seq 1 40); do
    KWIN_PGID="$(process_group "$KWIN_PID")"
    [ "$KWIN_PGID" = "$KWIN_PID" ] && break
    sleep 0.1
  done
  if [ "$KWIN_PGID" != "$KWIN_PID" ]; then
    printf 'virtual KWin did not obtain a private process group; evidence retained at %s\n' \
      "$RUN_DIR" >&2
    return 1
  fi
  for i in $(seq 1 40); do
    [ -S "$KWIN_DISPLAY" ] && break
    sleep 0.2
  done
  if ! kill -0 "$KWIN_PID" 2>/dev/null || [ ! -S "$KWIN_DISPLAY" ]; then
    printf 'virtual KWin did not start; tail of log:\n' >&2
    tail -20 "$kwin_log" >&2
    return 1
  fi

  NIRI_PARENT_WAYLAND="$KWIN_DISPLAY"
  printf 'background capture host: kwin-wayland --virtual (%s)\n' "$KWIN_DISPLAY"
}

start_capture_host || exit 1

XDG_RUNTIME_DIR="$RUNTIME_DIR" XDG_CONFIG_HOME="$RUNTIME_DIR/config" \
  XDG_DATA_HOME="$RUNTIME_DIR/data" XDG_CACHE_HOME="$RUNTIME_DIR/cache" \
  XDG_STATE_HOME="$RUNTIME_DIR/state" WAYLAND_DISPLAY="$NIRI_PARENT_WAYLAND" \
  LIBGL_ALWAYS_SOFTWARE=1 RUST_LOG=niri=info \
  setsid timeout --foreground --kill-after=10s 20m niri --config "$CONF" \
  >"$RUN_DIR/niri.log" 2>&1 &
NIRI_PID=$!
for _ in $(seq 1 40); do
  observed_group="$(process_group "$NIRI_PID")"
  if [ "$observed_group" = "$NIRI_PID" ]; then
    NIRI_PGID="$observed_group"
    break
  fi
  kill -0 "$NIRI_PID" 2>/dev/null || break
  sleep 0.05
done
[ "$NIRI_PGID" = "$NIRI_PID" ] || {
  printf 'nested Niri did not obtain a private process group\n' >&2
  exit 1
}

SOCK=""
IPC=""
for _ in $(seq 1 60); do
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
  if [ -n "$SOCK" ] && [ -S "$RUNTIME_DIR/$SOCK" ] && [ -n "$IPC" ]; then
    break
  fi
  sleep 0.2
done
if ! kill -0 "$NIRI_PID" 2>/dev/null || [ -z "$SOCK" ] || [ -z "$IPC" ]; then
  tail -20 "$RUN_DIR/niri.log" >&2
  exit 1
fi

maximize_nested_niri_host() {
  [ "$CAPTURE_NIRI_BACKGROUND" -eq 1 ] || return 0
  local kwin_script="$RUN_DIR/maximize-niri-host.js"
  local kwin_receipt="$RUN_DIR/maximize-niri-host.txt"
  local kwin_ready="$RUN_DIR/maximize-niri-host.ready"
  local script_id=""
  local script_loaded="false"
  cat >"$kwin_script" <<'JS'
try {
    var windows = workspace.stackingOrder;
    var selected = null;
    var normalCount = 0;
    for (var i = 0; i < windows.length; i++) {
        if (windows[i].normalWindow) {
            normalCount += 1;
            if (selected === null) selected = windows[i];
        }
    }
    if (selected !== null) {
        selected.setMaximize(true, true);
        callDBus("io.github.YellowWhiteBlackCat.TaskForest.CaptureReceipt", "/Capture",
            "io.github.YellowWhiteBlackCat.CaptureReceipt", "publish",
            "TASKFOREST_WINDOW status=maximize-requested caption=" + selected.caption +
                " normal=" + selected.normalWindow + " windows=" + windows.length +
                " normal_count=" + normalCount + " width=" + selected.width +
                " height=" + selected.height);
    } else {
        callDBus("io.github.YellowWhiteBlackCat.TaskForest.CaptureReceipt", "/Capture",
            "io.github.YellowWhiteBlackCat.CaptureReceipt", "publish",
            "TASKFOREST_WINDOW status=not-found windows=" + windows.length +
                " normal_count=" + normalCount + " width=0 height=0");
    }
} catch (error) {
    callDBus("io.github.YellowWhiteBlackCat.TaskForest.CaptureReceipt", "/Capture",
        "io.github.YellowWhiteBlackCat.CaptureReceipt", "publish",
        "TASKFOREST_WINDOW status=error reason=" + String(error).replace(/[ \\t]+/g, "_") +
            " width=0 height=0");
}
JS
  for _ in $(seq 1 40); do
    if qdbus6 org.kde.KWin /Scripting >"$RUN_DIR/kwin-scripting-interface.txt" 2>&1; then
      break
    fi
    sleep 0.1
  done
  if ! qdbus6 org.kde.KWin /Scripting >"$RUN_DIR/kwin-scripting-interface.txt" 2>&1; then
    printf 'private KWin scripting D-Bus interface did not become ready\n' >&2
    return 1
  fi
  rm -f "$kwin_receipt" "$kwin_ready"
  timeout --kill-after=3s 10s python3 "$REPO/scripts/receive_kwin_window_receipt.py" \
    "$kwin_receipt" "$kwin_ready" >"$RUN_DIR/kwin-receiver.out" \
    2>"$RUN_DIR/kwin-receiver.err" &
  KWIN_RECEIVER_PID=$!
  for _ in $(seq 1 40); do
    [ -f "$kwin_ready" ] && break
    sleep 0.1
  done
  if [ ! -f "$kwin_ready" ]; then
    printf 'private KWin host-window receipt receiver did not start\n' >&2
    return 1
  fi
  qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting.loadScript \
    "$kwin_script" "taskforest-capture-maximize-niri" \
    >"$RUN_DIR/kwin-script-load.out" 2>"$RUN_DIR/kwin-script-load.err" || true
  script_id="$(tr -d '[:space:]' <"$RUN_DIR/kwin-script-load.out")"
  script_loaded="$(qdbus6 org.kde.KWin /Scripting \
    org.kde.kwin.Scripting.isScriptLoaded taskforest-capture-maximize-niri \
    2>/dev/null || printf 'false')"
  if [ -z "$script_id" ] || [ "$script_loaded" != "true" ]; then
    printf 'private KWin did not load its nested Niri maximize script\n' >&2
    return 1
  fi
  qdbus6 org.kde.KWin "/Scripting/Script${script_id}" \
    >"$RUN_DIR/kwin-script-introspection.txt" \
    2>"$RUN_DIR/kwin-script-introspection.err" || true
  if ! qdbus6 org.kde.KWin "/Scripting/Script${script_id}" \
    org.kde.kwin.Script.run >"$RUN_DIR/kwin-script-run.out" \
    2>"$RUN_DIR/kwin-script-run.err"; then
    printf 'private KWin could not maximize its nested Niri host window\n' >&2
    cat "$RUN_DIR/kwin-script-run.out" >&2
    return 1
  fi
  if ! wait "$KWIN_RECEIVER_PID"; then
    KWIN_RECEIVER_PID=""
    printf 'private KWin did not report the nested Niri host window\n' >&2
    cat "$RUN_DIR/kwin-receiver.err" >&2
    exit 1
  fi
  KWIN_RECEIVER_PID=""
  if ! grep -Eq '^TASKFOREST_WINDOW status=maximize-requested .+ width=[1-9][0-9]* height=[1-9][0-9]*$' \
    "$kwin_receipt"; then
    printf 'private KWin returned an invalid nested Niri host-window receipt\n' >&2
    cat "$kwin_receipt" >&2
    exit 1
  fi
  printf 'kwin_maximize_script_id=%s\n' "$script_id" >>"$METADATA"
  cp "$kwin_receipt" "$RUN_DIR/kwin-niri-host-window.txt"
}

maximize_nested_niri_host || exit 1

NIRI_OUTPUTS_TMP="$RUN_DIR/niri-outputs.json.tmp"
OUTPUT_READY=0
for _ in $(seq 1 30); do
  if NIRI_SOCKET="$IPC" timeout 1s niri msg -j outputs >"$NIRI_OUTPUTS_TMP" 2>/dev/null \
    && jq -e '((type == "object" and (.winit | type == "object") and .winit.name == "winit" and .winit.logical.scale == 1) or (type == "array" and length == 1 and .[0].name == "winit" and .[0].logical.scale == 1))' \
      "$NIRI_OUTPUTS_TMP" >/dev/null 2>&1; then
    mv "$NIRI_OUTPUTS_TMP" "$NIRI_OUTPUTS"
    OUTPUT_READY=1
    break
  fi
  sleep 0.5
done
[ "$OUTPUT_READY" -eq 1 ] || {
  printf 'nested Niri output receipt failed; evidence retained at %s\n' "$RUN_DIR" >&2
  exit 1
}
if [ -n "$KWIN_RECEIVER_PID" ]; then
  if ! wait "$KWIN_RECEIVER_PID"; then
    KWIN_RECEIVER_PID=""
    printf 'private KWin did not report the nested Niri host window\n' >&2
    cat "$RUN_DIR/kwin-receiver.err" >&2
    cat "$RUN_DIR/kwin-script-run.err" >&2
    exit 1
  fi
  KWIN_RECEIVER_PID=""
  if ! grep -Eq '^TASKFOREST_WINDOW .+ width=[1-9][0-9]* height=[1-9][0-9]*$' \
    "$RUN_DIR/maximize-niri-host.txt"; then
    printf 'private KWin returned an invalid nested Niri host-window receipt\n' >&2
    cat "$RUN_DIR/maximize-niri-host.txt" >&2
    exit 1
  fi
fi
NIRI_OUTPUT_LOGICAL="$(jq -r 'if type == "object" then .winit.logical else .[0].logical end as $logical | if ($logical.width and $logical.height) then "\($logical.width)x\($logical.height)" else empty end' "$NIRI_OUTPUTS")"
[ -n "$NIRI_OUTPUT_LOGICAL" ] || {
  printf 'nested Niri output has no logical dimensions\n' >&2
  exit 1
}
NIRI_OUTPUT_WIDTH="$(jq -r 'if type == "object" then .winit.logical.width else .[0].logical.width end' "$NIRI_OUTPUTS")"
NIRI_OUTPUT_HEIGHT="$(jq -r 'if type == "object" then .winit.logical.height else .[0].logical.height end' "$NIRI_OUTPUTS")"
if [ "$NIRI_OUTPUT_WIDTH" -lt 1600 ] || [ "$NIRI_OUTPUT_HEIGHT" -lt 900 ]; then
  printf 'private nested Niri output is undersized: %sx%s (need at least 1600x900)\n' \
    "$NIRI_OUTPUT_WIDTH" "$NIRI_OUTPUT_HEIGHT" >&2
  cat "$NIRI_OUTPUTS" >&2
  tail -40 "$RUN_DIR/kwin-wayland.log" >&2
  exit 1
fi
sed -i "s/^nested_output_logical=.*/nested_output_logical=$NIRI_OUTPUT_LOGICAL/" "$METADATA"

capture_one() {
  local name="$1" device="$2" window_size="$3" skin="$4"
  # A "-zh" or "-zh-compact" scenario-name suffix renders the localized surface (ICED-002
  # geometry evidence): the launch reads XDG_CONFIG_HOME/taskmanager/config.json
  # (JSON, serde), whose shared language token is "en"/"zh".
  local locale=""
  case "$name" in
  *-zh|*-zh-compact) locale="zh" ;;
  esac
  local scenario_dir="$RUN_DIR/$name"
  local log="$scenario_dir/app.log"
  local markers="$scenario_dir/markers.log"
  local windows="$scenario_dir/window.json"
  local windows_tmp="$scenario_dir/window.json.tmp"
  local windows_error="$scenario_dir/window.err"
  local action="$scenario_dir/action.log"
  local image="$scenario_dir/image.png"
  local config_home="$RUNTIME_DIR/config-$name"
  local data_home="$RUNTIME_DIR/data-$name"
  local cache_home="$RUNTIME_DIR/cache-$name"
  local state_home="$RUNTIME_DIR/state-$name"
  local window_id="" window_ready=0 marker_ready=0 action_status=failed
  local width=0 height=0 bytes=0 hash=- rendered=unknown control=unknown
  local stable_bytes="" current_bytes=0
  local page=performance
  case "$device" in
  applications|services|startup|users|system|app-history) page="$device" ;;
  users-session-confirmation) page=users ;;
  process-context-menu|tooltip-overlay|feedback-overlay) page=applications ;;
  cpu-facts) page=performance ;;
  application-history-replay) page=app-history ;;
  system-hardware|system-dashboard|history-60m|sensor-center|storage-health) page=system ;;
  service-details|service-details-logs|services-search-highlight) page=services ;;
  process-selection|saved-view-presets) page=applications ;;
  apps-container-group) page=applications ;;
process-details|process-properties-performance|process-insights|process-command|process-affinity|process-end-confirm|process-force-kill|process-tree-confirm|process-batch-confirm|apps-search-highlight|process-memory-pss-swap|process-network-details|process-gpu-details|process-resource-limits|process-isolation|apps-group-expanded|apps-container-group|apps-zero-gray|apps-identity-matrix|tooltip-overlay|keyboard-focus|vertical-nav) page=applications ;;
  startup-impact|startup-failure-evidence|startup-boot-markers) page=startup ;;
  about|settings|containers|alerts|first-run|run-task|disk-smart|smart-self-test-confirm|system-about|active-alert|alert-rules-manager|telemetry-paused|sidebar-hidden|diagnostic-preview|diagnostic-failure|smart-missing-tool|smart-permission|partition-disk-usage|partition-live-usage|gpu-engine-inventory|intel-gpu-telemetry|settings-zero-gray|settings-switch-focus|history-replay|battery-fan-performance|battery-live-performance|device-hotplug|sidebar-edit|settings-permission-center|event-center) page=performance ;;
  esac
  mkdir -p "$scenario_dir" "$config_home" "$data_home" "$cache_home" "$state_home"
  case "$device" in
    history-replay|application-history-replay)
      mkdir -p "$config_home/taskmanager"
      printf '{"history_persistence":true}\n' >"$config_home/taskmanager/config.json"
      local history_kind=system
      [ "$device" != application-history-replay ] || history_kind=application
      timeout 60s python3 "$REPO/scripts/capture_history_fixtures.py" --directory "$data_home/taskmanager/history" --kind "$history_kind"
      ;;
  esac

  # Two attempts per scenario: the nested-Wayland session occasionally shows
  # late-session resource flakiness (a launch that produces no window and no
  # log, ICED-002 ledger note). Each attempt tears the previous app down and
  # starts clean; the manifest and marker receipts are written exactly once
  # from the final attempt so validation still sees one row per scenario.
  local attempt=0
  while [ "$attempt" -lt 2 ]; do
    attempt=$((attempt + 1))
    if [ "$attempt" -gt 1 ]; then
      printf '  retry %-13s (attempt %d/2)\n' "$name" "$attempt"
    fi
    rm -f "$markers" "$windows" "$windows_tmp" "$windows_error" "$action" "$image"
    terminate_owned "$APP_PID" "$APP_PGID"
    APP_PID=""
    APP_PGID=""
    window_id=""
    window_ready=0
    marker_ready=0
    action_status=failed
    width=0
    height=0
    bytes=0
    hash="-"
    rendered=unknown

    printf '  start %-13s device=%-7s window=%s\n' "$name" "$device" "$window_size"
    XDG_RUNTIME_DIR="$RUNTIME_DIR" XDG_CONFIG_HOME="$config_home" \
      XDG_DATA_HOME="$data_home" XDG_CACHE_HOME="$cache_home" \
    XDG_STATE_HOME="$state_home" \
      WAYLAND_DISPLAY="$SOCK" TM_ICED_CAPTURE_MARKER_FILE="$markers" \
      TM_ICED_CAPTURE_DEVICE="$device" TM_ICED_WINDOW_SIZE="$window_size" \
      TM_ICED_CAPTURE_LOCALE="$locale" TM_SKIN="$skin" \
      LIBGL_ALWAYS_SOFTWARE=1 setsid "$APP" --demo >"$log" 2>&1 &
    APP_PID=$!
    APP_PGID=""
    for _ in $(seq 1 20); do
      APP_PGID="$(process_group "$APP_PID")"
      [ "$APP_PGID" = "$APP_PID" ] && break
      kill -0 "$APP_PID" 2>/dev/null || break
      sleep 0.05
    done

    if [ "$APP_PGID" = "$APP_PID" ]; then
      for _ in $(seq 1 80); do
        if NIRI_SOCKET="$IPC" timeout 3s niri msg -j windows >"$windows_tmp" 2>"$windows_error" \
          && jq -e --arg app "$APP_ID" --arg pid "$APP_PID" \
            'any(.[]; .app_id == $app and ((.pid | tostring) == $pid))' \
            "$windows_tmp" >/dev/null 2>&1; then
          mv "$windows_tmp" "$windows"
          window_id="$(jq -r --arg app "$APP_ID" --arg pid "$APP_PID" \
            '.[] | select(.app_id == $app and ((.pid | tostring) == $pid)) | .id' \
            "$windows" | head -1)"
          window_ready=1
          break
        fi
        sleep 0.25
      done

      for _ in $(seq 1 120); do
        if grep -q "ICED_CAPTURE_MARKER event=frame_ready mode=demo page=$page" "$markers" 2>/dev/null \
          && grep -q "ICED_CAPTURE_MARKER event=target_ready mode=demo page=$page device=$device" "$markers" 2>/dev/null \
          && { [ "$device" != "process-context-menu" ] \
            || grep -Eq '^ICED_CAPTURE_MARKER event=surface_ready mode=demo page=applications surface=process-context-menu pid=[1-9][0-9]* start_token=[1-9][0-9]*$' "$markers" 2>/dev/null; } \
          && { [ "$device" != "tooltip-overlay" ] \
            || grep -q "ICED_CAPTURE_MARKER event=surface_ready mode=demo page=applications surface=tooltip-overlay" "$markers" 2>/dev/null; } \
          && { [ "$device" != "cpu-facts" ] \
            || grep -q "ICED_CAPTURE_MARKER event=cpu_facts_ready mode=demo page=performance device=cpu-facts rail=stats-end core_breakdown=6/8/2 cache_kib=64/64/1024/16384 base_frequency_mhz=2400 core_counts=16/22 virtualization=VT-x core_temperature_c=55/59" "$markers" 2>/dev/null; } \
          && { [ "$page" != "performance" ] \
            || grep -q "ICED_CAPTURE_MARKER event=viewport_ready mode=demo page=performance device=$device " "$markers" 2>/dev/null; }; then
          marker_ready=1
          break
        fi
        kill -0 "$APP_PID" 2>/dev/null || break
        sleep 0.25
      done
      sleep 0.5
    fi

    {
      printf 'app_pid=%s\n' "$APP_PID"
      printf 'window_id=%s\n' "$window_id"
      printf 'requested_window=%s\n' "$window_size"
      printf 'command=niri msg action screenshot-window --id %s --write-to-disk true --path %s\n' \
        "$window_id" "$image"
    } >"$action"

    if [ "$window_ready" -eq 1 ] && [ "$marker_ready" -eq 1 ] \
      && kill -0 "$APP_PID" 2>/dev/null \
      && NIRI_SOCKET="$IPC" timeout 3s niri msg -j windows >"$windows_tmp" 2>"$windows_error" \
      && jq -e --arg app "$APP_ID" --arg pid "$APP_PID" --arg id "$window_id" \
        'any(.[]; .app_id == $app and ((.pid | tostring) == $pid) and ((.id | tostring) == $id))' \
        "$windows_tmp" >/dev/null 2>&1; then
      mv "$windows_tmp" "$windows"
      for _ in $(seq 1 5); do
        rm -f "$image"
        if NIRI_SOCKET="$IPC" timeout 8s niri msg action screenshot-window \
          --id "$window_id" --write-to-disk true --path "$image" >>"$action" 2>&1; then
          action_status=ok
          break
        fi
        sleep 0.25
      done
    fi

    if [ "$action_status" = ok ]; then
      # Niri acknowledges the screenshot action BEFORE the PNG writer has
      # flushed the file: a half-written PNG already carries the header, so
      # "the file is bigger than 5000 bytes" can still race the writer and
      # record a TRUNCATED size — the receipt then contradicts the bytes on
      # disk and the evidence validator rejects the run. Wait for a parseable
      # PNG whose size has STOPPED growing, then take the size and the hash
      # from that same settled file.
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
      bytes="$(stat -c%s "$image" 2>/dev/null || echo 0)"
      if [ "$bytes" -gt 5000 ]; then
        local dimensions
        dimensions="$(file "$image" | sed -nE 's/.*PNG image data, ([0-9]+) x ([0-9]+).*/\1 \2/p')"
        read -r width height <<<"$dimensions"
        if [ -n "$width" ] && [ -n "$height" ]; then
          hash="$(sha256sum "$image" | cut -d' ' -f1)"
          rendered="$(appearance_of "$image")"
        else
          action_status=failed
        fi
      else
        action_status=failed
      fi
    fi

    [ "$action_status" = ok ] && break
  done

  if [ "$action_status" = ok ]; then
    printf '  pass  %-13s %sx%s %s B\n' "$name" "$width" "$height" "$bytes"
  else
    printf '  FAIL  %-13s markers=%s window=%s action=%s (see %s)\n' \
      "$name" "$marker_ready" "$window_ready" "$action_status" "$log" >&2
  fi
  grep 'ICED_CAPTURE_MARKER' "$markers" 2>/dev/null | sed "s/^/$name\t/" \
    >>"$RUN_DIR/iced-capture-markers.log" || true
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$name" "$device" "$window_size" \
    "$name/image.png" "$name/markers.log" "$name/window.json" "$name/action.log" \
    "$APP_PID" "$window_id" "$width" "$height" "$bytes" "$hash" "$action_status" \
    "$rendered" >>"$MANIFEST"
  control="$(appearance_control_of "$skin" "$rendered")"
  printf '%s\t%s\t%s\t%s\n' "$name" "$skin" "$rendered" "$control" \
    >>"$APPEARANCE_RECEIPT"

  terminate_owned "$APP_PID" "$APP_PGID"
  APP_PID=""
  APP_PGID=""
  [ "$action_status" = ok ]
}

: >"$RUN_DIR/iced-capture-markers.log"
FAILURES=0
while IFS=$'\t' read -r name device window_size skin; do
  [ "$name" = name ] && continue
  [ -n "$name" ] || continue
  if ! capture_one "$name" "$device" "$window_size" "$skin"; then
    FAILURES=$((FAILURES + 1))
  fi
done <"$MATRIX"

if [ "$FAILURES" -ne 0 ]; then
  printf 'Iced matrix failed: %s scenario(s); evidence retained at %s\n' \
    "$FAILURES" "$RUN_DIR" >&2
  exit 1
fi

# The validator owns the identity-column contract; the explicit appearance
# dimension stays in the reader-facing manifest.tsv/appearance.tsv and the
# projected copies keep the validator's exact field sets.
cut -f1-3 "$MATRIX" >"$VALIDATOR_MATRIX"
cut -f1-14 "$MANIFEST" >"$VALIDATOR_MANIFEST"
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
# The metadata block is written before the scenarios launch (the run identity is
# fixed up front); append the appearance dimension once the frames exist. Keys
# are unique, so the validator's duplicate-key rejection still holds.
{
  printf 'appearance_requested=%s\n' "$APPEARANCE_REQUESTED"
  printf 'appearance_rendered=%s\n' "$APPEARANCE_RENDERED"
  printf 'appearance_control=%s\n' "$APPEARANCE_CONTROL"
  printf 'appearance_mechanism=iced-demo-config-snapshot-honors-tm-skin\n'
  printf 'appearance_receipt=%s\n' "${APPEARANCE_RECEIPT#"$REPO/"}"
} >>"$METADATA"

# The current canonical matrix has 205 images. visual_content_receipt fully
# decodes each PNG in Python, so the old 120-second budget sized for the former
# 31-image matrix could reject a complete capture. Keep validation finite while
# leaving headroom under the supervisor's 30-minute run bound.
PYTHONDONTWRITEBYTECODE=1 timeout 900s python3 scripts/validate_iced_matrix.py \
  --matrix "$VALIDATOR_MATRIX" \
  --manifest "$VALIDATOR_MANIFEST" \
  --run-dir "$RUN_DIR" \
  --metadata "$METADATA" \
  --source-manifest "$SOURCE_MANIFEST" \
  --niri-outputs "$NIRI_OUTPUTS" \
  --receipt "$MATRIX_RECEIPT" \
  --repo-root "$REPO" \
  --binary "$APP" \
  --current-worktree

if [ "$CAPTURE_SCOPE" = full-matrix ]; then
  PYTHONDONTWRITEBYTECODE=1 timeout --kill-after=5s 30s python3 scripts/capture_publish.py \
    --repo-root "$REPO" --frontend iced --run-root "$RUN_DIR" --run-uuid "$RUN_ID"
else
  printf 'targeted Iced capture accepted locally; durable matrix unchanged. Evidence: %s\n' \
    "$RUN_DIR"
fi
printf 'ICED sequential matrix: PASS -> %s\n' "$RUN_DIR"
