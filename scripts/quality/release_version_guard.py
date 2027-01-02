#!/usr/bin/env python3
"""Guard the workspace-wide 0.8.0-alpha1 release boundary."""
from pathlib import Path
import re
import sys


EXPECTED = "0.8.0-alpha1"


def main() -> int:
    root = Path(__file__).resolve().parents[2]
    paths = [root / "Cargo.toml", *sorted((root / "crates").glob("*/Cargo.toml"))]
    errors: list[str] = []
    seen: set[str] = set()
    for path in paths:
        text = path.read_text(encoding="utf-8")
        package = re.search(r"(?ms)^\[package\]\s*(.*?)(?=^\[|\Z)", text)
        if not package:
            continue
        name = re.search(r'^name\s*=\s*"([^"]+)"$', package.group(1), re.M)
        version = re.search(r'^version\s*=\s*"([^"]+)"$', package.group(1), re.M)
        if not name or not version:
            continue
        package_name, package_version = name.group(1), version.group(1)
        seen.add(package_name)
        if package_version != EXPECTED:
            errors.append(
                f"{path.relative_to(root)}: {package_name}={package_version}, expected {EXPECTED}"
            )
    if not seen:
        errors.append("no workspace package manifests found")
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print("release-version-boundary: PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
