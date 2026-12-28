#!/usr/bin/env python3
"""Fail-closed contract guard for the remaining TUI capture matrix.

NSH is the GPUI-hosted desktop product; its real-device capture route lands
with the NSH parity acceptance. The TUI is the committed capture surface today,
so this guard verifies that every declared TUI scenario is consumed by the
committed runner and that the matrix is non-empty.

The default invocation is deliberately contract-only. It does not inspect a
capture directory and must not be read as fresh visual evidence. Use
``--require-fresh`` when a real, current full-matrix capture is an explicit
requirement for the caller.
"""

from __future__ import annotations

import argparse
import csv
import importlib.util
import json
import sys
import tempfile
from pathlib import Path


class CoverageError(RuntimeError):
    """Raised when the TUI capture contract is missing or empty."""


MATRIX = Path("scripts/capture_tui_scenarios.tsv")
RUNNER = Path("scripts/capture-tui.sh")
REQUIRED_COLUMNS = {"name", "page", "device", "columns", "lines", "skin"}


def read_matrix(root: Path) -> list[dict[str, str]]:
    path = root / MATRIX
    if not path.is_file():
        raise CoverageError(f"missing TUI capture matrix: {MATRIX}")
    with path.open(newline="", encoding="utf-8") as stream:
        rows = list(csv.DictReader(stream, delimiter="\t"))
    if not rows:
        raise CoverageError(f"empty TUI capture matrix: {MATRIX}")
    missing = REQUIRED_COLUMNS - set(rows[0])
    if missing:
        raise CoverageError(f"{MATRIX} is missing columns: {sorted(missing)}")
    return rows


def _tui_matrix_receipt_module():
    """Load the TUI receipt validator without duplicating its schema here."""
    path = Path(__file__).parent.parent / "tui_matrix_receipt.py"
    spec = importlib.util.spec_from_file_location("tui_matrix_receipt", path)
    if spec is None or spec.loader is None:
        raise CoverageError(f"cannot load TUI matrix receipt validator: {path}")
    scripts = str(path.parent)
    if scripts not in sys.path:
        sys.path.insert(0, scripts)
    module = importlib.util.module_from_spec(spec)
    try:
        spec.loader.exec_module(module)
    except (OSError, ImportError, ValueError) as error:
        raise CoverageError(f"cannot load TUI matrix receipt validator: {error}") from error
    return module


def validate_fresh_capture(root: Path) -> dict[str, object]:
    """Require the durable full-matrix receipt to match the live TUI source."""
    latest = root / "target" / "tui-evidence" / "matrix-latest"
    if not latest.is_symlink():
        raise CoverageError(
            "fresh TUI capture is unavailable: target/tui-evidence/matrix-latest "
            "is not a symlink"
        )
    receipt_path = latest / "tui-matrix-receipt.json"
    if not receipt_path.is_file():
        raise CoverageError(f"fresh TUI matrix receipt is missing: {receipt_path}")
    try:
        payload = json.loads(receipt_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise CoverageError(f"fresh TUI matrix receipt is invalid: {receipt_path}") from error
    if not isinstance(payload, dict):
        raise CoverageError(f"fresh TUI matrix receipt is not an object: {receipt_path}")

    validator = _tui_matrix_receipt_module()
    try:
        matrix_names = validator.read_matrix(root / MATRIX)
        live_source = validator.current_source_manifest_sha256(root)
        source, binary = validator.validate_full_matrix_receipt(
            payload, matrix_names, live_source
        )
    except (OSError, ValueError, validator.ReceiptError) as error:
        raise CoverageError(f"fresh TUI capture is not current: {error}") from error
    return {
        "fresh_capture": True,
        "source_manifest_sha256": source,
        "binary_sha256": binary,
        "matrix_rows": len(matrix_names),
    }


def validate(root: Path, *, require_fresh: bool = False) -> dict[str, object]:
    rows = read_matrix(root)
    runner = root / RUNNER
    if not runner.is_file():
        raise CoverageError(f"missing TUI capture runner: {RUNNER}")
    source = runner.read_text(encoding="utf-8")
    if MATRIX.name not in source:
        raise CoverageError(f"{RUNNER} does not consume {MATRIX.name}")
    pages = sorted({row["page"] for row in rows})
    devices = sorted({row["device"] for row in rows})
    summary: dict[str, object] = {
        "contract_only": not require_fresh,
        "fresh_capture": False,
        "rows": len(rows),
        "pages": pages,
        "devices": devices,
    }
    if require_fresh:
        summary.update(validate_fresh_capture(root))
    return summary


def self_test() -> int:
    with tempfile.TemporaryDirectory() as temporary:
        root = Path(temporary)
        scripts = root / "scripts"
        scripts.mkdir()
        matrix = root / MATRIX
        matrix.write_text(
            "name\tpage\tdevice\tcolumns\tlines\tskin\n"
            "performance\tperformance\tcpu\t120\t36\tgnome-dark\n",
            encoding="utf-8",
        )
        (root / RUNNER).write_text(f"cat {MATRIX.name}\n", encoding="utf-8")
        summary = validate(root)
        if summary["contract_only"] is not True or summary["fresh_capture"] is not False:
            raise AssertionError("default coverage must be explicitly contract-only")
        try:
            validate(root, require_fresh=True)
        except CoverageError:
            pass
        else:
            raise AssertionError("missing real capture must fail when fresh mode is required")

        empty = root / "empty"
        (empty / "scripts").mkdir(parents=True)
        (empty / MATRIX).write_text(
            "name\tpage\tdevice\tcolumns\tlines\tskin\n", encoding="utf-8"
        )
        try:
            read_matrix(empty)
        except CoverageError:
            pass
        else:
            raise AssertionError("an empty TUI matrix must fail closed")
    print("visual capture coverage self-test: PASS")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo-root", type=Path, default=Path.cwd())
    parser.add_argument(
        "--require-fresh",
        "--require-real-capture",
        dest="require_fresh",
        action="store_true",
        help="opt in to requiring a current real full-matrix TUI capture",
    )
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    try:
        summary = validate(args.repo_root.resolve(), require_fresh=args.require_fresh)
    except (CoverageError, OSError, KeyError) as error:
        print(f"visual capture coverage: FAIL: {error}", file=sys.stderr)
        return 1
    if summary["contract_only"]:
        print(
            "visual capture coverage: SKIP "
            "(contract-only; fresh visual evidence was not checked; "
            "use --require-fresh to require it) "
            f"TUI {summary['rows']} rows/{len(summary['pages'])} pages/"
            f"{len(summary['devices'])} devices"
        )
    else:
        print(
            "visual capture coverage: PASS "
            "(contract + fresh TUI matrix evidence) "
            f"{summary['matrix_rows']} rows, "
            f"source={summary['source_manifest_sha256']}"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
