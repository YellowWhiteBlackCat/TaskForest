#!/usr/bin/env python3
"""Validate the captured HealthReview Events scene through screenshot OCR.

The ADR-066 TUI presents the former HealthReview Events view as the shared
Event Center inspector over the Performance page. This validator checks the
current rendered owner state: the Event center heading, its filter/action row,
alert history rows from the demo fixture, and the compact/standard sizes.
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageChops

import instrument_budget


class EvidenceError(RuntimeError):
    """The captured frame does not prove the complete Event Center state."""


REQUIRED_PHRASES = (
    "event center",
    "2 unread",
    "alert history",
    "activated",
    "cleared",
    "mark all read clear",
    "alert activated",
    "cpu usage",
    "warning",
)
SUPPORTED_SIZES = {(120, 36), (54, 16)}
MATRIX_ROWS = {
    "health-review-events": ("performance", "default", "120", "36"),
    "health-review-events-compact": ("performance", "default", "54", "16"),
}


def normalize_text(text: str) -> str:
    return " ".join(re.findall(r"[a-z0-9]+", text.casefold()))


def validate_event_center_text(
    text: str, columns: int, lines: int, language: str
) -> str:
    if (columns, lines) not in SUPPORTED_SIZES:
        raise EvidenceError(
            f"unsupported HealthReview Events capture size: {columns}x{lines}"
        )
    if language != "en":
        raise EvidenceError(
            "HealthReview Events OCR requires the English terminal profile"
        )
    normalized = normalize_text(text)
    missing = [phrase for phrase in REQUIRED_PHRASES if phrase not in normalized]
    if missing:
        raise EvidenceError(
            "HealthReview Events Event Center content is missing or truncated: "
            + "; ".join(missing)
        )
    return normalized


def terminal_content(image: Image.Image) -> Image.Image:
    """Crop a real compositor frame to its terminal paint area.

    Headless Alacritty frames include a transparent window shadow and a GTK
    title bar. Full-frame OCR can lose low-contrast muted text depending on
    the theme palette, while the terminal area itself carries consistent
    solid background pixels. Composite transparency onto white, find the
    dominant background color in the frame interior, and crop to the bounding
    box of exactly that background. The crop removes only window chrome; every
    rendered terminal cell stays in the image passed to OCR.
    """
    if image.mode == "RGBA":
        background = Image.new("RGBA", image.size, (255, 255, 255, 255))
        image = Image.alpha_composite(background, image).convert("RGB")
    elif image.mode != "RGB":
        image = image.convert("RGB")
    width, height = image.size
    if width < 8 or height < 8:
        raise EvidenceError(f"HealthReview Events image is too small: {width}x{height}")
    center = image.crop((width // 4, height // 4, 3 * width // 4, 3 * height // 4))
    colors = center.getcolors(maxcolors=width * height * 4)
    if not colors:
        raise EvidenceError("HealthReview Events image has no interior colors")
    background_color = max(colors, key=lambda item: item[0])[1]
    solid = Image.new("RGB", image.size, background_color)
    difference = ImageChops.difference(image, solid).convert("L")
    background_mask = difference.point(lambda value: 255 if value == 0 else 0)
    bbox = background_mask.getbbox()
    if bbox is None:
        raise EvidenceError("HealthReview Events image has no terminal background")
    left, top, right, bottom = bbox
    if right - left < width * 0.6 or bottom - top < height * 0.5:
        raise EvidenceError(
            f"HealthReview Events terminal area is implausible: {right - left}x{bottom - top}"
        )
    return image.crop(bbox)


def ocr_text(image: Path) -> str:
    environment = os.environ.copy()
    environment.update(OMP_THREAD_LIMIT="1", OMP_NUM_THREADS="1")
    try:
        with Image.open(image) as raw:
            cropped = terminal_content(raw)
        with tempfile.TemporaryDirectory(prefix="taskforest-event-center-ocr-") as temporary:
            prepared = Path(temporary) / "terminal-content.png"
            cropped.save(prepared, format="PNG")
            result = subprocess.run(
                ["tesseract", str(prepared), "stdout", "--psm", "6", "-l", "eng"],
                env=environment,
                check=True,
                text=True,
                capture_output=True,
                timeout=instrument_budget.seconds(),
            )
    except (OSError, subprocess.SubprocessError) as error:
        raise EvidenceError(f"HealthReview Events OCR failed: {error}") from error
    return result.stdout


def validate_capture_matrix(path: Path) -> None:
    with path.open(encoding="utf-8", newline="") as handle:
        rows = {
            row["name"]: row
            for row in csv.DictReader(handle, delimiter="\t")
        }
    for name, expected in MATRIX_ROWS.items():
        row = rows.get(name)
        if row is None:
            raise EvidenceError(f"capture matrix is missing scenario {name!r}")
        actual = (row["page"], row["device"], row["columns"], row["lines"])
        if actual != expected:
            raise EvidenceError(
                f"capture matrix scenario {name!r} has {actual!r}, expected {expected!r}"
            )


def self_test() -> None:
    repository = Path(__file__).resolve().parent.parent
    validate_capture_matrix(repository / "scripts" / "capture_tui_scenarios.tsv")
    complete = "\n".join(
        (
            "Event center 2 unread [Close]",
            "[Activated] [Cleared] [Mark all read] [Clear]",
            "Alert history",
            "Cleared - CPU usage - Warning",
            "CPU - 65.0% / 90.0% - 3595000 ms",
            "Alert activated - CPU usage - Warning",
            "CPU - 93.0% / 90.0% - 3590000 ms",
            "Esc Close · Tab/Enter · PgUp/PgDn · q Quit",
        )
    )
    validate_event_center_text(complete, 120, 36, "en")
    validate_event_center_text(complete, 54, 16, "en")
    normalized_complete = normalize_text(complete)
    for phrase in REQUIRED_PHRASES:
        truncated = re.sub(re.escape(phrase), " ", normalized_complete)
        if truncated == normalized_complete:
            raise EvidenceError(
                f"self-test fixture does not contain required phrase: {phrase!r}"
            )
        try:
            validate_event_center_text(truncated, 120, 36, "en")
        except EvidenceError:
            pass
        else:
            raise EvidenceError(f"self-test accepted missing Event Center content: {phrase!r}")
    for invalid in [(120, 24), (80, 24), (54, 24)]:
        try:
            validate_event_center_text(complete, *invalid, "en")
        except EvidenceError:
            pass
        else:
            raise EvidenceError(f"self-test accepted unsupported size: {invalid!r}")
    frame = Image.new("RGBA", (100, 80), (0, 0, 0, 0))
    frame.paste(Image.new("RGBA", (60, 50), (36, 42, 47, 255)), (20, 15))
    frame.putpixel((30, 30), (255, 255, 255, 255))
    cropped = terminal_content(frame)
    if cropped.size != (60, 50):
        raise EvidenceError(f"self-test terminal crop was {cropped.size!r}, expected (60, 50)")


def validate_image(
    image: Path,
    columns: int,
    lines: int,
    language: str,
    ocr_output: Path | None,
    receipt_path: Path | None,
) -> dict[str, object]:
    if not image.is_file():
        raise EvidenceError(f"HealthReview Events image is missing: {image}")
    recognized = ocr_text(image)
    normalized = validate_event_center_text(
        recognized, columns, lines, language
    )
    if ocr_output is not None:
        ocr_output.write_text(recognized, encoding="utf-8")
    receipt: dict[str, object] = {
        "schema_version": 1,
        "status": "pass",
        "scene": "health-review-events",
        "language": language,
        "terminal_columns": columns,
        "terminal_lines": lines,
        "image_sha256": hashlib.sha256(image.read_bytes()).hexdigest(),
        "ocr_sha256": hashlib.sha256(recognized.encode("utf-8")).hexdigest(),
        "required_phrases": list(REQUIRED_PHRASES),
        "normalized_text": normalized,
    }
    if receipt_path is not None:
        receipt_path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    return receipt


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--image", type=Path)
    parser.add_argument("--columns", type=int)
    parser.add_argument("--lines", type=int)
    parser.add_argument("--language", choices=("en", "zh"), default="en")
    parser.add_argument("--ocr-output", type=Path)
    parser.add_argument("--receipt", type=Path)
    args = parser.parse_args(argv)
    if args.self_test:
        self_test()
        print("TUI HealthReview Events OCR validator self-test: PASS")
        return 0
    if args.image is None or args.columns is None or args.lines is None:
        parser.error("--image, --columns and --lines are required unless --self-test is used")
    try:
        receipt = validate_image(
            args.image,
            args.columns,
            args.lines,
            args.language,
            args.ocr_output,
            args.receipt,
        )
    except (EvidenceError, OSError, json.JSONDecodeError) as error:
        print(f"TUI HealthReview Events OCR validation: FAIL: {error}", file=sys.stderr)
        return 2
    print(
        "TUI HealthReview Events OCR validation: PASS "
        f"({args.columns}x{args.lines}, language={args.language})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
