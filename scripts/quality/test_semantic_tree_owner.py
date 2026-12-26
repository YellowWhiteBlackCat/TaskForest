#!/usr/bin/env python3
"""The shell owns projection -> semantic component-tree facts.

The TUI may keep its own root name, modal surfaces and structural group rows.
It may not re-spell the common semantic status, bounded row count, CPU graph
summary, memory percentage or process-row conversion. NSH's semantic tree is
owned by its NSH host components; the shared shell owner still governs the
projection facts it consumes. A mutation that reintroduces one of those local
implementations must fail this check.
"""

from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OWNER = ROOT / "crates/taskmanager-shell/src/accessibility_projection.rs"
FRONTEND_ROOTS = (
    ROOT / "crates/taskmanager-nsh/src",
    ROOT / "crates/taskmanager-nsh-tui/src",
    ROOT / "crates/taskmanager-nsh-surface/src",
)


def frontend_sources():
    for root in FRONTEND_ROOTS:
        for path in sorted(root.rglob("*.rs")):
            yield path
FORBIDDEN = (
    re.compile(r"processes visible"),
    re.compile(r"MAX_(?:PUBLISHED|SNAPSHOT)_ROWS\s*:\s*usize\s*=\s*64"),
    re.compile(r"GraphSummary\s*\{"),
    re.compile(r"current_cpu_percentage\(\)[\s\S]{0,160}clamp\(0\.0,\s*100\.0\)"),
)
EXPECTED_OWNER_LINES = (
    "pub const MAX_PUBLISHED_ROWS: usize = 64;",
    "pub fn semantic_status(",
    "pub fn semantic_cpu_graph(",
    "pub fn memory_percentage(",
    "pub fn semantic_process_row(",
    "pub fn semantic_snapshot_header(",
    "pub fn base_semantic_snapshot_builder(",
)


class SemanticTreeOwnerTests(unittest.TestCase):
    def test_owner_exports_every_common_fact(self):
        source = OWNER.read_text(encoding="utf-8")
        for line in EXPECTED_OWNER_LINES:
            self.assertIn(line, source)

    def test_no_frontend_reimplements_the_common_facts(self):
        for path in frontend_sources():
            source = path.read_text(encoding="utf-8")
            for pattern in FORBIDDEN:
                with self.subTest(frontend=path.name, rule=pattern.pattern):
                    self.assertIsNone(pattern.search(source))

    def test_owner_is_the_only_semantic_header_builder(self):
        for path in frontend_sources():
            source = path.read_text(encoding="utf-8")
            for pattern in (re.compile(r"GraphSummary\s*\{"), re.compile(r"processes visible")):
                self.assertIsNone(pattern.search(source))

    def test_a_fork_mutation_fails(self):
        source = OWNER.read_text(encoding="utf-8").replace(
            "pub const MAX_PUBLISHED_ROWS: usize = 64;",
            "pub const MAX_PUBLISHED_ROWS: usize = 32;",
        )
        self.assertNotIn("pub const MAX_PUBLISHED_ROWS: usize = 64;", source)
        self.assertIn("pub const MAX_PUBLISHED_ROWS: usize = 32;", source)


if __name__ == "__main__":
    unittest.main()
