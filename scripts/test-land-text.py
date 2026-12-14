#!/usr/bin/env python3
"""Tests of scripts/land-text.py: which changes are text, on the real lists."""

from __future__ import annotations

import importlib.util
from pathlib import Path
import sys
import unittest

SCRIPTS = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS))
SPEC = importlib.util.spec_from_file_location("land_text", SCRIPTS / "land-text.py")
assert SPEC is not None and SPEC.loader is not None
land_text = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(land_text)

TEXT, NEVER = land_text.text_lists(SCRIPTS.parent)


def refused(*paths: str) -> list[str]:
    return land_text.not_text(set(paths), TEXT, NEVER)


class TextChanges(unittest.TestCase):
    def test_rules_and_documents_are_text(self) -> None:
        self.assertEqual(
            refused(
                "AGENTS.md",
                "cuprita/AGENTS.md",
                "CONTRIBUTING.md",
                "docs/standards/verification.md",
                "docs/contracts/landing.md",
                "docs/superpowers/plans/2026-12-13-hematita-rust-plan.md",
                "docs/evidence/2026-12-13-hem-rust-area/gallery-graph-scale-1.5.png",
                "hematita/VALIDATION.md",
                "celestina/docs/STATUS.md",
            ),
            [],
        )

    def test_what_a_build_or_a_guard_reads_is_never_text(self) -> None:
        paths = [
            "celestina/src/main.rs",
            "docs/inventories/2026-11-25-cel-tracks-docs/DLV-1-A.numstat.tsv",
            "docs/plans/active/2026-11-25-cel-tracks-docs.md",
            "docs/projects.toml",
            "docs/version-history.tsv",
            "scripts/land-unit.py",
            "scripts/landing-tiers.toml",
            "scripts/preflight-baseline.tsv",
            ".githooks/pre-commit",
            ".github/workflows/README.md",
            "celestina-style/tokens.toml",
            "celestina/Cargo.lock",
            "celestina/scripts/smoke.sh",
        ]
        self.assertEqual(refused(*paths), sorted(paths))

    def test_one_path_that_is_not_text_is_named_among_text(self) -> None:
        self.assertEqual(refused("AGENTS.md", "scripts/code_map.py"), ["scripts/code_map.py"])

    def test_a_test_fixture_is_not_text_though_it_is_markdown(self) -> None:
        paths = [
            "scripts/fixtures/documentation/invalid/broken-link/app/README.md",
            "celestina/tests/fixtures/cutover/notes.md",
        ]
        self.assertEqual(refused(*paths), sorted(paths))

    def test_under_docs_only_documents_and_pictures_are_text(self) -> None:
        paths = [
            "docs/.gitattributes",
            "docs/Cargo.lock",
            "docs/evidence/measure.sh",
            "docs/evidence/shell.json",
            "docs/x.PY",
            "docs/x.kdl",
        ]
        self.assertEqual(refused(*paths), sorted(paths))
        self.assertEqual(refused("docs/previews/a/index.html", "celestina/docs/evidence/a/b.png"), [])

    def test_the_lists_must_be_lists_of_patterns(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            (root / "scripts").mkdir()
            (root / "scripts/landing-tiers.toml").write_text('text = ["**/*.md"]\n', encoding="utf-8")
            with self.assertRaises(land_text.Refusal):
                land_text.text_lists(root)


if __name__ == "__main__":
    unittest.main()
