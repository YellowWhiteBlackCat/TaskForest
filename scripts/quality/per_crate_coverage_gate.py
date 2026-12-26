#!/usr/bin/env python3
"""Per-crate line-coverage floors over an llvm-cov LCOV report.

The workspace-wide ``--fail-under-lines 71`` floor is a single global number:
hot crates can silently sink while coverage "moves" to well-tested ones. This
gate re-reads the SAME lcov.info and enforces a per-crate floor from
``docs/quality/coverage-floors.toml`` at zero extra compile cost.

Modes
  --check                 enforce floors against the given lcov file (default)
  --baseline [--write]    print measured values; with --write, seed
                          coverage-floors.toml at measured - 1.0 tolerance
  --self-test             run the internal correctness fixtures

Floors apply to crates listed in the TOML. Unlisted crates are reported
(``--report``) but never enforced — a crate joins the enforced set only via
a deliberate --baseline write. Floors only ever move up.

Exit codes: 0 pass / skip-no-data, 1 violation, 2 usage/config error.
"""

from __future__ import annotations

import argparse
import re
import sys
import tomllib
import tempfile
from pathlib import Path

FLOORS_DEFAULT = Path(__file__).resolve().parent.parent.parent / "docs" / "quality" / "coverage-floors.toml"
REPO = Path(__file__).resolve().parent.parent.parent

SF_RE = re.compile(r"^SF:(.+)$")
DA_RE = re.compile(r"^DA:(\d+),(\d+)$")
FN_RE = re.compile(r"^FN:(\d+),(.+)$")


def crate_of_path(path: Path) -> str | None:
    """Map one absolute source path to its owning crate.

    The lcov `SF:` header already carries an absolute path, so no filesystem
    resolution is needed: `Path.resolve()` would stat every path component
    (millions of `lstat` calls over a workspace report), which turns this
    gate into the slowest step of the coverage stage. The repository prefix
    is compared textually; `REPO` is already resolved, and llvm-cov writes
    the same absolute prefix it was invoked with.
    """
    try:
        relative = path.relative_to(REPO)
    except ValueError:
        return None
    parts = relative.parts
    if len(parts) >= 3 and parts[0] == "crates":
        return parts[1]
    if len(parts) >= 1 and parts[0] == "src":
        # ADR-051: the root package is the gates host; its src/ holds the
        # conformance lib only.
        return "taskmanager-gates"
    return None


def parse_lcov(text: str) -> dict[str, tuple[int, int]]:
    covered: dict[str, list[int]] = {}
    total: dict[str, list[int]] = {}
    # Split on the LCOV record terminator first: llvm-cov may omit the final
    # newline, so concatenated reports glue `end_of_record` to the next `SF:`
    # header. Record-scoped parsing attributes every DA line to the right file.
    for record in text.split("end_of_record"):
        current_crate: str | None = None
        for line in record.splitlines():
            match = SF_RE.match(line)
            if match:
                # The crate is a property of the FILE, not of the line: resolve
                # it once per record instead of once per DA line.
                current_crate = crate_of_path(Path(match.group(1)))
                continue
            match = DA_RE.match(line)
            if match and current_crate is not None:
                covered.setdefault(current_crate, []).append(int(match.group(2)) > 0)
                total.setdefault(current_crate, []).append(True)
    result: dict[str, tuple[int, int]] = {}
    for crate in set(covered) | set(total):
        hits = sum(1 for hit in covered.get(crate, []) if hit)
        result[crate] = (hits, len(total.get(crate, [])))
    return result


def read_floors(path: Path) -> dict[str, float]:
    if not path.exists():
        raise ConfigError(f"floors file missing: {path} (run --baseline --write first)")
    with path.open("rb") as handle:
        data = tomllib.load(handle)
    floors = data.get("floors")
    if not isinstance(floors, dict):
        raise ConfigError(f"{path}: expected a [floors] table")
    result: dict[str, float] = {}
    for crate, value in floors.items():
        if not isinstance(value, (int, float)):
            raise ConfigError(f"{path}: floor for '{crate}' is not a number")
        result[crate] = float(value)
    return result


class ConfigError(Exception):
    pass


def format_report(measured: dict[str, tuple[int, int]], floors: dict[str, float]) -> list[str]:
    lines: list[str] = []
    width = max(len(name) for name in measured) if measured else 1
    for crate in sorted(measured):
        hits, total = measured[crate]
        pct = 100.0 * hits / total if total else 0.0
        floor = floors.get(crate)
        status = "ENFORCED" if floor is not None else "reported"
        verdict = "ok" if floor is None or pct >= floor else "BELOW"
        lines.append(f"{crate:<{width}} {pct:6.2f}%  floor={floor if floor is not None else '-':>6}  {status:8} {verdict}")
    return lines


def check(measured: dict[str, tuple[int, int]], floors: dict[str, float]) -> int:
    violations: list[str] = []
    for crate, floor in floors.items():
        if crate not in measured:
            violations.append(f"{crate}: no lines measured (typo in floors file?)")
            continue
        hits, total = measured[crate]
        pct = 100.0 * hits / total if total else 0.0
        if pct < floor:
            violations.append(f"{crate}: {pct:.2f}% < floor {floor}%")
    if violations:
        for line in violations:
            print(f"coverage floor violation: {line}")
        return 1
    return 0


# A Rust v0-mangled crate-root token: `C<disambiguator>_<len><crate-name>`.
# The optional `s` prefix on a stable crate id is folded into the disambiguator
# group; only its decoded crate name is used to tell the owning crate apart
# from the dependency crates its symbols also mention.
CRATE_ROOT_RE = re.compile(r"C([0-9A-Za-z]+)_(\d+)")


def _own_crate_symbol(mangled: str, crate_ident: str) -> tuple[str, str] | None:
    """Return `(disambiguator, normalized)` for a symbol owned by `crate_ident`.

    The normalized form replaces the `C<disambiguator>_<len>` crate-root token
    with a constant so two compilations of the SAME crate at the SAME revision
    produce the same normalized symbol. Non-owning crate tokens (dependencies
    in generic arguments, inlined paths) are left as-is: they are identical
    across a legitimate rebuild of the same revision, and differing dependency
    hashes likewise indicate two different builds.
    """
    for match in CRATE_ROOT_RE.finditer(mangled):
        length = int(match.group(2))
        name = mangled[match.end() : match.end() + length]
        if name == crate_ident:
            normalized = mangled[: match.start()] + "C" + mangled[match.end() :]
            return match.group(1), normalized
    return None


def detect_stale_merge(text: str) -> list[str]:
    """Report files whose coverage data was merged across DIFFERENT revisions.

    cargo-llvm-cov merges every profraw it finds into one report. A fresh
    ``--all-targets`` build legitimately compiles the same source file more
    than once: once as the library and once as the ``--test`` unit-test
    harness (``cfg(test)``). Those two crate hashes carry IDENTICAL line maps,
    and merging them is normal — a file is expected to show two crate hashes.

    The harmful case is a leftover instrumented object from an EARLIER source
    revision. Its line map is shifted relative to the current source, so the
    same function (`norm`) appears at a DIFFERENT line under two crate hashes
    of the owning crate, and llvm-cov then blends two line maps: documentation
    lines surface as uncovered ``DA`` entries, covered code can show as
    uncovered, and the percentage is wrong in whichever direction is unlucky.

    So a stale merge is detected precisely by a function of the owning crate
    appearing at two different line numbers across disambiguators. A report
    with such a conflict must never judge a floor. The fix is
    ``cargo llvm-cov clean --workspace``, not a different floor.
    """
    findings: list[str] = []
    for record in text.split("end_of_record"):
        source: str | None = None
        crate_ident: str | None = None
        per_dis: dict[str, dict[str, int]] = {}
        for line in record.splitlines():
            match = SF_RE.match(line)
            if match:
                source = match.group(1)
                crate = crate_of_path(Path(source))
                crate_ident = crate.replace("-", "_") if crate is not None else None
                continue
            if crate_ident is None:
                continue
            match = FN_RE.match(line)
            if not match:
                continue
            line_number = int(match.group(1))
            owned = _own_crate_symbol(match.group(2), crate_ident)
            if owned is None:
                continue
            disambiguator, normalized = owned
            per_dis.setdefault(disambiguator, {})[normalized] = line_number
        if len(per_dis) < 2:
            continue
        disambiguators = sorted(per_dis)
        conflicts: list[str] = []
        for index, first in enumerate(disambiguators):
            for second in disambiguators[index + 1 :]:
                first_map = per_dis[first]
                second_map = per_dis[second]
                for normalized in set(first_map) & set(second_map):
                    if first_map[normalized] != second_map[normalized]:
                        conflicts.append(
                            f"line {first_map[normalized]} vs {second_map[normalized]} "
                            f"({normalized})"
                        )
                        break
        if conflicts:
            findings.append(
                f"{source}: the same function appears at conflicting lines across "
                f"{len(disambiguators)} crate hashes ({', '.join(disambiguators)}): "
                f"{'; '.join(conflicts[:3])} — a stale build was merged into this report"
            )
    return findings


def self_test() -> int:
    failures: list[str] = []
    sample = """\
SF:{repo}/crates/taskforest-core/src/lib.rs
DA:1,1
DA:2,0
DA:3,1
SF:{repo}/crates/taskforest-core/src/other.rs
DA:1,1
SF:{repo}/src/main.rs
DA:1,1
end_of_record
""".format(repo=REPO)
    measured = parse_lcov(sample)
    if measured != {"taskforest-core": (3, 4), "taskmanager-gates": (1, 1)}:
        failures.append(f"parse_lcov mapping wrong: {measured}")
    if crate_of_path(Path("/elsewhere/x.rs")) is not None:
        failures.append("crate_of_path must ignore outside paths")
    with tempfile.TemporaryDirectory() as scratch:
        floors_path = Path(scratch) / "floors.toml"
        floors_path.write_text("[floors]\ntaskforest-core = 74.0\n", encoding="utf-8")
        floors = read_floors(floors_path)
        if floors != {"taskforest-core": 74.0}:
            failures.append(f"read_floors wrong: {floors}")
        if check(measured, floors) != 0:
            failures.append("check must pass 75% vs 74% floor")
        if check(measured, {"taskforest-core": 76.0}) != 1:
            failures.append("check must flag 75% vs 76% floor")
        floors_path.write_text("[floors]\nmissing-crate = 80.0\n", encoding="utf-8")
        if check(measured, read_floors(floors_path)) != 1:
            failures.append("check must flag a crate absent from the lcov")
    # A fresh workspace `--all-targets` build compiles the same file twice: the
    # library and the `--test` unit harness. Same functions at the same lines
    # under two crate hashes are NORMAL and must not be flagged.
    dual_compile = f"""\
SF:{REPO}/crates/taskforest-core/src/lib.rs
FN:10,_RNvCsaaaaaaaaaaaaaaa_15taskforest_core5fn_a
FN:10,_RNvCsbbbbbbbbbbbbbbb_15taskforest_core5fn_a
FN:30,_RNvCsbbbbbbbbbbbbbbb_15taskforest_core13fn_test_only
DA:10,1
end_of_record
"""
    if detect_stale_merge(dual_compile) != []:
        failures.append("detect_stale_merge must accept a legit dual-target compile")
    # A stale build from an earlier revision shifts a function's line; the
    # merged report then carries the same function at two different lines.
    stale_merge = f"""\
SF:{REPO}/crates/taskforest-core/src/lib.rs
FN:10,_RNvCsaaaaaaaaaaaaaaa_15taskforest_core5fn_a
FN:14,_RNvCsbbbbbbbbbbbbbbb_15taskforest_core5fn_a
DA:10,1
DA:14,0
end_of_record
"""
    if detect_stale_merge(stale_merge) == []:
        failures.append("detect_stale_merge must flag a function at conflicting lines")
    single = f"""\
SF:{REPO}/crates/taskforest-core/src/lib.rs
FN:1,_RNvCsaaaaaaaaaaaaaaa_15taskforest_core5fn_a
DA:1,1
end_of_record
"""
    if detect_stale_merge(single) != []:
        failures.append("detect_stale_merge must leave a single build alone")
    # Two different files under different hashes is a normal report: each file
    # is judged on its own hashes.
    if detect_stale_merge(sample) != []:
        failures.append("detect_stale_merge must leave a clean sample alone")
    if failures:
        for failure in failures:
            print(f"self-test FAIL: {failure}")
        return 1
    print("per_crate_coverage_gate self-test: ok")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lcov", default="target/lcov.info", help="path to the lcov report")
    parser.add_argument("--floors", default=str(FLOORS_DEFAULT), help="floors TOML path")
    parser.add_argument("--check", action="store_true", help="enforce floors (default)")
    parser.add_argument("--baseline", action="store_true", help="print measured values")
    parser.add_argument("--write", action="store_true", help="with --baseline: seed the floors file")
    parser.add_argument("--self-test", action="store_true", help="run internal fixtures")
    args = parser.parse_args()

    if args.self_test:
        return self_test()

    lcov_path = Path(args.lcov)
    if not lcov_path.exists():
        print(f"coverage-gate: SKIP (no lcov report at {lcov_path}; run the extended coverage stage first)")
        return 0

    text = lcov_path.read_text(encoding="utf-8")
    stale = detect_stale_merge(text)
    if stale:
        print("coverage-gate: refusing to judge a report that merged several builds")
        for finding in stale:
            print(f"coverage-gate: stale-build finding: {finding}")
        print("coverage-gate: fix: cargo llvm-cov clean --workspace, then re-measure")
        return 1

    measured = parse_lcov(text)
    if not measured:
        print("coverage-gate: no measurable lines found in lcov report")
        return 0

    if args.baseline:
        floors = {}
        try:
            floors = read_floors(Path(args.floors))
        except ConfigError:
            pass
        for line in format_report(measured, floors):
            print(line)
        if not args.write:
            return 0
        entries = {crate: round(100.0 * hits / total - 1.0, 1) for crate, (hits, total) in measured.items()}
        content = "# Per-crate line-coverage floors; bootstrapped by\n# scripts/quality/per_crate_coverage_gate.py --baseline --write.\n# Floors only move up; tolerance baked in at seed time is 1.0%.\n[floors]\n"
        for crate in sorted(entries):
            content += f"{crate} = {entries[crate]}\n"
        Path(args.floors).parent.mkdir(parents=True, exist_ok=True)
        Path(args.floors).write_text(content, encoding="utf-8")
        print(f"wrote {args.floors} with {len(entries)} crates (measured - 1.0 tolerance)")
        return 0

    try:
        floors = read_floors(Path(args.floors))
    except ConfigError as error:
        print(f"coverage-gate: config error: {error}")
        return 2
    for line in format_report(measured, floors):
        print(line)
    return check(measured, floors)


if __name__ == "__main__":
    sys.exit(main())
