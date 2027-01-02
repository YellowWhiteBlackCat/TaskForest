#!/usr/bin/env python3
"""Run one supervised TUI capture session over a set of matrix rows.

The matrix capture surface is layered so the expensive, row-independent work
happens once per supervised session while each matrix row keeps its own
UUID-scoped evidence run and validation/publication receipts:

* L0 session: one supervisor/cgroup/watchdog, one private D-Bus session, one
  virtual KWin + nested Niri compositor pair, and one private runtime root.
* L1 row: Alacritty + taskforest-nt, window/marker bind, screenshot, validator,
  publication, and row-root cleanup for each row.
* L2 provenance: the canonical TUI source manifest is computed once per matrix
  invocation and the binary is copied/hashed once; each row still carries its
  own manifest copy and metadata hash, and publication re-verifies the live
  source scope before writing the latest pointer.
* L3 shards: several independent sessions may process disjoint round-robin row
  subsets concurrently; they share only the read-only manifest/binary files.
"""

from __future__ import annotations

import argparse
import csv
import fnmatch
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import uuid
from datetime import UTC, datetime
from pathlib import Path
from typing import TextIO

from frontend_source_manifest import verify_manifest_live


SESSION_CHILD_TIMEOUT_SECONDS = 14400
DEFAULT_ROW_TIMEOUT_SECONDS = 300.0
TUI_EVIDENCE_HEADER = "name\trun_uuid\trun_root\tsource_manifest_sha256\tbinary_sha256"
FAILURE_HEADER = "name\treason"
SELECTION_COLUMNS = {"name", "page", "device", "columns", "lines", "skin", "scene"}
REMOVED_ROW_ENV = (
    "TM_TUI_CAPTURE_SCENE",
    "TM_TUI_CAPTURE_DEVICE",
    "TM_TUI_CAPTURE_SOURCE_FAILURE",
    "TM_TUI_CAPTURE_TERMINAL_SCENARIO",
    "TM_TUI_CAPTURE_PAGE",
    "TM_TUI_CAPTURE_COLUMNS",
    "TM_TUI_CAPTURE_LINES",
    "TM_TUI_CAPTURE_SKIN",
    "TM_TUI_CAPTURE_MATRIX_ROW",
    "TM_TUI_CAPTURE_PREBUILT_BINARY",
    "TM_TUI_CAPTURE_ROW_RUN_UUID",
    "TM_TUI_CAPTURE_ROW_RUN_ROOT",
)


class SessionError(RuntimeError):
    """A fail-closed TUI matrix session error."""


def log(message: str) -> None:
    print(message, flush=True)


def sha256_file(path: Path) -> str:
    hasher = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            hasher.update(block)
    return hasher.hexdigest()


def atomic_write(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    descriptor, temporary_name = tempfile.mkstemp(prefix=f".{path.name}.", dir=path.parent)
    temporary = Path(temporary_name)
    try:
        os.fchmod(descriptor, 0o600)
        with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
            handle.write(content)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, path)
    finally:
        temporary.unlink(missing_ok=True)


def atomic_json(path: Path, payload: dict[str, object]) -> None:
    atomic_write(path, json.dumps(payload, indent=2, sort_keys=True) + "\n")


def require_env(name: str) -> str:
    value = os.environ.get(name, "")
    if not value:
        raise SessionError(f"required supervisor environment is missing: {name}")
    return value


def resolve_repo_path(repo: Path, value: str, label: str) -> Path:
    candidate = Path(value)
    if not candidate.is_absolute():
        candidate = repo / candidate
    try:
        resolved = candidate.resolve()
        resolved.relative_to(repo)
    except (OSError, ValueError) as error:
        raise SessionError(f"{label} is outside the repository evidence root: {value}") from error
    return resolved


def ensure_under_evidence_root(repo: Path, path: Path, label: str) -> Path:
    resolved = path.resolve()
    evidence_root = (repo / "target" / "tui-evidence").resolve()
    try:
        resolved.relative_to(evidence_root)
    except ValueError as error:
        raise SessionError(f"{label} is outside target/tui-evidence: {path}") from error
    return resolved


def ensure_private_dbus(repo: Path) -> None:
    if os.environ.get("TM_CAPTURE_PRIVATE_DBUS") == "1":
        return
    if shutil.which("dbus-run-session") is None:
        raise SessionError("background TUI capture requires dbus-run-session")
    config = repo / "scripts" / "private-session.conf"
    if not config.is_file():
        raise SessionError(f"private D-Bus config is missing: {config}")
    environment = os.environ.copy()
    environment["TM_CAPTURE_PRIVATE_DBUS"] = "1"
    os.execvpe(
        "dbus-run-session",
        [
            "dbus-run-session",
            f"--config-file={config}",
            "--",
            sys.executable,
            str(Path(__file__).resolve()),
            *sys.argv[1:],
        ],
        environment,
    )


def cleanup_lease(lease_text: str) -> None:
    if not lease_text:
        return
    lease = Path(lease_text)
    if not lease.is_absolute() or lease.name == "":
        return
    if lease.exists() and "agent-runs" in lease.parts:
        shutil.rmtree(lease, ignore_errors=True)


def load_selection(path: Path) -> list[dict[str, str]]:
    with path.open(encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle, delimiter="\t")
        if reader.fieldnames is None or not SELECTION_COLUMNS.issubset(reader.fieldnames):
            raise SessionError(f"selection file is missing columns: {path}")
        rows = [dict(row) for row in reader if row.get("name")]
    if not rows:
        raise SessionError(f"selection file has no rows: {path}")
    seen: set[str] = set()
    for row in rows:
        name = row["name"]
        if name in seen:
            raise SessionError(f"selection file has a duplicate row: {name}")
        seen.add(name)
        if not row["columns"].isdigit() or not row["lines"].isdigit():
            raise SessionError(f"selection row has invalid terminal geometry: {name}")
        scene = row.get("scene", "")
        if scene in ("", "<none>"):
            row["scene"] = ""
    return rows


def write_selection_rows_file(path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(TUI_EVIDENCE_HEADER + "\n", encoding="utf-8")


def write_failures_file(path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(FAILURE_HEADER + "\n", encoding="utf-8")


def parse_metadata(path: Path) -> dict[str, str]:
    values: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        key, separator, value = line.partition("=")
        if not separator or not key or key in values:
            raise SessionError(f"capture metadata line is invalid: {line!r}")
        values[key] = value
    return values


def tail_log(path: Path, limit: int = 1200) -> str:
    try:
        text = path.read_text(encoding="utf-8", errors="replace").strip()
    except OSError:
        return ""
    return text[-limit:]


def run_checked(
    command: list[str],
    *,
    cwd: Path,
    timeout: float,
    env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    try:
        return subprocess.run(
            command,
            cwd=cwd,
            env=env,
            text=True,
            capture_output=True,
            timeout=timeout,
            check=True,
        )
    except subprocess.TimeoutExpired as error:
        raise SessionError(f"command timed out: {' '.join(command)}") from error
    except subprocess.CalledProcessError as error:
        detail = (error.stderr or error.stdout or "").strip()
        raise SessionError(f"command failed: {' '.join(command)}: {detail[-500:]}") from error


def command_text(command: list[str], cwd: Path, timeout: float = 30.0) -> str:
    return run_checked(command, cwd=cwd, timeout=timeout).stdout.strip()


def terminate_process_group(process: subprocess.Popen[bytes] | None, grace: float = 2.0) -> None:
    if process is None or process.poll() is not None:
        return
    try:
        os.killpg(process.pid, signal.SIGTERM)
    except (ProcessLookupError, PermissionError):
        try:
            process.terminate()
        except (ProcessLookupError, PermissionError):
            pass
    deadline = time.monotonic() + grace
    for _ in range(max(1, int(grace / 0.05) + 1)):
        if process.poll() is not None or time.monotonic() >= deadline:
            break
        time.sleep(0.05)
    if process.poll() is None:
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            try:
                process.kill()
            except (ProcessLookupError, PermissionError):
                pass
    try:
        process.wait(timeout=2.0)
    except subprocess.TimeoutExpired:
        pass


def niri_windows(
    repo: Path,
    ipc_socket: Path,
    niri_runtime: Path,
    environment: dict[str, str],
) -> list[dict[str, object]] | None:
    row_env = environment.copy()
    row_env["XDG_RUNTIME_DIR"] = str(niri_runtime)
    row_env["NIRI_SOCKET"] = str(ipc_socket)
    try:
        result = subprocess.run(
            ["timeout", "3s", "niri", "msg", "-j", "windows"],
            cwd=repo,
            env=row_env,
            text=True,
            capture_output=True,
            timeout=5,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if result.returncode != 0 or not result.stdout.strip():
        return None
    try:
        payload = json.loads(result.stdout)
    except json.JSONDecodeError:
        return None
    if not isinstance(payload, list):
        return None
    return [
        window
        for window in payload
        if isinstance(window, dict) and window.get("app_id") == "taskforest-nt"
    ]


def kill_window_process(window: dict[str, object]) -> None:
    pid_value = window.get("pid")
    if not isinstance(pid_value, int) or pid_value < 2:
        return
    try:
        process_group = os.getpgid(pid_value)
    except (ProcessLookupError, PermissionError):
        return
    own_group = os.getpgrp()
    kill_group = process_group > 1 and process_group != own_group
    for signum in (signal.SIGTERM, signal.SIGKILL):
        try:
            if kill_group:
                os.killpg(process_group, signum)
            else:
                os.kill(pid_value, signum)
        except (ProcessLookupError, PermissionError):
            return
        time.sleep(0.1)
        for _ in range(20):
            try:
                os.kill(pid_value, 0)
            except ProcessLookupError:
                return
            except PermissionError:
                break
            time.sleep(0.05)


def cleanup_row_windows(
    repo: Path,
    ipc_socket: Path,
    niri_runtime: Path,
    environment: dict[str, str],
) -> bool:
    for _ in range(50):
        windows = niri_windows(repo, ipc_socket, niri_runtime, environment)
        if windows is None:
            return False
        if not windows:
            return True
        for window in windows:
            kill_window_process(window)
        time.sleep(0.1)
    return False


def write_session_receipt(path: Path, payload: dict[str, object]) -> None:
    atomic_json(path, payload)


def build_session_env(
    repo: Path,
    session_uuid: uuid.UUID,
    session_root: Path,
    runtime_root: Path,
    binary_rel: str,
    binary_hash: str,
    binary_source: str,
    binary_provision: str,
    manifest_rel: str,
    manifest_hash: str,
    git_head: str,
    worktree: str,
    rust_version: str,
    niri_version: str,
    terminal_version: str,
    niri_runtime: Path,
    niri_socket: str,
    niri_ipc: Path,
    dbus_hash: str,
) -> dict[str, str]:
    environment = os.environ.copy()
    for key in REMOVED_ROW_ENV:
        environment.pop(key, None)
    environment.pop("TM_TUI_CAPTURE_SESSION_ATTACHED", None)
    environment.update(
        {
            "TM_CAPTURE_PRIVATE_DBUS": "1",
            "TM_CAPTURE_NIRI_BACKGROUND": "1",
            "TM_TUI_CAPTURE_SESSION_ATTACHED": "1",
            "TM_TUI_CAPTURE_SESSION_UUID": str(session_uuid),
            "TM_TUI_CAPTURE_SESSION_ROOT": session_root.relative_to(repo).as_posix(),
            "TM_TUI_CAPTURE_SESSION_SOURCE_MANIFEST": manifest_rel,
            "TM_TUI_CAPTURE_SESSION_SOURCE_MANIFEST_SHA256": manifest_hash,
            "TM_TUI_CAPTURE_SESSION_BINARY": binary_rel,
            "TM_TUI_CAPTURE_SESSION_BINARY_SHA256": binary_hash,
            "TM_TUI_CAPTURE_SESSION_BINARY_SOURCE": binary_source,
            "TM_TUI_CAPTURE_SESSION_BINARY_PROVISION": binary_provision,
            "TM_TUI_CAPTURE_SESSION_GIT_HEAD": git_head,
            "TM_TUI_CAPTURE_SESSION_WORKTREE": worktree,
            "TM_TUI_CAPTURE_SESSION_RUST_VERSION": rust_version,
            "TM_TUI_CAPTURE_SESSION_NIRI_VERSION": niri_version,
            "TM_TUI_CAPTURE_SESSION_TERMINAL_VERSION": terminal_version,
            "TM_TUI_CAPTURE_SESSION_NIRI_RUNTIME_DIR": str(niri_runtime),
            "TM_TUI_CAPTURE_SESSION_NIRI_SOCKET": niri_socket,
            "TM_TUI_CAPTURE_SESSION_NIRI_IPC": str(niri_ipc),
            "TM_TUI_CAPTURE_SESSION_DBUS_SHA256": dbus_hash,
            "TM_TUI_CAPTURE_LIVE_SOURCE_MANIFEST": manifest_rel,
        }
    )
    return environment


def validate_row_output(
    *,
    repo: Path,
    row: dict[str, str],
    row_uuid: str,
    row_root: Path,
    session_uuid: str,
    session_root_rel: str,
    runtime_root: str,
    supervisor_pid: str,
    cgroup_path: str,
    manifest_hash: str,
    binary_hash: str,
    binary_rel: str,
    dbus_hash: str,
) -> None:
    metadata_path = row_root / "tui-capture-metadata.txt"
    validation_path = row_root / "tui-capture-validation.json"
    manifest_path = row_root / "tui-source-manifest.sha256"
    image_path = row_root / "tui-mvp.png"
    cleanup_path = row_root / "cleanup-status.txt"
    for item in (metadata_path, validation_path, manifest_path, image_path, cleanup_path):
        if not item.is_file():
            raise SessionError(f"row evidence is missing {item.name}: {row['name']}")
    if "residue=none" not in cleanup_path.read_text(encoding="utf-8"):
        raise SessionError(f"row cleanup receipt is not clean: {row['name']}")
    values = parse_metadata(metadata_path)
    expected = {
        "run_id": row_uuid,
        "run_uuid": row_uuid,
        "frontend": "tui",
        "matrix_row": row["name"],
        "page": row["page"],
        "device": row["device"] or "default",
        "scene": row["scene"] or "default",
        "source_manifest_sha256": manifest_hash,
        "binary_sha256": binary_hash,
        "binary": binary_rel,
        "capture_session_uuid": session_uuid,
        "capture_session_root": session_root_rel,
        "runtime_root": runtime_root,
        "supervisor_pid": supervisor_pid,
        "cgroup_path": cgroup_path,
        "dbus_address_sha256": dbus_hash,
    }
    for field, value in expected.items():
        if values.get(field) != value:
            raise SessionError(
                f"row metadata {field} differs: {values.get(field)!r} != {value!r}: {row['name']}"
            )
    expected_root = f"target/tui-evidence/runs/{row_uuid}"
    if values.get("run_root") != expected_root:
        raise SessionError(f"row metadata run_root differs: {row['name']}")
    if sha256_file(manifest_path) != manifest_hash:
        raise SessionError(f"row source manifest bytes differ: {row['name']}")
    try:
        validation = json.loads(validation_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise SessionError(f"row validation receipt is invalid: {row['name']}") from error
    if validation.get("status") != "pass":
        raise SessionError(f"row validation is not passing: {row['name']}")
    for field in ("run_uuid", "source_manifest_sha256", "binary_sha256"):
        if validation.get(field) != values.get(field):
            raise SessionError(f"row validation {field} differs: {row['name']}")


class SessionRuntime:
    """Own the session's processes and cleanup with a single exit path."""

    def __init__(
        self,
        *,
        repo: Path,
        session_uuid: uuid.UUID,
        session_root: Path,
        runtime_root: Path,
        selection: list[dict[str, str]],
        rows_path: Path,
        failures_path: Path,
        binary: Path,
        binary_rel: str,
        binary_hash: str,
        binary_source: str,
        binary_provision: str,
        manifest: Path,
        manifest_rel: str,
        manifest_hash: str,
        dbus_hash: str,
        supervisor_pid: str,
        cgroup_path: str,
        row_timeout: float,
        shard_index: int,
        shard_count: int,
    ) -> None:
        self.repo = repo
        self.session_uuid = session_uuid
        self.session_root = session_root
        self.session_root_rel = session_root.relative_to(repo).as_posix()
        self.runtime_root = runtime_root
        self.selection = selection
        self.rows_path = rows_path
        self.failures_path = failures_path
        self.binary = binary
        self.binary_rel = binary_rel
        self.binary_hash = binary_hash
        self.binary_source = binary_source
        self.binary_provision = binary_provision
        self.manifest = manifest
        self.manifest_rel = manifest_rel
        self.manifest_hash = manifest_hash
        self.dbus_hash = dbus_hash
        self.supervisor_pid = supervisor_pid
        self.cgroup_path = cgroup_path
        self.row_timeout = row_timeout
        self.shard_index = shard_index
        self.shard_count = shard_count
        self.kwin_root = runtime_root / "kwin"
        self.kwin_runtime = self.kwin_root / "runtime"
        self.niri_runtime = runtime_root / "niri"
        self.rows_runtime = runtime_root / "rows"
        self.kwin_socket_name = f"wayland-{str(session_uuid).split('-', 1)[0]}"
        self.kwin_display = self.kwin_runtime / self.kwin_socket_name
        self.kwin_process: subprocess.Popen[bytes] | None = None
        self.niri_process: subprocess.Popen[bytes] | None = None
        self.niri_socket = ""
        self.niri_ipc: Path | None = None
        self.stopped = False
        self.current_row: subprocess.Popen[bytes] | None = None
        self.rows_handle: TextIO | None = None
        self.failures_handle: TextIO | None = None
        self.captured = 0
        self.failed = 0
        self.provenance_payload: dict[str, object] = {}

    def handle_signal(self, _signum: int, _frame: object) -> None:
        self.stopped = True

    def write_failure(self, name: str, reason: str) -> None:
        self.failed += 1
        if self.failures_handle is not None:
            self.failures_handle.write(f"{name}\t{reason.replace(chr(9), ' ')}\n")
            self.failures_handle.flush()
            os.fsync(self.failures_handle.fileno())

    def write_row(
        self,
        row: dict[str, str],
        row_uuid: str,
        row_root: Path,
    ) -> None:
        self.captured += 1
        if self.rows_handle is None:
            raise SessionError("row output handle was not opened")
        row_rel = row_root.relative_to(self.repo).as_posix()
        self.rows_handle.write(
            "\t".join(
                [
                    row["name"],
                    row_uuid,
                    row_rel,
                    self.manifest_hash,
                    self.binary_hash,
                ]
            )
            + "\n"
        )
        self.rows_handle.flush()
        os.fsync(self.rows_handle.fileno())

    def prepare_directories(self) -> None:
        for directory in (
            self.kwin_root / "config",
            self.kwin_root / "data",
            self.kwin_root / "cache",
            self.kwin_root / "state",
            self.kwin_runtime,
            self.niri_runtime / "config",
            self.niri_runtime / "data",
            self.niri_runtime / "cache",
            self.niri_runtime / "state",
            self.rows_runtime,
        ):
            directory.mkdir(parents=True, exist_ok=True, mode=0o700)
        os.chmod(self.kwin_runtime, 0o700)
        os.chmod(self.niri_runtime, 0o700)
        os.chmod(self.rows_runtime, 0o700)

    def write_niri_config(self) -> Path:
        config = self.session_root / "config.kdl"
        config.write_text(
            f'screenshot-path "{self.session_root}/shot-%Y-%m-%d-%H-%M-%S.png"\n'
            "hotkey-overlay {\n"
            "    skip-at-startup\n"
            "}\n"
            "window-rule {\n"
            '    match app-id="taskforest-nt"\n'
            "    open-floating true\n"
            "}\n",
            encoding="utf-8",
        )
        run_checked(
            ["timeout", "10s", "niri", "validate", "--config", str(config)],
            cwd=self.repo,
            timeout=15,
        )
        return config

    def start_kwin(self) -> None:
        environment = os.environ.copy()
        environment.update(
            {
                "XDG_RUNTIME_DIR": str(self.kwin_runtime),
                "XDG_CONFIG_HOME": str(self.kwin_root / "config"),
                "XDG_DATA_HOME": str(self.kwin_root / "data"),
                "XDG_CACHE_HOME": str(self.kwin_root / "cache"),
                "XDG_STATE_HOME": str(self.kwin_root / "state"),
                "WAYLAND_DISPLAY": "",
                "DISPLAY": "",
                "LIBGL_ALWAYS_SOFTWARE": "1",
                "QT_QPA_PLATFORM": "wayland",
            }
        )
        log_path = self.session_root / "kwin-wayland.log"
        with log_path.open("wb") as handle:
            self.kwin_process = subprocess.Popen(
                [
                    "timeout",
                    "--foreground",
                    "--kill-after=10s",
                    f"{SESSION_CHILD_TIMEOUT_SECONDS}s",
                    "kwin_wayland",
                    "--virtual",
                    f"--socket={self.kwin_socket_name}",
                    "--width=1920",
                    "--height=1080",
                    "--scale=1",
                    "--no-global-shortcuts",
                    "--no-lockscreen",
                ],
                cwd=self.repo,
                env=environment,
                stdin=subprocess.DEVNULL,
                stdout=handle,
                stderr=subprocess.STDOUT,
                start_new_session=True,
            )
        for _ in range(75):
            if self.kwin_display.is_socket():
                break
            if self.kwin_process.poll() is not None:
                break
            time.sleep(0.2)
        if (
            self.kwin_process.poll() is not None
            or not self.kwin_display.is_socket()
        ):
            raise SessionError(
                "virtual KWin did not start: " + tail_log(log_path)
            )
        log(f"background capture session host: kwin-wayland --virtual ({self.kwin_display})")

    def start_niri(self, config: Path) -> None:
        environment = os.environ.copy()
        environment.update(
            {
                "XDG_RUNTIME_DIR": str(self.niri_runtime),
                "XDG_CONFIG_HOME": str(self.niri_runtime / "config"),
                "XDG_DATA_HOME": str(self.niri_runtime / "data"),
                "XDG_CACHE_HOME": str(self.niri_runtime / "cache"),
                "XDG_STATE_HOME": str(self.niri_runtime / "state"),
                "WAYLAND_DISPLAY": str(self.kwin_display),
                "DISPLAY": "",
                "LIBGL_ALWAYS_SOFTWARE": "1",
                "RUST_LOG": "niri=info",
            }
        )
        log_path = self.session_root / "niri.log"
        with log_path.open("wb") as handle:
            self.niri_process = subprocess.Popen(
                [
                    "timeout",
                    "--foreground",
                    "--kill-after=10s",
                    f"{SESSION_CHILD_TIMEOUT_SECONDS}s",
                    "niri",
                    "--config",
                    str(config),
                ],
                cwd=self.repo,
                env=environment,
                stdin=subprocess.DEVNULL,
                stdout=handle,
                stderr=subprocess.STDOUT,
                start_new_session=True,
            )
        socket_name = ""
        ipc_path: Path | None = None
        for _ in range(90):
            for entry in sorted(self.niri_runtime.iterdir()):
                if re.fullmatch(r"wayland-\d+", entry.name) and entry.is_socket():
                    socket_name = entry.name
                    break
            if not socket_name:
                match = re.search(r"wayland-\d+", tail_log(log_path, 4000))
                if match:
                    socket_name = match.group(0)
            if ipc_path is None:
                for entry in sorted(self.niri_runtime.iterdir()):
                    if entry.name.startswith("niri.") and entry.name.endswith(".sock") and entry.is_socket():
                        ipc_path = entry
                        break
            if ipc_path is None:
                match = re.search(
                    re.escape(str(self.niri_runtime)) + r"/niri\.[^ \n]*\.sock",
                    log_path.read_text(encoding="utf-8", errors="replace"),
                )
                if match:
                    ipc_path = Path(match.group(0))
            if (
                self.niri_process.poll() is not None
                or (
                    socket_name
                    and (self.niri_runtime / socket_name).is_socket()
                    and ipc_path is not None
                    and ipc_path.exists()
                )
            ):
                break
            time.sleep(0.2)
        if (
            self.niri_process.poll() is not None
            or not socket_name
            or not (self.niri_runtime / socket_name).is_socket()
            or ipc_path is None
            or not ipc_path.exists()
        ):
            raise SessionError("nested Niri did not start: " + tail_log(log_path))
        self.niri_socket = socket_name
        self.niri_ipc = ipc_path

    def prepare_row_root(self) -> tuple[str, Path]:
        runs = self.repo / "target" / "tui-evidence" / "runs"
        runs.mkdir(parents=True, exist_ok=True)
        for _ in range(8):
            row_uuid = str(uuid.uuid4())
            row_root = runs / row_uuid
            if not row_root.exists():
                row_root.mkdir(mode=0o700)
                return row_uuid, row_root
        raise SessionError("could not allocate an unused row UUID")

    def prepare_row_xdg(self, row_uuid: str) -> Path:
        row_xdg = self.rows_runtime / row_uuid
        for name in ("config", "data", "cache", "state"):
            (row_xdg / name).mkdir(parents=True, exist_ok=True, mode=0o700)
        os.chmod(row_xdg, 0o700)
        return row_xdg

    def run_row(
        self,
        row: dict[str, str],
        base_environment: dict[str, str],
    ) -> None:
        row_uuid, row_root = self.prepare_row_root()
        row_xdg = self.prepare_row_xdg(row_uuid)
        environment = base_environment.copy()
        environment.update(
            {
                "TM_TUI_CAPTURE_PAGE": row["page"],
                "TM_TUI_CAPTURE_COLUMNS": row["columns"],
                "TM_TUI_CAPTURE_LINES": row["lines"],
                "TM_TUI_CAPTURE_SKIN": row["skin"],
                "TM_TUI_CAPTURE_MATRIX_ROW": row["name"],
                "TM_TUI_CAPTURE_ROW_RUN_UUID": row_uuid,
                "TM_TUI_CAPTURE_ROW_RUN_ROOT": str(row_root),
            }
        )
        if row["device"] not in ("", "default"):
            environment["TM_TUI_CAPTURE_DEVICE"] = row["device"]
        if row["scene"]:
            environment["TM_TUI_CAPTURE_SCENE"] = row["scene"]
        environment.pop("TM_TUI_CAPTURE_SOURCE_FAILURE", None)
        environment.pop("TM_TUI_CAPTURE_TERMINAL_SCENARIO", None)
        log_path = row_root / "capture.log"
        started = time.monotonic()
        with log_path.open("wb") as handle:
            self.current_row = subprocess.Popen(
                [
                    "timeout",
                    "--kill-after=10s",
                    f"{self.row_timeout:g}s",
                    "bash",
                    str(self.repo / "scripts" / "capture-tui.sh"),
                ],
                cwd=self.repo,
                env=environment,
                stdin=subprocess.DEVNULL,
                stdout=handle,
                stderr=subprocess.STDOUT,
                start_new_session=True,
            )
            try:
                row_process = self.current_row
                for _ in range(max(1, int((self.row_timeout + 30.0) / 0.05))):
                    if row_process.poll() is not None:
                        break
                    if self.stopped:
                        terminate_process_group(row_process)
                        break
                    time.sleep(0.05)
                return_code = row_process.wait()
            finally:
                if self.current_row is not None and self.current_row.poll() is None:
                    terminate_process_group(self.current_row)
                self.current_row = None
        elapsed = time.monotonic() - started
        clean = False
        if self.niri_ipc is not None:
            clean = cleanup_row_windows(self.repo, self.niri_ipc, self.niri_runtime, base_environment)
        shutil.rmtree(row_xdg, ignore_errors=True)
        if self.stopped:
            self.write_failure(row["name"], "session interrupted")
            return
        if return_code != 0:
            reason = f"capture exited {return_code}: {tail_log(log_path)}"
            self.write_failure(row["name"], reason)
            log(f"TUI matrix session row {row['name']}: FAILED ({elapsed:.1f}s): {tail_log(log_path)}")
            return
        if not clean:
            reason = "row process cleanup could not be confirmed"
            self.write_failure(row["name"], reason)
            log(f"TUI matrix session row {row['name']}: FAILED ({elapsed:.1f}s): {reason}")
            return
        atomic_write(
            row_root / "cleanup-status.txt",
            "residue=none\nstatus=session-row-cleanup\n",
        )
        try:
            validate_row_output(
                repo=self.repo,
                row=row,
                row_uuid=row_uuid,
                row_root=row_root,
                session_uuid=str(self.session_uuid),
                session_root_rel=self.session_root_rel,
                runtime_root=str(self.runtime_root),
                supervisor_pid=self.supervisor_pid,
                cgroup_path=self.cgroup_path,
                manifest_hash=self.manifest_hash,
                binary_hash=self.binary_hash,
                binary_rel=self.binary_rel,
                dbus_hash=self.dbus_hash,
            )
        except SessionError as error:
            self.write_failure(row["name"], str(error))
            log(f"TUI matrix session row {row['name']}: FAILED ({elapsed:.1f}s): {error}")
            return
        self.write_row(row, row_uuid, row_root)
        log(f"TUI matrix session row {row['name']}: PASS ({elapsed:.1f}s)")

    def cleanup(self) -> None:
        if self.current_row is not None and self.current_row.poll() is None:
            terminate_process_group(self.current_row)
        if self.niri_ipc is not None:
            try:
                cleanup_row_windows(
                    self.repo,
                    self.niri_ipc,
                    self.niri_runtime,
                    os.environ.copy(),
                )
            except (OSError, SessionError):
                pass
        terminate_process_group(self.niri_process)
        terminate_process_group(self.kwin_process)
        for directory in (self.kwin_root, self.niri_runtime, self.rows_runtime):
            try:
                directory.resolve().relative_to(self.runtime_root.resolve())
            except ValueError:
                continue
            if directory.exists():
                shutil.rmtree(directory, ignore_errors=True)

    def record_provenance(self, status: str) -> None:
        self.provenance_payload.update(
            {
                "status": status,
                "completed_at": datetime.now(UTC).isoformat(timespec="seconds"),
                "captured_rows": self.captured,
                "failed_rows": self.failed,
            }
        )
        try:
            write_session_receipt(
                self.session_root / "session-provenance.json",
                self.provenance_payload,
            )
        except OSError:
            pass


def run_session(args: argparse.Namespace) -> int:
    repo = Path(args.repo_root).resolve()
    selection_path = resolve_repo_path(repo, str(args.selection), "selection file")
    rows_path = resolve_repo_path(repo, str(args.rows), "rows file")
    failures_path = resolve_repo_path(repo, str(args.failures), "failures file")
    ensure_under_evidence_root(repo, selection_path, "selection file")
    ensure_under_evidence_root(repo, rows_path, "rows file")
    ensure_under_evidence_root(repo, failures_path, "failures file")
    if args.shard_count < 1 or args.shard_index < 0 or args.shard_index >= args.shard_count:
        raise SessionError("invalid shard index/count")

    if os.environ.get("TM_CAPTURE_SUPERVISED") != "1":
        raise SessionError("TUI matrix session must be started by capture_supervisor.py")
    session_uuid_text = require_env("TM_CAPTURE_RUN_UUID")
    try:
        session_uuid = uuid.UUID(session_uuid_text)
    except ValueError as error:
        raise SessionError("supervisor session UUID is invalid") from error
    if require_env("TM_CAPTURE_SUPERVISOR_TOKEN") != session_uuid_text:
        raise SessionError("supervisor token does not match the session UUID")
    session_root = Path(require_env("TM_CAPTURE_RUN_ROOT")).resolve()
    expected_session_root = (
        repo / "target" / "tui-evidence" / "sessions" / "runs" / str(session_uuid)
    ).resolve()
    if session_root != expected_session_root:
        raise SessionError("session run root is not the UUID-owned session directory")
    runtime_root = Path(require_env("TM_CAPTURE_RUNTIME_ROOT"))
    if not runtime_root.is_absolute() or not runtime_root.name.startswith("taskforest-capture-tui-"):
        raise SessionError("session runtime root is not TUI-private")
    supervisor_pid = require_env("TM_CAPTURE_SUPERVISOR_PID")
    if not supervisor_pid.isdigit() or int(supervisor_pid) < 1:
        raise SessionError("supervisor PID is invalid")
    cgroup_path = require_env("TM_CAPTURE_CGROUP_PATH")
    if not cgroup_path.startswith("/sys/fs/cgroup/") or not cgroup_path.endswith(
        f"taskforest-capture-{session_uuid.hex}"
    ):
        raise SessionError("session cgroup path is not owned by the session UUID")
    if os.environ.get("TM_CAPTURE_PRIVATE_DBUS") != "1":
        raise SessionError("matrix session requires the private-session D-Bus bootstrap")
    dbus_address = os.environ.get("DBUS_SESSION_BUS_ADDRESS", "")
    if not fnmatch.fnmatch(dbus_address, "unix:path=/tmp/dbus-*,guid=*"):
        raise SessionError("matrix session requires the private D-Bus address")
    dbus_hash = hashlib.sha256(dbus_address.encode()).hexdigest()

    selection = load_selection(selection_path)
    write_selection_rows_file(rows_path)
    write_failures_file(failures_path)

    binary = resolve_repo_path(repo, str(args.binary), "session binary")
    ensure_under_evidence_root(repo, binary, "session binary")
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise SessionError(f"session binary is not executable: {binary}")
    if sha256_file(binary) != args.binary_sha256:
        raise SessionError("session binary hash differs from the matrix receipt")
    if args.binary_source != "target/debug/taskforest-nt":
        raise SessionError("session binary source is not taskforest-nt")
    if args.binary_provision not in {"prebuilt"}:
        raise SessionError("matrix rows must use a prebuilt taskforest-nt binary")

    manifest = resolve_repo_path(repo, str(args.source_manifest), "source manifest")
    ensure_under_evidence_root(repo, manifest, "source manifest")
    if manifest.name != "tui-source-manifest.sha256":
        raise SessionError("session source manifest has an unexpected name")
    if sha256_file(manifest) != args.source_manifest_sha256:
        raise SessionError("session source manifest hash differs from its receipt")
    try:
        live_manifest_hash = verify_manifest_live(repo, "tui", manifest)
    except (OSError, ValueError) as error:
        raise SessionError(f"session source manifest is stale: {error}") from error
    if live_manifest_hash != args.source_manifest_sha256:
        raise SessionError("session source manifest digest changed during startup")

    binary_rel = binary.relative_to(repo).as_posix()
    manifest_rel = manifest.relative_to(repo).as_posix()

    required_commands = [
        "alacritty",
        "dbus-run-session",
        "file",
        "git",
        "jq",
        "kwin_wayland",
        "niri",
        "python3",
        "rustc",
        "sha256sum",
        "stat",
        "timeout",
    ]
    if any(row["scene"] in {"health-review-events", "apps-empty"} for row in selection):
        required_commands.append("tesseract")
    missing = [command for command in required_commands if shutil.which(command) is None]
    if missing:
        raise SessionError(f"required session command is unavailable: {', '.join(missing)}")

    for script in ("capture_tui_terminal_profiles.py", "validate_tui_evidence.py"):
        result = run_checked(
            [sys.executable, str(repo / "scripts" / script), "--self-test"],
            cwd=repo,
            timeout=30,
        )
        for line in result.stdout.splitlines():
            log(line)
    if any(row["scene"] == "health-review-events" for row in selection):
        run_checked(
            [sys.executable, str(repo / "scripts" / "validate_tui_health_review_events.py"), "--self-test"],
            cwd=repo,
            timeout=30,
        )
    if any(row["scene"] == "apps-empty" for row in selection):
        run_checked(
            [sys.executable, str(repo / "scripts" / "validate_tui_apps_empty.py"), "--self-test"],
            cwd=repo,
            timeout=30,
        )

    try:
        git_head = command_text(["git", "-C", str(repo), "rev-parse", "--short=12", "HEAD"], repo)
    except SessionError:
        git_head = "no-git"
    try:
        worktree = "dirty" if command_text(["git", "-C", str(repo), "status", "--porcelain"], repo) else "clean"
    except SessionError:
        worktree = "dirty"
    rust_version = command_text(["rustc", "-V"], repo)
    niri_version = command_text(["niri", "--version"], repo)
    terminal_version = command_text(["alacritty", "--version"], repo)

    session = SessionRuntime(
        repo=repo,
        session_uuid=session_uuid,
        session_root=session_root,
        runtime_root=runtime_root,
        selection=selection,
        rows_path=rows_path,
        failures_path=failures_path,
        binary=binary,
        binary_rel=binary_rel,
        binary_hash=args.binary_sha256,
        binary_source=args.binary_source,
        binary_provision=args.binary_provision,
        manifest=manifest,
        manifest_rel=manifest_rel,
        manifest_hash=args.source_manifest_sha256,
        dbus_hash=dbus_hash,
        supervisor_pid=supervisor_pid,
        cgroup_path=cgroup_path,
        row_timeout=args.row_timeout,
        shard_index=args.shard_index,
        shard_count=args.shard_count,
    )
    session.provenance_payload = {
        "schema_version": 1,
        "session_uuid": str(session_uuid),
        "frontend": "tui-session",
        "source_manifest_sha256": args.source_manifest_sha256,
        "binary_sha256": args.binary_sha256,
        "binary": binary_rel,
        "binary_source": args.binary_source,
        "binary_provision": args.binary_provision,
        "git_head": git_head,
        "worktree": worktree,
        "rust": rust_version,
        "niri": niri_version,
        "terminal": terminal_version,
        "dbus_address_sha256": dbus_hash,
        "shard_index": args.shard_index,
        "shard_count": args.shard_count,
        "selected_rows": len(selection),
        "started_at": datetime.now(UTC).isoformat(timespec="seconds"),
    }
    write_session_receipt(session_root / "session-provenance.json", session.provenance_payload)

    signal.signal(signal.SIGINT, session.handle_signal)
    signal.signal(signal.SIGTERM, session.handle_signal)
    session.rows_handle = rows_path.open("w", encoding="utf-8", newline="")
    session.failures_handle = failures_path.open("w", encoding="utf-8", newline="")
    session.rows_handle.write(TUI_EVIDENCE_HEADER + "\n")
    session.failures_handle.write(FAILURE_HEADER + "\n")
    session.rows_handle.flush()
    session.failures_handle.flush()

    status = "fail"
    try:
        session.prepare_directories()
        config = session.write_niri_config()
        session.start_kwin()
        session.start_niri(config)
        assert session.niri_ipc is not None
        base_environment = build_session_env(
            repo=repo,
            session_uuid=session_uuid,
            session_root=session_root,
            runtime_root=runtime_root,
            binary_rel=binary_rel,
            binary_hash=args.binary_sha256,
            binary_source=args.binary_source,
            binary_provision=args.binary_provision,
            manifest_rel=manifest_rel,
            manifest_hash=args.source_manifest_sha256,
            git_head=git_head,
            worktree=worktree,
            rust_version=rust_version,
            niri_version=niri_version,
            terminal_version=terminal_version,
            niri_runtime=session.niri_runtime,
            niri_socket=session.niri_socket,
            niri_ipc=session.niri_ipc,
            dbus_hash=dbus_hash,
        )
        log(
            f"TUI matrix session shard {session.shard_index + 1}/{session.shard_count} "
            f"session={session_uuid} rows={len(selection)} ready"
        )
        for index, row in enumerate(selection):
            if session.stopped:
                session.write_failure(row["name"], "session interrupted")
                continue
            if (
                session.kwin_process is None
                or session.kwin_process.poll() is not None
                or session.niri_process is None
                or session.niri_process.poll() is not None
            ):
                for remaining in selection[index:]:
                    session.write_failure(remaining["name"], "session compositor exited")
                break
            session.run_row(row, base_environment)
        if session.failed == 0 and not session.stopped and session.captured == len(selection):
            status = "pass"
    finally:
        session.cleanup()
        session.record_provenance(status)
        if session.rows_handle is not None:
            session.rows_handle.close()
        if session.failures_handle is not None:
            session.failures_handle.close()
    log(
        f"TUI matrix session shard {session.shard_index + 1}/{session.shard_count} "
        f"summary: captured={session.captured} failed={session.failed}"
    )
    return 0 if status == "pass" else 1


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo-root", type=Path, required=True)
    parser.add_argument("--selection", type=Path, required=True)
    parser.add_argument("--rows", type=Path, required=True)
    parser.add_argument("--failures", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--binary-sha256", required=True)
    parser.add_argument("--binary-source", default="target/debug/taskforest-nt")
    parser.add_argument("--binary-provision", default="prebuilt")
    parser.add_argument("--source-manifest", type=Path, required=True)
    parser.add_argument("--source-manifest-sha256", required=True)
    parser.add_argument("--shard-index", type=int, default=0)
    parser.add_argument("--shard-count", type=int, default=1)
    parser.add_argument("--row-timeout", type=float, default=DEFAULT_ROW_TIMEOUT_SECONDS)
    return parser.parse_args(argv)


def main(argv: list[str]) -> int:
    lease = os.environ.get("TASKMGR_AGENT_LEASE", "")
    try:
        args = parse_args(argv)
        repo = Path(args.repo_root).resolve()
        ensure_private_dbus(repo)
        return run_session(args)
    except SessionError as error:
        print(f"TUI matrix session: FAIL: {error}", file=sys.stderr, flush=True)
        return 2
    except (OSError, subprocess.SubprocessError, ValueError) as error:
        print(f"TUI matrix session: FAIL: {error}", file=sys.stderr, flush=True)
        return 2
    finally:
        cleanup_lease(lease)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
