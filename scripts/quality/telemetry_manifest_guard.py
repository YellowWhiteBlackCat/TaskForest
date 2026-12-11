#!/usr/bin/env python3
"""Check the telemetry manifest cells covered by provider catalog mappings."""

from __future__ import annotations

import argparse
import re
import tempfile
from pathlib import Path

WINDOWS_ROW_CAPABILITIES = {
    "显示器静态硬件详情": ("HARDWARE_INVENTORY",),
    "进程打开文件详情清单 (`open_files`)": ("PROCESS_INSIGHTS_OPEN_FILES",),
    "挂起 / 恢复进程 (Suspend / Resume)": ("PROCESS_CONTROL",),
    "服务日志快照与实时流": ("SERVICE_LOGS", "SERVICE_LOG_STREAM"),
}
EXPECTED_WINDOWS_ROWS = frozenset(WINDOWS_ROW_CAPABILITIES)
UNSUPPORTED_MARKERS = ("Unsupported", "待接入", "Pending")
CAPABILITY_PATTERN = re.compile(
    r"\(\s*CapabilityId::([A-Z0-9_]+)\s*,\s*(PlatformSource::Present|absent\(\))",
    re.DOTALL,
)


def parse_provider_sources(text: str) -> dict[str, str]:
    marker = "const REGISTERED_CAPABILITY_SOURCES:"
    if marker not in text:
        raise ValueError("provider catalog declaration is missing")
    block = text.split(marker, 1)[1].split("];", 1)[0]
    sources = {
        match.group(1): ("present" if match.group(2) == "PlatformSource::Present" else "unsupported")
        for match in CAPABILITY_PATTERN.finditer(block)
    }
    if not sources:
        raise ValueError("provider catalog declaration contains no capability entries")
    return sources


def parse_manifest_windows_cells(text: str) -> dict[str, str]:
    cells: dict[str, str] = {}
    for line in text.splitlines():
        if not line.startswith("| **") or not line.endswith("|"):
            continue
        parts = [part.strip() for part in line.strip().split("|")]
        if len(parts) < 6:
            raise ValueError("manifest table row has fewer than four cells")
        label = parts[1]
        for row_label in WINDOWS_ROW_CAPABILITIES:
            if row_label in label:
                cells[row_label] = parts[3]
    missing = sorted(EXPECTED_WINDOWS_ROWS - set(cells))
    if missing:
        raise ValueError(f"manifest rows are missing: {', '.join(missing)}")
    return cells


def cell_is_unsupported(cell: str) -> bool:
    return any(marker in cell for marker in UNSUPPORTED_MARKERS)


def validate(manifest_text: str, provider_text: str) -> list[str]:
    manifest_cells = parse_manifest_windows_cells(manifest_text)
    provider_sources = parse_provider_sources(provider_text)
    findings: list[str] = []
    for row_label, capability_ids in WINDOWS_ROW_CAPABILITIES.items():
        missing_ids = [capability_id for capability_id in capability_ids if capability_id not in provider_sources]
        if missing_ids:
            findings.append(
                f"{row_label}: provider catalog is missing {', '.join(missing_ids)}"
            )
            continue
        states = {provider_sources[capability_id] for capability_id in capability_ids}
        if len(states) != 1:
            findings.append(f"{row_label}: provider capability sources disagree: {sorted(states)}")
            continue
        expected_unsupported = states == {"unsupported"}
        observed_unsupported = cell_is_unsupported(manifest_cells[row_label])
        if expected_unsupported != observed_unsupported:
            expected = "typed Unsupported" if expected_unsupported else "implemented provider"
            findings.append(
                f"{row_label}: manifest says "
                f"{'typed Unsupported' if observed_unsupported else 'implemented provider'} "
                f"but provider catalog says {expected}"
            )
    return findings


def self_test() -> None:
    if set(WINDOWS_ROW_CAPABILITIES) != EXPECTED_WINDOWS_ROWS:
        raise ValueError("the checked Windows row census changed without updating its pin")
    provider_present = """
const REGISTERED_CAPABILITY_SOURCES: &[(CapabilityId, PlatformSource)] = &[
    (CapabilityId::HARDWARE_INVENTORY, PlatformSource::Present),
    (CapabilityId::PROCESS_CONTROL, PlatformSource::Present),
    (CapabilityId::PROCESS_INSIGHTS_OPEN_FILES, PlatformSource::Present),
    (CapabilityId::SERVICE_LOGS, PlatformSource::Present),
    (CapabilityId::SERVICE_LOG_STREAM, PlatformSource::Present),
];
"""
    provider_unsupported = provider_present.replace(
        "PlatformSource::Present", "absent()", 5
    )
    manifest_supported = """
| **显示器静态硬件详情** | Linux | Windows provider | Mac | User |
| **进程打开文件详情清单 (`open_files`)** | Linux | Windows provider | Mac | User |
| **挂起 / 恢复进程 (Suspend / Resume)** | Linux | Windows provider | Mac | User |
| **服务日志快照与实时流** | Linux | Windows provider | Mac | User |
"""
    manifest_unsupported = manifest_supported.replace(
        "Windows provider", "typed `Unsupported`"
    )
    if validate(manifest_supported, provider_present):
        raise ValueError("implemented provider fixture should pass")
    if not validate(manifest_unsupported, provider_present):
        raise ValueError("implemented provider reverse fixture should fail")
    if validate(manifest_unsupported, provider_unsupported):
        raise ValueError("unsupported provider fixture should pass")
    if not validate(manifest_supported, provider_unsupported):
        raise ValueError("unsupported provider reverse fixture should fail")
    with tempfile.TemporaryDirectory() as temporary:
        path = Path(temporary) / "manifest.md"
        path.write_text(manifest_supported, encoding="utf-8")
        if parse_manifest_windows_cells(path.read_text(encoding="utf-8"))["服务日志快照与实时流"] != "Windows provider":
            raise ValueError("manifest parser fixture failed")
    print(
        "telemetry-manifest guard self-test: PASS "
        f"({len(EXPECTED_WINDOWS_ROWS)} Windows rows pinned)"
    )


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo-root", type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument("--self-test", action="store_true")
    return parser.parse_args()


def main() -> int:
    args = parse_args()
    try:
        if args.self_test:
            self_test()
            return 0
        repository = args.repo_root.resolve()
        manifest = (repository / "docs/TELEMETRY_MANIFEST.md").read_text(encoding="utf-8")
        provider = (
            repository / "crates/taskmanager-platform-windows/src/provider.rs"
        ).read_text(encoding="utf-8")
        findings = validate(manifest, provider)
        if findings:
            print(f"telemetry-manifest guard: FAIL ({len(findings)} finding(s))")
            for finding in findings:
                print(f" - {finding}")
            return 1
        print(
            "telemetry-manifest guard: PASS "
            f"({len(EXPECTED_WINDOWS_ROWS)} Windows rows agree with provider catalog)"
        )
        return 0
    except (OSError, ValueError) as error:
        print(f"telemetry-manifest guard: FAIL: {error}")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
