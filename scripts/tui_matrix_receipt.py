#!/usr/bin/env python3
"""Validate per-row TUI evidence and emit one matrix-level receipt.

The individual `capture-tui.sh` runs own their frames and validators. This
helper only folds those completed rows into a matrix receipt: it never
re-validates pixels by trusting a filename, and it never treats a targeted
selection as the complete matrix.
"""

from __future__ import annotations

import argparse
import contextlib
import csv
import hashlib
import io
import json
import subprocess
import sys
import tempfile
from datetime import UTC, datetime
from pathlib import Path

from frontend_source_manifest import write_manifest


class ReceiptError(RuntimeError):
    """A fail-closed matrix evidence error."""


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def current_source_manifest_sha256(repo: Path) -> str:
    """Return the live TUI source-manifest digest for a full matrix."""
    with tempfile.TemporaryDirectory(prefix="taskforest-tui-matrix-source-") as value:
        output = Path(value) / "source-manifest.sha256"
        try:
            with contextlib.redirect_stdout(io.StringIO()):
                write_manifest(repo, "tui", output)
        except (
            OSError,
            ValueError,
            subprocess.CalledProcessError,
            subprocess.TimeoutExpired,
        ) as error:
            raise ReceiptError(f"cannot recompute TUI source manifest: {error}") from error
        return sha256_file(output)


def read_matrix(path: Path) -> list[str]:
    with path.open(encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle, delimiter="\t")
        if reader.fieldnames is None or "name" not in reader.fieldnames:
            raise ReceiptError(f"matrix has no name column: {path}")
        names = [row["name"] for row in reader if row.get("name")]
    if not names:
        raise ReceiptError(f"matrix has no rows: {path}")
    return names


def read_rows(path: Path) -> list[dict[str, str]]:
    with path.open(encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle, delimiter="\t")
        required = {
            "name",
            "run_uuid",
            "run_root",
            "source_manifest_sha256",
            "binary_sha256",
        }
        if reader.fieldnames is None or not required.issubset(reader.fieldnames):
            raise ReceiptError(f"row receipt is missing columns: {sorted(required)}")
        rows = [dict(row) for row in reader if row.get("name")]
    if not rows:
        raise ReceiptError(f"row receipt has no captured rows: {path}")
    return rows


def read_metadata(path: Path) -> dict[str, str]:
    values: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        key, separator, value = line.partition("=")
        if not separator or not key or key in values:
            raise ReceiptError(f"invalid metadata line: {line!r}")
        values[key] = value
    return values


def resolve_run_root(repo: Path, value: str) -> Path:
    candidate = Path(value)
    if candidate.is_absolute():
        raise ReceiptError(f"run root must be repository-relative: {value}")
    evidence_root = (repo / "target" / "tui-evidence").resolve()
    run_root = (repo / candidate).resolve()
    try:
        run_root.relative_to(evidence_root)
    except ValueError as error:
        raise ReceiptError(f"run root escapes TUI evidence: {value}") from error
    return run_root


def validate_row(repo: Path, row: dict[str, str], matrix_names: set[str]) -> dict[str, object]:
    name = row["name"]
    if name not in matrix_names:
        raise ReceiptError(f"row is not in the canonical matrix: {name}")
    run_root = resolve_run_root(repo, row["run_root"])
    if not run_root.is_dir():
        raise ReceiptError(f"row run root is missing: {run_root}")
    if run_root.name != row["run_uuid"]:
        raise ReceiptError(f"run UUID does not match its directory: {name}")
    metadata_path = run_root / "tui-capture-metadata.txt"
    validation_path = run_root / "tui-capture-validation.json"
    manifest_path = run_root / "tui-source-manifest.sha256"
    image_path = run_root / "tui-mvp.png"
    for required in (metadata_path, validation_path, manifest_path, image_path):
        if not required.is_file():
            raise ReceiptError(f"row evidence is missing {required.name}: {name}")
    metadata = read_metadata(metadata_path)
    if metadata.get("matrix_row") != name:
        raise ReceiptError(f"metadata matrix_row differs: {name}")
    if metadata.get("run_uuid") != row["run_uuid"]:
        raise ReceiptError(f"metadata run_uuid differs: {name}")
    if metadata.get("source_manifest_sha256") != row["source_manifest_sha256"]:
        raise ReceiptError(f"metadata source manifest differs: {name}")
    if metadata.get("binary_sha256") != row["binary_sha256"]:
        raise ReceiptError(f"metadata binary hash differs: {name}")
    if sha256_file(manifest_path) != row["source_manifest_sha256"]:
        raise ReceiptError(f"source manifest bytes differ: {name}")
    if sha256_file(manifest_path) != metadata["source_manifest_sha256"]:
        raise ReceiptError(f"source manifest binding differs: {name}")
    try:
        validation = json.loads(validation_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise ReceiptError(f"invalid validation receipt: {name}") from error
    if validation.get("status") != "pass":
        raise ReceiptError(f"row validation is not passing: {name}")
    if validation.get("run_uuid") != row["run_uuid"]:
        raise ReceiptError(f"validation run_uuid differs: {name}")
    if validation.get("source_manifest_sha256") != row["source_manifest_sha256"]:
        raise ReceiptError(f"validation source manifest differs: {name}")
    if validation.get("binary_sha256") != row["binary_sha256"]:
        raise ReceiptError(f"validation binary hash differs: {name}")
    return {
        "name": name,
        "run_uuid": row["run_uuid"],
        "run_root": row["run_root"],
        "source_manifest_sha256": row["source_manifest_sha256"],
        "binary_sha256": row["binary_sha256"],
        "validation_receipt": validation_path.name,
        "validation_sha256": sha256_file(validation_path),
        "image": image_path.name,
        "image_sha256": sha256_file(image_path),
        "captured_at": metadata.get("captured_at", ""),
        "page": metadata.get("page", ""),
        "device": metadata.get("device", ""),
        "scene": metadata.get("scene", ""),
    }


def validate_full_matrix_provenance(
    rows: list[dict[str, object]], live_source_sha256: str
) -> tuple[str, str]:
    """Require one binary and one current source across a full matrix."""
    if not rows:
        raise ReceiptError("full matrix has no captured rows")
    binaries = {str(row.get("binary_sha256", "")) for row in rows}
    sources = {str(row.get("source_manifest_sha256", "")) for row in rows}
    if "" in binaries:
        raise ReceiptError("full matrix contains a row without binary_sha256")
    if "" in sources:
        raise ReceiptError("full matrix contains a row without source_manifest_sha256")
    if len(binaries) != 1:
        raise ReceiptError(
            "full matrix mixes binary_sha256 values: " + ", ".join(sorted(binaries))
        )
    if len(sources) != 1:
        raise ReceiptError(
            "full matrix mixes source_manifest_sha256 values: "
            + ", ".join(sorted(sources))
        )
    source = next(iter(sources))
    binary = next(iter(binaries))
    if source != live_source_sha256:
        raise ReceiptError(
            "full matrix source manifest is stale: "
            f"recorded={source} live={live_source_sha256}"
        )
    return source, binary


def validate_full_matrix_receipt(
    receipt: dict[str, object],
    matrix_names: list[str],
    live_source_sha256: str,
) -> tuple[str, str]:
    """Validate an existing full-matrix receipt without trusting its counters."""
    if receipt.get("kind") != "tui-matrix-receipt":
        raise ReceiptError("receipt kind is not tui-matrix-receipt")
    if receipt.get("status") != "pass":
        raise ReceiptError("receipt status is not pass")
    if receipt.get("scope") != "full-matrix":
        raise ReceiptError("receipt scope is not full-matrix")
    if receipt.get("schema_version") not in (1, 2):
        raise ReceiptError("receipt schema_version is unsupported")
    rows = receipt.get("rows")
    if not isinstance(rows, list) or not all(isinstance(row, dict) for row in rows):
        raise ReceiptError("receipt rows are missing or malformed")
    typed_rows = [dict(row) for row in rows]
    if receipt.get("matrix_rows") != len(matrix_names):
        raise ReceiptError(
            f"receipt matrix_rows={receipt.get('matrix_rows')} expected={len(matrix_names)}"
        )
    if receipt.get("captured_rows") != len(typed_rows):
        raise ReceiptError(
            f"receipt captured_rows={receipt.get('captured_rows')} rows={len(typed_rows)}"
        )
    if len(typed_rows) != len(matrix_names):
        raise ReceiptError(
            f"receipt has {len(typed_rows)} rows, expected {len(matrix_names)}"
        )
    names = [str(row.get("name", "")) for row in typed_rows]
    if names != matrix_names:
        raise ReceiptError("receipt row names or order differ from the canonical matrix")
    source, binary = validate_full_matrix_provenance(typed_rows, live_source_sha256)
    recorded_source = receipt.get("source_manifest_sha256")
    recorded_binary = receipt.get("binary_sha256")
    if recorded_source is not None and recorded_source != source:
        raise ReceiptError("receipt source_manifest_sha256 differs from its rows")
    if recorded_binary is not None and recorded_binary != binary:
        raise ReceiptError("receipt binary_sha256 differs from its rows")
    return source, binary


def build_receipt(
    repo: Path,
    matrix: Path,
    rows_path: Path,
    scope: str,
) -> dict[str, object]:
    matrix_names = read_matrix(matrix)
    matrix_set = set(matrix_names)
    rows = read_rows(rows_path)
    seen: set[str] = set()
    validated: list[dict[str, object]] = []
    for row in rows:
        if row["name"] in seen:
            raise ReceiptError(f"duplicate matrix row: {row['name']}")
        seen.add(row["name"])
        validated.append(validate_row(repo, row, matrix_set))
    if scope == "full-matrix":
        missing = matrix_set - seen
        extra = seen - matrix_set
        if missing or extra:
            raise ReceiptError(
                f"full matrix row set differs: missing={sorted(missing)} "
                f"extra={sorted(extra)}"
            )
        if len(validated) != len(matrix_names):
            raise ReceiptError(
                f"full matrix has {len(validated)} rows, expected {len(matrix_names)}"
            )
        live_source_sha256 = current_source_manifest_sha256(repo)
        source_sha256, binary_sha256 = validate_full_matrix_provenance(
            validated, live_source_sha256
        )
    receipt = {
        "schema_version": 2,
        "kind": "tui-matrix-receipt",
        "status": "pass",
        "scope": scope,
        "created_at": datetime.now(UTC).isoformat(timespec="seconds"),
        "matrix": matrix.name,
        "matrix_rows": len(matrix_names),
        "captured_rows": len(validated),
        "rows": sorted(validated, key=lambda row: matrix_names.index(str(row["name"]))),
    }
    if scope == "full-matrix":
        receipt["source_manifest_sha256"] = source_sha256
        receipt["binary_sha256"] = binary_sha256
    return receipt


def self_test() -> int:
    matrix_names = ["applications", "cpu"]
    live_source = "current-source"

    def row(name: str, source: str, binary: str) -> dict[str, object]:
        return {
            "name": name,
            "source_manifest_sha256": source,
            "binary_sha256": binary,
        }

    def receipt(
        rows: list[dict[str, object]],
        *,
        matrix_rows: int = 2,
        captured_rows: int = 2,
    ) -> dict[str, object]:
        return {
            "schema_version": 2,
            "kind": "tui-matrix-receipt",
            "status": "pass",
            "scope": "full-matrix",
            "matrix_rows": matrix_rows,
            "captured_rows": captured_rows,
            "source_manifest_sha256": live_source,
            "binary_sha256": "binary-a",
            "rows": rows,
        }

    def expect_failure(label: str, value: dict[str, object]) -> None:
        try:
            validate_full_matrix_receipt(value, matrix_names, live_source)
        except ReceiptError:
            return
        raise ReceiptError(f"self-test expected failure: {label}")

    try:
        source, binary = validate_full_matrix_receipt(
            receipt(
                [
                    row("applications", live_source, "binary-a"),
                    row("cpu", live_source, "binary-a"),
                ]
            ),
            matrix_names,
            live_source,
        )
        if (source, binary) != (live_source, "binary-a"):
            raise ReceiptError("self-test current receipt returned the wrong provenance")
        expect_failure(
            "mixed binary",
            receipt(
                [
                    row("applications", live_source, "binary-a"),
                    row("cpu", live_source, "binary-b"),
                ]
            ),
        )
        expect_failure(
            "mixed source",
            receipt(
                [
                    row("applications", live_source, "binary-a"),
                    row("cpu", "another-source", "binary-a"),
                ]
            ),
        )
        expect_failure(
            "stale source",
            receipt(
                [
                    row("applications", "old-source", "binary-a"),
                    row("cpu", "old-source", "binary-a"),
                ]
            ),
        )
        expect_failure(
            "single row masquerading as full matrix",
            receipt(
                [row("applications", live_source, "binary-a")],
                captured_rows=1,
            ),
        )
    except ReceiptError as error:
        print(f"tui_matrix_receipt.py self-test: FAIL: {error}", file=sys.stderr)
        return 1
    print("tui_matrix_receipt.py self-test: PASS")
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo-root", type=Path)
    parser.add_argument("--matrix", type=Path)
    parser.add_argument("--rows", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--scope", choices=("full-matrix", "targeted"))
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()
    if any(value is None for value in (args.repo_root, args.matrix, args.rows, args.output, args.scope)):
        parser.error("all paths and --scope are required unless --self-test is used")
    try:
        receipt = build_receipt(
            args.repo_root.resolve(),
            args.matrix.resolve(),
            args.rows.resolve(),
            args.scope,
        )
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(
            json.dumps(receipt, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
    except (OSError, ReceiptError) as error:
        print(f"TUI matrix receipt: FAIL: {error}", file=sys.stderr)
        return 1
    print(
        f"TUI matrix receipt: PASS scope={args.scope} "
        f"rows={receipt['captured_rows']}/{receipt['matrix_rows']}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
