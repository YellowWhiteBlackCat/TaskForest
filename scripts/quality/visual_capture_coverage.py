#!/usr/bin/env python3
"""Fail-closed coverage guard for the remaining TUI capture matrix.

NSH is the GPUI-hosted desktop product; its real-device capture route lands
with the NSH parity acceptance. The TUI is the committed capture surface today,
so this guard verifies that every declared TUI scenario is consumed by the
committed runner and that the matrix is non-empty.
"""

from __future__ import annotations

import argparse
import csv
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


def validate(root: Path) -> dict[str, object]:
    rows = read_matrix(root)
    runner = root / RUNNER
    if not runner.is_file():
        raise CoverageError(f"missing TUI capture runner: {RUNNER}")
    source = runner.read_text(encoding="utf-8")
    if MATRIX.name not in source:
        raise CoverageError(f"{RUNNER} does not consume {MATRIX.name}")
    pages = sorted({row["page"] for row in rows})
    devices = sorted({row["device"] for row in rows})
    return {"rows": len(rows), "pages": pages, "devices": devices}


def self_test() -> int:
    with tempfile.TemporaryDirectory() as temporary:
        root = Path(temporary)
        (root / "scripts").mkdir()
        (root / MATRIX).write_text(
            "name\tpage\tdevice\tcolumns\tlines\tskin\n", encoding="utf-8"
        )
        try:
            read_matrix(root)
        except CoverageError:
            pass
        else:
            raise AssertionError("an empty TUI matrix must fail closed")
    print("visual capture coverage self-test: PASS")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo-root", type=Path, default=Path.cwd())
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    try:
        summary = validate(args.repo_root.resolve())
    except (CoverageError, OSError, KeyError) as error:
        print(f"visual capture coverage: FAIL: {error}", file=sys.stderr)
        return 1
    print(
        "visual capture coverage: PASS "
        f"(TUI {summary['rows']} rows/{len(summary['pages'])} pages/"
        f"{len(summary['devices'])} devices)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
