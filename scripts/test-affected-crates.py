#!/usr/bin/env python3
"""Tests of scripts/affected-crates.py: which workspace members a change selects."""

from __future__ import annotations

import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parent / "affected-crates.py"
spec = importlib.util.spec_from_file_location("affected_crates", SCRIPT)
assert spec is not None and spec.loader is not None
affected_crates = importlib.util.module_from_spec(spec)
spec.loader.exec_module(affected_crates)

REPO = Path("/repo")


def package(name: str, directory: str, *, local: bool = True) -> dict:
    return {
        "id": name,
        "name": name,
        "source": None if local else "registry+https://example.invalid",
        "manifest_path": str(REPO / directory / "Cargo.toml"),
    }


# shell (the workspace root package) -> ui -> paint, shell -> core (outside the
# workspace), lock -> core, video alone; `dep` is a registry crate.
METADATA = {
    "workspace_root": str(REPO / "shell"),
    "workspace_members": ["shell", "ui", "paint", "lock", "video"],
    "packages": [
        package("shell", "shell"),
        package("ui", "shell/crates/ui"),
        package("paint", "shell/crates/paint"),
        package("lock", "shell/crates/lock"),
        package("video", "shell/crates/video"),
        package("core", "rs/crates/core"),
        package("dep", "registry/dep", local=False),
    ],
    "resolve": {
        "nodes": [
            {"id": "shell", "dependencies": ["ui", "core", "dep"]},
            {"id": "ui", "dependencies": ["paint"]},
            {"id": "paint", "dependencies": ["dep"]},
            {"id": "lock", "dependencies": ["core"]},
            {"id": "video", "dependencies": []},
            {"id": "core", "dependencies": []},
            {"id": "dep", "dependencies": []},
        ]
    },
}


def select(*changed: str) -> str:
    return affected_crates.selection(METADATA, REPO, list(changed))


class Selection(unittest.TestCase):
    def test_a_leaf_selects_itself(self) -> None:
        self.assertEqual(select("shell/crates/video/src/lib.rs"), "-p video")
        self.assertEqual(select("shell/src/main.rs", "shell/scripts/smoke.sh"), "-p shell")

    def test_a_crate_selects_the_members_that_depend_on_it_at_any_depth(self) -> None:
        self.assertEqual(select("shell/crates/paint/src/lib.rs"), "-p paint -p shell -p ui")

    def test_a_local_crate_outside_the_workspace_selects_its_dependents_only(self) -> None:
        self.assertEqual(select("rs/crates/core/src/lib.rs"), "-p lock -p shell")

    def test_a_crate_named_always_joins_every_narrowed_selection(self) -> None:
        # A source guard that reads crates it does not depend on.
        chosen = affected_crates.selection(
            METADATA, REPO, ["shell/crates/video/src/lib.rs"], ("lock", "missing")
        )
        self.assertEqual(chosen, "-p lock -p video")
        whole = affected_crates.selection(
            METADATA, REPO, ["shell/crates/paint/src/lib.rs"], ("lock", "video")
        )
        self.assertEqual(whole, "--workspace")
        self.assertEqual(affected_crates.selection(METADATA, REPO, [], ("lock",)), "--workspace")

    def test_what_cannot_be_narrowed_is_the_workspace(self) -> None:
        for changed in (
            (),
            ("shell/Cargo.lock",),
            ("shell/clippy.toml",),
            ("shell/.cargo/config.toml",),
            ("style/tokens.toml",),
            ("registry/dep/src/lib.rs",),
            ("shell/crates/video/src/lib.rs", "style/tokens.toml"),
            # Every member affected.
            ("shell/crates/paint/src/a.rs", "rs/crates/core/b.rs", "shell/crates/video/c.rs"),
        ):
            self.assertEqual(select(*changed), "--workspace", changed)


class CommandLine(unittest.TestCase):
    def run_script(self, environment: dict[str, str], *arguments: str) -> str:
        result = subprocess.run(
            [sys.executable, str(SCRIPT), *arguments],
            env={**os.environ, **environment},
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout.strip()

    def test_no_list_or_a_broken_workspace_is_the_workspace(self) -> None:
        with tempfile.TemporaryDirectory() as raw:
            listed = Path(raw) / "changed.txt"
            listed.write_text("a/src/lib.rs\n")
            manifest = str(Path(raw) / "Cargo.toml")
            self.assertEqual(self.run_script({"CELESTINA_CHANGED_PATHS": ""}, manifest), "--workspace")
            self.assertEqual(
                self.run_script({"CELESTINA_CHANGED_PATHS": str(Path(raw) / "none")}, manifest),
                "--workspace",
            )
            # The list is there, but cargo cannot read the manifest.
            self.assertEqual(
                self.run_script({"CELESTINA_CHANGED_PATHS": str(listed)}, manifest), "--workspace"
            )
            self.assertEqual(self.run_script({"CELESTINA_CHANGED_PATHS": str(listed)}), "--workspace")
            self.assertEqual(
                self.run_script({"CELESTINA_CHANGED_PATHS": str(listed)}, manifest, "--always"),
                "--workspace",
            )

    def test_the_answer_is_noted_for_the_landing(self) -> None:
        with tempfile.TemporaryDirectory() as raw:
            note = Path(raw) / "note.txt"
            workspace = Path(raw) / "shell"
            workspace.mkdir()
            environment = {"CELESTINA_CHANGED_PATHS": "", "CELESTINA_CRATES_NOTE": str(note)}
            self.run_script(environment, str(workspace / "Cargo.toml"))
            self.run_script(environment, str(workspace / "Cargo.toml"))
            self.assertEqual(note.read_text(), "shell: --workspace\nshell: --workspace\n")
            # A note that cannot be written never changes the answer.
            environment["CELESTINA_CRATES_NOTE"] = str(Path(raw) / "none" / "note.txt")
            self.assertEqual(
                self.run_script(environment, str(workspace / "Cargo.toml")), "--workspace"
            )


SUITE = SCRIPT.parent.parent


class RealWorkspaces(unittest.TestCase):
    """The selection over the suite's own workspaces; skipped where cargo cannot resolve them offline."""

    def select(self, workspace: str, changed: str, *always: str) -> set[str]:
        manifest = SUITE / workspace / "Cargo.toml"
        try:
            resolved = subprocess.run(
                ["cargo", "metadata", "--format-version", "1", "--locked", "--offline",
                 "--manifest-path", str(manifest)],
                capture_output=True, check=False,
            ).returncode == 0
        except OSError:
            resolved = False
        if not resolved:
            self.skipTest(f"cargo cannot resolve {workspace} offline")
        with tempfile.TemporaryDirectory() as raw:
            listed = Path(raw) / "changed.txt"
            listed.write_text(changed + "\n")
            flags = [part for crate in always for part in ("--always", crate)]
            answer = CommandLine.run_script(
                self,
                {"CELESTINA_CHANGED_PATHS": str(listed), "CELESTINA_CRATES_NOTE": ""},
                str(manifest),
                *flags,
            )
        return set(answer.split()) - {"-p"}

    def test_the_shell_narrows_to_the_crate_its_dependents_and_the_source_guards(self) -> None:
        guards = ("celestina-wayland", "celestina-lock-verify")
        own = self.select("celestina", "celestina/src/lock/mod.rs", *guards)
        self.assertEqual(own, {"celestina", *guards})
        toolkit = self.select("celestina", "celestina/crates/celestina-paint/src/lib.rs", *guards)
        self.assertLessEqual({"celestina-paint", "celestina-ui", "celestina-app", "celestina", *guards}, toolkit)
        self.assertNotIn("--workspace", toolkit)
        self.assertEqual(self.select("celestina", "celestina/Cargo.lock", *guards), {"--workspace"})

    def test_the_shared_workspace_leaves_out_the_crates_a_change_does_not_reach(self) -> None:
        chosen = self.select("celestina-rs", "celestina-rs/crates/grafita-core/src/lib.rs")
        self.assertIn("grafita-core", chosen)
        self.assertNotIn("fluorita-engine", chosen)
        self.assertNotIn("--workspace", chosen)


if __name__ == "__main__":
    unittest.main()
