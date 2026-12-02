#!/usr/bin/env python3
"""Classify one Bevy frame-timing JSONL sink as a release performance receipt.

The Bevy frame hook owns the wire record. This helper only consumes that
record, validates its identity and timing facts, and writes a bounded receipt
with nearest-rank percentiles. It never invents a frame, clamps a sample, or
turns an unobserved interval into zero.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import sys
import tempfile
from datetime import UTC, datetime
from pathlib import Path


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def percentile(values: list[float], fraction: float) -> float | None:
    if not values:
        return None
    ordered = sorted(values)
    index = max(0, math.ceil(fraction * len(ordered)) - 1)
    return ordered[min(index, len(ordered) - 1)]


def finite_number(value: object, field: str, line: int) -> float:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError(f"line {line}: {field} must be a number")
    number = float(value)
    if not math.isfinite(number) or number < 0.0:
        raise ValueError(f"line {line}: {field} must be finite and non-negative")
    return number


def parse_sink(path: Path) -> tuple[list[dict[str, object]], int]:
    text = path.read_text(encoding="utf-8")
    lines = text.splitlines()
    records: list[dict[str, object]] = []
    truncated_tail = 0
    for line_number, line in enumerate(lines, 1):
        if not line.strip():
            continue
        try:
            record = json.loads(line)
        except json.JSONDecodeError:
            if line_number == len(lines) and not text.endswith("\n"):
                truncated_tail = 1
                continue
            raise ValueError(f"line {line_number}: malformed JSONL record")
        if not isinstance(record, dict):
            raise ValueError(f"line {line_number}: record must be an object")
        records.append(record)
    if not records:
        raise ValueError("sink contains no frame records")
    return records, truncated_tail


def validate_identity(
    records: list[dict[str, object]],
    *,
    product: str,
    target: str,
    frontend: str,
) -> None:
    expected = {"product": product, "target": target, "frontend": frontend}
    for index, record in enumerate(records, 1):
        for key, value in expected.items():
            if record.get(key) != value:
                raise ValueError(
                    f"record {index}: {key} must be {value!r}, got {record.get(key)!r}"
                )


def collect_metrics(
    records: list[dict[str, object]],
    *,
    minimum_samples: int,
    budget_ms: float,
    stutter_count_offset: int = 0,
) -> dict[str, object]:
    if len(records) < minimum_samples:
        raise ValueError(
            f"insufficient samples: got {len(records)}, need at least {minimum_samples}"
        )
    execution: list[float] = []
    intervals: list[float] = []
    stutter_frames = 0
    previous_frame_id = -1
    for index, record in enumerate(records, 1):
        frame_id = record.get("frame_id")
        if isinstance(frame_id, bool) or not isinstance(frame_id, int) or frame_id < 0:
            raise ValueError(f"record {index}: frame_id must be a non-negative integer")
        if frame_id <= previous_frame_id:
            raise ValueError(
                f"record {index}: frame_id={frame_id} does not advance past "
                f"{previous_frame_id}; the sink contains more than one run"
            )
        previous_frame_id = frame_id
        record_budget = finite_number(record.get("budget_ms"), "budget_ms", index)
        if abs(record_budget - budget_ms) > 0.001:
            raise ValueError(
                f"record {index}: budget_ms={record_budget} differs from {budget_ms}"
            )
        execution_ms = record.get("frame_execution_ms")
        if execution_ms is not None:
            execution.append(finite_number(execution_ms, "frame_execution_ms", index))
        interval_ms = record.get("frame_interval_ms")
        if interval_ms is not None:
            intervals.append(finite_number(interval_ms, "frame_interval_ms", index))
        stutter = record.get("stutter")
        if not isinstance(stutter, bool):
            raise ValueError(f"record {index}: stutter must be a boolean")
        stutter_frames += int(stutter)
        recorded_stutter = int(
            finite_number(record.get("stutter_count"), "stutter_count", index)
        )
        adjusted_stutter = recorded_stutter - stutter_count_offset
        if adjusted_stutter != stutter_frames:
            raise ValueError(
                f"record {index}: stutter_count={recorded_stutter} minus offset "
                f"{stutter_count_offset} does not match the cumulative frame rows "
                f"({stutter_frames})"
            )
    if not execution:
        raise ValueError("sink has no observed frame_execution_ms values")
    if not intervals:
        raise ValueError("sink has no observed frame_interval_ms values")
    return {
        "sample_count": len(records),
        "execution_sample_count": len(execution),
        "interval_sample_count": len(intervals),
        "first_frame_id": records[0].get("frame_id"),
        "last_frame_id": records[-1].get("frame_id"),
        "execution_ms": {
            "p50": percentile(execution, 0.50),
            "p95": percentile(execution, 0.95),
            "p99": percentile(execution, 0.99),
            "max": max(execution),
        },
        "interval_ms": {
            "p50": percentile(intervals, 0.50),
            "p95": percentile(intervals, 0.95),
            "p99": percentile(intervals, 0.99),
            "max": max(intervals),
        },
        "stutter_frames": stutter_frames,
        "stutter_count_offset": stutter_count_offset,
        "recorded_stutter_count": stutter_frames,
    }


def evaluate(
    metrics: dict[str, object],
    *,
    budget_ms: float,
    execution_p95_limit_ms: float,
    execution_max_limit_ms: float,
) -> list[str]:
    findings: list[str] = []
    execution = metrics["execution_ms"]
    intervals = metrics["interval_ms"]
    if execution["p95"] > execution_p95_limit_ms:
        findings.append(
            f"execution p95 {execution['p95']:.3f}ms exceeds {execution_p95_limit_ms:.3f}ms"
        )
    if execution["max"] > execution_max_limit_ms:
        findings.append(
            f"execution max {execution['max']:.3f}ms exceeds {execution_max_limit_ms:.3f}ms"
        )
    if intervals["p95"] > budget_ms:
        findings.append(
            f"interval p95 {intervals['p95']:.3f}ms exceeds budget {budget_ms:.3f}ms"
        )
    if metrics["stutter_frames"] != 0:
        findings.append(f"{metrics['stutter_frames']} frame(s) exceeded the budget")
    if metrics["recorded_stutter_count"] != metrics["stutter_frames"]:
        findings.append(
            "recorded cumulative stutter_count disagrees with the frame rows"
        )
    return findings


def build_receipt(
    *,
    sink: Path,
    metrics: dict[str, object],
    findings: list[str],
    budget_ms: float,
    execution_p95_limit_ms: float,
    execution_max_limit_ms: float,
    truncated_tail: int,
    product: str,
    target: str,
    frontend: str,
    run_uuid: str,
    source_manifest: Path | None,
    binary_sha256: str | None,
    build_profile: str | None,
    hardware_wesl: bool | None,
    hardware_compositor: bool | None,
) -> dict[str, object]:
    provenance: dict[str, object] = {
        "run_uuid": run_uuid or None,
        "source_manifest": None,
        "source_manifest_sha256": None,
        "binary_sha256": binary_sha256 or None,
        "build_profile": build_profile,
        "hardware_wesl": hardware_wesl,
        "hardware_compositor": hardware_compositor,
    }
    if source_manifest is not None:
        if not source_manifest.is_file():
            raise ValueError(f"source manifest does not exist: {source_manifest}")
        provenance["source_manifest"] = str(source_manifest)
        provenance["source_manifest_sha256"] = sha256_file(source_manifest)
    return {
        "schema_version": 1,
        "kind": "bevy-frame-performance",
        "created_at": datetime.now(UTC).isoformat(),
        "product": product,
        "target": target,
        "frontend": frontend,
        "provenance": provenance,
        "sink": str(sink),
        "sink_sha256": sha256_file(sink),
        "truncated_tail_records_ignored": truncated_tail,
        "budget_ms": budget_ms,
        "thresholds": {
            "execution_p95_ms": execution_p95_limit_ms,
            "execution_max_ms": execution_max_limit_ms,
            "interval_p95_ms": budget_ms,
            "stutter_frames": 0,
        },
        "metrics": metrics,
        "findings": findings,
        "verdict": "PASS" if not findings else "FAIL",
    }


def self_test() -> int:
    def record(frame_id: int, interval: float, execution: float, stutter: bool) -> str:
        return json.dumps(
            {
                "product": "taskforest",
                "target": "taskforest-bevy",
                "frontend": "bevy",
                "frame_id": frame_id,
                "frame_interval_ms": interval,
                "frame_execution_ms": execution,
                "stutter_count": int(stutter),
                "budget_ms": 16.0,
                "stutter": stutter,
                "reason": None,
                "capture_receipts": [],
            }
        )

    with tempfile.TemporaryDirectory(prefix="bevy-frame-performance-") as directory:
        sink = Path(directory) / "frames.jsonl"
        sink.write_text(
            "\n".join(
                [
                    record(0, 0.0, 2.0, False),
                    record(1, 8.0, 3.0, False),
                    record(2, 9.0, 4.0, False),
                    record(3, 10.0, 5.0, False),
                ]
            )
            + "\n",
            encoding="utf-8",
        )
        records, truncated = parse_sink(sink)
        validate_identity(
            records,
            product="taskforest",
            target="taskforest-bevy",
            frontend="bevy",
        )
        metrics = collect_metrics(records, minimum_samples=4, budget_ms=16.0)
        findings = evaluate(
            metrics,
            budget_ms=16.0,
            execution_p95_limit_ms=16.0,
            execution_max_limit_ms=32.0,
        )
        if truncated != 0 or findings:
            print(f"self-test pass case failed: {truncated=}, {findings=}", file=sys.stderr)
            return 1

        sink.write_text(
            "\n".join(
                [
                    record(0, 0.0, 2.0, False),
                    record(1, 8.0, 3.0, False),
                    record(2, 9.0, 4.0, False),
                    record(3, 20.0, 5.0, True),
                ]
            )
            + "\n",
            encoding="utf-8",
        )
        records, _ = parse_sink(sink)
        metrics = collect_metrics(records, minimum_samples=4, budget_ms=16.0)
        findings = evaluate(
            metrics,
            budget_ms=16.0,
            execution_p95_limit_ms=16.0,
            execution_max_limit_ms=32.0,
        )
        if not findings:
            print("self-test stutter case did not fail", file=sys.stderr)
            return 1

        manifest = Path(directory) / "source-manifest.sha256"
        manifest.write_text("abc  src/main.rs\n", encoding="utf-8")
        receipt = build_receipt(
            sink=sink,
            metrics=metrics,
            findings=findings,
            budget_ms=16.0,
            execution_p95_limit_ms=16.0,
            execution_max_limit_ms=32.0,
            truncated_tail=0,
            product="taskforest",
            target="taskforest-bevy",
            frontend="bevy",
            run_uuid="self-test-run",
            source_manifest=manifest,
            binary_sha256="f" * 64,
            build_profile="release",
            hardware_wesl=True,
            hardware_compositor=True,
        )
        provenance = receipt["provenance"]
        if (
            provenance["run_uuid"] != "self-test-run"
            or provenance["build_profile"] != "release"
            or provenance["hardware_wesl"] is not True
            or provenance["hardware_compositor"] is not True
            or not provenance["source_manifest_sha256"]
            or provenance["binary_sha256"] != "f" * 64
        ):
            print(f"self-test provenance binding failed: {provenance}", file=sys.stderr)
            return 1
    print("bevy_frame_performance.py self-test: PASS")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sink", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--budget-ms", type=float, default=16.0)
    parser.add_argument("--execution-p95-ms", type=float, default=16.0)
    parser.add_argument("--execution-max-ms", type=float, default=32.0)
    parser.add_argument("--minimum-samples", type=int, default=120)
    parser.add_argument("--stutter-count-offset", type=int, default=0)
    parser.add_argument("--product", default="taskforest")
    parser.add_argument("--target", default="taskforest-bevy")
    parser.add_argument("--frontend", default="bevy")
    parser.add_argument("--run-uuid", default="")
    parser.add_argument("--source-manifest", type=Path)
    parser.add_argument("--binary-sha256", default="")
    parser.add_argument("--build-profile", choices=("debug", "release"))
    parser.add_argument("--hardware-wesl", type=int, choices=(0, 1))
    parser.add_argument("--hardware-compositor", type=int, choices=(0, 1))
    parser.add_argument("--require-pass", action="store_true")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if args.sink is None or args.output is None:
        parser.error("--sink and --output are required unless --self-test is used")
    if args.budget_ms <= 0 or args.execution_p95_ms <= 0 or args.execution_max_ms <= 0:
        parser.error("performance thresholds must be positive")
    if args.minimum_samples < 1:
        parser.error("--minimum-samples must be positive")
    if args.stutter_count_offset < 0:
        parser.error("--stutter-count-offset must be non-negative")
    if args.require_pass:
        if not args.run_uuid:
            parser.error("--require-pass needs --run-uuid")
        if args.source_manifest is None:
            parser.error("--require-pass needs --source-manifest")
        if not args.binary_sha256:
            parser.error("--require-pass needs --binary-sha256")
        if args.build_profile != "release":
            parser.error("--require-pass only accepts release performance evidence")
        if args.hardware_wesl != 1:
            parser.error("--require-pass needs hardware WESL performance evidence")
        if args.hardware_compositor != 1:
            parser.error("--require-pass needs hardware-compositor performance evidence")
    try:
        records, truncated = parse_sink(args.sink)
        validate_identity(
            records,
            product=args.product,
            target=args.target,
            frontend=args.frontend,
        )
        metrics = collect_metrics(
            records,
            minimum_samples=args.minimum_samples,
            budget_ms=args.budget_ms,
            stutter_count_offset=args.stutter_count_offset,
        )
        findings = evaluate(
            metrics,
            budget_ms=args.budget_ms,
            execution_p95_limit_ms=args.execution_p95_ms,
            execution_max_limit_ms=args.execution_max_ms,
        )
        receipt = build_receipt(
            sink=args.sink,
            metrics=metrics,
            findings=findings,
            budget_ms=args.budget_ms,
            execution_p95_limit_ms=args.execution_p95_ms,
            execution_max_limit_ms=args.execution_max_ms,
            truncated_tail=truncated,
            product=args.product,
            target=args.target,
            frontend=args.frontend,
            run_uuid=args.run_uuid,
            source_manifest=args.source_manifest,
            binary_sha256=args.binary_sha256,
            build_profile=args.build_profile,
            hardware_wesl=(
                None if args.hardware_wesl is None else bool(args.hardware_wesl)
            ),
            hardware_compositor=(
                None
                if args.hardware_compositor is None
                else bool(args.hardware_compositor)
            ),
        )
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(
            json.dumps(receipt, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
    except (OSError, ValueError) as error:
        print(f"bevy frame performance: FAIL: {error}", file=sys.stderr)
        return 2
    if findings and args.require_pass:
        print(
            "bevy frame performance: FAIL: " + "; ".join(findings),
            file=sys.stderr,
        )
        return 1
    print(
        "bevy frame performance: "
        f"{receipt['verdict']} "
        f"samples={metrics['sample_count']} "
        f"execution_p95_ms={metrics['execution_ms']['p95']:.3f} "
        f"execution_max_ms={metrics['execution_ms']['max']:.3f} "
        f"interval_p95_ms={metrics['interval_ms']['p95']:.3f} "
        f"stutter_frames={metrics['stutter_frames']}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
