#!/usr/bin/env python3
"""Fixtures for `check-lock-alignment.py` (BLD-1-C)."""

from __future__ import annotations

import importlib.util
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent

_spec = importlib.util.spec_from_file_location("check_lock_alignment", HERE / "check-lock-alignment.py")
assert _spec and _spec.loader
guard = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(guard)

REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"


def lock(*packages: tuple[str, str, str | None]) -> str:
    text = "version = 4\n"
    for name, version, source in packages:
        text += f'\n[[package]]\nname = "{name}"\nversion = "{version}"\n'
        if source:
            text += f'source = "{source}"\n'
    return text


class Alignment(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)

    def tearDown(self) -> None:
        self.temp.cleanup()

    def write(self, name: str, text: str) -> Path:
        path = self.root / name
        path.write_text(text, encoding="utf-8")
        return path

    def test_equal_locks_give_none(self) -> None:
        text = lock(("serde", "1.0.1", REGISTRY), ("app", "1.0.0", None))
        self.assertEqual(guard.misaligned(self.write("a", text), self.write("b", text)), [])

    def test_a_version_the_base_lacks_is_reported_with_both_sets(self) -> None:
        base = self.write("a", lock(("rand", "0.8.5", REGISTRY), ("rand", "0.9.0", REGISTRY)))
        other = self.write("b", lock(("rand", "0.9.0", REGISTRY), ("rand", "0.9.1", REGISTRY)))
        self.assertEqual(guard.misaligned(base, other), [("rand", "0.8.5, 0.9.0", "0.9.0, 0.9.1")])

    def test_a_subset_of_the_base_versions_is_not(self) -> None:
        base = self.write("a", lock(("rand", "0.8.5", REGISTRY), ("rand", "0.9.0", REGISTRY)))
        other = self.write("b", lock(("rand", "0.9.0", REGISTRY)))
        self.assertEqual(guard.misaligned(base, other), [])

    def test_a_different_version_is_reported(self) -> None:
        base = self.write("a", lock(("image-webp", "0.2.1", REGISTRY)))
        other = self.write("b", lock(("image-webp", "0.2.4", REGISTRY)))
        self.assertEqual(guard.misaligned(base, other), [("image-webp", "0.2.1", "0.2.4")])

    def test_a_package_in_only_one_lock_is_not(self) -> None:
        base = self.write("a", lock(("serde", "1.0.1", REGISTRY)))
        other = self.write("b", lock(("serde", "1.0.1", REGISTRY), ("only-here", "1.0.0", REGISTRY)))
        self.assertEqual(guard.misaligned(base, other), [])
        self.assertEqual(guard.misaligned(other, base), [])

    def test_siderita_holds_zips_crypto_rows_and_only_those(self) -> None:
        base = self.write("a", lock(("aes", "0.9.0", REGISTRY), ("serde", "1.0.1", REGISTRY)))
        other = self.write("b", lock(("aes", "0.8.4", REGISTRY), ("serde", "1.0.2", REGISTRY)))
        self.assertEqual(guard.misaligned(base, other, "siderita/Cargo.lock"), [("serde", "1.0.1", "1.0.2")])
        self.assertEqual(guard.misaligned(base, other, "cuprita/Cargo.lock")[0][0], "aes")
        # Ten zip crypto rows and the eight of the PDF renderer (file art).
        self.assertEqual(len([k for k in guard.KNOWN if k[0] == "siderita/Cargo.lock"]), 18)

    def test_a_path_package_is_not(self) -> None:
        base = self.write("a", lock(("cuprita", "1.1.0", None)))
        other = self.write("b", lock(("cuprita", "9.9.9", None)))
        self.assertEqual(guard.misaligned(base, other), [])

    def test_the_command_prints_one_line_per_row_and_exits_1(self) -> None:
        root = self.root
        (root / "celestina").mkdir()
        (root / "cuprita").mkdir()
        (root / "celestina/Cargo.lock").write_text(lock(("x", "1.0.0", REGISTRY)), encoding="utf-8")
        (root / "cuprita/Cargo.lock").write_text(lock(("x", "1.0.1", REGISTRY)), encoding="utf-8")
        ran = subprocess.run(
            [sys.executable, str(HERE / "check-lock-alignment.py"), "--root", str(root)],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(ran.returncode, 1, ran.stderr)
        self.assertEqual(ran.stdout.strip().splitlines(), [
            "cuprita/Cargo.lock vs celestina/Cargo.lock: x 1.0.1 against 1.0.0",
        ])

    def test_the_hematita_lock_is_checked_when_it_exists(self) -> None:
        root = self.root
        (root / "celestina").mkdir()
        (root / "hematita").mkdir()
        (root / "celestina/Cargo.lock").write_text(lock(("x", "1.0.0", REGISTRY)), encoding="utf-8")
        (root / "hematita/Cargo.lock").write_text(lock(("x", "1.0.1", REGISTRY)), encoding="utf-8")
        ran = subprocess.run(
            [sys.executable, str(HERE / "check-lock-alignment.py"), "--root", str(root)],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(ran.returncode, 1, ran.stderr)
        self.assertEqual(ran.stdout.strip().splitlines(), [
            "hematita/Cargo.lock vs celestina/Cargo.lock: x 1.0.1 against 1.0.0",
        ])

    def test_the_selenita_lock_is_checked_when_it_exists(self) -> None:
        root = self.root
        (root / "celestina").mkdir()
        (root / "selenita").mkdir(parents=True)
        (root / "celestina/Cargo.lock").write_text(lock(("x", "1.0.0", REGISTRY)), encoding="utf-8")
        (root / "selenita/Cargo.lock").write_text(lock(("x", "1.0.1", REGISTRY)), encoding="utf-8")
        ran = subprocess.run(
            [sys.executable, str(HERE / "check-lock-alignment.py"), "--root", str(root)],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(ran.returncode, 1, ran.stderr)
        self.assertEqual(ran.stdout.strip().splitlines(), [
            "selenita/Cargo.lock vs celestina/Cargo.lock: x 1.0.1 against 1.0.0",
        ])

    def test_the_magnetita_lock_is_checked_when_it_exists(self) -> None:
        root = self.root
        (root / "celestina").mkdir()
        (root / "magnetita").mkdir()
        (root / "celestina/Cargo.lock").write_text(lock(("x", "1.0.0", REGISTRY)), encoding="utf-8")
        (root / "magnetita/Cargo.lock").write_text(lock(("x", "1.0.1", REGISTRY)), encoding="utf-8")
        ran = subprocess.run(
            [sys.executable, str(HERE / "check-lock-alignment.py"), "--root", str(root)],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(ran.returncode, 1, ran.stderr)
        self.assertEqual(ran.stdout.strip().splitlines(), [
            "magnetita/Cargo.lock vs celestina/Cargo.lock: x 1.0.1 against 1.0.0",
        ])

    def test_the_grafita_lock_is_checked_when_it_exists(self) -> None:
        root = self.root
        (root / "celestina").mkdir()
        (root / "grafita").mkdir(parents=True)
        (root / "celestina/Cargo.lock").write_text(lock(("x", "1.0.0", REGISTRY)), encoding="utf-8")
        (root / "grafita/Cargo.lock").write_text(lock(("x", "1.0.1", REGISTRY)), encoding="utf-8")
        ran = subprocess.run(
            [sys.executable, str(HERE / "check-lock-alignment.py"), "--root", str(root)],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(ran.returncode, 1, ran.stderr)
        self.assertEqual(ran.stdout.strip().splitlines(), [
            "grafita/Cargo.lock vs celestina/Cargo.lock: x 1.0.1 against 1.0.0",
        ])

    def test_the_rust_package_locks_are_checked_when_they_exist(self) -> None:
        root = self.root
        (root / "celestina").mkdir()
        (root / "calcita").mkdir()
        (root / "fluorita").mkdir(parents=True)
        (root / "celestina/Cargo.lock").write_text(lock(("x", "1.0.0", REGISTRY)), encoding="utf-8")
        (root / "calcita/Cargo.lock").write_text(lock(("x", "1.0.1", REGISTRY)), encoding="utf-8")
        (root / "fluorita/Cargo.lock").write_text(lock(("x", "1.0.1", REGISTRY)), encoding="utf-8")
        ran = subprocess.run(
            [sys.executable, str(HERE / "check-lock-alignment.py"), "--root", str(root)],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(ran.returncode, 1, ran.stderr)
        self.assertEqual(ran.stdout.strip().splitlines(), [
            "calcita/Cargo.lock vs celestina/Cargo.lock: x 1.0.1 against 1.0.0",
            "fluorita/Cargo.lock vs celestina/Cargo.lock: x 1.0.1 against 1.0.0",
        ])


    def test_the_siderita_lock_is_checked_when_it_exists(self) -> None:
        root = self.root
        (root / "celestina").mkdir()
        (root / "siderita").mkdir(parents=True)
        (root / "celestina/Cargo.lock").write_text(lock(("x", "1.0.0", REGISTRY)), encoding="utf-8")
        (root / "siderita/Cargo.lock").write_text(lock(("x", "1.0.1", REGISTRY)), encoding="utf-8")
        ran = subprocess.run(
            [sys.executable, str(HERE / "check-lock-alignment.py"), "--root", str(root)],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(ran.returncode, 1, ran.stderr)
        self.assertEqual(ran.stdout.strip().splitlines(), [
            "siderita/Cargo.lock vs celestina/Cargo.lock: x 1.0.1 against 1.0.0",
        ])


if __name__ == "__main__":
    unittest.main()
