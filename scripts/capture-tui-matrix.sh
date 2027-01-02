#!/usr/bin/env bash
# Drive the committed TUI scenario matrix through supervised capture sessions.
#
# The expensive row-independent layer is shared per supervised session: one
# cgroup/watchdog, private D-Bus session, virtual KWin + nested Niri pair, and
# runtime root. Provenance (canonical source manifest + prebuilt binary copy)
# is prepared once per matrix run and verified live again before each row
# publication. Each row still gets its own UUID-scoped run directory,
# validation receipt and latest publication, and rounds through Alacritty /
# niri screenshot-window independently. Optional --shards runs disjoint
# round-robin row subsets in independent supervised sessions.
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
MATRIX="$REPO/scripts/capture_tui_scenarios.tsv"
CAPTURE="$REPO/scripts/capture-tui.sh"
SESSION="$REPO/scripts/capture_tui_session.py"
BINARY="$REPO/target/debug/taskforest-nt"
BUILD=1
DRY_RUN=0
LIST=0
SHARDS="${TM_TUI_MATRIX_SHARDS:-1}"
SELECTED=()

usage() {
  cat >&2 <<'EOF'
usage: bash scripts/capture-tui-matrix.sh [options]

  --scenarios a,b       capture only these matrix rows (row name or base scene)
  --no-build            reuse target/debug/taskforest-nt
  --shards N            run N independent supervised sessions in parallel
  --dry-run             print the resolved env for each selected row
  --list                list matrix rows with their derived scene token
  -h, --help            show this help

Without --scenarios the complete matrix runs. Rows within a session share the
private compositor/D-Bus/runtime pair; each row still owns its UUID-scoped run
and validation/publication receipt.
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --scenarios)
      [ $# -ge 2 ] || { printf '%s\n' '--scenarios needs a comma-separated list' >&2; exit 2; }
      IFS=',' read -r -a SELECTED <<< "$2"
      shift 2
      ;;
    --shards)
      [ $# -ge 2 ] || { printf '%s\n' '--shards needs a positive integer' >&2; exit 2; }
      SHARDS="$2"
      shift 2
      ;;
    --no-build)
      BUILD=0
      shift
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    --list)
      LIST=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      printf 'unknown argument: %s\n' "$1" >&2
      usage
      exit 2
      ;;
  esac
done

if ! [[ "$SHARDS" =~ ^[0-9]+$ ]] || [ "$SHARDS" -lt 1 ] || [ "$SHARDS" -gt 8 ]; then
  printf '--shards must be an integer from 1 to 8: %s\n' "$SHARDS" >&2
  exit 2
fi

[ -f "$MATRIX" ] || { printf 'matrix not found: %s\n' "$MATRIX" >&2; exit 2; }
[ -f "$CAPTURE" ] || { printf 'capture runner not found: %s\n' "$CAPTURE" >&2; exit 2; }
[ -f "$SESSION" ] || { printf 'capture session runner not found: %s\n' "$SESSION" >&2; exit 2; }

HEADER="$(head -n 1 "$MATRIX")"
EXPECTED_HEADER=$'name\tpage\tdevice\tcolumns\tlines\tskin'
if [ "$HEADER" != "$EXPECTED_HEADER" ]; then
  printf 'unexpected TUI matrix header: %s\n' "$HEADER" >&2
  exit 2
fi

# The CAPTURE_SCENE case in capture-tui.sh is the runner-owned scene
# vocabulary. Parse it instead of keeping a second list in this file.
SUPPORTED_SCENES="$(
  awk '
    /^case "\$CAPTURE_SCENE" in/ { inside=1; next }
    inside && /^[[:space:]]*\*\)/ { exit }
    inside && /^[[:space:]]*[a-z0-9|-]+\)/ {
      line=$0
      sub(/\).*/, "", line)
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
      n=split(line, tokens, "|")
      for (i=1; i<=n; i++) if (tokens[i] != "") print tokens[i]
    }
  ' "$CAPTURE"
)"
[ -n "$SUPPORTED_SCENES" ] || {
  printf 'cannot parse supported scenes from %s\n' "$CAPTURE" >&2
  exit 2
}

is_scene() {
  grep -Fxq "$1" <<< "$SUPPORTED_SCENES"
}

selected() {
  [ "${#SELECTED[@]}" -eq 0 ] && return 0
  local want
  for want in "${SELECTED[@]}"; do
    [ "$want" = "$1" ] && return 0
    [ "$want" = "$2" ] && return 0
  done
  return 1
}

if [ "$LIST" -eq 0 ] && [ "$DRY_RUN" -eq 0 ] && [ "$BUILD" -eq 1 ]; then
  printf 'building %s\n' "$BINARY"
  (cd "$REPO" && cargo build --locked -p taskmanager-nsh-tui --bin taskforest-nt -j 4)
fi
if [ "$LIST" -eq 0 ] && [ "$DRY_RUN" -eq 0 ]; then
  [ -x "$BINARY" ] || { printf 'missing executable: %s\n' "$BINARY" >&2; exit 2; }
fi

MATCHED=0
MATRIX_RUN_ID="${TM_TUI_MATRIX_RUN_ID:-$(date -u +%Y%m%dT%H%M%SZ)-$$}"
MATRIX_ROOT="$REPO/target/tui-evidence/matrices/$MATRIX_RUN_ID"
ROWS="$MATRIX_ROOT/rows.tsv"
SELECTION="$MATRIX_ROOT/selected.tsv"
if [ "$LIST" -eq 0 ] && [ "$DRY_RUN" -eq 0 ]; then
  mkdir -p "$MATRIX_ROOT"
  printf 'name\tpage\tdevice\tcolumns\tlines\tskin\tscene\n' >"$SELECTION"
fi

while IFS=$'\t' read -r name page device columns lines skin; do
  [ "$name" = "name" ] && continue
  [ -z "$name" ] && continue
  case "$name" in \#*) continue ;; esac

  base="${name%-compact}"
  scene=""
  if is_scene "$base"; then
    scene="$base"
  fi
  if ! selected "$name" "$base"; then
    continue
  fi
  MATCHED=$((MATCHED + 1))

  if [ "$LIST" -eq 1 ]; then
    printf '%s\tpage=%s\tdevice=%s\tcolumns=%s\tlines=%s\tskin=%s\tscene=%s\n' \
      "$name" "$page" "$device" "$columns" "$lines" "$skin" "${scene:-<none>}"
    continue
  fi

  if [ "$DRY_RUN" -eq 1 ]; then
    printf 'DRY RUN %s: page=%s device=%s columns=%s lines=%s skin=%s scene=%s\n' \
      "$name" "$page" "$device" "$columns" "$lines" "$skin" "${scene:-<none>}"
    continue
  fi

  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$name" "$page" "$device" "$columns" "$lines" "$skin" "$scene" >>"$SELECTION"
done < "$MATRIX"

if [ "${#SELECTED[@]}" -gt 0 ] && [ "$MATCHED" -eq 0 ]; then
  printf 'no matrix rows matched --scenarios: %s\n' "${SELECTED[*]}" >&2
  exit 2
fi

if [ "$LIST" -eq 1 ] || [ "$DRY_RUN" -eq 1 ]; then
  exit 0
fi

TOTAL_SELECTED=$(( $(wc -l < "$SELECTION") - 1 ))
if [ "$TOTAL_SELECTED" -lt 1 ]; then
  printf 'no matrix rows selected\n' >&2
  exit 2
fi
ACTIVE_SHARDS="$SHARDS"
if [ "$ACTIVE_SHARDS" -gt "$TOTAL_SELECTED" ]; then
  ACTIVE_SHARDS="$TOTAL_SELECTED"
fi

# Layer 2 provenance and binary provisioning happen once per matrix run.
mkdir -p "$MATRIX_ROOT/bin"
cp -- "$BINARY" "$MATRIX_ROOT/bin/taskforest-nt"
chmod 0555 "$MATRIX_ROOT/bin/taskforest-nt"
BINARY_COPY="$MATRIX_ROOT/bin/taskforest-nt"
BINARY_REL="${BINARY_COPY#"$REPO/"}"
BINARY_HASH="$(timeout 120s sha256sum "$BINARY_COPY" | cut -d' ' -f1)"
printf 'TUI matrix binary: %s (%s)\n' "$BINARY_REL" "$BINARY_HASH"

MANIFEST="$MATRIX_ROOT/tui-source-manifest.sha256"
PYTHONDONTWRITEBYTECODE=1 timeout 300s python3 \
  "$REPO/scripts/frontend_source_manifest.py" \
  --frontend tui --repo-root "$REPO" --output "$MANIFEST"
MANIFEST_REL="${MANIFEST#"$REPO/"}"
SOURCE_HASH="$(sha256sum "$MANIFEST" | cut -d' ' -f1)"

SHARD_PIDS=()
SHARD_LOGS=()
SHARD_ROWS=()
SHARD_FAILS=()
for ((i = 0; i < ACTIVE_SHARDS; i++)); do
  input="$MATRIX_ROOT/shard-$i-input.tsv"
  output="$MATRIX_ROOT/shard-$i-rows.tsv"
  failures="$MATRIX_ROOT/shard-$i-failures.tsv"
  shard_log="$MATRIX_ROOT/shard-$i.log"
  printf 'name\tpage\tdevice\tcolumns\tlines\tskin\tscene\n' >"$input"
  printf 'name\trun_uuid\trun_root\tsource_manifest_sha256\tbinary_sha256\n' >"$output"
  printf 'name\treason\n' >"$failures"
  SHARD_LOGS+=("$shard_log")
  SHARD_ROWS+=("$output")
  SHARD_FAILS+=("$failures")
done

idx=0
while IFS= read -r line; do
  shard=$((idx % ACTIVE_SHARDS))
  printf '%s\n' "$line" >>"$MATRIX_ROOT/shard-$shard-input.tsv"
  idx=$((idx + 1))
done < <(tail -n +2 "$SELECTION")

cleanup_shards() {
  local pid
  if [ "${#SHARD_PIDS[@]}" -gt 0 ]; then
    for pid in "${SHARD_PIDS[@]}"; do
      kill -TERM "$pid" 2>/dev/null || true
    done
    for _ in $(seq 1 100); do
      local alive=0
      for pid in "${SHARD_PIDS[@]}"; do
        if kill -0 "$pid" 2>/dev/null; then
          alive=1
        fi
      done
      [ "$alive" -eq 0 ] && break
      sleep 0.1
    done
    for pid in "${SHARD_PIDS[@]}"; do
      kill -KILL "$pid" 2>/dev/null || true
      wait "$pid" 2>/dev/null || true
    done
  fi
}
trap cleanup_shards EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

for ((i = 0; i < ACTIVE_SHARDS; i++)); do
  input="$MATRIX_ROOT/shard-$i-input.tsv"
  output="${SHARD_ROWS[$i]}"
  failures="${SHARD_FAILS[$i]}"
  shard_log="${SHARD_LOGS[$i]}"
  rows_for_shard=$(( $(wc -l < "$input") - 1 ))
  if [ "$rows_for_shard" -lt 1 ]; then
    continue
  fi
  printf 'TUI matrix session shard %s/%s started (%s row(s), log=%s)\n' \
    "$((i + 1))" "$ACTIVE_SHARDS" "$rows_for_shard" "${shard_log#"$REPO/"}"
  (
    cd "$REPO"
    TM_CAPTURE_SUPERVISOR_WAIT_TICKS="${TM_CAPTURE_SUPERVISOR_WAIT_TICKS:-90000}" \
    timeout --kill-after=10s "${TM_MATRIX_SHARD_TIMEOUT:-7200}s" python3 \
      "$REPO/scripts/capture_supervisor.py" \
      --repo-root "$REPO" --frontend tui-session -- \
      bash -c 'set -euo pipefail; eval "$(scripts/agent-workdir.sh enter tui-matrix-session)"; exec "$1" "$2" "${@:3}"' _ \
        "$(command -v python3)" "$SESSION" \
        --repo-root "$REPO" \
        --selection "$input" \
        --rows "$output" \
        --failures "$failures" \
        --binary "$BINARY_REL" \
        --binary-sha256 "$BINARY_HASH" \
        --binary-source target/debug/taskforest-nt \
        --binary-provision prebuilt \
        --source-manifest "$MANIFEST_REL" \
        --source-manifest-sha256 "$SOURCE_HASH" \
        --shard-index "$i" \
        --shard-count "$ACTIVE_SHARDS"
  ) >"$shard_log" 2>&1 &
  SHARD_PIDS+=($!)
done

FAILED=0
for ((i = 0; i < ACTIVE_SHARDS; i++)); do
  shard_log="${SHARD_LOGS[$i]}"
  failures="${SHARD_FAILS[$i]}"
  if [ "${#SHARD_PIDS[@]}" -eq 0 ]; then
    continue
  fi
  rc=0
  wait "${SHARD_PIDS[$i]}" || rc=$?
  fcnt="$(awk 'NR > 1 && NF { n++ } END { print n + 0 }' "$failures")"
  if [ "$rc" -ne 0 ] && [ "$fcnt" -eq 0 ]; then
    fcnt=1
  fi
  FAILED=$((FAILED + fcnt))
  if [ "$rc" -ne 0 ]; then
    printf 'TUI matrix session shard %s/%s failed (rc=%s, failures=%s)\n' \
      "$((i + 1))" "$ACTIVE_SHARDS" "$rc" "$fcnt" >&2
    tail -30 "$shard_log" >&2 || true
  fi
done
SHARD_PIDS=()

printf 'name\trun_uuid\trun_root\tsource_manifest_sha256\tbinary_sha256\n' >"$ROWS"
for ((i = 0; i < ACTIVE_SHARDS; i++)); do
  if [ -f "${SHARD_ROWS[$i]}" ]; then
    tail -n +2 "${SHARD_ROWS[$i]}" >>"$ROWS"
  fi
done
RUNS=$(( $(wc -l < "$ROWS") - 1 ))
if [ "$FAILED" -eq 0 ] && [ "$RUNS" -ne "$TOTAL_SELECTED" ]; then
  printf 'TUI matrix capture: captured %s of %s selected rows without a failure receipt\n' \
    "$RUNS" "$TOTAL_SELECTED" >&2
  FAILED=1
fi

printf 'TUI matrix capture: %s run(s), %s failure(s)\n' "$RUNS" "$FAILED"
if [ "$FAILED" -ne 0 ]; then
  exit 1
fi

SCOPE=full-matrix
if [ "${#SELECTED[@]}" -gt 0 ]; then
  SCOPE=targeted
fi
PYTHONDONTWRITEBYTECODE=1 timeout 300s python3 "$REPO/scripts/tui_matrix_receipt.py" \
  --repo-root "$REPO" \
  --matrix "$MATRIX" \
  --rows "$ROWS" \
  --output "$MATRIX_ROOT/tui-matrix-receipt.json" \
  --scope "$SCOPE"
if [ "$SCOPE" = full-matrix ]; then
  ln -sfn "matrices/$MATRIX_RUN_ID" "$REPO/target/tui-evidence/matrix-latest"
else
  printf 'targeted TUI matrix accepted locally; durable matrix-latest unchanged: %s\n' \
    "$MATRIX_ROOT/tui-matrix-receipt.json"
fi
printf 'TUI matrix receipt: %s\n' "$MATRIX_ROOT/tui-matrix-receipt.json"
