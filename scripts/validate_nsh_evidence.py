#!/usr/bin/env python3
"""Fail-closed provenance validator for an NSH capture run.

NSH captures are publishable only while the checkout still describes the
pixels that were captured.  The run stores a frontend-scoped source manifest;
this validator re-hashes that manifest, recomputes the live manifest, and
compares the recorded git/worktree tuple before it emits a passing receipt.
"""

from __future__ import annotations

import argparse
import contextlib
import hashlib
import io
import json
import subprocess
import sys
import tempfile
import uuid
from datetime import UTC, datetime
from pathlib import Path
from typing import Mapping


class EvidenceError(RuntimeError):
    """A fail-closed NSH evidence error."""


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def read_metadata(path: Path) -> dict[str, str]:
    values: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        key, separator, value = line.partition("=")
        if not separator or not key or key in values:
            raise EvidenceError(f"invalid metadata line: {line!r}")
        values[key] = value
    required = {
        "run_id",
        "run_uuid",
        "frontend",
        "run_root",
        "git_head",
        "worktree",
        "source_scope",
        "source_manifest_sha256",
    }
    if missing := required - values.keys():
        raise EvidenceError(f"metadata missing fields: {sorted(missing)}")
    return values


def _source_manifest_module():
    scripts = str(Path(__file__).resolve().parent)
    if scripts not in sys.path:
        sys.path.insert(0, scripts)
    try:
        from frontend_source_manifest import source_paths, write_manifest
    except (ImportError, OSError, ValueError) as error:
        raise EvidenceError(f"cannot load frontend source manifest: {error}") from error
    return source_paths, write_manifest


def current_nsh_provenance(repo_root: Path) -> dict[str, str]:
    """Return the live NSH provenance tuple using the shared manifest writer."""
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
        _source_paths, write_manifest = _source_manifest_module()
        with tempfile.TemporaryDirectory(prefix="taskforest-nsh-source-") as directory:
            output = Path(directory) / "source-manifest.sha256"
            with contextlib.redirect_stdout(io.StringIO()):
                write_manifest(repo_root, "nsh", output)
            source = sha256_file(output)
    except (
        OSError,
        subprocess.CalledProcessError,
        subprocess.TimeoutExpired,
        ValueError,
        json.JSONDecodeError,
    ) as error:
        raise EvidenceError(f"cannot recompute current NSH provenance: {error}") from error
    if not head:
        raise EvidenceError("current NSH provenance has no git head")
    return {"git_head": head, "worktree": worktree, "source_manifest_sha256": source}


def validate_source_manifest(path: Path, repo_root: Path) -> None:
    """Validate every manifest row against the NSH production dependency scope."""
    source_paths, _write_manifest = _source_manifest_module()
    allowed_external: set[Path] | None = None
    seen: set[Path] = set()
    root = repo_root.resolve()
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
        digest, separator, relative = line.partition("  ")
        if not separator or len(digest) != 64 or not relative:
            raise EvidenceError(f"invalid source manifest line {number}")
        if Path(relative).is_absolute():
            raise EvidenceError(f"source path is not repository-relative: {relative}")
        source = (root / relative).resolve()
        try:
            source.relative_to(root)
        except ValueError:
            if allowed_external is None:
                try:
                    allowed_external = {entry.resolve() for entry in source_paths(root, "nsh")}
                except (
                    OSError,
                    subprocess.CalledProcessError,
                    subprocess.TimeoutExpired,
                    ValueError,
                    json.JSONDecodeError,
                ) as error:
                    raise EvidenceError(f"cannot resolve allowed NSH source scope: {error}") from error
            if source not in allowed_external:
                raise EvidenceError(f"source path is outside nsh production scope: {relative}")
        if source in seen:
            raise EvidenceError(f"duplicate source manifest path: {relative}")
        seen.add(source)
        if not source.is_file() or sha256_file(source) != digest:
            raise EvidenceError(f"source provenance mismatch: {relative}")
    if not seen:
        raise EvidenceError("NSH source manifest is empty")


def validate_run_identity(metadata: Mapping[str, str], repo_root: Path, run_root: Path, run_uuid: uuid.UUID) -> None:
    try:
        recorded_uuid = uuid.UUID(metadata["run_uuid"])
    except (KeyError, ValueError) as error:
        raise EvidenceError("metadata run_uuid is not a UUID") from error
    if recorded_uuid != run_uuid or metadata.get("run_id") != str(run_uuid):
        raise EvidenceError("NSH metadata run UUID does not own this run")
    if metadata.get("frontend") != "nsh":
        raise EvidenceError("metadata frontend is not nsh")
    if metadata.get("source_scope") != "nsh":
        raise EvidenceError(f"unexpected NSH source scope: {metadata.get('source_scope')!r}")
    recorded_root = Path(metadata["run_root"])
    expected_root = (
        recorded_root.resolve()
        if recorded_root.is_absolute()
        else (repo_root / recorded_root).resolve()
    )
    if expected_root != run_root.resolve():
        raise EvidenceError("metadata run_root does not own the NSH run")
    if not recorded_root.is_absolute() and run_root.name != str(run_uuid):
        raise EvidenceError("NSH run directory is not named by its UUID")
    if metadata.get("worktree") not in {"clean", "dirty"}:
        raise EvidenceError("metadata worktree must be clean or dirty")
    if not metadata.get("git_head"):
        raise EvidenceError("metadata git_head is empty")
    source_hash = metadata.get("source_manifest_sha256", "")
    if len(source_hash) != 64 or any(character not in "0123456789abcdef" for character in source_hash):
        raise EvidenceError("metadata source_manifest_sha256 is not a SHA-256 digest")
    if "captured" in metadata or "failures" in metadata:
        try:
            captured = int(metadata["captured"])
            failures = int(metadata["failures"])
        except (KeyError, ValueError) as error:
            raise EvidenceError("metadata capture counters are invalid") from error
        if captured < 1 or failures != 0:
            raise EvidenceError("NSH capture has no complete passing scenario set")


def validate_provenance(
    repo_root: Path,
    run_root: Path,
    run_uuid: uuid.UUID,
    validation_payload: Mapping[str, object],
    *,
    current: Mapping[str, str] | None = None,
) -> None:
    """Validate a passing receipt against its run and the live checkout."""
    metadata_path = run_root / "metadata.txt"
    source_manifest = run_root / "nsh-source-manifest.sha256"
    if not metadata_path.is_file() or not source_manifest.is_file():
        raise EvidenceError("NSH receipt is missing metadata or source manifest")
    metadata = read_metadata(metadata_path)
    validate_run_identity(metadata, repo_root, run_root, run_uuid)
    if sha256_file(source_manifest) != metadata["source_manifest_sha256"]:
        raise EvidenceError("NSH source manifest hash differs from metadata")
    validate_source_manifest(source_manifest, repo_root)

    if validation_payload.get("status") != "pass":
        raise EvidenceError("NSH validation receipt is not passing")
    for field in ("run_uuid", "git_head", "worktree", "source_scope", "source_manifest_sha256"):
        value = validation_payload.get(field)
        if not isinstance(value, str) or not value:
            raise EvidenceError(f"NSH validation receipt is missing {field}")
        if value != metadata.get(field):
            raise EvidenceError(f"NSH metadata disagrees with validation receipt on {field}")
    if validation_payload.get("run_uuid") != str(run_uuid):
        raise EvidenceError("NSH validation receipt run_uuid differs from the publication UUID")
    metadata_hash = validation_payload.get("metadata_sha256")
    if metadata_hash != sha256_file(metadata_path):
        raise EvidenceError("NSH metadata hash differs from its validation receipt")

    live = dict(current or current_nsh_provenance(repo_root))
    for field in ("git_head", "source_manifest_sha256", "worktree"):
        if metadata[field] != live.get(field):
            raise EvidenceError(
                "NSH receipt provenance is stale for "
                f"{field}: recorded={metadata[field]} current={live.get(field)}"
            )


def build_validation_receipt(
    repo_root: Path, run_root: Path, metadata_path: Path, source_manifest: Path
) -> dict[str, object]:
    expected_metadata = (run_root / "metadata.txt").resolve()
    expected_manifest = (run_root / "nsh-source-manifest.sha256").resolve()
    if metadata_path.resolve() != expected_metadata or source_manifest.resolve() != expected_manifest:
        raise EvidenceError("NSH metadata or source manifest is not run-owned")
    metadata = read_metadata(metadata_path)
    run_uuid = uuid.UUID(metadata["run_uuid"])
    payload: dict[str, object] = {
        "schema_version": 1,
        "status": "pass",
        "validated_at": datetime.now(UTC).isoformat(timespec="seconds"),
        "run_id": metadata["run_id"],
        "run_uuid": metadata["run_uuid"],
        "git_head": metadata["git_head"],
        "worktree": metadata["worktree"],
        "source_scope": metadata["source_scope"],
        "source_manifest_sha256": metadata["source_manifest_sha256"],
        "metadata_sha256": sha256_file(metadata_path),
        "source_manifest_file": source_manifest.name,
    }
    validate_provenance(repo_root, run_root, run_uuid, payload)
    return payload


def self_test() -> None:
    with tempfile.TemporaryDirectory(prefix="taskforest-nsh-validator-") as directory:
        repo = Path(directory).resolve()
        source = repo / "source.rs"
        source.write_text("pub fn current() {}\n", encoding="utf-8")
        run_uuid = uuid.uuid4()
        run_root = repo / "target" / "nsh-evidence" / "runs" / str(run_uuid)
        run_root.mkdir(parents=True)
        manifest_bytes = f"{sha256_file(source)}  source.rs\n".encode()
        manifest = run_root / "nsh-source-manifest.sha256"
        manifest.write_bytes(manifest_bytes)
        manifest_hash = sha256_file(manifest)
        metadata_text = (
            f"run_id={run_uuid}\n"
            f"run_uuid={run_uuid}\n"
            "frontend=nsh\n"
            f"run_root={run_root.relative_to(repo).as_posix()}\n"
            "git_head=0123456789ab\n"
            "worktree=clean\n"
            "source_scope=nsh\n"
            f"source_manifest_sha256={manifest_hash}\n"
            "captured=1\n"
            "failures=0\n"
        )
        metadata = run_root / "metadata.txt"
        metadata.write_text(metadata_text, encoding="utf-8")
        validation = {
            "status": "pass",
            "run_uuid": str(run_uuid),
            "git_head": "0123456789ab",
            "worktree": "clean",
            "source_scope": "nsh",
            "source_manifest_sha256": manifest_hash,
            "metadata_sha256": sha256_file(metadata),
        }
        current = {
            "git_head": "0123456789ab",
            "worktree": "clean",
            "source_manifest_sha256": manifest_hash,
        }
        validate_provenance(repo, run_root, run_uuid, validation, current=current)

        def expect_failure(label: str, values: Mapping[str, str]) -> None:
            try:
                validate_provenance(repo, run_root, run_uuid, validation, current=values)
            except EvidenceError:
                return
            raise EvidenceError(f"self-test accepted stale {label} provenance")

        expect_failure("source", dict(current, source_manifest_sha256="0" * 64))
        expect_failure("dirty", dict(current, worktree="dirty"))
        source.write_text("pub fn changed() {}\n", encoding="utf-8")
        try:
            validate_provenance(repo, run_root, run_uuid, validation, current=current)
        except EvidenceError:
            pass
        else:
            raise EvidenceError("self-test accepted a changed source file")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--repo-root", type=Path)
    parser.add_argument("--run-root", type=Path)
    parser.add_argument("--metadata", type=Path)
    parser.add_argument("--source-manifest", type=Path)
    parser.add_argument("--receipt", type=Path)
    parser.add_argument("--current-worktree", action="store_true")
    args = parser.parse_args(argv)
    try:
        if args.self_test:
            self_test()
            print("NSH evidence validator self-test: PASS")
            return 0
        if args.repo_root is None or args.run_root is None:
            parser.error("--repo-root and --run-root are required unless --self-test is used")
        repo_root = args.repo_root.resolve()
        run_root = args.run_root.resolve()
        metadata_path = (args.metadata or run_root / "metadata.txt").resolve()
        source_manifest = (
            args.source_manifest or run_root / "nsh-source-manifest.sha256"
        ).resolve()
        payload = build_validation_receipt(repo_root, run_root, metadata_path, source_manifest)
        if args.receipt is not None:
            args.receipt.parent.mkdir(parents=True, exist_ok=True)
            temporary = args.receipt.with_suffix(args.receipt.suffix + ".tmp")
            temporary.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
            temporary.replace(args.receipt)
        print("NSH evidence validation: PASS")
        return 0
    except (EvidenceError, OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"NSH evidence validation: FAIL: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
