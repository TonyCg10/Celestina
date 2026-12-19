#!/usr/bin/env python3
"""Fixtures for scripts/session-checks.py: a session's fast checks and its stamp."""

from __future__ import annotations

import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock


SCRIPTS = Path(__file__).resolve().parent
TOOL = SCRIPTS / "session-checks.py"
sys.path.insert(0, str(SCRIPTS))

import production_artifact  # noqa: E402  (the scripts directory is not a package)


REGISTRY_TOML = """schema_version = 1

[commit_policy]
workspace_manifests = []

[[projects]]
id = "demo"
path = "demo"
version_source = { kind = "cargo-package", path = "demo/Cargo.toml", package = "demo" }
deployable = false
toolchains = ["rust"]
build_script = "demo/scripts/build-production.sh"
verify_script = "demo/scripts/verify-production.sh"
status_script = "demo/scripts/status-production.sh"
artifact_manifest = "demo/target/production-artifact.toml"
artifact_paths = ["demo/target/release/demo"]
production_inputs = ["demo/Cargo.toml", "demo/src"]
verification_inputs = ["demo/tests"]
"""
DAY = 24 * 60 * 60


def load_tool():
    spec = importlib.util.spec_from_file_location("session_checks", TOOL)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


class SessionChecksFixture(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        top = Path(self.temporary.name)
        self.root = top / "repo.worktrees" / "suite-FX"
        self.stamps = top / "stamps"
        self.records = top / "records"
        self.records.mkdir()
        for relative, text in (
            ("docs/projects.toml", REGISTRY_TOML),
            ("demo/Cargo.toml", '[package]\nname = "demo"\nversion = "0.1.0"\n'),
            ("demo/src/main.rs", "fn main() {}\n"),
            ("demo/tests/case.rs", "// case\n"),
            ("demo/scripts/build-production.sh", "build\n"),
            ("demo/scripts/verify-production.sh", "verify\n"),
            ("demo/scripts/status-production.sh", "status\n"),
            (".celestina-worktree", f'project = "suite"\nunit = "FX"\ncanonical = "{top / "repo"}"\n'),
        ):
            path = self.root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        tools = top / "tools"
        tools.mkdir()
        for name in ("rustc", "cargo"):
            tool = tools / name
            tool.write_text(f"#!/bin/sh\nprintf '%s\\n' '{name} 1.0.0'\n", encoding="utf-8")
            tool.chmod(0o755)
        self.environment = {
            "PATH": f"{tools}{os.pathsep}{os.environ.get('PATH', '')}",
            "CELESTINA_CHECK_STAMPS": str(self.stamps),
        }

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def record(self, name: str) -> list[str]:
        """A fixture command that records its run in the records directory."""
        return ["sh", "-c", f"printf '%s\\n' {name} >> '{self.records}/ran'"]

    def ran(self) -> list[str]:
        path = self.records / "ran"
        return path.read_text(encoding="utf-8").splitlines() if path.exists() else []

    def run_checks(
        self, commands: list[list[str]] | None, *, expect: int, **environment: str
    ) -> subprocess.CompletedProcess[str]:
        variables = {**os.environ, **self.environment, **environment}
        if commands is not None:
            variables["CELESTINA_SESSION_CHECKS_COMMANDS"] = json.dumps(commands)
        result = subprocess.run(
            [sys.executable, str(TOOL), "--registry", str(self.root / "docs/projects.toml"), "demo"],
            cwd=self.root,
            check=False,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=variables,
        )
        self.assertEqual(
            result.returncode, expect, msg=f"stdout:\n{result.stdout}\nstderr:\n{result.stderr}"
        )
        return result

    def digest(self) -> str:
        root, registry, projects = production_artifact.load_registry(self.root / "docs/projects.toml")
        with mock.patch.dict(os.environ, self.environment):
            return production_artifact.stamp_digest(root, registry, projects["demo"])

    def stamp_names(self) -> list[str]:
        directory = self.stamps / "demo"
        return sorted(path.name for path in directory.iterdir()) if directory.is_dir() else []

    def test_session_checks_builds_in_a_target_of_its_own_without_inherited_flags(self) -> None:
        # The shared session target replays another worktree's crates when
        # this one's files are older (Cargo's freshness is by mtime), and
        # inherited flags or wrappers change what the checks compile.
        probe = [
            "sh",
            "-c",
            f"printf '%s|%s|%s|%s|%s|%s|%s|%s\\n' \"$CARGO_TARGET_DIR\" \"${{RUSTFLAGS-unset}}\" "
            f"\"${{RUSTC_WRAPPER-unset}}\" \"${{CLIPPY_CONF_DIR-unset}}\" "
            f"\"${{CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER-unset}}\" "
            f"\"${{CARGO_PROFILE_DEV_OPT_LEVEL-unset}}\" \"${{RUSTC-unset}}\" "
            f"\"${{CARGO_BUILD_TARGET-unset}}\" > '{self.records}/environment'",
        ]

        self.run_checks(
            [probe], expect=0, RUSTFLAGS="--cap-lints allow", RUSTC_WRAPPER="sccache",
            CARGO_TARGET_DIR="/elsewhere", CLIPPY_CONF_DIR="/elsewhere",
            CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="true",
            CARGO_PROFILE_DEV_OPT_LEVEL="3", RUSTC="/other/rustc",
            CARGO_BUILD_TARGET="wasm32-unknown-unknown",
        )

        self.assertEqual(
            (self.records / "environment").read_text(encoding="utf-8"),
            f"{self.root / 'target/session-checks'}" + "|unset" * 7 + "\n",
        )

    def test_session_checks_refuses_a_linked_target(self) -> None:
        # A worktree whose target/ links elsewhere would build in a shared place.
        elsewhere = self.root.parent / "elsewhere-target"
        elsewhere.mkdir()
        (self.root / "target").symlink_to(elsewhere)
        result = self.run_checks([["true"]], expect=2)
        self.assertIn("target/ is a link", result.stderr)
        self.assertFalse(any(self.stamps.rglob("*")) if self.stamps.exists() else False)

    def test_session_checks_refuses_an_empty_or_real_store_fixture_override(self) -> None:
        self.run_checks([], expect=2)
        home = self.stamps.parent / "home"
        result = self.run_checks(
            [self.record("fmt")],
            expect=2,
            HOME=str(home),
            XDG_STATE_HOME="",
            CELESTINA_CHECK_STAMPS=str(home / ".local/state/celestina/check-stamps"),
        )
        self.assertIn("the real stamp store", result.stderr)
        self.assertEqual(self.ran(), [])

    def test_session_checks_writes_the_stamp_after_passing_commands(self) -> None:
        result = self.run_checks([self.record("fmt"), self.record("clippy"), ["true"]], expect=0)

        digest = self.digest()
        self.assertEqual(self.stamp_names(), [digest])
        self.assertEqual((self.stamps / "demo" / digest).read_bytes(), b"")
        self.assertEqual(self.ran(), ["fmt", "clippy"])
        self.assertIn(f"session-checks: stamp {self.stamps / 'demo' / digest}", result.stdout)

    def test_session_checks_writes_no_stamp_when_a_command_fails(self) -> None:
        result = self.run_checks(
            [self.record("fmt"), ["sh", "-c", "exit 7"], self.record("test")], expect=7
        )

        self.assertEqual(self.stamp_names(), [])
        self.assertEqual(self.ran(), ["fmt"])
        self.assertIn("session-checks: sh -c 'exit 7' failed (exit 7); no stamp", result.stderr)

    def test_session_checks_writes_no_stamp_when_inputs_move(self) -> None:
        # The commands run in the project's directory; this one edits a source.
        result = self.run_checks(
            [["true"], ["sh", "-c", "printf '%s\\n' '// moved' >> src/main.rs"]], expect=1
        )

        self.assertEqual(self.stamp_names(), [])
        self.assertIn("session-checks: the inputs changed during the checks; no stamp", result.stderr)

    def test_session_checks_prunes_old_stamps(self) -> None:
        directory = self.stamps / "demo"
        directory.mkdir(parents=True)
        now = time.time()
        for name, age in (("old", 15 * DAY), ("recent", 13 * DAY)):
            (directory / name).write_bytes(b"")
            os.utime(directory / name, (now - age, now - age))

        self.run_checks([["true"]], expect=0)

        self.assertEqual(self.stamp_names(), sorted([self.digest(), "recent"]))

    def test_session_checks_refuses_outside_a_session_worktree(self) -> None:
        (self.root / ".celestina-worktree").unlink()

        result = self.run_checks([self.record("fmt")], expect=2)

        self.assertIn("session-checks: run it in a session worktree", result.stderr)
        self.assertEqual(self.ran(), [])
        self.assertEqual(self.stamp_names(), [])

    def test_session_checks_refuses_in_the_canonical_checkout(self) -> None:
        # A marker that names this checkout as the canonical one.
        (self.root / ".celestina-worktree").write_text(
            f'project = "suite"\nunit = "FX"\ncanonical = "{self.root}"\n', encoding="utf-8"
        )

        result = self.run_checks([self.record("fmt")], expect=2)

        self.assertIn("session-checks: this is the canonical checkout", result.stderr)
        self.assertEqual(self.ran(), [])

    def test_session_checks_takes_fixture_commands_only_with_a_fixture_stamp_store(self) -> None:
        result = self.run_checks([self.record("fmt")], expect=2, CELESTINA_CHECK_STAMPS="")

        self.assertIn(
            "session-checks: CELESTINA_SESSION_CHECKS_COMMANDS needs CELESTINA_CHECK_STAMPS",
            result.stderr,
        )
        self.assertEqual(self.ran(), [])

    def test_session_checks_refuses_a_project_without_fast_checks(self) -> None:
        result = self.run_checks(None, expect=2)

        self.assertIn("session-checks: demo has no fast checks; known: calcita, celestina, cuprita, fluorita, grafita, hematita, magnetita, selenita, siderita", result.stderr)

    def runs(self) -> list[dict]:
        path = self.root / "target" / "session-checks-runs.jsonl"
        if not path.exists():
            return []
        return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]

    def test_session_checks_records_a_passing_run(self) -> None:
        result = self.run_checks([self.record("fmt")], expect=0)

        (line,) = self.runs()
        self.assertEqual((line["project"], line["exit"], line["stamped"]), ("demo", 0, True))
        self.assertIsInstance(line["seconds"], float)
        self.assertIn("tip", line)
        self.assertEqual(
            result.stdout.splitlines()[-1], "session-checks: run 1 in this worktree"
        )

    def test_session_checks_records_a_failing_run(self) -> None:
        self.run_checks([["sh", "-c", "exit 7"]], expect=7)
        result = self.run_checks([["sh", "-c", "exit 7"]], expect=7)

        first, second = self.runs()
        self.assertEqual((first["exit"], first["stamped"]), (7, False))
        self.assertEqual((second["exit"], second["stamped"]), (7, False))
        self.assertEqual(
            result.stdout.splitlines()[-1], "session-checks: run 2 in this worktree"
        )

    def test_session_checks_records_a_run_whose_inputs_moved(self) -> None:
        self.run_checks(
            [["sh", "-c", "printf '%s\\n' '// moved' >> src/main.rs"]], expect=1
        )

        (line,) = self.runs()
        self.assertEqual((line["exit"], line["stamped"]), (1, False))

    def test_session_checks_still_stamps_with_a_record_present(self) -> None:
        # The record lives under target/, which is no input of the stamp.
        self.run_checks([self.record("fmt")], expect=0)
        first = self.stamp_names()
        self.run_checks([self.record("fmt")], expect=0)

        self.assertEqual(len(self.runs()), 2)
        self.assertEqual(self.stamp_names(), first)
        self.assertEqual(first, [self.digest()])

    def test_session_checks_warns_and_keeps_its_exit_when_the_record_cannot_be_written(self) -> None:
        (self.root / "target").mkdir()
        (self.root / "target" / "session-checks-runs.jsonl").mkdir()

        result = self.run_checks([["true"]], expect=0)

        self.assertIn("session-checks: cannot record this run", result.stderr)

    def test_session_checks_knows_cuprita(self) -> None:
        tool = load_tool()
        with mock.patch.dict(os.environ, {}, clear=False):
            os.environ.pop(tool.COMMANDS_ENV, None)
            commands = tool.fast_checks("cuprita")

        self.assertEqual(
            commands,
            [
                ["cargo", "fmt", "--all", "--", "--check"],
                ["cargo", "clippy", "--all-targets", "--locked", "--", "-D", "warnings"],
                ["cargo", "test", "--locked"],
            ],
        )
        self.assertEqual(tool.RUNS_FILE, "target/session-checks-runs.jsonl")

    def test_hematita_runs_the_same_checks_as_cuprita(self) -> None:
        tool = load_tool()
        self.assertEqual(tool.FAST_CHECKS["hematita"], tool.FAST_CHECKS["cuprita"])

    def test_selenita_runs_the_same_checks_as_cuprita(self) -> None:
        tool = load_tool()
        self.assertEqual(tool.FAST_CHECKS["selenita"], tool.FAST_CHECKS["cuprita"])

    def test_magnetita_runs_the_same_checks_as_cuprita(self) -> None:
        tool = load_tool()
        self.assertEqual(tool.FAST_CHECKS["magnetita"], tool.FAST_CHECKS["cuprita"])

    def test_grafita_runs_the_same_checks_as_cuprita(self) -> None:
        tool = load_tool()
        self.assertEqual(tool.FAST_CHECKS["grafita"], tool.FAST_CHECKS["cuprita"])

    def test_calcita_runs_the_package_checks_on_its_rust_manifest(self) -> None:
        tool = load_tool()
        self.assertEqual(
            tool.FAST_CHECKS["calcita"],
            (
                ("cargo", "fmt", "--manifest-path", "rust/Cargo.toml", "--all", "--", "--check"),
                ("cargo", "clippy", "--manifest-path", "rust/Cargo.toml", "--all-targets", "--locked", "--", "-D", "warnings"),
                ("cargo", "test", "--manifest-path", "rust/Cargo.toml", "--locked"),
            ),
        )

    def test_fluorita_checks_the_rust_build_beside_the_qt_one(self) -> None:
        tool = load_tool()
        checks = tool.FAST_CHECKS["fluorita"]
        self.assertEqual(checks[:3], tool.PACKAGE_CHECKS)
        self.assertEqual(
            checks[3:],
            (
                ("cargo", "fmt", "--manifest-path", "rust/Cargo.toml", "--all", "--", "--check"),
                ("cargo", "clippy", "--manifest-path", "rust/Cargo.toml", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"),
                ("cargo", "test", "--manifest-path", "rust/Cargo.toml", "--workspace", "--locked"),
            ),
        )

    def test_siderita_checks_the_rust_build_beside_the_qt_one(self) -> None:
        tool = load_tool()
        checks = tool.FAST_CHECKS["siderita"]
        self.assertEqual(checks[:3], tool.PACKAGE_CHECKS)
        self.assertEqual(
            checks[3:],
            (
                ("cargo", "fmt", "--manifest-path", "rust/Cargo.toml", "--all", "--", "--check"),
                ("cargo", "clippy", "--manifest-path", "rust/Cargo.toml", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"),
                ("cargo", "test", "--manifest-path", "rust/Cargo.toml", "--workspace", "--locked"),
            ),
        )

    def test_the_shell_runs_the_commands_its_agents_file_names(self) -> None:
        tool = load_tool()
        self.assertEqual(
            tool.FAST_CHECKS["celestina"],
            (
                ("cargo", "fmt", "--all", "--", "--check"),
                ("cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"),
                ("cargo", "test", "--workspace", "--locked"),
            ),
        )
        self.assertEqual(tool.STAMP_MAX_AGE_DAYS, 14)


if __name__ == "__main__":
    unittest.main()
