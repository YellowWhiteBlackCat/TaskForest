#!/usr/bin/env bash
# Capture the real Ratatui/Crossterm frame inside Alacritty on nested Niri.
# The default acceptance path mirrors capture-niri.sh: nested Niri is hosted by
# a private virtual KWin framebuffer, so no capture window reaches the user's
# foreground desktop. Niri's screenshot-window action is bound to the exact
# Alacritty PID/app-id/window-id tuple rather than whichever window has focus.
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
CAPTURE_ATTACHED="${TM_TUI_CAPTURE_SESSION_ATTACHED:-0}"
if [ "$CAPTURE_ATTACHED" = "1" ]; then
  if [ "${TM_CAPTURE_SUPERVISED:-0}" != "1" ] \
    || [ "${TM_CAPTURE_SUPERVISOR_TOKEN:-}" != "${TM_CAPTURE_RUN_UUID:-}" ]; then
    printf 'attached TUI capture requires a supervised matrix session\n' >&2
    exit 2
  fi
else
  if [ "${TM_CAPTURE_SUPERVISED:-0}" != "1" ] \
    || [ "${TM_CAPTURE_SUPERVISOR_TOKEN:-}" != "${TM_CAPTURE_RUN_UUID:-}" ]; then
    command -v python3 >/dev/null 2>&1 \
      || { printf 'capture requires the supervisor interpreter\n' >&2; exit 2; }
    command -v timeout >/dev/null 2>&1 \
      || { printf 'capture requires timeout for supervisor lifetime bounding\n' >&2; exit 2; }
    exec timeout --kill-after=10s 30m python3 "$REPO/scripts/capture_supervisor.py" \
      --repo-root "$REPO" --frontend tui -- bash "$0" "$@"
  fi
  unset TM_TUI_CAPTURE_LIVE_SOURCE_MANIFEST
fi
SESSION_RUN_UUID="${TM_CAPTURE_RUN_UUID:-}"
SESSION_RUN_ROOT="${TM_CAPTURE_RUN_ROOT:-}"
CAPTURE_RUNTIME_ROOT="${TM_CAPTURE_RUNTIME_ROOT:-}"
if [ "$CAPTURE_ATTACHED" = "1" ]; then
  CAPTURE_RUN_UUID="${TM_TUI_CAPTURE_ROW_RUN_UUID:-}"
  CAPTURE_RUN_ROOT="${TM_TUI_CAPTURE_ROW_RUN_ROOT:-}"
  if [ -z "$SESSION_RUN_UUID" ] || [ -z "$SESSION_RUN_ROOT" ] \
    || [ -z "$CAPTURE_RUN_UUID" ] || [ -z "$CAPTURE_RUN_ROOT" ] \
    || [ -z "$CAPTURE_RUNTIME_ROOT" ]; then
    printf 'attached capture is missing its matrix session identity\n' >&2
    exit 2
  fi
  case "$SESSION_RUN_ROOT" in
    "$REPO"/target/tui-evidence/sessions/runs/"$SESSION_RUN_UUID") ;;
    *)
      printf 'attached capture session root is not UUID-owned: %s\n' "$SESSION_RUN_ROOT" >&2
      exit 2
      ;;
  esac
  case "$CAPTURE_RUN_ROOT" in
    "$REPO"/target/tui-evidence/runs/"$CAPTURE_RUN_UUID") ;;
    *)
      printf 'attached capture row root is not UUID-owned: %s\n' "$CAPTURE_RUN_ROOT" >&2
      exit 2
      ;;
  esac
  [ -d "$SESSION_RUN_ROOT" ] && [ -d "$CAPTURE_RUN_ROOT" ] || {
    printf 'attached capture run directories are missing\n' >&2
    exit 2
  }
else
  CAPTURE_RUN_UUID="$SESSION_RUN_UUID"
  CAPTURE_RUN_ROOT="$SESSION_RUN_ROOT"
  if [ -z "$CAPTURE_RUN_UUID" ] || [ -z "$CAPTURE_RUN_ROOT" ] || [ -z "$CAPTURE_RUNTIME_ROOT" ]; then
    printf 'capture must be started by the private supervisor\n' >&2
    exit 2
  fi
fi

if [ "${TM_CAPTURE_NIRI_BACKGROUND:-1}" = "1" ] \
  && [ "${TM_CAPTURE_PRIVATE_DBUS:-0}" != "1" ]; then
  if [ "$CAPTURE_ATTACHED" = "1" ]; then
    printf 'attached TUI capture requires the session private D-Bus\n' >&2
    exit 2
  fi
  command -v dbus-run-session >/dev/null 2>&1 \
    || { printf 'background TUI capture requires dbus-run-session\n' >&2; exit 2; }
  private_session_config="$(cd "$(dirname "$0")" && pwd)/private-session.conf"
  TM_CAPTURE_PRIVATE_DBUS=1 exec dbus-run-session \
    --config-file="$private_session_config" -- bash "$0" "$@"
fi

cd "$REPO"
if [ "$CAPTURE_ATTACHED" != "1" ]; then
  eval "$(scripts/agent-workdir.sh enter tui-capture)"
fi
# The shared sccache socket exceeds Linux SUN_LEN for this repository path;
# keep Cargo on the shared target but use rustc directly for this bounded run.
export RUSTC_WRAPPER=
# ADR-066: the TUI product binary is taskmanager-nsh-tui's taskforest-nt target.
APP="$CAPTURE_RUN_ROOT/bin/taskforest-nt"
OUT="$REPO/target/tui-evidence/latest"
EVIDENCE_ROOT="$REPO/target/tui-evidence"
APP_ID="taskforest-nt"
CAPTURE_PREBUILT_BINARY="${TM_TUI_CAPTURE_PREBUILT_BINARY:-}"
source "$REPO/scripts/capture_tui_terminal_env.sh"
CAPTURE_PAGE="${TM_TUI_CAPTURE_PAGE:-performance}"
CAPTURE_DEVICE="${TM_TUI_CAPTURE_DEVICE:-}"
CAPTURE_SCENE="${TM_TUI_CAPTURE_SCENE:-}"
CAPTURE_MATRIX_ROW="${TM_TUI_CAPTURE_MATRIX_ROW:-<manual>}"
CAPTURE_COLUMNS="${TM_TUI_CAPTURE_COLUMNS:-120}"
CAPTURE_LINES="${TM_TUI_CAPTURE_LINES:-36}"
CAPTURE_FONT_SIZE="${TM_TUI_CAPTURE_FONT_SIZE:-13}"
CAPTURE_SKIN="${TM_TUI_CAPTURE_SKIN:-gnome-dark}"
CAPTURE_NIRI_BACKGROUND="${TM_CAPTURE_NIRI_BACKGROUND:-1}"
if ! [[ "$CAPTURE_COLUMNS" =~ ^[0-9]+$ ]] || [ "$CAPTURE_COLUMNS" -lt 54 ]; then
  printf 'TM_TUI_CAPTURE_COLUMNS must be an integer >= 54\n' >&2
  exit 2
fi
if ! [[ "$CAPTURE_LINES" =~ ^[0-9]+$ ]] || [ "$CAPTURE_LINES" -lt 16 ]; then
  printf 'TM_TUI_CAPTURE_LINES must be an integer >= 16\n' >&2
  exit 2
fi
if ! [[ "$CAPTURE_FONT_SIZE" =~ ^[0-9]+$ ]] || [ "$CAPTURE_FONT_SIZE" -lt 8 ] || [ "$CAPTURE_FONT_SIZE" -gt 30 ]; then
  printf 'TM_TUI_CAPTURE_FONT_SIZE must be an integer from 8 to 30\n' >&2
  exit 2
fi
# The appearance dimension reuses the product's existing `TM_SKIN` token
# vocabulary (`<skin>-<light|dark>`). The TUI demo boot resolves it through the
# shared `TM_SKIN` override (dark GNOME default when unset), and the rendered
# frame is read back to record what was actually painted. The canonical
# like-for-like pair, matching the Bevy/Iced performance pairs, is the same
# `TM_TUI_CAPTURE_PAGE=performance` frame captured with
# `TM_TUI_CAPTURE_SKIN=gnome-dark` (default) and `gnome-light`.
case "$CAPTURE_SKIN" in
  gnome-light|gnome-dark|gnome-eyeforest|gnome-eye-forest|\
  kde-light|kde-dark|kde-eyeforest|kde-eye-forest|\
  windows-light|windows-dark|windows-eyeforest|windows-eye-forest|\
  macos-light|macos-dark|macos-eyeforest|macos-eye-forest) ;;
  *)
    printf 'unsupported TM_TUI_CAPTURE_SKIN=%s (expected a TM_SKIN token like gnome-dark)\n' \
      "$CAPTURE_SKIN" >&2
    exit 2
    ;;
esac
case "$CAPTURE_DEVICE" in
  ""|cpu|memory|disk|network|gpu|battery|fan) ;;
  *)
    printf 'unsupported TM_TUI_CAPTURE_DEVICE=%s\n' "$CAPTURE_DEVICE" >&2
    exit 2
    ;;
esac
case "$CAPTURE_SCENE" in
  "") ;;
  keyboard-help|keyboard-help-end) CAPTURE_PAGE=performance ;;
  system-npu|system-hardware|system-dashboard|history-60m) CAPTURE_PAGE=system ;;
  process-selection|process-context-menu|feedback-overlay|process-force-kill|process-tree-confirm|process-batch-confirm|process-properties-performance|process-memory-pss-swap|process-network-details|process-gpu-details|process-resource-limits|process-isolation|apps-search-highlight|apps-group-expanded|apps-container-group|apps-zero-gray|apps-empty|apps-identity-matrix|keyboard-focus|vertical-nav) CAPTURE_PAGE=applications ;;
  users-session-confirmation) CAPTURE_PAGE=users ;;
  startup-impact|startup-failure-evidence|startup-boot-markers) CAPTURE_PAGE=startup ;;
  services-search-highlight|service-details-logs) CAPTURE_PAGE=services ;;
  application-history-replay) CAPTURE_PAGE=app-history ;;
  smart-self-test-confirm|about|system-about|storage-health|sensor-center|active-alert|alert-rules-manager|telemetry-paused|diagnostic-preview|diagnostic-failure|smart-missing-tool|smart-permission|smart-wear-critical|partition-disk-usage|partition-live-usage|gpu-engine-inventory|intel-gpu-telemetry|settings-zero-gray|settings-switch-focus|first-run|event-center|health-review-events|settings-permission-center|saved-view-presets|sidebar-edit|history-replay|battery-fan-performance|battery-live-performance|device-hotplug) CAPTURE_PAGE=performance ;;
  *)
    printf 'unsupported TM_TUI_CAPTURE_SCENE=%s\n' "$CAPTURE_SCENE" >&2
    exit 2
    ;;
esac
case "$CAPTURE_PAGE" in
  performance|applications|services|system|startup|users|app-history) ;;
  *)
    printf 'unsupported TM_TUI_CAPTURE_PAGE=%s\n' "$CAPTURE_PAGE" >&2
    exit 2
    ;;
esac
RUN_STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
if [ "$CAPTURE_ATTACHED" = "1" ]; then
  GIT_HEAD="${TM_TUI_CAPTURE_SESSION_GIT_HEAD:?attached capture needs session git head}"
  WORKTREE_STATE="${TM_TUI_CAPTURE_SESSION_WORKTREE:?attached capture needs session worktree state}"
  CAPTURE_SESSION_UUID="$SESSION_RUN_UUID"
  CAPTURE_SESSION_ROOT="${SESSION_RUN_ROOT#"$REPO/"}"
  SESSION_SOURCE_MANIFEST="${TM_TUI_CAPTURE_SESSION_SOURCE_MANIFEST:?attached capture needs session source manifest}"
  SESSION_SOURCE_MANIFEST_SHA256="${TM_TUI_CAPTURE_SESSION_SOURCE_MANIFEST_SHA256:?attached capture needs session source manifest hash}"
  SESSION_BINARY="${TM_TUI_CAPTURE_SESSION_BINARY:?attached capture needs session binary}"
  SESSION_BINARY_SHA256="${TM_TUI_CAPTURE_SESSION_BINARY_SHA256:?attached capture needs session binary hash}"
  SESSION_BINARY_SOURCE="${TM_TUI_CAPTURE_SESSION_BINARY_SOURCE:?attached capture needs session binary source}"
  SESSION_BINARY_PROVISION="${TM_TUI_CAPTURE_SESSION_BINARY_PROVISION:?attached capture needs session binary provision}"
  SESSION_RUST_VERSION="${TM_TUI_CAPTURE_SESSION_RUST_VERSION:?attached capture needs session rust version}"
  SESSION_NIRI_VERSION="${TM_TUI_CAPTURE_SESSION_NIRI_VERSION:?attached capture needs session niri version}"
  SESSION_TERMINAL_VERSION="${TM_TUI_CAPTURE_SESSION_TERMINAL_VERSION:?attached capture needs session terminal version}"
  SESSION_NIRI_RUNTIME_DIR="${TM_TUI_CAPTURE_SESSION_NIRI_RUNTIME_DIR:?attached capture needs session niri runtime}"
  SESSION_NIRI_SOCKET="${TM_TUI_CAPTURE_SESSION_NIRI_SOCKET:?attached capture needs session niri socket}"
  SESSION_NIRI_IPC="${TM_TUI_CAPTURE_SESSION_NIRI_IPC:?attached capture needs session niri IPC}"
else
  GIT_HEAD="$(git -C "$REPO" rev-parse --short=12 HEAD 2>/dev/null || printf 'no-git')"
  if [ -n "$(git -C "$REPO" status --porcelain 2>/dev/null)" ]; then
    WORKTREE_STATE=dirty
  else
    WORKTREE_STATE=clean
  fi
  CAPTURE_SESSION_UUID=""
  CAPTURE_SESSION_ROOT=""
fi
RUN_ID="$CAPTURE_RUN_UUID"
RUN_DIR="$CAPTURE_RUN_ROOT"
RUN_RELATIVE="${RUN_DIR#"$REPO/"}"
CONF="$RUN_DIR/config.kdl"
MARKERS="$RUN_DIR/tui-capture-markers.log"
METADATA="$RUN_DIR/tui-capture-metadata.txt"
MANIFEST="$RUN_DIR/tui-capture-manifest.tsv"
RECEIPT="$RUN_DIR/tui-capture-validation.json"
IMAGE="$RUN_DIR/tui-mvp.png"
SOURCE_MANIFEST="$RUN_DIR/tui-source-manifest.sha256"
HOST_XDG="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
HOST_DISPLAY="$HOST_XDG/${WAYLAND_DISPLAY:-wayland-0}"
NIRI_PARENT_WAYLAND="$HOST_DISPLAY"
NIRI_PID=""
NIRI_PGID=""
ALACRITTY_PID=""
ALACRITTY_PGID=""
WINDOW_PID=""
WINDOW_PGID=""
KWIN_PID=""
KWIN_PGID=""
KWIN_RUNTIME=""
KWIN_ROOT=""
KWIN_SOCKET=""
KWIN_DISPLAY=""
ROW_XDG_ROOT=""
XDG_CONFIG_DIR=""
XDG_DATA_DIR=""
XDG_CACHE_DIR=""
XDG_STATE_DIR=""

REQUIRED_CAPTURE_COMMANDS=(cargo chmod cp env file git jq niri ps rustc sha256sum setsid stat timeout)
if [ "$CAPTURE_SCENE" = "health-review-events" ]; then
  REQUIRED_CAPTURE_COMMANDS+=(tesseract)
elif [ "$CAPTURE_SCENE" = "apps-empty" ]; then
  REQUIRED_CAPTURE_COMMANDS+=(tesseract)
fi
for command in "${REQUIRED_CAPTURE_COMMANDS[@]}"; do
  if ! command -v "$command" >/dev/null 2>&1; then
    printf 'required capture command is unavailable: %s\n' "$command" >&2
    exit 2
  fi
done

if [ "$CAPTURE_TERMINAL_SCENARIO" != "<manual>" ]; then
  PYTHONDONTWRITEBYTECODE=1 timeout 15s python3 \
    "$REPO/scripts/capture_tui_terminal_profiles.py" \
    --check-environment "$CAPTURE_TERMINAL_SCENARIO"
fi
if [ "$CAPTURE_ATTACHED" != "1" ]; then
  PYTHONDONTWRITEBYTECODE=1 timeout 30s python3 \
    "$REPO/scripts/capture_tui_terminal_profiles.py" --self-test
  PYTHONDONTWRITEBYTECODE=1 timeout 30s python3 \
    "$REPO/scripts/validate_tui_evidence.py" --self-test
  if [ "$CAPTURE_SCENE" = "health-review-events" ]; then
    PYTHONDONTWRITEBYTECODE=1 timeout 15s python3 \
      "$REPO/scripts/validate_tui_health_review_events.py" --self-test
  elif [ "$CAPTURE_SCENE" = "apps-empty" ]; then
    PYTHONDONTWRITEBYTECODE=1 timeout 15s python3 \
      "$REPO/scripts/validate_tui_apps_empty.py" --self-test
  fi
fi

# Read the rendered frame's mean luminance so the receipt records what was
# actually painted, not only the requested `TM_SKIN` token. `identify` is the
# same optional ImageMagick tool the GPUI contact sheet already uses; when it
# is absent the appearance is reported as `unknown` rather than guessed.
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

# The measured verdict for the frame: `honored` when the readback agrees with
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
case "$CAPTURE_NIRI_BACKGROUND" in
  1) ;;
  0) printf 'visible TUI capture is disabled; use the private background route\n' >&2; exit 2 ;;
  *)
    printf 'TM_CAPTURE_NIRI_BACKGROUND must be 1: %s\n' \
      "$CAPTURE_NIRI_BACKGROUND" >&2
    exit 2
    ;;
esac
if [ "$CAPTURE_NIRI_BACKGROUND" -eq 1 ] \
  && ! command -v kwin_wayland >/dev/null 2>&1; then
  printf 'background TUI capture requires kwin_wayland --virtual; visible mode is disabled\n' >&2
  exit 2
fi
if [ "$CAPTURE_NIRI_BACKGROUND" -eq 1 ]; then
  case "${DBUS_SESSION_BUS_ADDRESS:-}" in
    unix:path=/tmp/dbus-*,guid=*) ;;
    *)
      printf 'background TUI capture requires the private-session D-Bus address\n' >&2
      exit 2
      ;;
  esac
fi
DBUS_ADDRESS_SHA256="$(printf '%s' "${DBUS_SESSION_BUS_ADDRESS:-}" | sha256sum | cut -d' ' -f1)"
case "$DBUS_ADDRESS_SHA256" in
  [0-9a-f][0-9a-f][0-9a-f][0-9a-f]*) ;;
  *) printf 'private D-Bus address hash could not be recorded\n' >&2; exit 2 ;;
esac

if [ "$CAPTURE_ATTACHED" = "1" ]; then
  RUNTIME_DIR="$SESSION_NIRI_RUNTIME_DIR"
  [ -d "$RUNTIME_DIR" ] || {
    printf 'attached capture session niri runtime is missing: %s\n' "$RUNTIME_DIR" >&2
    exit 2
  }
  ROW_XDG_ROOT="$CAPTURE_RUNTIME_ROOT/rows/$CAPTURE_RUN_UUID"
  XDG_CONFIG_DIR="$ROW_XDG_ROOT/config"
  XDG_DATA_DIR="$ROW_XDG_ROOT/data"
  XDG_CACHE_DIR="$ROW_XDG_ROOT/cache"
  XDG_STATE_DIR="$ROW_XDG_ROOT/state"
  mkdir -p "$RUN_DIR" "$XDG_CONFIG_DIR" "$XDG_DATA_DIR" "$XDG_CACHE_DIR" "$XDG_STATE_DIR"
  chmod 700 "$ROW_XDG_ROOT"
else
  mkdir -p "$RUN_DIR" "$RUN_DIR/bin" "$EVIDENCE_ROOT"
  RUNTIME_DIR="$CAPTURE_RUNTIME_ROOT/niri"
  mkdir -p "$RUNTIME_DIR" "$RUNTIME_DIR/config" "$RUNTIME_DIR/data" \
    "$RUNTIME_DIR/cache" "$RUNTIME_DIR/state"
  chmod 700 "$RUNTIME_DIR"
  XDG_CONFIG_DIR="$RUNTIME_DIR/config"
  XDG_DATA_DIR="$RUNTIME_DIR/data"
  XDG_CACHE_DIR="$RUNTIME_DIR/cache"
  XDG_STATE_DIR="$RUNTIME_DIR/state"
fi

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
  terminate_owned "$WINDOW_PID" "$WINDOW_PGID"
  terminate_owned "$ALACRITTY_PID" "$ALACRITTY_PGID"
  if [ "$CAPTURE_ATTACHED" = "1" ]; then
    if [ -n "$ROW_XDG_ROOT" ] && [ -d "$ROW_XDG_ROOT" ]; then
      case "$ROW_XDG_ROOT" in
        "$CAPTURE_RUNTIME_ROOT"/rows/*) rm -rf -- "$ROW_XDG_ROOT" ;;
        *) printf 'cleanup refused unexpected row XDG root: %s\n' "$ROW_XDG_ROOT" >&2 ;;
      esac
    fi
    return 0
  fi
  terminate_owned "$NIRI_PID" "$NIRI_PGID"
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
    rm -rf "$TASKMGR_AGENT_LEASE"
  fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

if [ "$CAPTURE_ATTACHED" = "1" ]; then
  case "$SESSION_SOURCE_MANIFEST" in
    /*) SHARED_SOURCE_MANIFEST="$SESSION_SOURCE_MANIFEST" ;;
    *) SHARED_SOURCE_MANIFEST="$REPO/$SESSION_SOURCE_MANIFEST" ;;
  esac
  if [ ! -f "$SHARED_SOURCE_MANIFEST" ]; then
    printf 'attached capture session source manifest is missing: %s\n' \
      "$SHARED_SOURCE_MANIFEST" >&2
    exit 2
  fi
  cp -- "$SHARED_SOURCE_MANIFEST" "$SOURCE_MANIFEST"
  SOURCE_MANIFEST_SHA256="$(sha256sum "$SOURCE_MANIFEST" | cut -d' ' -f1)"
  if [ "$SOURCE_MANIFEST_SHA256" != "$SESSION_SOURCE_MANIFEST_SHA256" ]; then
    printf 'attached capture source manifest differs from the session receipt\n' >&2
    exit 2
  fi
  export TM_TUI_CAPTURE_LIVE_SOURCE_MANIFEST="$SESSION_SOURCE_MANIFEST"
else
  git -C "$REPO" status --short >"$RUN_DIR/git-status.txt"
  git -C "$REPO" diff --binary >"$RUN_DIR/worktree.diff"
  git -C "$REPO" diff --binary --cached >>"$RUN_DIR/worktree.diff"
  PYTHONDONTWRITEBYTECODE=1 timeout 60s python3 scripts/frontend_source_manifest.py \
    --frontend tui --repo-root "$REPO" --output "$SOURCE_MANIFEST"
  SOURCE_MANIFEST_SHA256="$(sha256sum "$SOURCE_MANIFEST" | cut -d' ' -f1)"
fi

if [ "$CAPTURE_ATTACHED" = "1" ]; then
  case "$SESSION_BINARY" in
    /*) ATTACHED_APP="$SESSION_BINARY" ;;
    *) ATTACHED_APP="$REPO/$SESSION_BINARY" ;;
  esac
  case "$ATTACHED_APP" in
    "$REPO"/target/tui-evidence/*) ;;
    *)
      printf 'attached capture binary is outside TUI evidence: %s\n' "$ATTACHED_APP" >&2
      exit 2
      ;;
  esac
  if [ ! -f "$ATTACHED_APP" ] || [ ! -x "$ATTACHED_APP" ]; then
    printf 'attached capture session binary is not executable: %s\n' "$ATTACHED_APP" >&2
    exit 2
  fi
  APP="$ATTACHED_APP"
  APP_RELATIVE="${APP#"$REPO/"}"
  BINARY_SHA256="$SESSION_BINARY_SHA256"
  BINARY_PROVISION="$SESSION_BINARY_PROVISION"
  BINARY_SOURCE="$SESSION_BINARY_SOURCE"
elif [ -n "$CAPTURE_PREBUILT_BINARY" ]; then
  case "$CAPTURE_PREBUILT_BINARY" in
    /*) PREBUILT_PATH="$CAPTURE_PREBUILT_BINARY" ;;
    *) PREBUILT_PATH="$REPO/$CAPTURE_PREBUILT_BINARY" ;;
  esac
  if [ "$PREBUILT_PATH" != "$REPO/target/debug/taskforest-nt" ] \
    || [ ! -f "$PREBUILT_PATH" ] || [ ! -x "$PREBUILT_PATH" ]; then
    printf 'prebuilt TUI binary must be executable target/debug/taskforest-nt: %s\n' \
      "$PREBUILT_PATH" >&2
    exit 2
  fi
  cp -- "$PREBUILT_PATH" "$APP"
  chmod 0555 "$APP"
  BINARY_PROVISION=prebuilt
  BINARY_SOURCE=target/debug/taskforest-nt
  BINARY_SHA256="$(sha256sum "$APP" | cut -d' ' -f1)"
  APP_RELATIVE="${APP#"$REPO/"}"
else
  (cd "$REPO" && timeout --kill-after=10s 20m python3 scripts/capture_build.py \
    --repo-root "$REPO" --source "$REPO/target/debug/taskforest-nt" \
    --destination "$APP" -- cargo build --locked --quiet -p taskmanager-nsh-tui --bin taskforest-nt)
  BINARY_PROVISION=capture-build
  BINARY_SOURCE=target/debug/taskforest-nt
  BINARY_SHA256="$(sha256sum "$APP" | cut -d' ' -f1)"
  APP_RELATIVE="${APP#"$REPO/"}"
fi

if [ "$CAPTURE_ATTACHED" != "1" ]; then
  cat >"$CONF" <<KDL
screenshot-path "$RUN_DIR/shot-%Y-%m-%d-%H-%M-%S.png"
hotkey-overlay {
    skip-at-startup
}
window-rule {
    match app-id="taskforest-nt"
    open-floating true
}
KDL
  timeout 10s niri validate --config "$CONF"
fi

start_capture_host() {
  if [ "$CAPTURE_NIRI_BACKGROUND" -eq 0 ]; then
    return 0
  fi

  # Niri's nested winit backend is itself a host window. Put it inside a
  # private virtual KWin compositor so the capture never steals focus or
  # paints over the operator's desktop.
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
    LIBGL_ALWAYS_SOFTWARE=1 QT_QPA_PLATFORM=wayland \
    setsid timeout --foreground --kill-after=10s 20m \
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
  if [ "$KWIN_PGID" != "$KWIN_PID" ]; then
    printf 'virtual KWin did not obtain a private process group\n' >&2
    return 1
  fi
  for _ in $(seq 1 40); do
    [ -S "$KWIN_DISPLAY" ] && break
    sleep 0.2
  done
  if ! kill -0 "$KWIN_PID" 2>/dev/null || [ ! -S "$KWIN_DISPLAY" ]; then
    printf 'virtual KWin did not start; tail of log:\n' >&2
    tail -20 "$RUN_DIR/kwin-wayland.log" >&2 || true
    return 1
  fi
  NIRI_PARENT_WAYLAND="$KWIN_DISPLAY"
  printf 'background capture host: kwin-wayland --virtual (%s)\n' "$KWIN_DISPLAY"
}

if [ "$CAPTURE_ATTACHED" != "1" ]; then
  start_capture_host || exit 1
fi

case "$CAPTURE_SCENE" in
  history-replay|application-history-replay)
    mkdir -p "$XDG_CONFIG_DIR/taskmanager"
    printf '{"history_persistence":true}\n' >"$XDG_CONFIG_DIR/taskmanager/config.json"
    history_kind=system
    [ "$CAPTURE_SCENE" != application-history-replay ] || history_kind=application
    timeout 60s python3 "$REPO/scripts/capture_history_fixtures.py" --directory "$XDG_DATA_DIR/taskmanager/history" --kind "$history_kind"
    ;;
esac

if [ "$CAPTURE_ATTACHED" = "1" ]; then
  SOCK="$SESSION_NIRI_SOCKET"
  IPC="$SESSION_NIRI_IPC"
  if [ ! -S "$RUNTIME_DIR/$SOCK" ] || [ ! -S "$IPC" ]; then
    printf 'attached capture session compositor sockets are unavailable\n' >&2
    exit 1
  fi
else
  # Software GL keeps the nested capture reliable: on hosts whose GPU context
  # is degraded (KWin "atomic commit failed" storms), EGL initialization hangs
  # and windows never map or present. llvmpipe renders the same frame; pixel
  # content is unchanged. Applied to both the nested compositor and Alacritty.
  XDG_RUNTIME_DIR="$RUNTIME_DIR" XDG_CONFIG_HOME="$RUNTIME_DIR/config" \
    XDG_DATA_HOME="$RUNTIME_DIR/data" XDG_CACHE_HOME="$RUNTIME_DIR/cache" \
    XDG_STATE_HOME="$RUNTIME_DIR/state" WAYLAND_DISPLAY="$NIRI_PARENT_WAYLAND" DISPLAY= \
    LIBGL_ALWAYS_SOFTWARE=1 RUST_LOG=niri=info \
    setsid timeout --foreground --kill-after=10s 20m niri --config "$CONF" \
    >"$RUN_DIR/niri.log" 2>&1 &
  NIRI_PID=$!
  # setsid establishes the owned group after fork; wait for that transition.
  for _ in $(seq 1 20); do
    NIRI_PGID="$(process_group "$NIRI_PID")"
    [ "$NIRI_PGID" = "$NIRI_PID" ] && break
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
      IPC="$(grep -oE "$RUNTIME_DIR/niri\\.[^ ]*\\.sock" "$RUN_DIR/niri.log" | head -1 || true)"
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
fi

# Software GL keeps nested Alacritty's window creation reliable: on hosts
# whose GPU context is degraded (KWin "atomic commit failed" storms), EGL
# initialization against the nested compositor hangs and the terminal never
# maps a window. llvmpipe renders the same frame; pixel content is unchanged.
XDG_RUNTIME_DIR="$RUNTIME_DIR" XDG_CONFIG_HOME="$XDG_CONFIG_DIR" \
  XDG_DATA_HOME="$XDG_DATA_DIR" XDG_CACHE_HOME="$XDG_CACHE_DIR" \
  XDG_STATE_HOME="$XDG_STATE_DIR" WAYLAND_DISPLAY="$SOCK" \
  TM_SKIN="$CAPTURE_SKIN" \
  LIBGL_ALWAYS_SOFTWARE=1 \
  setsid alacritty --class "$APP_ID" --title "TaskForest TUI Evidence" \
    -o "window.dimensions.columns=$CAPTURE_COLUMNS" \
    -o "window.dimensions.lines=$CAPTURE_LINES" \
    -o 'window.padding.x=8' \
    -o 'window.padding.y=8' \
    -o "font.size=$CAPTURE_FONT_SIZE" \
    -e env "${TUI_APP_ENV_UNSET[@]}" "${TUI_APP_ENV_SET[@]}" \
      "TM_TUI_CAPTURE_MARKER_FILE=$MARKERS" \
      "TM_TUI_CAPTURE_PAGE=$CAPTURE_PAGE" \
      "TM_TUI_CAPTURE_DEVICE=$CAPTURE_DEVICE" \
      "TM_TUI_CAPTURE_SCENE=$CAPTURE_SCENE" \
      "TM_TUI_CAPTURE_SOURCE_FAILURE=${TM_TUI_CAPTURE_SOURCE_FAILURE:-}" \
      "$APP" --demo >"$RUN_DIR/alacritty.log" 2>&1 &
ALACRITTY_PID=$!
ALACRITTY_PGID="$(process_group "$ALACRITTY_PID")"

WINDOW_READY=0
WINDOWS="$RUN_DIR/windows.json"
WINDOWS_TMP="$RUN_DIR/windows.json.tmp"
WINDOW_ID=""
: >"$WINDOWS"
for _ in $(seq 1 80); do
  NIRI_SOCKET="$IPC" timeout 3s niri msg -j windows >"$WINDOWS_TMP" 2>/dev/null || true
  if [ -s "$WINDOWS_TMP" ]; then
    mv -f "$WINDOWS_TMP" "$WINDOWS"
  fi
  WINDOW_ID="$(jq -r --arg app "$APP_ID" \
    '[.[] | select(.app_id == $app)] | if length == 1 then .[0].id else empty end' \
    "$WINDOWS" 2>/dev/null || true)"
  WINDOW_PID="$(jq -r --arg app "$APP_ID" \
    '[.[] | select(.app_id == $app)] | if length == 1 then (.[0].pid|tostring) else empty end' \
    "$WINDOWS" 2>/dev/null || true)"
  if [ -n "$WINDOW_ID" ] && [ -n "$WINDOW_PID" ] \
    && kill -0 "$WINDOW_PID" 2>/dev/null; then
    WINDOW_PGID="$(process_group "$WINDOW_PID")"
    WINDOW_READY=1
    break
  fi
  sleep 0.25
done
for _ in $(seq 1 80); do
  if grep -q "TUI_CAPTURE_MARKER event=frame_ready page=$CAPTURE_PAGE" "$MARKERS" 2>/dev/null; then
    break
  fi
  sleep 0.25
done
if [ "$WINDOW_READY" -ne 1 ] || ! grep -q 'event=frame_ready' "$MARKERS" 2>/dev/null; then
  printf 'TUI window or frame marker did not become ready\n' >&2
  exit 1
fi
sleep 1
ACTION="$RUN_DIR/action.log"
printf 'window_id=%s\n' "$WINDOW_ID" >"$ACTION"
printf 'action=screenshot-window --id %s --write-to-disk true --path %s\n' \
  "$WINDOW_ID" "$IMAGE" >>"$ACTION"
if ! NIRI_SOCKET="$IPC" timeout 8s niri msg action screenshot-window \
  --id "$WINDOW_ID" --write-to-disk true --path "$IMAGE" >>"$ACTION" 2>&1; then
  printf 'TUI screenshot-window action failed\n' >&2
  exit 1
fi
# Niri acknowledges the screenshot action BEFORE the PNG writer has flushed
# the file: a half-written PNG already carries the header, so waiting for
# "it is a PNG" can still race the writer and leave a TRUNCATED image whose
# byte count contradicts the receipt. Wait for a parseable PNG whose size has
# STOPPED growing, so the recorded size and hash describe the same settled
# file.
stable_bytes=""
for _ in $(seq 1 50); do
  if [ -s "$IMAGE" ] && file "$IMAGE" | grep -q 'PNG image data'; then
    current_bytes="$(stat -c%s "$IMAGE" 2>/dev/null || echo 0)"
    if [ "$current_bytes" = "$stable_bytes" ]; then
      break
    fi
    stable_bytes="$current_bytes"
  fi
  sleep 0.1
done
if [ ! -s "$IMAGE" ] || ! file "$IMAGE" | grep -q 'PNG image data' \
  || [ "$(stat -c%s "$IMAGE")" -lt 5000 ]; then
  printf 'TUI screenshot missing or too small\n' >&2
  exit 1
fi
RENDERED_APPEARANCE="$(appearance_of "$IMAGE")"
APPEARANCE_CONTROL="$(appearance_control_of "$CAPTURE_SKIN" "$RENDERED_APPEARANCE")"
PROFILE_FIELDS="$(PYTHONDONTWRITEBYTECODE=1 timeout 15s python3 \
  "$REPO/scripts/capture_tui_terminal_profiles.py" --read-marker "$MARKERS")"
IFS=$'\t' read -r PROFILE_LANGUAGE PROFILE_GLYPHS PROFILE_COLOR <<<"$PROFILE_FIELDS"

if [ "$CAPTURE_SCENE" = "health-review-events" ]; then
  PYTHONDONTWRITEBYTECODE=1 timeout 30s python3 \
    "$REPO/scripts/validate_tui_health_review_events.py" \
    --image "$IMAGE" \
    --columns "$CAPTURE_COLUMNS" \
    --lines "$CAPTURE_LINES" \
    --language "$PROFILE_LANGUAGE" \
    --ocr-output "$RUN_DIR/health-review-events-ocr.txt" \
    --receipt "$RUN_DIR/health-review-events-validation.json"
elif [ "$CAPTURE_SCENE" = "apps-empty" ]; then
  PYTHONDONTWRITEBYTECODE=1 timeout 30s python3 \
    "$REPO/scripts/validate_tui_apps_empty.py" \
    --image "$IMAGE" \
    --columns "$CAPTURE_COLUMNS" \
    --lines "$CAPTURE_LINES" \
    --language "$PROFILE_LANGUAGE" \
    --ocr-output "$RUN_DIR/apps-empty-ocr.txt" \
    --receipt "$RUN_DIR/apps-empty-validation.json"
fi

if [ "$CAPTURE_ATTACHED" = "1" ]; then
  RUST_VERSION="$SESSION_RUST_VERSION"
  NIRI_VERSION="$SESSION_NIRI_VERSION"
  TERMINAL_VERSION="$SESSION_TERMINAL_VERSION"
else
  RUST_VERSION="$(rustc -V)"
  NIRI_VERSION="$(niri --version)"
  TERMINAL_VERSION="$(alacritty --version)"
fi
CAPTURED_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
{
  printf 'run_id=%s\n' "$RUN_ID"
  printf 'run_uuid=%s\n' "$CAPTURE_RUN_UUID"
  printf 'frontend=tui\n'
  printf 'run_root=%s\n' "$RUN_RELATIVE"
  if [ "$CAPTURE_ATTACHED" = "1" ]; then
    printf 'capture_session_uuid=%s\n' "$CAPTURE_SESSION_UUID"
    printf 'capture_session_root=%s\n' "$CAPTURE_SESSION_ROOT"
  fi
  printf 'runtime_root=%s\n' "$CAPTURE_RUNTIME_ROOT"
  printf 'supervisor_pid=%s\n' "${TM_CAPTURE_SUPERVISOR_PID:-}"
  printf 'cgroup_path=%s\n' "${TM_CAPTURE_CGROUP_PATH:-}"
  printf 'captured_at=%s\n' "$CAPTURED_AT"
  printf 'git_head=%s\n' "$GIT_HEAD"
  printf 'worktree=%s\n' "$WORKTREE_STATE"
  printf 'rust=%s\n' "$RUST_VERSION"
  printf 'niri=%s\n' "$NIRI_VERSION"
  printf 'terminal=%s\n' "$TERMINAL_VERSION"
  printf 'stack=ratatui 0.30.2 + crossterm 0.29.0\n'
  printf 'app_id=%s\n' "$APP_ID"
  printf 'binary=%s\n' "$APP_RELATIVE"
  printf 'binary_sha256=%s\n' "$BINARY_SHA256"
  printf 'binary_provision=%s\n' "$BINARY_PROVISION"
  printf 'binary_source=%s\n' "$BINARY_SOURCE"
  printf 'app_pid=%s\n' "$WINDOW_PID"
  printf 'launcher_pid=%s\n' "$ALACRITTY_PID"
  printf 'window_id=%s\n' "$WINDOW_ID"
  printf 'capture_backend=niri-screenshot-window-wayland\n'
  if [ "$CAPTURE_NIRI_BACKGROUND" -eq 1 ]; then
    printf 'niri_host=kwin-wayland-virtual\n'
  else
    printf 'niri_host=host-wayland-visible\n'
  fi
  printf 'niri_background=%s\n' "$CAPTURE_NIRI_BACKGROUND"
  printf 'dbus_isolation=private-session\n'
  printf 'dbus_address_sha256=%s\n' "$DBUS_ADDRESS_SHA256"
  printf 'windows_receipt=%s\n' "$WINDOWS"
  printf 'action_receipt=%s\n' "$ACTION"
  printf 'source_scope=tui\n'
  printf 'page=%s\n' "$CAPTURE_PAGE"
  printf 'device=%s\n' "${CAPTURE_DEVICE:-default}"
  printf 'scene=%s\n' "${CAPTURE_SCENE:-default}"
  printf 'matrix=scripts/capture_tui_scenarios.tsv\n'
  printf 'matrix_row=%s\n' "$CAPTURE_MATRIX_ROW"
  printf 'terminal_columns=%s\n' "$CAPTURE_COLUMNS"
  printf 'terminal_lines=%s\n' "$CAPTURE_LINES"
  printf 'terminal_font_size=%s\n' "$CAPTURE_FONT_SIZE"
  printf 'terminal_scenario=%s\n' "$CAPTURE_TERMINAL_SCENARIO"
  printf 'terminal_term=%s\n' "$CAPTURE_APP_TERM"
  printf 'terminal_colorterm=%s\n' "$CAPTURE_APP_COLORTERM"
  printf 'terminal_no_color=%s\n' "$CAPTURE_APP_NO_COLOR"
  printf 'terminal_lc_all=%s\n' "$CAPTURE_APP_LC_ALL"
  printf 'terminal_lc_ctype=%s\n' "$CAPTURE_APP_LC_CTYPE"
  printf 'terminal_lc_messages=%s\n' "$CAPTURE_APP_LC_MESSAGES"
  printf 'terminal_lang=%s\n' "$CAPTURE_APP_LANG"
  printf 'terminal_glyph_override=%s\n' "$CAPTURE_APP_GLYPH_OVERRIDE"
  printf 'terminal_profile_language=%s\n' "$PROFILE_LANGUAGE"
  printf 'terminal_profile_glyphs=%s\n' "$PROFILE_GLYPHS"
  printf 'terminal_profile_color=%s\n' "$PROFILE_COLOR"
  printf 'source_manifest_sha256=%s\n' "$SOURCE_MANIFEST_SHA256"
  printf 'appearance_requested=%s\n' "$CAPTURE_SKIN"
  printf 'appearance_rendered=%s\n' "$RENDERED_APPEARANCE"
  printf 'appearance_control=%s\n' "$APPEARANCE_CONTROL"
  printf 'appearance_mechanism=tui-demo-theme-honors-tm-skin-dark-default\n'
  printf 'appearance_receipt=%s\n' "${IMAGE#"$REPO/"}"
  printf 'command=bash scripts/capture-tui.sh\n'
} >"$METADATA"
printf 'image\twidth\theight\tbytes\tsha256\tmarkers\n' >"$MANIFEST"

PYTHONDONTWRITEBYTECODE=1 timeout 30s python3 "$REPO/scripts/validate_tui_evidence.py" \
  --image "$IMAGE" \
  --metadata "$METADATA" \
  --markers "$MARKERS" \
  --source-manifest "$SOURCE_MANIFEST" \
  --manifest "$MANIFEST" \
  --receipt "$RECEIPT" \
  --repo-root "$REPO" \
  --current-worktree

PYTHONDONTWRITEBYTECODE=1 timeout --kill-after=5s 30s python3 "$REPO/scripts/capture_publish.py" \
  --repo-root "$REPO" --frontend tui --run-root "$RUN_DIR" --run-uuid "$RUN_ID"
printf 'TUI capture evidence: PASS -> %s\n' "$RUN_DIR"
if [[ "${TM_CAPTURE_ISOLATION_HOLD_SECONDS:-0}" =~ ^[0-9]+$ ]] \
  && [ "${TM_CAPTURE_ISOLATION_HOLD_SECONDS:-0}" -gt 0 ]; then
  sleep "$TM_CAPTURE_ISOLATION_HOLD_SECONDS"
fi
