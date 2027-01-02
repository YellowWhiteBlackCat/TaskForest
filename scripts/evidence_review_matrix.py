#!/usr/bin/env python3
"""Render a local HTML review matrix over real headless-compositor captures.

TaskForest's real-effect sampling route is **headless compositor screenshots**,
not a browser/wasm product. TUI renders a real Ratatui/Crossterm frame in
Alacritty inside a private headless Wayland compositor pair (nested `niri` over
a virtual `kwin_wayland`); NSH renders a real `taskforest-n` window inside the
same kind of private compositor pair and captures it with `niri`'s
`screenshot-window` action. This tool organizes that existing evidence into a
sampling matrix: it overlays the committed scenario matrices on the captured
runs, records the provenance hashes and honest per-cell status, and renders a
self-contained `index.html`, a machine-readable `matrix.json` and a flat
`matrix.tsv` for review and scripting.

The pattern borrowed from Game Lab is only the *shape* of the evidence: a
committed matrix of rows, named effect checkpoints, a provenance manifest,
and per-cell `proves`/`does_not_prove`. The capture route itself is TaskForest's
own compositor/terminal route, and a `Not-run` cell is never presented as a
pass.

Output is local review evidence only. It is written under `target/` or
`.private/`, embeds no absolute host paths, and must not be committed; host
captures can contain hostnames, paths and live-host data.

Usage:
    python3 scripts/evidence_review_matrix.py
    python3 scripts/evidence_review_matrix.py --repo-root . --output target/evidence-review
    python3 scripts/evidence_review_matrix.py --self-test
"""

from __future__ import annotations

import argparse
import csv
import html
import json
import os
import re
import sys
import zlib
from dataclasses import dataclass, field
from datetime import datetime, timezone
from pathlib import Path

try:
    from capture_publish import EVIDENCE_ROOTS
    from evidence_status import live_digest, read_metadata, sha256_file, validation_state
except ModuleNotFoundError:  # imported as a module from the repository root
    from scripts.capture_publish import EVIDENCE_ROOTS
    from scripts.evidence_status import (
        live_digest,
        read_metadata,
        sha256_file,
        validation_state,
    )

TUI_MATRIX_FILE = "scripts/capture_tui_scenarios.tsv"
NSH_SCENARIOS_FILE = "scripts/capture-nsh.sh"
TUI_IMAGE = "tui-mvp.png"
NSH_MANIFEST = "manifest.tsv"
THUMB_DIR = "thumbs"

TUI_NOT_RUN_PROVES = ""
TUI_NOT_RUN_DOES_NOT_PROVE = (
    "not captured as a committed matrix row in this evidence set; Not-run must "
    "not be counted as pass."
)
NSH_NOT_RUN_PROVES = ""
NSH_NOT_RUN_DOES_NOT_PROVE = (
    "not captured as a committed scenario in this evidence set; Not-run must "
    "not be counted as pass."
)


class ReviewMatrixError(RuntimeError):
    """A fail-closed review-matrix error."""


@dataclass
class Cell:
    """One matrix cell: a committed row paired with its best captured frame."""

    frontend: str
    label: str
    page: str = ""
    device: str = ""
    detail: str = ""
    status: str = "NOT-RUN"
    freshness: str = "UNANCHORED"
    captured: bool = False
    image: str = ""
    image_sha256: str = ""
    recorded_sha256: str = ""
    hash_match: bool = False
    bytes: str = ""
    width: str = ""
    height: str = ""
    run_uuid: str = ""
    run_root: str = ""
    captured_at: str = ""
    cleanup: str = ""
    worktree: str = ""
    git_head: str = ""
    captures: int = 0
    proves: str = ""
    does_not_prove: str = ""


@dataclass
class ReviewMatrix:
    frontend: str
    expected: int = 0
    captured: int = 0
    validated: int = 0
    not_run: int = 0
    status_counts: dict[str, int] = field(default_factory=dict)
    cells: list[Cell] = field(default_factory=list)


def write_tiny_png(path: Path, width: int = 2, height: int = 2) -> None:
    """Write a minimal valid RGBA PNG without an image library."""

    def chunk(tag: bytes, data: bytes) -> bytes:
        return (
            len(data).to_bytes(4, "big")
            + tag
            + data
            + (zlib.crc32(tag + data) & 0xFFFFFFFF).to_bytes(4, "big")
        )

    header = width.to_bytes(4, "big") + height.to_bytes(4, "big") + bytes((8, 6, 0, 0, 0))
    raw = b"".join(b"\x00" + bytes((40, 40, 40, 255)) * width for _ in range(height))
    body = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")
    path.write_bytes(body)


def relative_to_repo(repo: Path, path: Path) -> str:
    try:
        return path.resolve().relative_to(repo.resolve()).as_posix()
    except ValueError:
        return path.resolve().as_posix()


def read_tui_matrix(repo: Path) -> list[dict[str, str]]:
    path = repo / TUI_MATRIX_FILE
    if not path.is_file():
        raise ReviewMatrixError(f"TUI scenario matrix not found: {path}")
    with path.open(encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle, delimiter="\t")
        if reader.fieldnames is None or not {"name", "page", "device", "columns", "lines", "skin"} <= set(reader.fieldnames):
            raise ReviewMatrixError(f"TUI matrix header is not the committed shape: {path}")
        return [
            {
                "name": row.get("name", "").strip(),
                "page": row.get("page", "").strip(),
                "device": row.get("device", "").strip(),
                "columns": row.get("columns", "").strip(),
                "lines": row.get("lines", "").strip(),
                "skin": row.get("skin", "").strip(),
            }
            for row in reader
            if row.get("name", "").strip()
        ]


def read_nsh_scenarios(repo: Path) -> list[dict[str, str]]:
    path = repo / NSH_SCENARIOS_FILE
    if not path.is_file():
        raise ReviewMatrixError(f"NSH scenario registry not found: {path}")
    scenarios: list[dict[str, str]] = []
    inside = False
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("SCENARIOS=("):
            inside = True
            continue
        if inside and line.startswith(")"):
            break
        if not inside:
            continue
        match = re.match(r'^\s*"(.+)"\s*$', line)
        if not match:
            continue
        parts = match.group(1).split("|")
        name = parts[0].strip()
        if not name:
            continue
        scenarios.append(
            {
                "name": name,
                "page": parts[1].strip() if len(parts) > 1 else "",
                "device": parts[2].strip() if len(parts) > 2 else "",
                "panel": parts[3].strip() if len(parts) > 3 else "",
                "mode": parts[4].strip() if len(parts) > 4 else "",
            }
        )
    if not scenarios:
        raise ReviewMatrixError(f"NSH scenario registry is empty: {path}")
    return scenarios


def run_roots(repo: Path, frontend: str) -> list[Path]:
    root = repo / "target" / EVIDENCE_ROOTS[frontend] / "runs"
    if not root.is_dir():
        return []
    return sorted((path for path in root.iterdir() if path.is_dir()), key=lambda path: path.stat().st_mtime)


def tui_frames(run_root: Path) -> list[tuple[str, str, str, str, str]]:
    """Return (image, recorded_sha, width, height, status) tuples for a TUI run."""

    manifest = run_root / "tui-capture-manifest.tsv"
    if manifest.is_file():
        lines = manifest.read_text(encoding="utf-8").splitlines()
        if len(lines) >= 2:
            header = lines[0].split("\t")
            frame: dict[str, str] = {}
            for line in lines[1:]:
                cells = line.split("\t")
                if len(cells) == len(header):
                    frame = dict(zip(header, cells, strict=True))
                    break
            image = frame.get("image", "").strip()
            if image:
                candidate = run_root / image
                if candidate.is_file():
                    return [(image, frame.get("sha256", ""), frame.get("width", ""), frame.get("height", ""), frame.get("markers", ""))]
    candidate = run_root / TUI_IMAGE
    if candidate.is_file():
        return [(TUI_IMAGE, "", "", "", "")]
    return []


def read_nsh_frames(run_root: Path) -> list[dict[str, str]]:
    """Return NSH manifest rows with the resolved PNG path attached."""

    manifest = run_root / NSH_MANIFEST
    if not manifest.is_file():
        return []
    lines = manifest.read_text(encoding="utf-8").splitlines()
    if len(lines) < 2:
        return []
    header = lines[0].split("\t")
    rows: list[dict[str, str]] = []
    for line in lines[1:]:
        cells = line.split("\t")
        if len(cells) != len(header):
            continue
        row = dict(zip(header, cells, strict=True))
        name = row.get("name", "").strip()
        if not name:
            continue
        png = run_root / f"{name}.png"
        if not png.is_file():
            png = run_root / f"{name}.jpg"
        row["_png"] = png.name if png.is_file() else ""
        rows.append(row)
    return rows


def cleanup_state(run_root: Path) -> str:
    path = run_root / "cleanup-status.txt"
    if not path.is_file():
        return "absent"
    text = path.read_text(encoding="utf-8").strip().replace("\n", ";")
    if "residue=none" in text:
        return "residue=none"
    return text or "unknown"


def nsh_validation_state(run_root: Path) -> str:
    """Read the NSH-specific validation receipt (the shared helper predates it)."""
    path = run_root / "nsh-capture-validation.json"
    if not path.is_file():
        return "absent"
    try:
        payload = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return "unreadable"
    status = payload.get("status")
    return str(status) if status else "unknown"


def freshness_for(repo: Path, frontend: str, recorded: str, live: str) -> str:
    if not recorded:
        return "UNANCHORED"
    return "CURRENT" if recorded == live else "STALE"


def status_for(
    captured: bool,
    image_present: bool,
    hash_match: bool,
    validation: str,
    manifest_status: str,
    cleanup: str,
) -> str:
    if not captured:
        return "NOT-RUN"
    if not image_present:
        return "MISSING"
    if not hash_match:
        return "INVALID"
    if manifest_status and manifest_status != "PASS":
        return "INVALID"
    if validation == "pass":
        base = "VALIDATED"
    elif validation in ("", "absent"):
        # A real, hash-matched frame whose run carries no validation receipt is
        # captured evidence, not a validated receipt.
        base = "CAPTURED"
    else:
        base = "INVALID"
    if cleanup and cleanup != "residue=none":
        base = "RESIDUE"
    return base


def cell_rank(cell: Cell) -> int:
    """Order candidate frames so a valid captured frame never yields to a worse one."""
    if not cell.captured:
        return 0
    if not cell.image:
        return 1
    if cell.hash_match:
        return 3
    return 2


def finalize_matrix(matrix: ReviewMatrix) -> ReviewMatrix:
    matrix.captured = sum(cell.captured for cell in matrix.cells)
    matrix.validated = sum(cell.status == "VALIDATED" for cell in matrix.cells)
    matrix.not_run = sum(cell.status == "NOT-RUN" for cell in matrix.cells)
    matrix.status_counts = {}
    for cell in matrix.cells:
        matrix.status_counts[cell.status] = matrix.status_counts.get(cell.status, 0) + 1
    return matrix


def build_tui_matrix(repo: Path, live: str) -> tuple[ReviewMatrix, list[Cell]]:
    rows = read_tui_matrix(repo)
    matrix = ReviewMatrix(frontend="tui", expected=len(rows))
    by_row: dict[str, Cell] = {}
    row_counts: dict[str, int] = {}
    unbound: list[Cell] = []

    for run_root in run_roots(repo, "tui"):
        metadata = read_metadata(run_root)
        matrix_row = metadata.get("matrix_row", "").strip()
        frames = tui_frames(run_root)
        if not metadata and not frames:
            continue
        validation = validation_state(run_root)
        cleanup = cleanup_state(run_root)
        worktree = metadata.get("worktree", "")
        git_head = metadata.get("git_head", "")
        captured_at = metadata.get("captured_at", "")
        recorded = metadata.get("source_manifest_sha256", "")
        if frames:
            image, recorded_sha, width, height, _markers = frames[0]
        else:
            image, recorded_sha, width, height = TUI_IMAGE, "", "", ""
        image_path = run_root / image
        image_present = image_path.is_file()
        actual_sha = sha256_file(image_path) if image_present else ""
        hash_match = bool(recorded_sha) and recorded_sha == actual_sha or (not recorded_sha and bool(actual_sha))
        cell = Cell(
            frontend="tui",
            label=matrix_row if matrix_row not in ("", "<manual>") else "<unbound>",
            page=metadata.get("page", ""),
            device=metadata.get("device", ""),
            detail=f"{metadata.get('terminal_columns', '')}x{metadata.get('terminal_lines', '')} {metadata.get('appearance_requested', '')}",
            status=status_for(True, image_present, hash_match, validation, "", cleanup),
            freshness=freshness_for(repo, "tui", recorded, live),
            captured=True,
            image=relative_to_repo(repo, image_path) if image_present else "",
            image_sha256=actual_sha,
            recorded_sha256=recorded_sha,
            hash_match=hash_match,
            bytes=str(image_path.stat().st_size) if image_present else "",
            width=width,
            height=height,
            run_uuid=run_root.name,
            run_root=relative_to_repo(repo, run_root),
            captured_at=captured_at,
            cleanup=cleanup,
            worktree=worktree,
            git_head=git_head,
            proves=(
                "real Ratatui/Crossterm frame rendered by taskforest-nt in Alacritty "
                "inside a private headless Wayland compositor pair (nested niri over "
                "virtual kwin_wayland), captured via niri screenshot-window."
            ),
            does_not_prove=(
                "other pages/devices/scenes, other terminals or themes, live-host "
                "data fidelity, motion, or Windows/macOS parity; not a pass for any "
                "0.9 surface absent from this set."
            ),
        )
        if matrix_row not in ("", "<manual>"):
            # Prefer a hash-matched frame over an invalid or missing one; among
            # equally valid frames the newest run wins (runs are oldest-first).
            current = by_row.get(matrix_row)
            if current is None or cell_rank(cell) >= cell_rank(current):
                by_row[matrix_row] = cell
                row_counts[matrix_row] = row_counts.get(matrix_row, 0) + 1
        else:
            unbound.append(cell)

    for row in rows:
        best = by_row.get(row["name"])
        if best is None:
            best = Cell(
                frontend="tui",
                label=row["name"],
                page=row["page"],
                device=row["device"],
                detail=f"{row['columns']}x{row['lines']} {row['skin']}",
                status="NOT-RUN",
                freshness="UNANCHORED",
                captured=False,
                proves=TUI_NOT_RUN_PROVES,
                does_not_prove=TUI_NOT_RUN_DOES_NOT_PROVE,
            )
        else:
            best.label = row["name"]
            best.page = best.page or row["page"]
            best.device = best.device or row["device"]
            best.detail = best.detail or f"{row['columns']}x{row['lines']} {row['skin']}"
        best.captures = row_counts.get(row["name"], 0)
        matrix.cells.append(best)
    return finalize_matrix(matrix), unbound


def build_nsh_matrix(repo: Path, live: str) -> ReviewMatrix:
    scenarios = read_nsh_scenarios(repo)
    matrix = ReviewMatrix(frontend="nsh", expected=len(scenarios))
    by_name: dict[str, Cell] = {}
    name_counts: dict[str, int] = {}

    for run_root in run_roots(repo, "nsh"):
        metadata = read_metadata(run_root)
        cleanup = cleanup_state(run_root)
        worktree = metadata.get("worktree", "")
        git_head = metadata.get("git_head", "")
        recorded = metadata.get("source_manifest_sha256", "")
        validation = nsh_validation_state(run_root)
        for row in read_nsh_frames(run_root):
            manifest_status = row.get("status", "").strip()
            if manifest_status != "PASS":
                continue
            image = row.get("_png", "")
            image_path = run_root / image if image else None
            image_present = bool(image_path and image_path.is_file())
            actual_sha = sha256_file(image_path) if image_present and image_path is not None else ""
            recorded_sha = row.get("sha256", "").strip()
            hash_match = bool(recorded_sha) and recorded_sha == actual_sha
            cell = Cell(
                frontend="nsh",
                label=row["name"],
                page=row.get("page", ""),
                device=row.get("device", ""),
                detail=f"{row.get('panel', '')} {row.get('mode', '')}".strip(),
                status=status_for(True, image_present, hash_match, validation, manifest_status, cleanup),
                freshness=freshness_for(repo, "nsh", recorded, live),
                captured=True,
                image=relative_to_repo(repo, image_path) if image_present and image_path is not None else "",
                image_sha256=actual_sha,
                recorded_sha256=recorded_sha,
                hash_match=hash_match,
                bytes=row.get("bytes", ""),
                width=row.get("size", ""),
                height="",
                run_uuid=run_root.name,
                run_root=relative_to_repo(repo, run_root),
                cleanup=cleanup,
                worktree=worktree,
                git_head=git_head,
                proves=(
                    "real taskforest-n window rendered inside a private headless "
                    "Wayland compositor pair (nested niri over virtual kwin_wayland) "
                    "and captured via niri screenshot-window."
                ),
                does_not_prove=(
                    "other scenarios, real desktop/tray/IME, live-host data fidelity, "
                    "Windows/macOS parity; not a pass for any 0.9 surface absent from "
                    "this set."
                ),
            )
            # Prefer a hash-matched frame over an invalid or missing one; among
            # equally valid frames the newest run wins (runs are oldest-first).
            current = by_name.get(cell.label)
            if current is None or cell_rank(cell) >= cell_rank(current):
                by_name[cell.label] = cell
                name_counts[cell.label] = name_counts.get(cell.label, 0) + 1

    for scenario in scenarios:
        best = by_name.get(scenario["name"])
        if best is None:
            best = Cell(
                frontend="nsh",
                label=scenario["name"],
                page=scenario["page"],
                device=scenario["device"],
                detail=scenario["panel"] or scenario["mode"],
                status="NOT-RUN",
                freshness="UNANCHORED",
                captured=False,
                proves=NSH_NOT_RUN_PROVES,
                does_not_prove=NSH_NOT_RUN_DOES_NOT_PROVE,
            )
        else:
            best.page = best.page or scenario["page"]
            best.device = best.device or scenario["device"]
        best.captures = name_counts.get(scenario["name"], 0)
        matrix.cells.append(best)
    return finalize_matrix(matrix)


def validate_output(repo: Path, output: Path) -> Path:
    resolved = output.resolve()
    repo_resolved = repo.resolve()
    bases = [repo_resolved / "target", repo_resolved / ".private"]
    if not any(resolved == base or resolved.is_relative_to(base) for base in bases):
        raise ReviewMatrixError(
            "output must live under target/ or .private/ (local review evidence; "
            "host captures must never be committed)"
        )
    return resolved


def make_thumbnail(image: Path, thumb: Path, max_width: int = 480) -> bool:
    try:
        from PIL import Image
    except ModuleNotFoundError:
        return False
    try:
        with Image.open(image) as opened:
            opened.thumbnail((max_width, max_width))
            thumb.parent.mkdir(parents=True, exist_ok=True)
            opened.save(thumb, format="PNG")
        return True
    except (OSError, ValueError):
        return False


def cell_status_class(status: str) -> str:
    return {
        "VALIDATED": "st-ok",
        "CAPTURED": "st-captured",
        "INVALID": "st-bad",
        "RESIDUE": "st-residue",
        "MISSING": "st-missing",
        "NOT-RUN": "st-notrun",
    }.get(status, "st-unknown")


def render_card(cell: Cell, thumb_rel: str) -> str:
    if thumb_rel:
        thumb = f'<img class="thumb" loading="lazy" src="{html.escape(thumb_rel)}" alt="{html.escape(cell.label)}">'
    else:
        thumb = f'<div class="thumb thumb-empty">{html.escape(cell.status)}</div>'
    provenance = ""
    if cell.captured:
        parts = [
            f'<span class="kv">run</span><code>{html.escape(cell.run_uuid[:8])}</code>',
            f'<span class="kv">image sha</span><code>{html.escape(cell.image_sha256[:12] or "—")}</code>',
            f'<span class="kv">freshness</span><span class="badge fresh {html.escape(cell.freshness.lower())}">{html.escape(cell.freshness)}</span>',
        ]
        if cell.captured_at:
            parts.append(f'<span class="kv">at</span>{html.escape(cell.captured_at)}')
        if cell.cleanup:
            parts.append(f'<span class="kv">cleanup</span>{html.escape(cell.cleanup)}')
        provenance = f'<div class="provenance">{"".join(parts)}</div>'
    dims = html.escape(cell.detail) if cell.detail else ""
    status = html.escape(cell.status)
    search = (cell.label + " " + cell.page + " " + cell.device + " " + cell.detail + " " + cell.status).lower()
    return f"""<article class="card" data-status="{html.escape(cell.status)}" data-search="{html.escape(search)}">
  <header><span class="badge {cell_status_class(cell.status)}">{status}</span><h3>{html.escape(cell.label)}</h3></header>
  <div class="thumb-row">{thumb}</div>
  <div class="meta"><span class="kv">page</span>{html.escape(cell.page or '—')}<span class="kv">device</span>{html.escape(cell.device or '—')}<span class="kv">dims</span>{dims or '—'}</div>
  {provenance}
  <p class="proves"><strong>proves:</strong> {html.escape(cell.proves) or '—'}</p>
  <p class="does-not"><strong>does not prove:</strong> {html.escape(cell.does_not_prove)}</p>
</article>"""


def render_html(matrix_set: list[ReviewMatrix], unbound: list[Cell], thumbs: dict[str, str], generated_at: str) -> str:
    def grid(matrix: ReviewMatrix) -> str:
        return "\n".join(
            render_card(cell, thumbs.get(f"{matrix.frontend}:{cell.run_uuid}:{cell.label}", ""))
            for cell in matrix.cells
        )

    def summary(matrix: ReviewMatrix) -> str:
        breakdown = " ".join(
            f'<span class="kv">{html.escape(status)}</span>{count}'
            for status, count in sorted(matrix.status_counts.items())
        )
        return (
            f'<li><span class="frontend">{html.escape(matrix.frontend)}</span> '
            f'<span class="kv">expected</span>{matrix.expected} '
            f'<span class="kv">captured</span>{matrix.captured} '
            f'<span class="kv">validated</span>{matrix.validated} '
            f'<span class="kv">not-run</span>{matrix.not_run}'
            + (f' <span class="breakdown">{breakdown}</span>' if breakdown else "")
            + "</li>"
        )

    unbound_grid = "\n".join(
        render_card(cell, thumbs.get(f"{cell.frontend}:{cell.run_uuid}:{cell.label}", ""))
        for cell in unbound
    )
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>TaskForest headless-compositor capture review matrix</title>
<style>
  :root {{ --bg:#0f1115; --panel:#171a21; --line:#2a2f3a; --fg:#e6e9ef; --muted:#9aa4b2; --ok:#2e7d52; --cap:#3b6fb5; --bad:#a33a3a; --res:#a8741f; --not:#5a6372; }}
  * {{ box-sizing:border-box; }}
  body {{ margin:0; background:var(--bg); color:var(--fg); font:14px/1.5 ui-monospace,SFMono-Regular,Menlo,monospace; }}
  header {{ padding:20px 24px; border-bottom:1px solid var(--line); background:var(--panel); }}
  h1 {{ margin:0 0 6px; font-size:18px; }}
  .note {{ color:var(--muted); max-width:960px; }}
  main {{ padding:20px 24px 60px; }}
  #filter {{ width:100%; max-width:720px; padding:8px 10px; background:var(--panel); color:var(--fg); border:1px solid var(--line); border-radius:6px; margin:14px 0 20px; }}
  .stats {{ list-style:none; display:flex; flex-wrap:wrap; gap:14px; padding:0; margin:0 0 24px; }}
  .stats li {{ background:var(--panel); border:1px solid var(--line); border-radius:8px; padding:10px 14px; }}
  .frontend {{ font-weight:700; margin-right:8px; }}
  h2 {{ font-size:15px; margin:28px 0 12px; border-bottom:1px solid var(--line); padding-bottom:6px; }}
  .grid {{ display:grid; grid-template-columns:repeat(auto-fill,minmax(240px,1fr)); gap:14px; }}
  .card {{ background:var(--panel); border:1px solid var(--line); border-radius:8px; padding:12px; display:flex; flex-direction:column; gap:8px; }}
  .card header {{ display:flex; align-items:center; gap:8px; background:none; border:none; padding:0; }}
  .card h3 {{ margin:0; font-size:13px; }}
  .badge {{ display:inline-block; padding:1px 7px; border-radius:999px; font-size:11px; border:1px solid; }}
  .st-ok {{ color:#bfe6cd; border-color:var(--ok); }}
  .st-captured {{ color:#cfe0ff; border-color:var(--cap); }}
  .st-bad {{ color:#ffd2d2; border-color:var(--bad); }}
  .st-residue {{ color:#ffd9a8; border-color:var(--res); }}
  .st-missing {{ color:#e2c7ff; border-color:#6f4b93; }}
  .st-notrun {{ color:#c9d0da; border-color:var(--not); }}
  .breakdown {{ margin-left:10px; color:var(--muted); }}
  .legend {{ background:var(--panel); border:1px solid var(--line); border-radius:8px; padding:10px 14px; margin:0 0 20px; color:var(--muted); font-size:12px; line-height:2; }}
  .fresh {{ border-style:dashed; }}
  .fresh.current {{ color:#bfe6cd; border-color:var(--ok); }}
  .fresh.stale {{ color:#ffd9a8; border-color:var(--res); }}
  .fresh.unanchored {{ color:var(--muted); }}
  .thumb-row {{ min-height:120px; display:flex; align-items:center; justify-content:center; }}
  .thumb {{ max-width:100%; max-height:160px; border:1px solid var(--line); border-radius:4px; background:#fff; }}
  .thumb-empty {{ color:var(--muted); font-size:12px; border:1px dashed var(--line); border-radius:4px; padding:28px 8px; }}
  .meta {{ color:var(--muted); font-size:12px; }}
  .kv {{ margin-right:6px; color:#7c8696; }}
  .provenance {{ font-size:11px; color:var(--muted); }}
  .provenance code {{ color:var(--fg); }}
  .proves, .does-not {{ margin:0; font-size:11px; color:var(--muted); }}
  .does-not {{ color:#8d98a8; }}
  .hidden {{ display:none; }}
</style>
</head>
<body>
<header>
  <h1>TaskForest headless-compositor capture review matrix</h1>
  <p class="note">Real-effect sampling route: headless compositor screenshots (real Ratatui/Crossterm in Alacritty on nested niri over virtual kwin_wayland; real taskforest-n windows in a private Wayland compositor pair). Not a browser/wasm matrix. Local review evidence only — generated {html.escape(generated_at)}; host captures may contain host data and this page must not be committed.</p>
</header>
<main>
  <input id="filter" placeholder="Filter by row, page, device, or status (e.g. NOT-RUN)" autocomplete="off">
  <ul class="stats">{''.join(summary(m) for m in matrix_set)}{('<li><span class="frontend">tui-unbound</span><span class="kv">captured</span>' + str(len(unbound)) + '</li>') if unbound else ''}</ul>
  <div class="legend">
    <strong>Status:</strong>
    <span class="badge st-ok">VALIDATED</span> real frame + hash match + passing validation receipt ·
    <span class="badge st-captured">CAPTURED</span> real frame + hash match, no validation receipt yet ·
    <span class="badge st-bad">INVALID</span> hash mismatch or non-passing receipt ·
    <span class="badge st-residue">RESIDUE</span> cleanup reported residue ·
    <span class="badge st-missing">MISSING</span> run recorded a frame whose image is absent ·
    <span class="badge st-notrun">NOT-RUN</span> expected row, not captured (never a pass)
    <br><strong>Freshness:</strong> CURRENT = recorded source digest matches the live tree; STALE = differs; UNANCHORED = no source digest recorded.
  </div>
  <h2>TUI scenario matrix</h2>
  <div class="grid" id="grid-tui">{grid(matrix_set[0]) if matrix_set and matrix_set[0].frontend == 'tui' else ''}</div>
  <h2>NSH scenario matrix</h2>
  <div class="grid" id="grid-nsh">{grid(matrix_set[1]) if len(matrix_set) > 1 else ''}</div>
  {f'<h2>TUI unbound manual runs</h2><div class="grid">{unbound_grid}</div>' if unbound_grid else ''}
</main>
<script>
  const input = document.getElementById('filter');
  const filter = () => {{
    const needle = input.value.trim().toLowerCase();
    document.querySelectorAll('.card').forEach(card => {{
      card.classList.toggle('hidden', needle !== '' && !card.dataset.search.includes(needle));
    }});
  }};
  input.addEventListener('input', filter);
</script>
</body>
</html>
"""


def cell_to_dict(cell: Cell) -> dict[str, object]:
    return {
        "frontend": cell.frontend,
        "label": cell.label,
        "page": cell.page,
        "device": cell.device,
        "detail": cell.detail,
        "status": cell.status,
        "freshness": cell.freshness,
        "captured": cell.captured,
        "image": cell.image,
        "image_sha256": cell.image_sha256,
        "recorded_sha256": cell.recorded_sha256,
        "hash_match": cell.hash_match,
        "bytes": cell.bytes,
        "width": cell.width,
        "height": cell.height,
        "run_uuid": cell.run_uuid,
        "run_root": cell.run_root,
        "captured_at": cell.captured_at,
        "cleanup": cell.cleanup,
        "worktree": cell.worktree,
        "git_head": cell.git_head,
        "captures": cell.captures,
        "proves": cell.proves,
        "does_not_prove": cell.does_not_prove,
    }


def build(repo: Path, output: Path, max_thumb: int) -> Path:
    output = validate_output(repo, output)
    output.mkdir(parents=True, exist_ok=True)
    thumbs_dir = output / THUMB_DIR

    def tui_live() -> str:
        # Best-effort freshness: a manifest recomputation must never fail the
        # matrix (for example a self-test scratch tree with no Cargo workspace).
        try:
            return live_digest(repo, "tui")
        except Exception:
            return ""

    def nsh_live() -> str:
        try:
            return live_digest(repo, "nsh")
        except Exception:
            return ""

    tui_matrix, unbound = build_tui_matrix(repo, tui_live())
    nsh_matrix = build_nsh_matrix(repo, nsh_live())

    thumbs: dict[str, str] = {}
    for cell in list(tui_matrix.cells) + list(nsh_matrix.cells) + unbound:
        if not cell.captured or not cell.image:
            continue
        image = repo / cell.image
        if not image.is_file():
            continue
        safe = re.sub(r"[^A-Za-z0-9._-]+", "-", f"{cell.frontend}-{cell.run_uuid}-{cell.label}")
        thumb = thumbs_dir / f"{safe}.png"
        if not thumb.exists():
            make_thumbnail(image, thumb, max_thumb)
        if thumb.exists():
            thumbs[f"{cell.frontend}:{cell.run_uuid}:{cell.label}"] = rel(output, thumb)

    generated_at = datetime.now(timezone.utc).isoformat(timespec="seconds")
    html_path = output / "index.html"
    json_path = output / "matrix.json"
    tsv_path = output / "matrix.tsv"
    html_path.write_text(
        render_html([tui_matrix, nsh_matrix], unbound, thumbs, generated_at),
        encoding="utf-8",
    )
    payload = {
        "kind": "taskforest-headless-compositor-capture-review-matrix",
        "route": "real headless compositor screenshots (Alacritty + nested niri over virtual kwin_wayland); not browser/wasm",
        "generated_at": generated_at,
        "matrixes": [
            {
                "frontend": matrix.frontend,
                "expected": matrix.expected,
                "captured": matrix.captured,
                "validated": matrix.validated,
                "not_run": matrix.not_run,
                "status_counts": matrix.status_counts,
                "cells": [cell_to_dict(cell) for cell in matrix.cells],
            }
            for matrix in (tui_matrix, nsh_matrix)
        ],
        "tui_unbound_manual_runs": [cell_to_dict(cell) for cell in unbound],
        "thumbnails": thumbs,
    }
    json_path.write_text(json.dumps(payload, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    write_tsv(payload, tsv_path)
    forbidden = [str(repo.resolve()), str(output.resolve()), str(thumbs_dir.resolve()), "/tmp", "/run/"]
    for path in (html_path, json_path, tsv_path):
        text = path.read_text(encoding="utf-8")
        for token in forbidden:
            if token in text:
                raise ReviewMatrixError(f"generated review evidence leaked a host path token {token!r} into {path}")
    return output


TSV_COLUMNS = (
    "section",
    "frontend",
    "label",
    "page",
    "device",
    "detail",
    "status",
    "freshness",
    "captured",
    "image",
    "image_sha256",
    "recorded_sha256",
    "hash_match",
    "bytes",
    "width",
    "height",
    "run_uuid",
    "run_root",
    "captured_at",
    "cleanup",
    "worktree",
    "git_head",
    "captures",
    "proves",
    "does_not_prove",
)


def write_tsv(payload: dict[str, object], path: Path) -> None:
    """Write one flat, scriptable row per matrix cell and unbound run."""
    rows: list[dict[str, object]] = []
    for matrix in payload["matrixes"]:  # type: ignore[union-attr]
        section = f"{matrix['frontend']}-matrix"
        for cell in matrix["cells"]:
            rows.append({"section": section, **cell})
    for cell in payload["tui_unbound_manual_runs"]:  # type: ignore[union-attr]
        rows.append({"section": "tui-unbound", **cell})
    with path.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.writer(handle, delimiter="\t", lineterminator="\n")
        writer.writerow(TSV_COLUMNS)
        for row in rows:
            values = []
            for column in TSV_COLUMNS:
                value = row.get(column, "")
                if isinstance(value, bool):
                    value = "true" if value else "false"
                values.append(str(value).replace("\t", " ").replace("\n", " "))
            writer.writerow(values)


def rel(output: Path, path: Path) -> str:
    return os.path.relpath(path, output).replace(os.sep, "/")


def self_test() -> int:
    import tempfile

    try:
        with tempfile.TemporaryDirectory(prefix="evidence-review-matrix-") as value:
            repo = Path(value).resolve()
            (repo / "scripts").mkdir(parents=True)
            (repo / "scripts" / "capture_tui_scenarios.tsv").write_text(
                "name\tpage\tdevice\tcolumns\tlines\tskin\n"
                "cpu\tperformance\tcpu\t120\t36\tgnome-dark\n"
                "memory\tperformance\tmemory\t120\t36\tgnome-dark\n"
                "disk\tperformance\tdisk\t120\t36\tgnome-dark\n",
                encoding="utf-8",
            )
            (repo / "scripts" / "capture-nsh.sh").write_text(
                'SCENARIOS=(\n'
                '    "01-applications|applications|||dark"\n'
                '    "02-performance-cpu|performance|cpu||dark"\n'
                '    "03-services|services|||dark"\n'
                ')\n',
                encoding="utf-8",
            )

            tui_run = repo / "target" / "tui-evidence" / "runs" / "tui-run"
            tui_run.mkdir(parents=True)
            write_tiny_png(tui_run / TUI_IMAGE)
            (tui_run / "tui-capture-metadata.txt").write_text(
                "run_uuid=tui-run\nmatrix_row=cpu\ncaptured_at=2026-12-31T00:00:00Z\n"
                "source_manifest_sha256=abc\nworktree=dirty\ngit_head=abc123\n",
                encoding="utf-8",
            )
            (tui_run / "tui-capture-validation.json").write_text('{"status":"pass"}', encoding="utf-8")
            actual = sha256_file(tui_run / TUI_IMAGE)
            (tui_run / "tui-capture-manifest.tsv").write_text(
                f"image\twidth\theight\tbytes\tsha256\tmarkers\n{TUI_IMAGE}\t2\t2\t{(tui_run / TUI_IMAGE).stat().st_size}\t{actual}\tready\n",
                encoding="utf-8",
            )
            (tui_run / "cleanup-status.txt").write_text("residue=none\nstatus=supervisor-cleanup\n", encoding="utf-8")

            # A bound run whose recorded frame is gone must surface MISSING, not NOT-RUN.
            tui_missing = repo / "target" / "tui-evidence" / "runs" / "tui-missing"
            tui_missing.mkdir(parents=True)
            (tui_missing / "tui-capture-metadata.txt").write_text(
                "run_uuid=tui-missing\nmatrix_row=disk\ncaptured_at=2026-12-31T00:00:00Z\n",
                encoding="utf-8",
            )

            nsh_run = repo / "target" / "nsh-evidence" / "runs" / "nsh-run"
            nsh_run.mkdir(parents=True)
            write_tiny_png(nsh_run / "01-applications.png")
            write_tiny_png(nsh_run / "02-performance-cpu.png")
            nsh_sha = sha256_file(nsh_run / "01-applications.png")
            (nsh_run / "manifest.tsv").write_text(
                "name\tpage\tdevice\tpanel\tmode\tstatus\tsize\tbytes\tsha256\n"
                f"01-applications\tapplications\t\t\tdark\tPASS\tPNG image data, 2 x 2\t{(nsh_run / '01-applications.png').stat().st_size}\t{nsh_sha}\n"
                "02-performance-cpu\tperformance\tcpu\t\tdark\tFAIL(10)\t-\t0\t-\n",
                encoding="utf-8",
            )
            (nsh_run / "metadata.txt").write_text("run_id=nsh-run\nfailures=0\n", encoding="utf-8")
            (nsh_run / "cleanup-status.txt").write_text("residue=none\nstatus=supervisor-cleanup\n", encoding="utf-8")
            (nsh_run / "nsh-capture-validation.json").write_text('{"status":"pass"}', encoding="utf-8")

            # A second run with a PASS manifest but no validation receipt: the
            # frame is captured evidence, not a validated receipt.
            nsh_run_two = repo / "target" / "nsh-evidence" / "runs" / "nsh-run-two"
            nsh_run_two.mkdir(parents=True)
            write_tiny_png(nsh_run_two / "03-services.png")
            nsh_two_sha = sha256_file(nsh_run_two / "03-services.png")
            (nsh_run_two / "manifest.tsv").write_text(
                "name\tpage\tdevice\tpanel\tmode\tstatus\tsize\tbytes\tsha256\n"
                f"03-services\tservices\t\t\tdark\tPASS\tPNG image data, 2 x 2\t{(nsh_run_two / '03-services.png').stat().st_size}\t{nsh_two_sha}\n",
                encoding="utf-8",
            )
            (nsh_run_two / "metadata.txt").write_text("run_id=nsh-run-two\nfailures=0\n", encoding="utf-8")
            (nsh_run_two / "cleanup-status.txt").write_text("residue=none\nstatus=supervisor-cleanup\n", encoding="utf-8")

            # A newer run with a bad hash must not downgrade an older valid frame.
            nsh_bad = repo / "target" / "nsh-evidence" / "runs" / "nsh-run-bad"
            nsh_bad.mkdir(parents=True)
            write_tiny_png(nsh_bad / "01-applications.png")
            (nsh_bad / "manifest.tsv").write_text(
                "name\tpage\tdevice\tpanel\tmode\tstatus\tsize\tbytes\tsha256\n"
                f"01-applications\tapplications\t\t\tdark\tPASS\tPNG image data, 2 x 2\t{(nsh_bad / '01-applications.png').stat().st_size}\t{'0' * 64}\n",
                encoding="utf-8",
            )
            (nsh_bad / "metadata.txt").write_text("run_id=nsh-run-bad\nfailures=0\n", encoding="utf-8")
            (nsh_bad / "cleanup-status.txt").write_text("residue=none\nstatus=supervisor-cleanup\n", encoding="utf-8")

            output = build(repo, repo / "target" / "evidence-review", 480)
            index = (output / "index.html").read_text(encoding="utf-8")
            payload = json.loads((output / "matrix.json").read_text(encoding="utf-8"))
            table = (output / "matrix.tsv").read_text(encoding="utf-8")
            if "NOT-RUN" not in index or "Status:" not in index or "Freshness:" not in index:
                raise AssertionError("the HTML matrix must render NOT-RUN and the status/freshness legend")
            if "cpu" not in index:
                raise AssertionError("a captured TUI row must render")
            tui = payload["matrixes"][0]
            if tui["expected"] != 3 or tui["captured"] != 2 or tui["validated"] != 1 or tui["not_run"] != 1:
                raise AssertionError("TUI matrix counts do not match the self-test evidence")
            tui_by_label = {cell["label"]: cell for cell in tui["cells"]}
            if tui_by_label["cpu"]["status"] != "VALIDATED":
                raise AssertionError("a TUI run with a passing validation receipt must be VALIDATED")
            if tui_by_label["disk"]["status"] != "MISSING":
                raise AssertionError("a bound TUI run with no frame must be MISSING")
            if tui_by_label["memory"]["status"] != "NOT-RUN":
                raise AssertionError("an unbound TUI row must remain NOT-RUN")
            nsh = payload["matrixes"][1]
            nsh_by_label = {cell["label"]: cell for cell in nsh["cells"]}
            if nsh_by_label["01-applications"]["status"] != "VALIDATED":
                raise AssertionError("a PASS NSH frame with a validation receipt must be VALIDATED")
            if nsh_by_label["01-applications"]["run_uuid"] != "nsh-run":
                raise AssertionError("a newer bad-hash run must not downgrade an older valid frame")
            if nsh_by_label["02-performance-cpu"]["status"] != "NOT-RUN":
                raise AssertionError("a FAIL-only scenario must remain NOT-RUN")
            if nsh_by_label["03-services"]["status"] != "CAPTURED":
                raise AssertionError("a PASS frame without a validation receipt must be CAPTURED, not VALIDATED")
            if table.splitlines()[0] != "\t".join(TSV_COLUMNS):
                raise AssertionError("matrix.tsv header drifted")
            if len(table.splitlines()) != 7 or "NOT-RUN" not in table:
                raise AssertionError("matrix.tsv must contain one row per matrix cell")
            for token in (str(repo), "/tmp", "/run/"):
                if token in index or token in json.dumps(payload) or token in table:
                    raise AssertionError(f"host path token leaked into review evidence: {token}")
            try:
                build(repo, repo / "docs" / "evidence-review", 480)
            except ReviewMatrixError:
                pass
            else:
                raise AssertionError("an output outside target/.private must be refused")
    except (AssertionError, ReviewMatrixError, OSError) as error:
        print(f"evidence_review_matrix.py self-test: FAIL: {error}", file=sys.stderr)
        return 1
    print("evidence_review_matrix.py self-test: PASS")
    return 0


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo-root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--output", type=Path, default=Path("target/evidence-review"))
    parser.add_argument("--max-thumb", type=int, default=480)
    parser.add_argument("--self-test", action="store_true")
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    if args.self_test:
        return self_test()
    repo = args.repo_root.resolve()
    output = build(repo, args.output.resolve(), args.max_thumb)
    print(f"evidence review matrix: {output / 'index.html'}")
    print(f"evidence review manifest: {output / 'matrix.json'}")
    print(f"evidence review table: {output / 'matrix.tsv'}")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except ReviewMatrixError as error:
        print(f"evidence review matrix: FAIL: {error}", file=sys.stderr)
        raise SystemExit(2)
