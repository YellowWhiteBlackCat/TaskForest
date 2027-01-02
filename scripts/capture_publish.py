#!/usr/bin/env python3
"""Publish one validated capture run through an atomic, locked pointer.

Publication is the only path that may claim a run is the current one. The
published pointer carries a structured receipt next to the symlink so a
reader can answer "is this the latest state?" without re-running a capture
and without opening the run's private bookkeeping.
"""

from __future__ import annotations

import argparse
import fcntl
import hashlib
import os
import json
import subprocess
import sys
import tempfile
import uuid
from datetime import datetime, timezone
from pathlib import Path
from importlib.util import module_from_spec, spec_from_file_location


def presentation_resolution_contract() -> dict[str, object]:
    """The shared presentation resolution contract (ADR-064).

    The Rust owner is welded by ``tests/logic/presentation_resolution_test``;
    this loader keeps the published receipt on the same single source as the
    gate instead of spelling a second role census in the publisher.
    """
    path = Path(__file__).parent / "quality" / "presentation_resolution_guard.py"
    spec = spec_from_file_location("presentation_resolution_guard", path)
    if spec is None or spec.loader is None:
        raise PublishError("cannot load the presentation resolution guard")
    module = module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.emit_contract()


def resolution_digest(declared: dict[str, object]) -> str:
    """Hash the same declared values the capture gate verifies."""
    path = Path(__file__).parent / "quality" / "presentation_resolution_guard.py"
    spec = spec_from_file_location("presentation_resolution_guard", path)
    if spec is None or spec.loader is None:
        raise PublishError("cannot load the presentation resolution guard")
    module = module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.digest(declared)


def validate_presentation_resolution(receipt: dict[str, object]) -> None:
    """Assert one published receipt satisfies the ADR-064 capture gate."""
    path = Path(__file__).parent / "quality" / "presentation_resolution_guard.py"
    spec = spec_from_file_location("presentation_resolution_guard", path)
    if spec is None or spec.loader is None:
        raise PublishError("cannot load the presentation resolution guard")
    module = module_from_spec(spec)
    spec.loader.exec_module(module)
    expected = module.emit_contract()
    resolution = receipt.get("presentation_resolution")
    if not isinstance(resolution, dict):
        raise PublishError("published receipt has no presentation resolution")
    contract = expected["contract"]
    for field in ("control_roles", "motion_roles", "hit_target_floor_px", "bottom_safety_band_px"):
        if resolution.get(field) != contract[field]:
            raise PublishError(f"published presentation resolution disagrees on {field}")
    declared = {key: resolution[key] for key in (
        "ui_size", "density", "motion_policy", "control_roles", "motion_roles",
        "hit_target_floor_px", "bottom_safety_band_px",
    )}
    if resolution.get("resolution_digest") != module.digest(declared):
        raise PublishError("published presentation resolution digest is not self-consistent")


EVIDENCE_ROOTS = {
    "gpui": "screenshot-evidence",
    "iced": "iced-evidence",
    "tui": "tui-evidence",
    "bevy": "bevy-evidence",
    "nsh": "nsh-evidence",
    "host-wayland": "host-wayland-diagnostic",
}
VALIDATION_FILES = {
    "gpui": "capture-validation.json",
    "bevy": "bevy-capture-validation.json",
    "iced": "iced-capture-validation.json",
    "tui": "tui-capture-validation.json",
    "nsh": "nsh-capture-validation.json",
}


class PublishError(RuntimeError):
    """A fail-closed publication error."""


def atomic_write(path: Path, content: str) -> None:
    descriptor, temporary_name = tempfile.mkstemp(
        prefix=f".{path.name}.", dir=path.parent
    )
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


def read_run_metadata(run_root: Path) -> dict[str, str]:
    """Read a run's key/value metadata, whichever name the frontend used."""
    candidates = sorted(run_root.glob("*metadata*.txt"))
    if not candidates:
        return {}
    values: dict[str, str] = {}
    for line in candidates[0].read_text(encoding="utf-8").splitlines():
        if "=" in line:
            key, _, value = line.partition("=")
            values.setdefault(key.strip(), value.strip())
    return values


def _tui_matrix_receipt_module():
    """Load the existing TUI source-manifest implementation."""
    path = Path(__file__).with_name("tui_matrix_receipt.py")
    spec = spec_from_file_location("tui_matrix_receipt", path)
    if spec is None or spec.loader is None:
        raise PublishError(f"cannot load TUI matrix receipt validator: {path}")
    scripts = str(path.parent)
    if scripts not in sys.path:
        sys.path.insert(0, scripts)
    module = module_from_spec(spec)
    try:
        spec.loader.exec_module(module)
    except (OSError, ImportError, ValueError) as error:
        raise PublishError(f"cannot load TUI matrix receipt validator: {error}") from error
    return module


def _frontend_source_manifest_module():
    """Load the shared frontend source-manifest helper."""

    path = Path(__file__).with_name("frontend_source_manifest.py")
    spec = spec_from_file_location("frontend_source_manifest", path)
    if spec is None or spec.loader is None:
        raise PublishError(f"cannot load frontend source manifest helper: {path}")
    scripts = str(path.parent)
    if scripts not in sys.path:
        sys.path.insert(0, scripts)
    module = module_from_spec(spec)
    try:
        spec.loader.exec_module(module)
    except (OSError, ImportError, ValueError) as error:
        raise PublishError(f"cannot load frontend source manifest helper: {error}") from error
    return module


def current_live_source_manifest_sha256(repo_root: Path) -> str:
    """Return the live TUI source-manifest digest.

    A matrix capture session computes the canonical manifest once and exports
    its path through ``TM_TUI_CAPTURE_LIVE_SOURCE_MANIFEST`` for row
    publications. That fast path still re-hashes every recorded file and
    re-enumerates package source trees, while the ordinary path recomputes the
    canonical manifest from ``cargo metadata``. The environment override is
    accepted only for a ``.sha256`` manifest inside the local TUI evidence root.
    """

    override = os.environ.get("TM_TUI_CAPTURE_LIVE_SOURCE_MANIFEST", "")
    if override:
        candidate = Path(override)
        if not candidate.is_absolute():
            candidate = repo_root / candidate
        try:
            resolved = candidate.resolve()
            resolved.relative_to((repo_root / "target" / "tui-evidence").resolve())
        except (OSError, ValueError) as error:
            raise PublishError(
                f"session live source manifest is outside target/tui-evidence: {override}"
            ) from error
        if resolved.name != "tui-source-manifest.sha256":
            raise PublishError(
                f"session live source manifest has unexpected name: {resolved.name}"
            )
        helper = _frontend_source_manifest_module()
        try:
            return helper.verify_manifest_live(repo_root, "tui", resolved)
        except (OSError, ValueError) as error:
            raise PublishError(f"session live source manifest is stale: {error}") from error
    validator = _tui_matrix_receipt_module()
    return validator.current_source_manifest_sha256(repo_root)


def current_tui_provenance(repo_root: Path) -> dict[str, str]:
    """Return the live provenance tuple used by the TUI receipt schema."""
    try:
        head = subprocess.run(
            ["git", "rev-parse", "--short=12", "HEAD"],
            cwd=repo_root,
            check=True,
            text=True,
            capture_output=True,
            timeout=30,
        ).stdout.strip()
        worktree = "dirty" if subprocess.run(
            ["git", "status", "--porcelain"],
            cwd=repo_root,
            check=True,
            text=True,
            capture_output=True,
            timeout=30,
        ).stdout else "clean"
        source = current_live_source_manifest_sha256(repo_root)
    except (
        OSError,
        subprocess.CalledProcessError,
        subprocess.TimeoutExpired,
        RuntimeError,
        ValueError,
    ) as error:
        raise PublishError(f"cannot recompute current TUI provenance: {error}") from error
    if not head:
        raise PublishError("current TUI provenance has no git head")
    return {"git_head": head, "source_manifest_sha256": source, "worktree": worktree}


def validate_tui_provenance(
    repo_root: Path,
    run_root: Path,
    run_uuid: uuid.UUID,
    validation_payload: dict[str, object],
) -> None:
    """Reject a passing TUI receipt unless its source is current right now.

    This intentionally follows the fields emitted by ``validate_tui_evidence``
    and ``tui_matrix_receipt`` rather than inventing a publisher-only schema.
    """
    metadata_path = run_root / "tui-capture-metadata.txt"
    source_manifest = run_root / "tui-source-manifest.sha256"
    if not metadata_path.is_file() or not source_manifest.is_file():
        raise PublishError("TUI receipt is missing metadata or source manifest")
    metadata = read_run_metadata(run_root)
    if metadata.get("run_uuid") != str(run_uuid):
        raise PublishError("TUI metadata run_uuid differs from the publication UUID")
    if metadata.get("source_scope") != "tui" or validation_payload.get("source_scope") != "tui":
        raise PublishError("TUI receipt has no tui source scope")
    recorded: dict[str, str] = {}
    for field in ("git_head", "source_manifest_sha256", "worktree"):
        value = validation_payload.get(field)
        if not isinstance(value, str) or not value:
            raise PublishError(f"TUI validation receipt is missing {field}")
        if metadata.get(field) != value:
            raise PublishError(f"TUI metadata disagrees with validation receipt on {field}")
        recorded[field] = value
    if validation_payload.get("run_uuid") != str(run_uuid):
        raise PublishError("TUI validation receipt run_uuid differs from the publication UUID")
    if sha256_file(source_manifest) != recorded["source_manifest_sha256"]:
        raise PublishError("TUI source manifest hash differs from its validation receipt")
    if (
        "metadata_sha256" in validation_payload
        and validation_payload["metadata_sha256"] != sha256_file(metadata_path)
    ):
        raise PublishError("TUI metadata hash differs from its validation receipt")
    if metadata.get("run_root"):
        if (repo_root / metadata["run_root"]).resolve() != run_root.resolve():
            raise PublishError("TUI metadata run_root does not own this publication")

    current = current_tui_provenance(repo_root)
    for field in ("git_head", "source_manifest_sha256", "worktree"):
        if recorded[field] != current[field]:
            raise PublishError(
                "TUI receipt provenance is stale for "
                f"{field}: recorded={recorded[field]} current={current[field]}"
            )


def _nsh_evidence_module():
    """Load the independent NSH provenance validator."""
    path = Path(__file__).with_name("validate_nsh_evidence.py")
    spec = spec_from_file_location("validate_nsh_evidence", path)
    if spec is None or spec.loader is None:
        raise PublishError(f"cannot load NSH evidence validator: {path}")
    scripts = str(path.parent)
    if scripts not in sys.path:
        sys.path.insert(0, scripts)
    module = module_from_spec(spec)
    try:
        spec.loader.exec_module(module)
    except (OSError, ImportError, ValueError) as error:
        raise PublishError(f"cannot load NSH evidence validator: {error}") from error
    return module


def current_nsh_provenance(repo_root: Path) -> dict[str, str]:
    """Return the live provenance tuple used by the NSH receipt schema."""
    try:
        return _nsh_evidence_module().current_nsh_provenance(repo_root)
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        raise PublishError(f"cannot recompute current NSH provenance: {error}") from error


def validate_nsh_provenance(
    repo_root: Path,
    run_root: Path,
    run_uuid: uuid.UUID,
    validation_payload: dict[str, object],
) -> None:
    """Reject an NSH receipt unless its source is current right now."""
    try:
        _nsh_evidence_module().validate_provenance(
            repo_root,
            run_root,
            run_uuid,
            validation_payload,
            current=current_nsh_provenance(repo_root),
        )
    except PublishError:
        raise
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        raise PublishError(f"NSH receipt provenance is not current: {error}") from error


def run_provenance(frontend: str, run_root: Path, run_uuid: uuid.UUID) -> dict[str, object]:
    """Build the published receipt of one run.

    The source manifest digest is the run's link to the pixels: a reader
    recomputes the same digest over the live tree and compares.
    """
    metadata = read_run_metadata(run_root)
    validation_name = VALIDATION_FILES[frontend]
    validation = run_root / validation_name
    resolution = presentation_resolution_contract()["contract"]
    receipt = {
        "frontend": frontend,
        "run_uuid": str(run_uuid),
        "run_root": run_root.as_posix(),
        "captured_at": metadata.get("captured_at", ""),
        "git_head": metadata.get("git_head", ""),
        "worktree": metadata.get("worktree", ""),
        "source_scope": metadata.get("source_scope", frontend),
        "source_manifest_sha256": metadata.get("source_manifest_sha256", ""),
        "scenario_count": metadata.get("scenario_count", ""),
        "validation_receipt": validation.name,
        "validation_sha256": sha256_file(validation),
        "presentation_resolution": {
            "ui_size": metadata.get("ui_size", "Standard"),
            "density": metadata.get("density", "Comfortable"),
            "motion_policy": metadata.get("motion_policy", "normal"),
            "control_roles": resolution["control_roles"],
            "motion_roles": resolution["motion_roles"],
            "hit_target_floor_px": resolution["hit_target_floor_px"],
            "bottom_safety_band_px": resolution["bottom_safety_band_px"],
            "resolution_digest": resolution_digest({
                "ui_size": metadata.get("ui_size", "Standard"),
                "density": metadata.get("density", "Comfortable"),
                "motion_policy": metadata.get("motion_policy", "normal"),
                **resolution,
            }),
        },
        "published_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    }
    return receipt


def sha256_file(path: Path) -> str:
    """Return the SHA-256 digest of a file."""
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def publish(repo_root: Path, frontend: str, run_root: Path, run_uuid: uuid.UUID) -> Path:
    try:
        evidence_root = repo_root / "target" / EVIDENCE_ROOTS[frontend]
    except KeyError as error:
        raise PublishError(f"unsupported publication frontend: {frontend}") from error
    expected_run_root = evidence_root / "runs" / str(run_uuid)
    resolved_run_root = run_root.resolve()
    if resolved_run_root != expected_run_root.resolve() or not resolved_run_root.is_dir():
        raise PublishError(f"run root is not the UUID-owned evidence directory: {run_root}")
    validation_name = VALIDATION_FILES.get(frontend)
    if validation_name is None:
        raise PublishError(f"frontend does not support latest publication: {frontend}")
    validation = resolved_run_root / validation_name
    if not validation.is_file():
        raise PublishError(f"run validation is not a passing receipt: {validation}")
    try:
        validation_payload = json.loads(validation.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise PublishError(f"run validation is not valid JSON: {validation}") from error
    if not isinstance(validation_payload, dict):
        raise PublishError(f"run validation is not an object: {validation}")
    if validation_payload.get("status") != "pass":
        raise PublishError(f"run validation is not a passing receipt: {validation}")
    if frontend == "tui":
        # Do this before creating or replacing any publication pointer. The
        # capture may have been valid when it ran but stale by direct entry.
        validate_tui_provenance(repo_root, resolved_run_root, run_uuid, validation_payload)
    elif frontend == "nsh":
        # NSH uses the same fail-closed provenance rule as TUI: a passing
        # receipt is not publishable after its source or worktree has drifted.
        validate_nsh_provenance(repo_root, resolved_run_root, run_uuid, validation_payload)

    evidence_root.mkdir(parents=True, exist_ok=True)
    lock_path = evidence_root / ".latest.lock"
    latest = evidence_root / "latest"
    temporary_link = evidence_root / f".latest.{run_uuid}.next"
    with lock_path.open("a+", encoding="ascii") as lock:
        fcntl.flock(lock.fileno(), fcntl.LOCK_EX)
        try:
            if frontend == "tui":
                # Recheck under the publication lock so a source change racing
                # the first check cannot make an old receipt latest.
                validate_tui_provenance(
                    repo_root, resolved_run_root, run_uuid, validation_payload
                )
            elif frontend == "nsh":
                # Recheck under the publication lock for the same race-free
                # guarantee on the NSH pointer.
                validate_nsh_provenance(
                    repo_root, resolved_run_root, run_uuid, validation_payload
                )
            receipt = run_provenance(frontend, resolved_run_root, run_uuid)
            if latest.exists() or latest.is_symlink():
                if not latest.is_symlink():
                    legacy = evidence_root / f"latest-legacy-{run_uuid}"
                    os.replace(latest, legacy)
            relative_target = os.path.relpath(resolved_run_root, evidence_root)
            os.symlink(relative_target, temporary_link)
            os.replace(temporary_link, latest)
            atomic_write(evidence_root / "latest.txt", f"{run_uuid}\n")
            atomic_write(
                evidence_root / "latest.json",
                json.dumps(receipt, indent=2, sort_keys=True) + "\n",
            )
            directory_fd = os.open(evidence_root, os.O_RDONLY | getattr(os, "O_DIRECTORY", 0))
            try:
                os.fsync(directory_fd)
            finally:
                os.close(directory_fd)
        finally:
            temporary_link.unlink(missing_ok=True)
            fcntl.flock(lock.fileno(), fcntl.LOCK_UN)
    return latest


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--repo-root", type=Path)
    parser.add_argument("--frontend", choices=sorted(EVIDENCE_ROOTS))
    parser.add_argument("--run-root", type=Path)
    parser.add_argument("--run-uuid")
    args = parser.parse_args(argv)
    if args.self_test:
        from concurrent.futures import ThreadPoolExecutor
        import tempfile

        with tempfile.TemporaryDirectory(prefix="taskforest-publish-test-") as temporary:
            root = Path(temporary)
            run_uuid = uuid.uuid4()
            run_root = root / "target" / "screenshot-evidence" / "runs" / str(run_uuid)
            run_root.mkdir(parents=True)
            (run_root / "capture-validation.json").write_text(
                json.dumps({"status": "pass"}) + "\n", encoding="utf-8"
            )
            latest = publish(root, "gpui", run_root, run_uuid)
            if not latest.is_symlink() or latest.resolve() != run_root.resolve():
                raise PublishError("self-test first publication did not create the UUID pointer")
            next_uuid = uuid.uuid4()
            next_root = root / "target" / "screenshot-evidence" / "runs" / str(next_uuid)
            next_root.mkdir(parents=True)
            (next_root / "capture-validation.json").write_text(
                json.dumps({"status": "pass"}) + "\n", encoding="utf-8"
            )
            publish(root, "gpui", next_root, next_uuid)
            if (root / "target" / "screenshot-evidence" / "latest").resolve() != next_root.resolve():
                raise PublishError("self-test second publication did not replace the pointer")
            receipt = json.loads(
                (root / "target" / "screenshot-evidence" / "latest.json").read_text(
                    encoding="utf-8"
                )
            )
            if receipt.get("run_uuid") != str(next_uuid):
                raise PublishError("self-test receipt does not name the published run")
            if receipt.get("frontend") != "gpui":
                raise PublishError("self-test receipt does not name the publishing frontend")
            if not receipt.get("validation_sha256"):
                raise PublishError("self-test receipt does not bind the validation receipt")
            resolution = receipt.get("presentation_resolution")
            if not isinstance(resolution, dict) or not resolution.get("resolution_digest"):
                raise PublishError("self-test receipt does not bind the presentation resolution")
            if resolution.get("hit_target_floor_px") != 44.0:
                raise PublishError("self-test receipt does not carry the shared hit-target floor")
            validate_presentation_resolution(receipt)

            # A passing status alone is not enough for the current TUI route:
            # publish one receipt only when all three provenance fields still
            # describe the live checkout, then prove a stale direct republish
            # leaves the existing latest pointer untouched.
            from unittest.mock import patch

            tui_uuid = uuid.uuid4()
            tui_root = root / "target" / "tui-evidence" / "runs" / str(tui_uuid)
            tui_root.mkdir(parents=True)
            manifest_bytes = b"manifest entry\n"
            source_hash = hashlib.sha256(manifest_bytes).hexdigest()
            (tui_root / "tui-source-manifest.sha256").write_bytes(manifest_bytes)
            metadata = (
                f"run_uuid={tui_uuid}\n"
                "source_scope=tui\n"
                f"run_root={tui_root.relative_to(root).as_posix()}\n"
                "git_head=self-test-head\n"
                "worktree=clean\n"
                f"source_manifest_sha256={source_hash}\n"
            )
            metadata_path = tui_root / "tui-capture-metadata.txt"
            metadata_path.write_text(metadata, encoding="utf-8")
            tui_validation = {
                "schema_version": 1,
                "status": "pass",
                "run_uuid": str(tui_uuid),
                "git_head": "self-test-head",
                "worktree": "clean",
                "source_scope": "tui",
                "source_manifest_sha256": source_hash,
                "metadata_sha256": hashlib.sha256(metadata.encode()).hexdigest(),
            }
            (tui_root / "tui-capture-validation.json").write_text(
                json.dumps(tui_validation) + "\n", encoding="utf-8"
            )
            current = {
                "git_head": "self-test-head",
                "worktree": "clean",
                "source_manifest_sha256": source_hash,
            }
            with patch(
                __name__ + ".current_tui_provenance", return_value=current
            ):
                tui_latest = publish(root, "tui", tui_root, tui_uuid)
            if tui_latest.resolve() != tui_root.resolve():
                raise PublishError("self-test current TUI receipt was not published")
            stale = dict(current, source_manifest_sha256="stale-source")
            with patch(__name__ + ".current_tui_provenance", return_value=stale):
                try:
                    publish(root, "tui", tui_root, tui_uuid)
                except PublishError:
                    pass
                else:
                    raise PublishError("self-test stale TUI receipt was republished")
            if tui_latest.resolve() != tui_root.resolve():
                raise PublishError("self-test stale TUI receipt changed latest")

            nsh_uuid = uuid.uuid4()
            nsh_root = root / "target" / "nsh-evidence" / "runs" / str(nsh_uuid)
            nsh_root.mkdir(parents=True)
            nsh_source = root / "nsh-self-test-source.rs"
            nsh_source.write_text("pub fn current() {}\n", encoding="utf-8")
            nsh_manifest_bytes = (
                f"{sha256_file(nsh_source)}  {nsh_source.name}\n".encode()
            )
            nsh_manifest = nsh_root / "nsh-source-manifest.sha256"
            nsh_manifest.write_bytes(nsh_manifest_bytes)
            nsh_source_hash = sha256_file(nsh_manifest)
            nsh_metadata = (
                f"run_id={nsh_uuid}\n"
                f"run_uuid={nsh_uuid}\n"
                "frontend=nsh\n"
                f"run_root={nsh_root.relative_to(root).as_posix()}\n"
                "git_head=0123456789ab\n"
                "worktree=clean\n"
                "source_scope=nsh\n"
                f"source_manifest_sha256={nsh_source_hash}\n"
                "captured=1\n"
                "failures=0\n"
            )
            nsh_metadata_path = nsh_root / "metadata.txt"
            nsh_metadata_path.write_text(nsh_metadata, encoding="utf-8")
            nsh_validation = {
                "schema_version": 1,
                "status": "pass",
                "run_uuid": str(nsh_uuid),
                "git_head": "0123456789ab",
                "worktree": "clean",
                "source_scope": "nsh",
                "source_manifest_sha256": nsh_source_hash,
                "metadata_sha256": hashlib.sha256(nsh_metadata.encode()).hexdigest(),
            }
            (nsh_root / "nsh-capture-validation.json").write_text(
                json.dumps(nsh_validation) + "\n", encoding="utf-8"
            )
            nsh_current = {
                "git_head": "0123456789ab",
                "worktree": "clean",
                "source_manifest_sha256": nsh_source_hash,
            }
            with patch(__name__ + ".current_nsh_provenance", return_value=nsh_current):
                nsh_latest = publish(root, "nsh", nsh_root, nsh_uuid)
            if nsh_latest.resolve() != nsh_root.resolve():
                raise PublishError("self-test current NSH receipt was not published")
            with patch(
                __name__ + ".current_nsh_provenance",
                return_value=dict(nsh_current, source_manifest_sha256="stale-source"),
            ):
                try:
                    publish(root, "nsh", nsh_root, nsh_uuid)
                except PublishError:
                    pass
                else:
                    raise PublishError("self-test stale NSH receipt was republished")
            if nsh_latest.resolve() != nsh_root.resolve():
                raise PublishError("self-test stale NSH receipt changed latest")
            with patch(
                __name__ + ".current_nsh_provenance",
                return_value=dict(nsh_current, worktree="dirty"),
            ):
                try:
                    publish(root, "nsh", nsh_root, nsh_uuid)
                except PublishError:
                    pass
                else:
                    raise PublishError("self-test dirty NSH receipt was republished")
            if nsh_latest.resolve() != nsh_root.resolve():
                raise PublishError("self-test dirty NSH receipt changed latest")

            bevy_uuid = uuid.uuid4()
            bevy_root = root / "target" / "bevy-evidence" / "runs" / str(bevy_uuid)
            bevy_root.mkdir(parents=True)
            (bevy_root / "bevy-capture-validation.json").write_text(
                json.dumps({"status": "pass"}) + "\n", encoding="utf-8"
            )
            bevy_latest = publish(root, "bevy", bevy_root, bevy_uuid)
            if bevy_latest.resolve() != bevy_root.resolve():
                raise PublishError("self-test Bevy publication did not create the pointer")
            concurrent_runs: list[tuple[uuid.UUID, Path]] = []
            for _ in range(8):
                concurrent_uuid = uuid.uuid4()
                concurrent_root = (
                    root
                    / "target"
                    / "screenshot-evidence"
                    / "runs"
                    / str(concurrent_uuid)
                )
                concurrent_root.mkdir(parents=True)
                (concurrent_root / "capture-validation.json").write_text(
                    json.dumps({"status": "pass"}) + "\n", encoding="utf-8"
                )
                concurrent_runs.append((concurrent_uuid, concurrent_root))
            with ThreadPoolExecutor(max_workers=8) as executor:
                list(
                    executor.map(
                        lambda item: publish(root, "gpui", item[1], item[0]),
                        concurrent_runs,
                    )
                )
            final_target = (root / "target" / "screenshot-evidence" / "latest").resolve()
            if final_target not in {run_root.resolve() for _, run_root in concurrent_runs}:
                raise PublishError("self-test concurrent publication selected an unknown run")
            if list((root / "target" / "screenshot-evidence").glob(".latest.*.next")):
                raise PublishError("self-test left a temporary latest pointer")

            # The session fast path still rejects edited source files and
            # refuses manifests outside target/tui-evidence.
            fast_root = root / "fast-session"
            package = fast_root / "crate"
            (package / "src").mkdir(parents=True)
            (package / "Cargo.toml").write_text("[package]\nname = \"crate\"\n", encoding="utf-8")
            (package / "src" / "lib.rs").write_text("pub fn live() {}\n", encoding="utf-8")
            fast_manifest = (
                fast_root / "target" / "tui-evidence" / "sessions" / "tui-source-manifest.sha256"
            )
            fast_manifest.parent.mkdir(parents=True)
            fast_manifest.write_text(
                f"{sha256_file(package / 'Cargo.toml')}  crate/Cargo.toml\n"
                f"{sha256_file(package / 'src' / 'lib.rs')}  crate/src/lib.rs\n",
                encoding="utf-8",
            )
            with patch.dict(
                os.environ,
                {"TM_TUI_CAPTURE_LIVE_SOURCE_MANIFEST": str(fast_manifest)},
            ):
                if current_live_source_manifest_sha256(fast_root) != sha256_file(fast_manifest):
                    raise PublishError("session live manifest fast path returned the wrong digest")
                (package / "src" / "lib.rs").write_text("pub fn stale() {}\n", encoding="utf-8")
                try:
                    current_live_source_manifest_sha256(fast_root)
                except PublishError:
                    pass
                else:
                    raise PublishError("session live manifest fast path accepted edited source")
            outside_manifest = root / "outside.sha256"
            outside_manifest.write_text("manifest\n", encoding="utf-8")
            with patch.dict(
                os.environ,
                {"TM_TUI_CAPTURE_LIVE_SOURCE_MANIFEST": str(outside_manifest)},
            ):
                try:
                    current_live_source_manifest_sha256(fast_root)
                except PublishError:
                    pass
                else:
                    raise PublishError("session live manifest accepted a path outside evidence")
        print("capture publish self-test: PASS")
        return 0
    required = (args.repo_root, args.frontend, args.run_root, args.run_uuid)
    if any(value is None for value in required):
        parser.error("all publication paths are required unless --self-test is used")
    try:
        latest = publish(
            args.repo_root.resolve(),
            args.frontend,
            args.run_root,
            uuid.UUID(args.run_uuid),
        )
    except (OSError, ValueError, PublishError) as error:
        print(f"capture publish: FAIL: {error}", file=sys.stderr)
        return 2
    print(f"capture publish: {latest}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
