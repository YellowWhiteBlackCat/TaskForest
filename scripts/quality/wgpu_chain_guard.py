#!/usr/bin/env python3
"""Guard the documented wgpu dependency topology.

The workspace intentionally carries three wgpu major lines for different
frontend stacks. This guard prevents Cargo.lock and todo/future.md from
silently drifting back to the stale two-line description. It is deliberately
read-only and uses only the checked-in lockfile and documentation.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

EXPECTED = ("27.0.1", "30.0.2", "31.0.1")
WGPUT_PACKAGE = re.compile(
    r'^\[\[package\]\]\s*'
    r'name = "wgpu"\s*'
    r'version = "([^"]+)"',
    re.MULTILINE,
)
DOC_MARKER = chr(96) + "wgpu" + chr(96) + " 27/30/31 三条外部链"


def read_wgpu_versions(lock_text: str) -> tuple[str, ...]:
    """Return wgpu package versions in lockfile order."""
    return tuple(WGPUT_PACKAGE.findall(lock_text))


def check(lock_path: Path, future_path: Path) -> list[str]:
    errors: list[str] = []
    versions = read_wgpu_versions(lock_path.read_text(encoding="utf-8"))
    if versions != EXPECTED:
        errors.append(
            f"Cargo.lock wgpu topology {versions!r} != expected {EXPECTED!r}"
        )
    if DOC_MARKER not in future_path.read_text(encoding="utf-8"):
        errors.append(
            "todo/future.md is missing the explicit 27/30/31 external-chain marker"
        )
    return errors


def self_test() -> int:
    sample = (
        '[[package]]\nname = "wgpu"\nversion = "27.0.1"\n\n'
        '[[package]]\nname = "wgpu"\nversion = "30.0.2"\n\n'
        '[[package]]\nname = "wgpu"\nversion = "31.0.1"\n'
    )
    assert read_wgpu_versions(sample) == EXPECTED
    assert read_wgpu_versions(sample.replace("31.0.1", "30.0.3")) != EXPECTED
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[2])
    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()

    repo = args.repo
    errors = check(repo / "Cargo.lock", repo / "todo" / "future.md")
    if errors:
        for error in errors:
            print(f"wgpu-chain-guard: ERROR: {error}", file=sys.stderr)
        return 1
    print("wgpu-chain-guard: PASS (27.0.1 / 30.0.2 / 31.0.1)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
