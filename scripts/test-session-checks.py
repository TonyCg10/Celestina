#!/usr/bin/env python3
"""Fixtures for scripts/session-checks.py: a session's fast checks and its stamp."""

from __future__ import annotations

import importlib.util
import json
import os
from pathlib import Path
import re
import shlex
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


def checked(command: tuple[str, ...] | list[str]) -> tuple[str, ...]:
    """What a command checks: its directory, tool and arguments. Only what
    changes how it builds, not what it checks, is left out."""
    directory, words = ".", list(command)
    if words[:2] == ["env", "-C"]:
        directory, words = words[2], words[3:]
    tool, rest = words[0], iter(words[1:])
    kept = []
    for word in rest:
        if word in ("--config", "-j"):
            next(rest)
        elif word == "-p":
            kept.append(f"-p {next(rest)}")
        elif word not in ("--locked", "--release", "--", "-D"):
            kept.append(word)
    return (directory, tool, *sorted(kept))


def verification_checks(script: str) -> set[tuple[str, ...]]:
    """Every cargo run and project script a verify-production.sh makes."""
    text = script.replace("\\\n", " ")
    lines = [line.strip() for line in text.splitlines() if not line.lstrip().startswith(("#", "echo"))]
    found: set[tuple[str, ...]] = set()
    parsed = 0
    for line in lines:
        run = re.search(r'\(cd "\$(project_root|suite_root)/?([\w-]*)" &&\s+(?:\w+="[^"]*"\s+)*(cargo .*)\)$', line)
        if run:
            parsed += 1
            root, folder, cargo = run.groups()
            directory = "." if root == "project_root" and not folder else f"../{folder}"
            words = shlex.split(cargo)
            found.add(checked(words if directory == "." else ["env", "-C", directory, *words]))
        helper = re.search(r'^(?:\w+="[^"]*"\s+)*"\$project_root/(scripts/[\w-]+\.sh)"(.*)$', line)
        if helper:
            parsed += 1
            found.add(checked([helper.group(1), *shlex.split(helper.group(2))]))
    runs = sum(len(re.findall(r'\bcargo\b(?!-)|\$project_root/scripts/', line)) for line in lines)
    if parsed != runs:
        raise AssertionError(f"read {parsed} of {runs} checks; teach the parser the new shape")
    return found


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

        # The list comes from the tool's own table: a copy here went stale
        # each time a project gained fast checks.
        known = ", ".join(sorted(load_tool().FAST_CHECKS))
        self.assertIn(f"session-checks: demo has no fast checks; known: {known}", result.stderr)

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

    def test_calcita_runs_the_same_checks_as_cuprita(self) -> None:
        tool = load_tool()
        self.assertEqual(tool.FAST_CHECKS["calcita"], tool.FAST_CHECKS["cuprita"])

    def test_fluorita_checks_its_whole_workspace(self) -> None:
        tool = load_tool()
        self.assertEqual(
            tool.FAST_CHECKS["fluorita"],
            (
                ("cargo", "fmt", "--all", "--", "--check"),
                ("cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"),
                ("cargo", "test", "--workspace", "--locked"),
            ),
        )

    def test_siderita_checks_its_whole_workspace(self) -> None:
        tool = load_tool()
        self.assertEqual(
            tool.FAST_CHECKS["siderita"],
            (
                ("cargo", "fmt", "--all", "--", "--check"),
                ("cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"),
                ("cargo", "test", "--workspace", "--locked"),
            ),
        )

    def test_barita_checks_its_whole_workspace(self) -> None:
        tool = load_tool()
        self.assertEqual(tool.FAST_CHECKS["barita"], tool.FAST_CHECKS["siderita"])

    def test_berilo_checks_its_workspace_and_its_security_harness(self) -> None:
        tool = load_tool()
        checks = tool.FAST_CHECKS["berilo"]
        self.assertEqual(checks[0], ("scripts/cef-sistema.sh",))
        self.assertEqual(checks[2:4], tool.FAST_CHECKS["siderita"][1:3])
        self.assertIn(("scripts/security-harness.sh",), checks)

    def test_berilo_checks_cover_what_its_production_verification_runs(self) -> None:
        tool = load_tool()
        script = SCRIPTS.parent / "berilo" / "scripts" / "verify-production.sh"
        verified = verification_checks(script.read_text(encoding="utf-8"))
        self.assertGreaterEqual(len(verified), 8, verified)
        session = {checked(command) for command in tool.FAST_CHECKS["berilo"]}
        self.assertEqual(sorted(verified - session), [])

    def test_a_check_the_parser_cannot_place_is_never_silently_dropped(self) -> None:
        plain = '(cd "$project_root" && cargo test --locked)\n'
        featured = '(cd "$project_root" && cargo test --locked --features cef-harness)\n'
        self.assertNotEqual(verification_checks(plain), verification_checks(featured))
        for unread in ("(cargo test -p x)\n", 'if "$project_root/scripts/x.sh"; then\n'):
            with self.assertRaises(AssertionError):
                verification_checks(unread)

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
