#!/usr/bin/env python3
"""Derive the four-frontend capture -> parity-token map.

The four capture matrices name rows differently: GPUI keeps the parity token in
its `scenario` column and uses `name` for the device/skin variant, while Iced,
Bevy, and TUI pack `token + suffix` into `name`. This script reduces every row
to one of four kinds so the Contact Sheet generator (UIKIT-058) can join rows
across frontends without renaming any existing capture row.

Output is deterministic: run it after editing a matrix and commit the TSV.
"""

from __future__ import annotations

import csv
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

MATRICES = {
    "gpui": ROOT / "scripts/capture_scenarios.tsv",
    "iced": ROOT / "scripts/capture_iced_scenarios.tsv",
    "bevy": ROOT / "scripts/capture_bevy_scenarios.tsv",
    "tui": ROOT / "scripts/capture_tui_scenarios.tsv",
}

OUTPUT = ROOT / "scripts/parity/capture_scenario_map.tsv"

# Longest-first so `-compact-dark` is consumed before `-compact`.
AXIS_SUFFIXES: tuple[tuple[str, str], ...] = (
    ("-compact-dark", "compact+dark"),
    ("-compact-light", "compact+light"),
    ("-windows-dark", "windows-dark"),
    ("-macos-light", "macos-light"),
    ("-kde-dark", "kde-dark"),
    ("-gnome-light", "gnome-light"),
    ("-gnome-dark", "gnome-dark"),
    ("-eyeforest", "eyeforest"),
    ("-theme", "theme"),
    ("-80x24", "compact"),
    ("-compact", "compact"),
    ("-normal", "normal"),
    ("-narrow", "narrow"),
    ("-short", "short"),
    ("-tall", "tall"),
    ("-wide", "wide"),
    ("-light", "light"),
    ("-dark", "dark"),
    ("-zh", "zh"),
)

# Compound variants whose axis word sits mid-name
# (`applications-card-lane-details-compact`). Tried only after the direct
# reduction fails, because several parity tokens themselves end in `-details`
# (`process-network-details-compact`).
AXIS_INFIXES: tuple[tuple[str, str], ...] = (
    ("-details-", "details"),
    ("-optical-menu-", "optical"),
    ("-optical-", "optical"),
)

# Page-level aliases: a matrix page is not a parity token.
PAGE_ALIASES = {
    "processes": "apps",
    "applications": "apps",
    "sessions": "users",
}

# Capture-only sub-scenarios that exercise a sub-surface of an audited scene.
# They stay in the matrices (and are still runner-verified) but must not be
# mistaken for a sixtieth parity token: the audit owns the product contract,
# and the parent scene already carries the behavior evidence.
SCENARIO_ALIASES = {
    "apps-container-group": "apps-group-expanded",
    "performance-chart-detached": "history-replay",
}

# Some GPUI baseline rows put the density axis as a prefix (`compact-settings`).
AXIS_PREFIXES: tuple[tuple[str, str], ...] = (("compact-", "compact"),)


def audit_tokens() -> list[str]:
    source = (ROOT / "docs/UI_PARITY_AUDIT.md").read_text(encoding="utf-8")
    tokens: list[str] = []
    for line in source.splitlines():
        if not line.startswith("|"):
            continue
        cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
        if len(cells) != 7:
            continue
        match = re.search(r"`([a-z0-9-]+)`", cells[1])
        if match is not None:
            tokens.append(match.group(1))
    if len(tokens) != 59:
        raise SystemExit(f"expected 59 parity tokens, found {len(tokens)}")
    return tokens


def read_matrix(path: Path) -> list[dict[str, str]]:
    with path.open(newline="", encoding="utf-8") as stream:
        rows = list(csv.DictReader(stream, delimiter="\t"))
    if not rows:
        raise SystemExit(f"empty matrix: {path}")
    return rows


def strip_axes(value: str) -> tuple[str, str]:
    axes: list[str] = []
    changed = True
    while changed:
        changed = False
        for prefix, axis in AXIS_PREFIXES:
            if value.startswith(prefix) and len(value) > len(prefix):
                value = value[len(prefix) :]
                axes.append(axis)
                changed = True
                break
        if changed:
            continue
        for suffix, axis in AXIS_SUFFIXES:
            if value.endswith(suffix) and len(value) > len(suffix):
                value = value[: -len(suffix)]
                axes.append(axis)
                changed = True
                break
    return value, "+".join(axes) if axes else "none"


def strip_infix_axis(value: str) -> tuple[str, str] | None:
    for infix, axis in AXIS_INFIXES:
        if infix in value:
            reduced, axes = strip_axes(value.replace(infix, "-", 1))
            combined = axis if axes == "none" else f"{axis}+{axes}"
            return reduced, combined
    return None


def baseline_words(row: dict[str, str]) -> set[str]:
    words: set[str] = set()
    for column in ("page", "device"):
        raw = row.get(column, "")
        if not raw:
            continue
        base, _ = strip_axes(raw)
        words.add(base)
        words.add(PAGE_ALIASES.get(base, base))
    return words


def classify(
    end: str, row: dict[str, str], tokens: set[str]
) -> tuple[str, str, str, str]:
    """Return (scenario_token, variant_axis, row_kind, note)."""
    # GPUI's `scenario` column is the behavioural token; `name` carries the
    # device/skin/size variant.
    key = row["scenario"] if end == "gpui" else row["name"]
    if end == "gpui" and key in SCENARIO_ALIASES:
        _, name_axes = strip_axes(row["name"])
        return SCENARIO_ALIASES[key], name_axes, "parity", "sub-surface of parent scene"
    if end == "gpui" and key == "standard":
        # A `standard` GPUI row is the page/device baseline. Its `name` axis is
        # still meaningful (skin, size, density) and must be recorded.
        _, name_axes = strip_axes(row["name"])
        page_base, _ = strip_axes(row.get("page", ""))
        page_base = PAGE_ALIASES.get(page_base, page_base)
        if page_base in tokens:
            return page_base, name_axes, "parity", "page baseline for its token"
        kind = "variant" if name_axes != "none" else "page-baseline"
        return "", name_axes, kind, f"page baseline ({page_base})"

    candidate, axes = strip_axes(key) if key else ("", "none")
    if candidate in SCENARIO_ALIASES:
        return SCENARIO_ALIASES[candidate], axes, "parity", "sub-surface of parent scene"
    if candidate and candidate.startswith("perf-"):
        candidate = candidate[len("perf-") :]

    # GPUI's `name` may carry the variant axis when `scenario` is a token.
    if end == "gpui":
        _, name_axes = strip_axes(row["name"])
        if name_axes != "none":
            axes = name_axes

    for value in (key, candidate):
        if value and value in tokens:
            axis = axes if value == candidate else "none"
            note = "token from scenario column" if end == "gpui" else "token from name"
            return value, axis, "parity", note

    if key:
        infix = strip_infix_axis(key)
        if infix is not None:
            reduced, infix_axes = infix
            if reduced in tokens:
                return reduced, infix_axes, "parity", "token plus mid-name axis"

    if candidate and (
        candidate in baseline_words(row)
        or PAGE_ALIASES.get(candidate) in baseline_words(row)
    ):
        kind = "variant" if axes != "none" else "baseline"
        return "", axes, kind, f"page/device {candidate}"

    # Rows whose own page is a parity token but whose name is a sub-surface
    # (for example `cpu-facts` under `performance`).
    page_base, _ = strip_axes(row.get("page") or row.get("device", ""))
    page_base = PAGE_ALIASES.get(page_base, page_base)
    if page_base in tokens and row.get("page", "") != "performance":
        return "", axes, "non-parity", f"sub-surface of {page_base}"

    return "", axes, "variant" if axes != "none" else "baseline", "no parity token"


def main() -> int:
    tokens = audit_tokens()
    token_set = set(tokens)
    rows_out: list[tuple[str, ...]] = []
    for end, path in MATRICES.items():
        for row in read_matrix(path):
            token, axis, kind, note = classify(end, row, token_set)
            page = row.get("page") or row.get("device", "")
            size = row.get("window_size", "")
            if not size and row.get("columns"):
                size = f"{row['columns']}x{row['lines']}"
            rows_out.append(
                (row["name"], end, token, axis, kind, page, size, row.get("skin", ""), note)
            )

    duplicates = {
        (name, end)
        for name, end, *_ in rows_out
        if sum(1 for other in rows_out if other[0] == name and other[1] == end) > 1
    }
    if duplicates:
        raise SystemExit(f"duplicate (name, end) pairs: {sorted(duplicates)}")

    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    with OUTPUT.open("w", newline="", encoding="utf-8") as stream:
        writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
        writer.writerow(
            [
                "capture_name",
                "end",
                "scenario_token",
                "variant_axis",
                "row_kind",
                "page",
                "window_size",
                "skin",
                "note",
            ]
        )
        writer.writerows(rows_out)

    counts: dict[str, int] = {}
    for _, _, _, _, kind, *_ in rows_out:
        counts[kind] = counts.get(kind, 0) + 1
    parity_tokens = {
        token for _, _, token, _, kind, *_ in rows_out if kind == "parity"
    }
    print(f"rows: {len(rows_out)} -> {OUTPUT.relative_to(ROOT)}")
    print(f"kinds: {counts}")
    print(f"parity tokens reached: {len(parity_tokens)}/{len(tokens)}")
    missing = sorted(token_set - parity_tokens)
    if missing:
        print(f"tokens with no parity row: {missing}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
