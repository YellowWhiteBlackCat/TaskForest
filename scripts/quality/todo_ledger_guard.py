#!/usr/bin/env python3
"""Validate the public TODO ledger's version, target and single-home rules.

The ledger lives in `todo/` with its roadmap in `plans/`; this guard is invoked
directly from the repository root.

Rules enforced:
  1. every task header carries `[line: ...] [version: ...] [kind: ...]
     [target: ...]`;
  2. a task ID appears exactly once across now/past/future/archive and the
     100-item UIKIT child ledger;
  3. statuses, versions, kinds and targets are from the documented vocabularies;
  4. a task's home matches its status: DONE only in archive, PENDING VERIFY only
     in past, IN PROGRESS only in now, external only for BLOCKED;
  5. bug entries are due in the current release window; arch-risk entries are due
     within three versions;
  6. `now.md` only holds the current release window (0.7.2); `future.md`
     only holds windows after it.

Closed work is history, not a schedule: entries already marked `DONE` in
`archive.md` keep the version they shipped in and are exempt from the due-date
rules, which only govern open work.
"""

from __future__ import annotations

import argparse
import re
import sys
from collections import Counter
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
TODO = REPO / "todo"
LIVE = ("now.md", "past.md", "future.md")
LEDGERS = LIVE + ("archive.md",)
CHILD = "zhuge_ui_kit_enterprise_100_todo.md"
MANUAL = "manual.md"

HEADER = re.compile(
    r"^### (?P<id>[A-Z][A-Z0-9]*(?:-[A-Z0-9]+)*) `(?P<status>[A-Z ]+)`"
    r" \[line: (?P<line>[a-z0-9-]+)\]"
    r" \[version: (?P<version>[0-9]+\.[0-9]+\.[0-9]+|external)\]"
    r" \[kind: (?P<kind>[a-z-]+)\]"
    r" \[target: (?P<target>[a-z0-9-]+)\]："
)

STATUSES = {
    "OPEN",
    "IN PROGRESS",
    "BLOCKED",
    "PENDING VERIFY",
    "ACCEPTED DIFFERENCE",
    "DONE",
}
KINDS = {"bug", "arch-risk", "feature", "refactor", "test", "docs", "release", "infra"}
VERSIONS = {
    "0.6.0",
    "0.6.1",
    "0.6.2",
    "0.7.0",
    "0.7.1",
    "0.7.2",
    "0.8.0",
    "0.9.0",
    "1.0.0",
    "external",
}
TARGETS = {
    "core",
    "gpui",
    "nsh",
    "iced",
    "tui",
    "bevy",
    "platform-linux",
    "platform-windows",
    "platform-macos",
    "platform",
    "zhuge-ui-core",
    "zhuge-ui-tokens",
    "zhuge-ui-kit",
    "zhuge-ui-kit-bevy",
    "zhuge-ui-kit-iced",
    "zhuge-ui-kit-gpui",
    "zhuge-ui-kit-ratatui",
    "infra",
}
CURRENT = "0.7.2"
NEXT = "0.8.0"
ARCH_DEADLINE = "0.9.0"
ROADMAP = REPO / "plans" / "2026-12-02-product-roadmap-0.7-1.0.md"
ROADMAP_ID = re.compile(r"`([A-Z][A-Z0-9]*(?:-[A-Z0-9]+)*)`")

# ADR-066 retired the independent GPUI/Iced/Bevy product surfaces.  These IDs
# remain in the public roadmap only as explicitly labelled historical context;
# this exact set is the controlled exception, not a general unknown-ID bypass.
ADR066_LEGACY_ROADMAP_IDS = {
    "BEVY-0701",
    "BEVY-0801",
    "BEVY-0802",
    "BEVY-0901",
    "BEVY-0902",
    "BEVY-1001",
    "BEVY-1002",
    "BEVY-1003",
    "BEVY-194",
    "GLASS-08",
    "GPUI-0701",
    "GPUI-0801",
    "GPUI-0802",
    "GPUI-0901",
    "GPUI-0902",
    "GPUI-1001",
    "GPUI-1002",
    "GPUI-1003",
    "ICED-055",
    "ICED-0701",
    "ICED-0801",
    "ICED-0802",
    "ICED-0901",
    "ICED-0902",
    "ICED-1001",
    "ICED-1002",
    "ICED-1003",
    "UIFRAME-154",
}


def version_key(version: str) -> tuple[int, ...] | None:
    if version == "external":
        return None
    return tuple(int(part) for part in version.split("."))


def iter_headers(path: Path) -> list[tuple[int, str]]:
    headers = []
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if line.startswith("### "):
            headers.append((number, line))
    return headers


def check_text(
    path: Path, name: str, problems: list[str], *, require_fields: bool = True
) -> list[tuple[str, dict[str, str]]]:
    parsed = []
    for number, line in iter_headers(path):
        match = HEADER.match(line)
        if not match:
            if require_fields:
                problems.append(
                    f"{name}:{number}: header lacks [line]/[version]/[kind]/[target]"
                )
            continue
        data = match.groupdict()
        parsed.append((data["id"], data))
        if not require_fields:
            continue
        if data["status"] not in STATUSES:
            problems.append(f"{name}:{number}: invalid status {data['status']!r}")
        if data["version"] not in VERSIONS:
            problems.append(f"{name}:{number}: invalid version {data['version']!r}")
        if data["kind"] not in KINDS:
            problems.append(f"{name}:{number}: invalid kind {data['kind']!r}")
        if data["target"] not in TARGETS:
            problems.append(f"{name}:{number}: invalid target {data['target']!r}")
        if data["status"] == "DONE" and name != "archive.md":
            problems.append(f"{name}:{number}: DONE must live in archive.md")
        if data["status"] == "PENDING VERIFY" and name != "past.md":
            problems.append(f"{name}:{number}: PENDING VERIFY must live in past.md")
        if data["status"] == "IN PROGRESS" and name != "now.md":
            problems.append(f"{name}:{number}: IN PROGRESS must live in now.md")
        if data["version"] == "external" and data["status"] != "BLOCKED":
            problems.append(f"{name}:{number}: external version requires BLOCKED")
    return parsed


def check_sla(parsed: dict[str, dict[str, str]], problems: list[str]) -> None:
    for task_id, data in parsed.items():
        if data["version"] == "external":
            continue
        if data["status"] == "DONE":
            # Closed work is history: it keeps the version it shipped in.
            continue
        version = data["version"]
        if data["kind"] == "bug" and version_key(version) > version_key(CURRENT):
            problems.append(f"{task_id}: bug due in {CURRENT}, scheduled {version}")
        if data["kind"] == "arch-risk" and version_key(version) > version_key(ARCH_DEADLINE):
            problems.append(f"{task_id}: arch-risk due by {ARCH_DEADLINE}, scheduled {version}")
        if data["kind"] == "bug" and version_key(version) < version_key(CURRENT):
            problems.append(f"{task_id}: bug cannot be scheduled in a released version")


def check_plans() -> int:
    plans = REPO / "plans"
    problems: list[str] = []
    current = sorted(plans.glob("*.md"))
    if len(current) > 8:
        problems.append(f"plans/: {len(current)} root plans; archive old receipts first")
    for path in current:
        if path.name.startswith("tmp-") or "corrupt" in path.name:
            problems.append(f"plans/: accident snapshot left in root: {path.name}")
    if problems:
        print(f"TODO plans guard FAILED ({len(problems)} problem(s)):")
        for problem in problems:
            print(f"  - {problem}")
        return 1
    print(f"TODO plans guard OK: {len(current)} current plan(s)")
    return 0


def check_roadmap(seen: dict[str, tuple[str, dict[str, str]]], problems: list[str]) -> None:
    if not ROADMAP.is_file():
        problems.append(f"roadmap: missing {ROADMAP.relative_to(REPO)}")
        return
    text = ROADMAP.read_text(encoding="utf-8")
    for version in ("0.6.1", "0.6.2", "0.7.0", "0.8.0", "0.9.0", "1.0.0"):
        if f"## {version}" not in text and f"| `{version}`" not in text:
            problems.append(f"roadmap: missing version window {version}")
    roadmap_ids = set(ROADMAP_ID.findall(text))
    unknown = sorted(
        task_id
        for task_id in roadmap_ids
        if (
            task_id not in seen
            and task_id not in ADR066_LEGACY_ROADMAP_IDS
            and re.search(r"-\d", task_id)
        )
    )
    for task_id in unknown:
        problems.append(f"roadmap: {task_id} has no ledger home")
    for task_id, (name, data) in seen.items():
        if name != "future.md" or data["version"] == "external":
            continue
        if task_id.startswith("UIKIT-"):
            continue
        if task_id not in roadmap_ids:
            problems.append(f"roadmap: {task_id} missing from product roadmap")


def check_manual(seen: dict[str, tuple[str, dict[str, str]]], problems: list[str]) -> None:
    """External conditions live in one place and never block a window."""
    for task_id, (name, data) in seen.items():
        external = data["version"] == "external"
        if external and name != MANUAL:
            problems.append(
                f"{task_id}: external entry must live in {MANUAL}, found in {name}"
            )
        if name == MANUAL and not (external and data["status"] == "BLOCKED"):
            problems.append(
                f"{task_id}: {MANUAL} entries must be BLOCKED with version external"
            )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--plans", action="store_true")
    args = parser.parse_args()

    if args.self_test:
        return self_test()
    if args.plans:
        return check_plans()

    problems: list[str] = []
    seen: dict[str, tuple[str, dict[str, str]]] = {}
    for name in LEDGERS + (CHILD, MANUAL):
        path = TODO / name
        if not path.is_file():
            problems.append(f"{name}: missing")
            continue
        active = name != "archive.md"
        for task_id, data in check_text(path, name, problems, require_fields=active):
            if task_id in seen:
                problems.append(
                    f"{task_id}: duplicated in {seen[task_id][0]} and {name}"
                )
            else:
                seen[task_id] = (name, data)

    check_sla({task_id: data for task_id, (_, data) in seen.items()}, problems)
    check_roadmap(seen, problems)
    check_manual(seen, problems)

    now = TODO / "now.md"
    if now.is_file():
        for number, line in iter_headers(now):
            match = HEADER.match(line)
            if match and match.group("version") not in (CURRENT, "external"):
                problems.append(
                    f"now.md:{number}: {match.group('id')} is outside the {CURRENT} window"
                )

    future = TODO / "future.md"
    if future.is_file():
        for number, line in iter_headers(future):
            match = HEADER.match(line)
            if not match:
                continue
            version = match.group("version")
            if version == "external":
                continue
            if version_key(version) <= version_key(CURRENT):
                problems.append(
                    f"future.md:{number}: {match.group('id')} is not in a future window"
                )

    if problems:
        print(f"TODO ledger guard FAILED ({len(problems)} problem(s)):")
        for problem in problems:
            print(f"  - {problem}")
        return 1

    counts = Counter(data["status"] for _, data in seen.values())
    print(
        f"TODO ledger guard OK: {len(seen)} unique task(s); "
        + ", ".join(f"{status}={count}" for status, count in sorted(counts.items()))
    )
    return 0


def self_test() -> int:
    cases = [
        (
            "valid",
            "### CORE-01 `OPEN` [line: mainline] [version: 0.6.1] [kind: bug] [target: core]：x",
            True,
        ),
        (
            "current window",
            "### CORE-01 `OPEN` [line: mainline] [version: 0.7.2] [kind: bug] [target: core]：x",
            True,
        ),
        (
            "missing target",
            "### CORE-01 `OPEN` [line: mainline] [version: 0.6.1] [kind: bug]：x",
            False,
        ),
        (
            "bad target",
            "### CORE-01 `OPEN` [line: mainline] [version: 0.6.1] [kind: bug] [target: unknown]：x",
            False,
        ),
        (
            "external open",
            "### CORE-01 `OPEN` [line: mainline] [version: external] [kind: feature] [target: core]：x",
            False,
        ),
    ]
    failed = 0
    for name, line, expected in cases:
        match = HEADER.match(line)
        ok = bool(match)
        if match:
            ok = (
                match.group("status") in STATUSES
                and match.group("kind") in KINDS
                and match.group("target") in TARGETS
                and not (
                    match.group("version") == "external"
                    and match.group("status") != "BLOCKED"
                )
            )
        if ok != expected:
            print(f"  FAIL {name}: expected {expected}, got {ok}")
            failed += 1
        else:
            print(f"  ok   {name}")

    sla = [
        ("bug in current release window", "0.7.2", "bug", "OPEN", True),
        ("bug late", "0.8.0", "bug", "OPEN", False),
        ("closed bug in a released version", "0.7.1", "bug", "DONE", True),
        ("arch-risk at deadline", "0.9.0", "arch-risk", "OPEN", True),
        ("arch-risk late", "1.0.0", "arch-risk", "OPEN", False),
    ]
    for name, version, kind, status, expected in sla:
        ok = True
        if status != "DONE":
            if kind == "bug" and version_key(version) > version_key(CURRENT):
                ok = False
            if kind == "bug" and version_key(version) < version_key(CURRENT):
                ok = False
        if kind == "arch-risk" and version_key(version) > version_key(ARCH_DEADLINE):
            ok = False
        if ok != expected:
            print(f"  FAIL {name}: expected {expected}, got {ok}")
            failed += 1
        else:
            print(f"  ok   {name}")

    legacy_ok = (
        "GPUI-0701" in ADR066_LEGACY_ROADMAP_IDS
        and "GPUI-9999" not in ADR066_LEGACY_ROADMAP_IDS
    )
    if legacy_ok:
        print("  ok   ADR-066 legacy IDs are explicit and bounded")
    else:
        print("  FAIL ADR-066 legacy ID set is not bounded")
        failed += 1

    print(f"TODO ledger guard self-test: {'PASS' if failed == 0 else 'FAIL'}")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
