#!/usr/bin/env python3
"""Fixtures for `check-crate-size.py` (BLD-1-D), on temporary git repositories."""

from __future__ import annotations

import importlib.util
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("check_crate_size", HERE / "check-crate-size.py")
assert _spec and _spec.loader
guard = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(guard)

CAP = guard.CRATE_LINE_CAP
MANIFEST = '[package]\nname = "x"\nversion = "0.1.0"\n'


class CrateSize(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.git("init", "-q")

    def tearDown(self) -> None:
        self.temp.cleanup()

    def git(self, *args: str) -> None:
        subprocess.run(["git", *args], cwd=self.root, check=True, capture_output=True)

    def crate(self, directory: str, lines: int, manifest: str = MANIFEST, name: str = "src/lib.rs") -> None:
        base = self.root / directory
        (base / name).parent.mkdir(parents=True, exist_ok=True)
        (base / "Cargo.toml").write_text(manifest, encoding="utf-8")
        (base / name).write_text("// line\n" * lines, encoding="utf-8")
        self.git("add", "-A")

    def baseline(self, *rows: tuple[str, int]) -> Path:
        path = self.root / "scripts" / "crate-size-baseline.tsv"
        path.parent.mkdir(exist_ok=True)
        path.write_text("".join(f"{name}\t{lines}\n" for name, lines in rows), encoding="utf-8")
        return path

    def run_guard(self, *extra: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [sys.executable, str(HERE / "check-crate-size.py"), "--root", str(self.root), *extra],
            capture_output=True, text=True, check=False,
        )

    def test_an_unlisted_crate_over_the_cap_fails_and_one_at_the_cap_passes(self) -> None:
        self.crate("big", CAP + 1)
        self.crate("edge", CAP)
        self.baseline()
        ran = self.run_guard()
        self.assertEqual(ran.returncode, 1)
        self.assertIn("big", ran.stdout + ran.stderr)
        self.assertNotIn("edge", ran.stdout + ran.stderr)

    def test_a_nested_package_is_not_counted_in_its_parent(self) -> None:
        self.crate("outer", 10)
        self.crate("outer/inner", 25)
        self.assertEqual(guard.crate_sizes(self.root), {"outer": 10, "outer/inner": 25})

    def test_a_listed_crate_that_grew_passes_and_prints_the_growth(self) -> None:
        self.crate("shell", CAP + 708)
        self.baseline(("shell", CAP))
        ran = self.run_guard()
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        self.assertIn(f"shell: {CAP} -> {CAP + 708} (+708)", ran.stdout)

    def test_a_row_for_a_crate_now_under_the_cap_fails(self) -> None:
        self.crate("shell", CAP)
        self.baseline(("shell", CAP + 5))
        self.assertEqual(self.run_guard().returncode, 1)

    def test_a_row_for_a_crate_that_is_gone_fails(self) -> None:
        self.crate("small", 5)
        self.baseline(("gone", CAP + 5))
        ran = self.run_guard()
        self.assertEqual(ran.returncode, 1)
        self.assertIn("gone", ran.stdout + ran.stderr)

    def test_a_halted_projects_crate_is_ignored(self) -> None:
        self.crate("old/crates/big", CAP + 10)
        registry = self.root / "docs" / "projects.toml"
        registry.parent.mkdir()
        registry.write_text(
            'schema_version = 1\n[[projects]]\nid = "old"\nname = "Old"\npath = "old"\n'
            'commit_prefix = "old"\ncommit_roots = ["old/"]\nhalted = "2026-09-27"\n',
            encoding="utf-8",
        )
        self.git("add", "-A")
        self.baseline()
        self.assertEqual(guard.crate_sizes(self.root), {})
        self.assertEqual(self.run_guard().returncode, 0)

    def test_a_halted_package_nested_in_a_live_one_is_not_added_to_it(self) -> None:
        self.crate("outer", 1)
        self.crate("outer/old", 30)
        registry = self.root / "docs" / "projects.toml"
        registry.parent.mkdir()
        registry.write_text(
            'schema_version = 1\n[[projects]]\nid = "old"\nname = "Old"\npath = "outer/old"\n'
            'commit_prefix = "old"\ncommit_roots = ["outer/old/"]\nhalted = "2026-09-27"\n',
            encoding="utf-8",
        )
        self.git("add", "-A")
        self.assertEqual(guard.crate_sizes(self.root), {"outer": 1})

    def test_an_invalid_manifest_is_an_error_that_names_it(self) -> None:
        self.crate("bad", CAP + 1, manifest="[package\n")
        ran = self.run_guard()
        self.assertEqual(ran.returncode, 1)
        self.assertIn("bad", ran.stderr)

    def test_a_tracked_file_missing_from_the_tree_and_a_symlink_are_not_counted(self) -> None:
        self.crate("c", 3)
        (self.root / "c" / "src" / "gone.rs").write_text("x\n" * 9, encoding="utf-8")
        (self.root / "c" / "src" / "link.rs").symlink_to("lib.rs")
        self.git("add", "-A")
        (self.root / "c" / "src" / "gone.rs").unlink()
        self.assertEqual(guard.crate_sizes(self.root), {"c": 3})

    def test_a_malformed_baseline_row_is_an_error_that_names_the_line(self) -> None:
        self.crate("c", 3)
        (self.root / "scripts").mkdir()
        (self.root / "scripts" / "crate-size-baseline.tsv").write_text("c 5\n", encoding="utf-8")
        ran = self.run_guard()
        self.assertEqual(ran.returncode, 1)
        self.assertIn("crate-size-baseline.tsv:1", ran.stderr)

    def test_update_wrote_nothing_while_a_row_is_wrong(self) -> None:
        self.crate("small", 5)
        path = self.baseline(("small", CAP + 5))
        ran = self.run_guard("--update")
        self.assertEqual(ran.returncode, 1)
        self.assertIn("wrote nothing", ran.stderr)
        self.assertEqual(path.read_text(encoding="utf-8"), f"small\t{CAP + 5}\n")

    def test_untracked_and_non_rust_files_are_not_counted(self) -> None:
        self.crate("c", 3)
        (self.root / "c" / "src" / "untracked.rs").write_text("x\n" * 50, encoding="utf-8")
        (self.root / "c" / "notes.md").write_text("x\n" * 50, encoding="utf-8")
        self.git("add", "c/notes.md")
        self.assertEqual(guard.crate_sizes(self.root), {"c": 3})

    def test_update_rewrites_the_recorded_lines_of_existing_rows_only(self) -> None:
        self.crate("shell", CAP + 100)
        self.crate("other", CAP + 7)
        path = self.baseline(("shell", CAP + 1))
        self.assertEqual(self.run_guard("--update").returncode, 1)  # `other` has no row
        self.assertEqual(path.read_text(encoding="utf-8"), f"shell\t{CAP + 100}\n")


if __name__ == "__main__":
    unittest.main()
