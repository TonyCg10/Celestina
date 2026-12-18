#!/usr/bin/env python3
"""Regression fixtures for the reusable production-artifact contract."""

from __future__ import annotations

import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest


TOOL = Path(__file__).resolve().parent / "production_artifact.py"
SUITE_ROOT = TOOL.parent.parent


class ProductionArtifactFixture(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name)
        for directory in (
            "docs",
            "scripts",
            "demo/scripts",
            "demo/src",
            "demo/tests",
            "demo/target/release",
            "library/scripts",
            "library/src",
            "library/tests",
            "library/target/release",
            "shared",
        ):
            (self.root / directory).mkdir(parents=True, exist_ok=True)

        self.registry = self.root / "docs/projects.toml"
        self.registry.write_text(
            """schema_version = 1

[commit_policy]
workspace_manifests = []

[[projects]]
id = "demo"
path = "demo"
deployable = true
build_script = "demo/scripts/build-production.sh"
verify_script = "demo/scripts/verify-production.sh"
complete_script = "demo/scripts/complete-production.sh"
deploy_script = "demo/scripts/deploy-production.sh"
activate_script = "demo/scripts/activate-production.sh"
status_script = "demo/scripts/status-production.sh"
artifact_manifest = "demo/target/production-artifact.toml"
artifact_paths = ["demo/target/release/demo"]
production_inputs = ["demo/src"]
verification_inputs = ["demo/tests/*.txt"]

[[projects]]
id = "library"
path = "library"
deployable = false
build_script = "library/scripts/build-production.sh"
verify_script = "library/scripts/verify-production.sh"
status_script = "library/scripts/status-production.sh"
artifact_manifest = "library/target/production-artifact.toml"
artifact_paths = ["library/target/release/library"]
production_inputs = ["library/src"]
verification_inputs = ["library/tests/*.txt"]
""",
            encoding="utf-8",
        )
        self.write_entry_script("demo", "build", "v1")
        self.write_entry_script("demo", "verify", "v1")
        (self.root / "demo/scripts/complete-production.sh").write_text(
            "complete v1\n", encoding="utf-8"
        )
        (self.root / "demo/scripts/deploy-production.sh").write_text("deploy v1\n", encoding="utf-8")
        (self.root / "demo/scripts/activate-production.sh").write_text(
            "activate v1\n", encoding="utf-8"
        )
        (self.root / "demo/scripts/status-production.sh").write_text("status v1\n", encoding="utf-8")
        (self.root / "scripts/production_artifact.py").write_text("contract v1\n", encoding="utf-8")
        (self.root / "scripts/production-common.sh").write_text("common v1\n", encoding="utf-8")
        (self.root / "scripts/complete-production.py").write_text(
            "orchestrator v1\n", encoding="utf-8"
        )
        # A declared verification glob must match something: an input that
        # matches nothing is refused, so the fixture ships one case per project.
        (self.root / "demo/tests/case.txt").write_text("case v1\n", encoding="utf-8")
        (self.root / "library/tests/case.txt").write_text("case v1\n", encoding="utf-8")
        (self.root / "demo/src/main.rs").write_text("fn main() {}\n", encoding="utf-8")
        (self.root / "demo/target/release/demo").write_bytes(b"release-v1\n")
        self.write_entry_script("library", "build", "v1")
        self.write_entry_script("library", "verify", "v1")
        (self.root / "library/scripts/status-production.sh").write_text(
            "status library v1\n", encoding="utf-8"
        )
        (self.root / "library/src/lib.rs").write_text("pub fn value() {}\n", encoding="utf-8")
        (self.root / "library/target/release/library").write_bytes(b"library-v1\n")

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def write_entry_script(self, project: str, phase: str, version: str) -> None:
        behavior_variable = f"PRODUCTION_FIXTURE_{phase.upper()}_BEHAVIOR"
        script = self.root / project / "scripts" / f"{phase}-production.sh"
        source_file = f"{project}/src/{'main.rs' if project == 'demo' else 'lib.rs'}"
        artifact = f"{project}/target/release/{project}"
        script.write_text(
            f"""#!/bin/sh
set -eu
# Fixture entrypoint {version}.
[ "$#" -eq 1 ] && [ "$1" = "--production-runner-internal" ] || exit 64
[ "${{CELESTINA_PRODUCTION_RUNNER_PHASE:-}}" = "{phase}" ] || exit 64
printf '%s\n' '{phase} {version}' > .fixture-{project}-{phase}-ran
case "${{{behavior_variable}:-success}}" in
    success) ;;
    fail) exit 7 ;;
    change-source) printf '%s\n' 'changed during {phase}' >> {source_file} ;;
    change-artifact) printf '%s\n' 'changed during {phase}' > {artifact} ;;
    change-verification-input)
        printf '%s\n' 'changed during {phase}' > {project}/tests/changed.txt
        ;;
    *) exit 65 ;;
esac
""",
            encoding="utf-8",
        )
        script.chmod(0o755)

    @property
    def demo_manifest(self) -> Path:
        return self.root / "demo/target/production-artifact.toml"

    def run_tool(
        self,
        *arguments: str,
        expect: int = 0,
        environment: dict[str, str] | None = None,
    ) -> subprocess.CompletedProcess[str]:
        command_environment = os.environ.copy()
        command_environment.update(environment or {})
        result = subprocess.run(
            [sys.executable, str(TOOL), "--registry", str(self.registry), *arguments],
            check=False,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=command_environment,
        )
        self.assertEqual(
            result.returncode,
            expect,
            msg=f"stdout:\n{result.stdout}\nstderr:\n{result.stderr}",
        )
        return result

    def run_build(
        self,
        project: str = "demo",
        behavior: str = "success",
    ) -> None:
        self.run_tool(
            "run-build",
            project,
            environment={"PRODUCTION_FIXTURE_BUILD_BEHAVIOR": behavior},
        )

    def run_verification(
        self,
        project: str = "demo",
        behavior: str = "success",
    ) -> None:
        self.run_tool(
            "run-verification",
            project,
            environment={"PRODUCTION_FIXTURE_VERIFY_BEHAVIOR": behavior},
        )

    def assert_missing_script_cannot_be_resealed(self, relative: str) -> None:
        self.run_build()
        self.run_verification()
        (self.root / relative).unlink()

        message = f"declared input does not exist: {relative}"
        stale = self.run_tool("check", "demo", "--require-verified", expect=1)
        self.assertIn(message, stale.stderr)
        reseal = self.run_tool(
            "run-verification",
            "demo",
            expect=1,
        )
        self.assertIn(message, reseal.stderr)

    def test_direct_sealing_commands_do_not_exist(self) -> None:
        for command in (
            "start-build",
            "record-build",
            "start-verification",
            "record-verification",
        ):
            with self.subTest(command=command):
                result = self.run_tool(command, "demo", expect=2)
                self.assertIn("invalid choice", result.stderr)
        self.assertFalse(self.demo_manifest.exists())

    def test_internal_entry_cannot_seal_on_its_own(self) -> None:
        environment = os.environ.copy()
        environment["CELESTINA_PRODUCTION_RUNNER_PHASE"] = "build"
        result = subprocess.run(
            [
                str(self.root / "demo/scripts/build-production.sh"),
                "--production-runner-internal",
            ],
            cwd=self.root,
            env=environment,
            check=False,
        )
        self.assertEqual(result.returncode, 0)
        self.assertFalse(self.demo_manifest.exists())

    def test_all_repository_entries_delegate_sealing_to_the_runner(self) -> None:
        with (SUITE_ROOT / "docs/projects.toml").open("rb") as stream:
            registry = tomllib.load(stream)
        for project in registry["projects"]:
            if "halted" in project and project.get("history_owner"):
                # A renamed halted project's entries keep the bytes they were
                # written with, under its old id; the halt keeps every tool
                # from running them (AGENTS.md "Halted projects").
                continue
            for phase, key, command in (
                ("build", "build_script", "run-build"),
                ("verify", "verify_script", "run-verification"),
            ):
                with self.subTest(project=project["id"], phase=phase):
                    script = (SUITE_ROOT / project[key]).read_text(encoding="utf-8")
                    self.assertIn(
                        f'exec python3 "$artifact_tool" {command} {project["id"]}',
                        script,
                    )
                    self.assertIn("--production-runner-internal", script)
                    self.assertIn(
                        f'CELESTINA_PRODUCTION_RUNNER_PHASE:-}}" != "{phase}"',
                        script,
                    )
                    self.assertNotIn("start-build", script)
                    self.assertNotIn("record-build", script)
                    self.assertNotIn("start-verification", script)
                    self.assertNotIn("record-verification", script)

    def test_success_runs_registered_entries_before_sealing(self) -> None:
        self.run_build()
        self.assertTrue((self.root / ".fixture-demo-build-ran").is_file())
        manifest = tomllib.loads(self.demo_manifest.read_text(encoding="utf-8"))
        self.assertEqual(
            manifest["build_commands"],
            ["demo/scripts/build-production.sh --production-runner-internal"],
        )
        self.assertFalse(manifest["verified"])

        self.run_verification()
        self.assertTrue((self.root / ".fixture-demo-verify-ran").is_file())
        manifest = tomllib.loads(self.demo_manifest.read_text(encoding="utf-8"))
        self.assertEqual(
            manifest["verify_commands"],
            ["demo/scripts/verify-production.sh --production-runner-internal"],
        )
        self.assertTrue(manifest["verified"])

    def test_failed_build_entry_does_not_seal(self) -> None:
        result = self.run_tool(
            "run-build",
            "demo",
            expect=1,
            environment={"PRODUCTION_FIXTURE_BUILD_BEHAVIOR": "fail"},
        )
        self.assertIn("registered build_script failed with exit 7", result.stderr)
        self.assertFalse(self.demo_manifest.exists())

    def test_failed_verify_entry_does_not_seal(self) -> None:
        self.run_build()
        result = self.run_tool(
            "run-verification",
            "demo",
            expect=1,
            environment={"PRODUCTION_FIXTURE_VERIFY_BEHAVIOR": "fail"},
        )
        self.assertIn("registered verify_script failed with exit 7", result.stderr)
        manifest = tomllib.loads(self.demo_manifest.read_text(encoding="utf-8"))
        self.assertFalse(manifest["verified"])

    def test_failed_reverification_removes_the_previous_seal(self) -> None:
        self.run_build()
        self.run_verification()
        result = self.run_tool(
            "run-verification",
            "demo",
            expect=1,
            environment={"PRODUCTION_FIXTURE_VERIFY_BEHAVIOR": "fail"},
        )
        self.assertIn("registered verify_script failed with exit 7", result.stderr)
        manifest = tomllib.loads(self.demo_manifest.read_text(encoding="utf-8"))
        self.assertFalse(manifest["verified"])
        stale = self.run_tool("check", "demo", "--require-verified", expect=1)
        self.assertIn("artifact is not verified yet", stale.stderr)

    def test_source_change_during_build_is_rejected(self) -> None:
        result = self.run_tool(
            "run-build",
            "demo",
            expect=1,
            environment={"PRODUCTION_FIXTURE_BUILD_BEHAVIOR": "change-source"},
        )
        self.assertIn("production inputs changed during the build", result.stderr)
        self.assertFalse(self.demo_manifest.exists())

    def test_verification_input_change_during_verification_is_rejected(self) -> None:
        self.run_build()
        result = self.run_tool(
            "run-verification",
            "demo",
            expect=1,
            environment={
                "PRODUCTION_FIXTURE_VERIFY_BEHAVIOR": "change-verification-input"
            },
        )
        self.assertIn("changed during verification", result.stderr)

    def test_source_change_during_verification_is_rejected(self) -> None:
        self.run_build()
        result = self.run_tool(
            "run-verification",
            "demo",
            expect=1,
            environment={"PRODUCTION_FIXTURE_VERIFY_BEHAVIOR": "change-source"},
        )
        self.assertIn("production inputs changed", result.stderr)

    def test_artifact_change_during_verification_is_rejected(self) -> None:
        self.run_build()
        result = self.run_tool(
            "run-verification",
            "demo",
            expect=1,
            environment={"PRODUCTION_FIXTURE_VERIFY_BEHAVIOR": "change-artifact"},
        )
        self.assertIn("artifact digest or set does not match", result.stderr)

    def test_build_verify_and_exact_installed_copy(self) -> None:
        self.run_build()
        unverified = self.run_tool("check", "demo", "--require-verified", expect=1)
        self.assertIn("is not verified yet", unverified.stderr)

        self.run_verification()
        self.run_tool("check", "demo", "--require-verified")

        installed = self.root / "stage/bin/demo"
        installed.parent.mkdir(parents=True)
        shutil.copy2(self.root / "demo/target/release/demo", installed)
        mapping = f"demo/target/release/demo={installed}"
        self.run_tool("status", "demo", "--installed", mapping)

        installed.write_bytes(b"different\n")
        result = self.run_tool("status", "demo", "--installed", mapping, expect=1)
        self.assertIn("DIFFERENT", result.stdout)

    def test_source_and_artifact_changes_invalidate_manifest(self) -> None:
        self.run_build()
        (self.root / "demo/src/main.rs").write_text("fn main() { println!(\"changed\"); }\n", encoding="utf-8")
        source_result = self.run_tool("check", "demo", expect=1)
        self.assertIn("production inputs changed", source_result.stderr)

        (self.root / "demo/src/main.rs").write_text("fn main() {}\n", encoding="utf-8")
        self.run_build()
        (self.root / "demo/target/release/demo").write_bytes(b"tampered\n")
        artifact_result = self.run_tool("check", "demo", expect=1)
        self.assertIn("digest", artifact_result.stderr)

    def test_verification_change_requires_only_reverification(self) -> None:
        self.run_build()
        self.run_verification()
        self.write_entry_script("demo", "verify", "v2")

        self.run_tool("check", "demo")
        stale = self.run_tool("check", "demo", "--require-verified", expect=1)
        self.assertIn("run verify-production.sh again", stale.stderr)
        self.run_verification()
        self.run_tool("check", "demo", "--require-verified")

    def test_shared_deploy_helper_change_requires_only_reverification(self) -> None:
        self.run_build()
        self.run_verification()
        (self.root / "scripts/production-common.sh").write_text("common v2\n", encoding="utf-8")

        self.run_tool("check", "demo")
        stale = self.run_tool("check", "demo", "--require-verified", expect=1)
        self.assertIn("run verify-production.sh again", stale.stderr)

    def test_verification_inputs_are_the_fingerprinted_set(self) -> None:
        sys.path.insert(0, str(TOOL.parent))
        import production_artifact

        _root, _registry, projects = production_artifact.load_registry(self.registry)
        demo = projects["demo"]
        # Every declared, required and shared path that exists in the fixture,
        # in the order and form the fingerprint has always hashed.
        expected = [
            "demo/scripts/activate-production.sh",
            "demo/scripts/complete-production.sh",
            "demo/scripts/deploy-production.sh",
            "demo/scripts/status-production.sh",
            "demo/scripts/verify-production.sh",
            "demo/tests/*.txt",
            "docs/projects.toml",
            "scripts/complete-production.py",
            "scripts/production-common.sh",
        ]
        self.assertEqual(
            production_artifact.verification_input_patterns(self.root, demo), expected
        )
        contract = {
            "project": "demo",
            "verify_script": "demo/scripts/verify-production.sh",
            "status_script": "demo/scripts/status-production.sh",
            "complete_script": "demo/scripts/complete-production.sh",
            "deploy_script": "demo/scripts/deploy-production.sh",
            "activate_script": "demo/scripts/activate-production.sh",
            "inputs": expected,
            # The registry and the lint ratchet count by the project's slice.
            "scoped": ["docs/projects.toml", "scripts/qmllint-baseline.tsv"],
        }
        self.assertEqual(
            production_artifact.verification_fingerprint(self.root, demo),
            production_artifact.digest_paths(
                self.root, expected, contract_data=contract, project=demo
            ),
        )
        library = production_artifact.verification_input_patterns(self.root, projects["library"])
        self.assertNotIn("scripts/complete-production.py", library)
        self.assertIn("scripts/production-common.sh", library)

    def test_project_deploy_change_requires_only_reverification(self) -> None:
        self.run_build()
        self.run_verification()
        (self.root / "demo/scripts/deploy-production.sh").write_text("deploy v2\n", encoding="utf-8")

        self.run_tool("check", "demo")
        stale = self.run_tool("check", "demo", "--require-verified", expect=1)
        self.assertIn("run verify-production.sh again", stale.stderr)

    def test_project_completion_change_requires_only_reverification(self) -> None:
        self.run_build()
        self.run_verification()
        (self.root / "demo/scripts/complete-production.sh").write_text(
            "complete v2\n", encoding="utf-8"
        )

        self.run_tool("check", "demo")
        stale = self.run_tool("check", "demo", "--require-verified", expect=1)
        self.assertIn("run verify-production.sh again", stale.stderr)
        self.run_verification()
        self.run_tool("check", "demo", "--require-verified")

    def test_shared_completion_change_requires_only_reverification(self) -> None:
        self.run_build()
        self.run_verification()
        (self.root / "scripts/complete-production.py").write_text(
            "orchestrator v2\n", encoding="utf-8"
        )

        self.run_tool("check", "demo")
        stale = self.run_tool("check", "demo", "--require-verified", expect=1)
        self.assertIn("run verify-production.sh again", stale.stderr)
        self.run_verification()
        self.run_tool("check", "demo", "--require-verified")

    def test_missing_project_completion_cannot_be_resealed(self) -> None:
        self.assert_missing_script_cannot_be_resealed(
            "demo/scripts/complete-production.sh"
        )

    def test_missing_shared_completion_cannot_be_resealed(self) -> None:
        self.assert_missing_script_cannot_be_resealed(
            "scripts/complete-production.py"
        )

    def test_missing_verify_script_cannot_be_resealed(self) -> None:
        self.assert_missing_script_cannot_be_resealed(
            "demo/scripts/verify-production.sh"
        )

    def test_missing_deploy_script_cannot_be_resealed(self) -> None:
        self.assert_missing_script_cannot_be_resealed(
            "demo/scripts/deploy-production.sh"
        )

    def test_missing_status_script_cannot_be_resealed(self) -> None:
        self.assert_missing_script_cannot_be_resealed(
            "demo/scripts/status-production.sh"
        )

    def test_missing_declared_activation_script_cannot_be_resealed(self) -> None:
        self.assert_missing_script_cannot_be_resealed(
            "demo/scripts/activate-production.sh"
        )

    def test_missing_required_script_declarations_cannot_be_resealed(self) -> None:
        self.run_build()
        self.run_verification()
        registered = self.registry.read_text(encoding="utf-8")

        declarations = {
            "verify_script": 'verify_script = "demo/scripts/verify-production.sh"\n',
            "status_script": 'status_script = "demo/scripts/status-production.sh"\n',
            "complete_script": 'complete_script = "demo/scripts/complete-production.sh"\n',
            "deploy_script": 'deploy_script = "demo/scripts/deploy-production.sh"\n',
        }
        for key, declaration in declarations.items():
            with self.subTest(key=key):
                self.registry.write_text(registered.replace(declaration, ""), encoding="utf-8")
                message = f"demo does not declare {key}"
                stale = self.run_tool("check", "demo", "--require-verified", expect=1)
                self.assertIn(message, stale.stderr)
                reseal = self.run_tool(
                    "run-verification",
                    "demo",
                    expect=1,
                )
                self.assertIn(message, reseal.stderr)
        self.registry.write_text(registered, encoding="utf-8")

    def test_shared_completion_does_not_invalidate_non_deployable_project(self) -> None:
        self.run_build("library")
        self.run_verification("library")
        (self.root / "scripts/complete-production.py").unlink()

        self.run_tool("check", "library", "--require-verified")

    def test_verification_glob_that_matches_nothing_is_refused(self) -> None:
        # A renamed or emptied test directory used to leave the glob matching
        # nothing, and the verification fingerprint was sealed anyway — a
        # project could lose its recorded verification with nothing said. It is
        # now refused exactly like a production input that does not exist.
        self.run_build()
        self.run_verification()
        (self.root / "demo/tests/case.txt").unlink()

        message = "declared input does not exist: demo/tests/*.txt"
        stale = self.run_tool("check", "demo", "--require-verified", expect=1)
        self.assertIn(message, stale.stderr)
        reseal = self.run_tool("run-verification", "demo", expect=1)
        self.assertIn(message, reseal.stderr)

    def test_production_glob_that_matches_nothing_is_refused_the_same_way(self) -> None:
        self.run_build()
        registered = self.registry.read_text(encoding="utf-8")
        self.registry.write_text(
            registered.replace(
                'production_inputs = ["demo/src"]',
                'production_inputs = ["demo/src/*.toml"]',
            ),
            encoding="utf-8",
        )
        result = self.run_tool("check", "demo", expect=1)
        self.assertIn("declared input does not exist: demo/src/*.toml", result.stderr)
        self.registry.write_text(registered, encoding="utf-8")

    def test_symlink_target_content_is_part_of_source_fingerprint(self) -> None:
        shared = self.root / "shared/value.qml"
        shared.write_text("Item {}\n", encoding="utf-8")
        os.symlink("../../shared/value.qml", self.root / "demo/src/value.qml")
        self.run_build()
        shared.write_text("Item { enabled: false }\n", encoding="utf-8")
        result = self.run_tool("check", "demo", expect=1)
        self.assertIn("production inputs changed", result.stderr)

    def replace_in_registry(self, old: str, new: str) -> None:
        registered = self.registry.read_text(encoding="utf-8")
        self.assertIn(old, registered)
        self.registry.write_text(registered.replace(old, new, 1), encoding="utf-8")

    def write_file(self, relative: str, text: str) -> None:
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def write_cargo_fixture(self) -> None:
        """A demo app that links a workspace crate the way Magnetita links magnetitad's.

        `demo` reaches `link` under a renamed key, `link` reaches `core` only
        through the workspace table, `demo` needs `helper` only to build, and
        `link` names `fixtures` only for its tests. Cargo, not this file,
        decides which of them the release artifact links.
        """
        self.write_file(
            "rs/Cargo.toml",
            """[workspace]
members = ["crates/core", "crates/link", "crates/helper", "crates/fixtures"]
resolver = "2"

[workspace.dependencies]
core = { path = "crates/core" }
""",
        )
        for name in ("core", "helper", "fixtures"):
            self.write_file(
                f"rs/crates/{name}/Cargo.toml",
                f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2021"\n',
            )
            self.write_file(f"rs/crates/{name}/src/lib.rs", "\n")
        self.write_file(
            "rs/crates/link/Cargo.toml",
            """[package]
name = "link"
version = "0.1.0"
edition = "2021"

[dependencies]
core.workspace = true

[dev-dependencies]
fixtures = { path = "../fixtures" }
""",
        )
        self.write_file("rs/crates/link/src/lib.rs", "\n")
        self.write_file(
            "demo/Cargo.toml",
            """[package]
name = "demo"
version = "0.1.0"
edition = "2021"

[dependencies]
linked = { package = "link", path = "../rs/crates/link" }

[build-dependencies]
helper = { path = "../rs/crates/helper" }
""",
        )
        self.write_file("demo/build.rs", "fn main() {}\n")
        self.replace_in_registry(
            'production_inputs = ["demo/src"]',
            'cargo_manifests = ["demo/Cargo.toml"]\n'
            'production_inputs = ["demo/Cargo.toml", "demo/build.rs", "demo/src", '
            '"rs/Cargo.toml", "rs/crates/link", "rs/crates/core", "rs/crates/helper"]',
        )

    def test_linked_cargo_packages_satisfy_the_input_guard(self) -> None:
        self.write_cargo_fixture()
        result = self.run_tool("check-inputs")
        self.assertIn("production inputs: every buildable project", result.stdout)

    def test_input_guard_names_a_missing_linked_path_package(self) -> None:
        # The TOOL-3 defect: a crate the app links only through another crate
        # and a workspace-inherited key, absent from production_inputs, so a
        # fix to it left the installed binary "current".
        self.write_cargo_fixture()
        self.replace_in_registry('"rs/crates/core", ', "")
        result = self.run_tool("check-inputs", expect=1)
        self.assertIn(
            "demo: production_inputs miss rs/crates/core (core, a linked path package)",
            result.stderr,
        )

        self.replace_in_registry(', "rs/crates/helper"', "")
        result = self.run_tool("check-inputs", expect=1)
        self.assertIn("demo: production_inputs miss rs/crates/helper", result.stderr)

    def test_input_guard_requires_the_inherited_workspace_manifest(self) -> None:
        self.write_cargo_fixture()
        self.replace_in_registry('"rs/Cargo.toml", ', "")
        result = self.run_tool("check-inputs", expect=1)
        self.assertIn(
            "demo: production_inputs miss rs/Cargo.toml (the workspace manifest core inherits from)",
            result.stderr,
        )

    WORKSPACE_TOML = """[workspace]
members = ["crates/core"]

[workspace.package]
version = "0.1.0"
edition = "2021"

[workspace.dependencies]
serde = "1.0.100"

[workspace.lints.clippy]
dbg_macro = "warn"
"""

    def write_workspace_fixture(self) -> None:
        """`demo` inherits the shared `lib` workspace manifests and owns its lock.

        `library` lists both manifests itself, so it reads them whole.
        """
        self.write_file("lib/Cargo.toml", self.WORKSPACE_TOML)
        self.write_file("lib/Cargo.lock", "version = 4\n")
        self.write_file("demo/Cargo.toml", '[package]\nname = "demo"\nversion = "0.1.0"\n')
        self.write_file("demo/Cargo.lock", "version = 4\n")
        self.write_file("library/Cargo.toml", '[package]\nname = "library"\nversion = "0.1.0"\n')
        self.write_file("library/Cargo.lock", "version = 4\n")
        self.replace_in_registry(
            "workspace_manifests = []",
            'workspace_manifests = ["lib/Cargo.toml", "lib/Cargo.lock"]',
        )
        self.replace_in_registry(
            'production_inputs = ["demo/src"]',
            'include_workspace_manifests = true\n'
            'cargo_manifests = ["demo/Cargo.toml"]\n'
            'production_inputs = ["demo/Cargo.toml", "demo/Cargo.lock", "demo/src"]',
        )
        self.replace_in_registry(
            'production_inputs = ["library/src"]',
            'include_workspace_manifests = true\n'
            'cargo_manifests = ["library/Cargo.toml"]\n'
            'production_inputs = ["library/Cargo.toml", "library/Cargo.lock", '
            '"lib/Cargo.toml", "lib/Cargo.lock", "library/src"]',
        )
        for project in ("demo", "library"):
            self.run_build(project)
            self.run_verification(project)
            self.run_tool("check", project, "--require-verified")

    def edit_workspace_toml(self, old: str, new: str) -> None:
        self.assertIn(old, self.WORKSPACE_TOML)
        self.write_file("lib/Cargo.toml", self.WORKSPACE_TOML.replace(old, new, 1))

    def test_shared_lockfile_change_keeps_an_app_with_its_own_lock_current(self) -> None:
        self.write_workspace_fixture()
        lock = self.root / "lib/Cargo.lock"
        lock.write_text(lock.read_text(encoding="utf-8") + '[[package]]\nname = "x"\n')
        self.run_tool("check", "demo", "--require-verified")

    def test_workspace_members_change_keeps_the_app_current(self) -> None:
        self.write_workspace_fixture()
        self.edit_workspace_toml('members = ["crates/core"]', 'members = ["crates/core", "crates/b"]')
        self.run_tool("check", "demo", "--require-verified")

    def test_workspace_dependencies_change_makes_the_app_stale(self) -> None:
        self.write_workspace_fixture()
        self.edit_workspace_toml('serde = "1.0.100"', 'serde = "1.0.200"')
        stale = self.run_tool("check", "demo", expect=1)
        self.assertIn("lib/Cargo.toml", stale.stderr)

    def test_workspace_lints_and_package_changes_make_the_app_stale(self) -> None:
        self.write_workspace_fixture()
        for old, new in (
            ('dbg_macro = "warn"', 'dbg_macro = "deny"'),
            ('edition = "2021"', 'edition = "2024"'),
        ):
            with self.subTest(old=old):
                self.edit_workspace_toml(old, new)
                stale = self.run_tool("check", "demo", expect=1)
                self.assertIn("lib/Cargo.toml", stale.stderr)
                self.write_file("lib/Cargo.toml", self.WORKSPACE_TOML)
                self.run_tool("check", "demo", "--require-verified")

    def test_unparseable_workspace_manifest_counts_whole(self) -> None:
        self.write_workspace_fixture()
        self.write_file("lib/Cargo.toml", "[workspace\nbroken")
        stale = self.run_tool("check", "demo", expect=1)
        self.assertIn("lib/Cargo.toml", stale.stderr)

    def test_project_listing_the_manifests_itself_reads_them_whole(self) -> None:
        self.write_workspace_fixture()
        lock = self.root / "lib/Cargo.lock"
        lock.write_text(lock.read_text(encoding="utf-8") + '[[package]]\nname = "x"\n')
        stale = self.run_tool("check", "library", expect=1)
        self.assertIn("lib/Cargo.lock", stale.stderr)

    def test_inherited_manifests_count_whole_without_an_own_lock(self) -> None:
        self.write_workspace_fixture()
        self.replace_in_registry(
            'production_inputs = ["demo/Cargo.toml", "demo/Cargo.lock", "demo/src"]',
            'production_inputs = ["demo/Cargo.toml", "demo/src"]',
        )
        self.run_build("demo")
        self.run_verification("demo")
        lock = self.root / "lib/Cargo.lock"
        lock.write_text(lock.read_text(encoding="utf-8") + '[[package]]\nname = "x"\n')
        stale = self.run_tool("check", "demo", expect=1)
        self.assertIn("lib/Cargo.lock", stale.stderr)

    def assert_shared_lock_counts_whole(self) -> None:
        self.run_build("demo")
        self.run_verification("demo")
        self.run_tool("check", "demo", "--require-verified")
        lock = self.root / "lib/Cargo.lock"
        lock.write_text(lock.read_text(encoding="utf-8") + '[[package]]\nname = "x"\n')
        stale = self.run_tool("check", "demo", expect=1)
        self.assertIn("lib/Cargo.lock", stale.stderr)

    def test_lock_listed_only_through_a_parent_directory_counts_whole(self) -> None:
        self.write_workspace_fixture()
        self.replace_in_registry(
            'production_inputs = ["demo/Cargo.toml", "demo/Cargo.lock", "demo/src"]',
            'production_inputs = ["demo/Cargo.toml", "demo", "demo/src"]',
        )
        self.assert_shared_lock_counts_whole()

    def test_lock_listed_but_missing_on_disk_counts_whole(self) -> None:
        self.write_workspace_fixture()
        (self.root / "demo/Cargo.lock").unlink()
        # A listed lock that does not exist makes the input list unreadable, so
        # the predicate is checked directly.
        sys.path.insert(0, str(TOOL.parent))
        import production_artifact

        registry = production_artifact.read_registry_file(self.registry)
        project = next(p for p in registry["projects"] if p["id"] == "demo")
        self.assertFalse(production_artifact.owns_lockfile(self.root, registry, project))
        (self.root / "demo/Cargo.lock").write_text("version = 4\n", encoding="utf-8")
        self.assertTrue(production_artifact.owns_lockfile(self.root, registry, project))

    def test_cargo_manifest_under_the_shared_workspace_counts_whole(self) -> None:
        self.write_workspace_fixture()
        self.write_file("lib/crates/m/Cargo.toml", '[package]\nname = "m"\nversion = "0.1.0"\n')
        self.write_file("lib/crates/m/Cargo.lock", "version = 4\n")
        self.replace_in_registry(
            'cargo_manifests = ["demo/Cargo.toml"]',
            'cargo_manifests = ["lib/crates/m/Cargo.toml"]',
        )
        self.replace_in_registry(
            '"demo/Cargo.lock", "demo/src"]',
            '"demo/Cargo.lock", "lib/crates/m/Cargo.lock", "demo/src"]',
        )
        self.assert_shared_lock_counts_whole()

    def test_two_manifests_one_without_a_lock_count_whole(self) -> None:
        self.write_workspace_fixture()
        self.write_file("demo/extra/Cargo.toml", '[package]\nname = "e"\nversion = "0.1.0"\n')
        self.replace_in_registry(
            'cargo_manifests = ["demo/Cargo.toml"]',
            'cargo_manifests = ["demo/Cargo.toml", "demo/extra/Cargo.toml"]',
        )
        self.replace_in_registry(
            '"demo/Cargo.lock", "demo/src"]', '"demo/Cargo.lock", "demo/extra/Cargo.toml", "demo/src"]'
        )
        self.assert_shared_lock_counts_whole()

    def test_workspace_manifest_with_a_toml_date_is_sliced(self) -> None:
        self.write_workspace_fixture()
        self.write_file(
            "lib/Cargo.toml",
            self.WORKSPACE_TOML.replace(
                'edition = "2021"', 'edition = "2021"\nreleased = 2026-12-03'
            ),
        )
        self.run_tool("check", "demo", expect=1)
        self.run_build("demo")
        self.run_verification("demo")
        self.write_file(
            "lib/Cargo.toml",
            self.WORKSPACE_TOML.replace(
                'edition = "2021"', 'edition = "2021"\nreleased = 2026-12-03'
            ).replace('members = ["crates/core"]', 'members = ["crates/core", "crates/b"]'),
        )
        self.run_tool("check", "demo", "--require-verified")

    def test_input_guard_requires_the_own_targets_and_lockfile(self) -> None:
        self.write_cargo_fixture()
        self.write_file("demo/Cargo.lock", "version = 4\n")
        result = self.run_tool("check-inputs", expect=1)
        self.assertIn(
            "demo: production_inputs miss demo/Cargo.lock (the lockfile the build resolves against)",
            result.stderr,
        )
        self.replace_in_registry('"demo/build.rs", ', '"demo/Cargo.lock", ')
        result = self.run_tool("check-inputs", expect=1)
        self.assertIn(
            "demo: production_inputs miss demo/build.rs (a build target of demo)", result.stderr
        )

    def test_input_guard_requires_an_existing_cargo_manifest_to_be_declared(self) -> None:
        self.write_cargo_fixture()
        self.replace_in_registry('cargo_manifests = ["demo/Cargo.toml"]\n', "")
        result = self.run_tool("check-inputs", expect=1)
        self.assertIn(
            "demo: demo/Cargo.toml exists, but cargo_manifests does not name it", result.stderr
        )

    def test_closure_follows_normal_and_build_dependencies_only(self) -> None:
        self.write_cargo_fixture()
        sys.path.insert(0, str(TOOL.parent))
        import cargo_closure

        closure = cargo_closure.path_closure(self.root, ["demo/Cargo.toml"])
        # `fixtures` is linked into link's tests only, so it is not part of
        # what the release artifact is made from.
        self.assertEqual(
            [package.directory for package in closure.packages],
            ["demo", "rs/crates/core", "rs/crates/helper", "rs/crates/link"],
        )
        demo = closure.packages[0]
        self.assertEqual(demo.sources, ("demo/build.rs", "demo/src/main.rs"))
        self.assertEqual(demo.workspace_manifest, "demo/Cargo.toml")
        self.assertEqual(closure.packages[1].workspace_manifest, "rs/Cargo.toml")
        self.run_tool("check-inputs")

    def test_input_guard_requires_the_selected_toolchain_file(self) -> None:
        self.write_cargo_fixture()
        self.write_file("demo/rust-toolchain.toml", '[toolchain]\nchannel = "stable"\n')
        result = self.run_tool("check-inputs", expect=1)
        self.assertIn(
            "demo: production_inputs miss demo/rust-toolchain.toml "
            "(the toolchain file the build selects)",
            result.stderr,
        )
        self.replace_in_registry('"demo/build.rs", ', '"demo/build.rs", "demo/rust-toolchain.toml", ')
        self.run_tool("check-inputs")

    def test_input_guard_reports_a_manifest_cargo_cannot_read(self) -> None:
        self.write_cargo_fixture()
        self.write_file("demo/Cargo.toml", "[package\nname = \n")
        result = self.run_tool("check-inputs", expect=1)
        self.assertIn(
            "production-artifact: demo: cargo metadata failed for demo/Cargo.toml with exit ",
            result.stderr,
        )

    def test_input_guard_refuses_a_path_dependency_outside_the_repository(self) -> None:
        self.write_cargo_fixture()
        outside = tempfile.TemporaryDirectory()
        self.addCleanup(outside.cleanup)
        crate = Path(outside.name) / "stray"
        (crate / "src").mkdir(parents=True)
        (crate / "Cargo.toml").write_text(
            '[package]\nname = "stray"\nversion = "0.1.0"\nedition = "2021"\n',
            encoding="utf-8",
        )
        (crate / "src/lib.rs").write_text("\n", encoding="utf-8")
        manifest = (self.root / "demo/Cargo.toml").read_text(encoding="utf-8")
        self.write_file(
            "demo/Cargo.toml",
            manifest.replace(
                "[build-dependencies]", f'stray = {{ path = "{crate}" }}\n\n[build-dependencies]'
            ),
        )
        result = self.run_tool("check-inputs", expect=1)
        self.assertIn(
            "demo: the path dependency of demo lies outside the repository", result.stderr
        )

    def fake_rustc_reporting_its_directory(self) -> dict[str, str]:
        tools = self.root / "fake-tools"
        tools.mkdir(exist_ok=True)
        rustc = tools / "rustc"
        rustc.write_text("#!/bin/sh\nprintf 'rustc in %s\\n' \"$(pwd -P)\"\n", encoding="utf-8")
        rustc.chmod(0o755)
        return {"PATH": f"{tools}{os.pathsep}{os.environ.get('PATH', '')}"}

    def test_toolchain_is_probed_where_the_build_runs(self) -> None:
        # rustup picks the toolchain by directory, so a probe at the root
        # recorded the default compiler for an app built with a pinned one.
        environment = self.fake_rustc_reporting_its_directory()
        real = self.root.resolve()
        self.run_tool("run-build", "demo", environment=environment)
        manifest = tomllib.loads(self.demo_manifest.read_text(encoding="utf-8"))
        self.assertEqual(manifest["toolchain"]["rustc"], f"rustc in {real / 'demo'}")

        # A project whose Cargo builds run in two places records both.
        self.write_cargo_fixture()
        self.replace_in_registry(
            'cargo_manifests = ["demo/Cargo.toml"]',
            'cargo_manifests = ["demo/Cargo.toml", "rs/crates/link/Cargo.toml"]',
        )
        self.run_tool("run-build", "demo", environment=environment)
        manifest = tomllib.loads(self.demo_manifest.read_text(encoding="utf-8"))
        self.assertEqual(manifest["toolchain"]["rustc@demo"], f"rustc in {real / 'demo'}")
        self.assertEqual(
            manifest["toolchain"]["rustc@rs/crates/link"],
            f"rustc in {real / 'rs/crates/link'}",
        )
        self.assertNotIn("rustc", manifest["toolchain"])
        self.run_tool("check", "demo", environment=environment)

    def test_buildable_project_with_empty_inputs_is_refused(self) -> None:
        # Magnetita Android declared no inputs, so its fingerprint hashed only
        # the build script and the APK stayed "current" forever (TOOL-4).
        self.replace_in_registry(
            'production_inputs = ["demo/src"]', "production_inputs = []"
        )
        message = "demo declares no production_inputs"
        for arguments in (("run-build", "demo"), ("check", "demo"), ("check-inputs",)):
            with self.subTest(arguments=arguments):
                result = self.run_tool(*arguments, expect=1)
                self.assertIn(message, result.stderr)
        self.assertFalse(self.demo_manifest.exists())

        self.replace_in_registry("production_inputs = []\n", "")
        result = self.run_tool("check-inputs", expect=1)
        self.assertIn(message, result.stderr)

    def fake_rustc(self, version: str) -> dict[str, str]:
        tools = self.root / "fake-tools"
        tools.mkdir(exist_ok=True)
        rustc = tools / "rustc"
        rustc.write_text(f"#!/bin/sh\nprintf '%s\\n' 'rustc {version}'\n", encoding="utf-8")
        rustc.chmod(0o755)
        return {"PATH": f"{tools}{os.pathsep}{os.environ.get('PATH', '')}"}

    def fake_tool(self, name: str, output: str) -> dict[str, str]:
        tools = self.root / "fake-tools"
        tools.mkdir(exist_ok=True)
        tool = tools / name
        tool.write_text(f"#!/bin/sh\nprintf '%s\\n' '{output}'\n", encoding="utf-8")
        tool.chmod(0o755)
        return {"PATH": f"{tools}{os.pathsep}{os.environ.get('PATH', '')}"}

    def test_only_the_declared_toolchains_are_compared(self) -> None:
        # A Qt upgrade staled every artifact, a pure-Rust library's and an
        # APK's included, because every project was probed for every tool.
        self.replace_in_registry(
            'production_inputs = ["demo/src"]',
            'production_inputs = ["demo/src"]\ntoolchains = ["rust"]',
        )
        self.fake_rustc("1.0.0")
        old_qt = self.fake_tool("qtpaths6", "6.5.0")
        self.run_tool("run-build", "demo", environment=old_qt)
        self.run_tool("run-verification", "demo", environment=old_qt)
        manifest = tomllib.loads(self.demo_manifest.read_text(encoding="utf-8"))
        self.assertEqual(sorted(manifest["toolchain"]), ["cargo", "rustc"])
        new_qt = self.fake_tool("qtpaths6", "6.9.0")
        self.run_tool("check", "demo", "--require-verified", environment=new_qt)
        new_rust = self.fake_rustc("2.0.0")
        stale = self.run_tool("check", "demo", "--require-verified", expect=1, environment=new_rust)
        self.assertIn("the toolchain changed since the build", stale.stderr)

        # An older manifest that recorded every probe is judged by the
        # declared ones only.
        undeclared = self.demo_manifest.read_text(encoding="utf-8").replace(
            "[toolchain]\n", "[toolchain]\nqt = \"6.0.0\"\n"
        )
        self.demo_manifest.write_text(undeclared, encoding="utf-8")
        self.run_tool("run-build", "demo", environment=new_rust)
        self.run_tool("run-verification", "demo", environment=new_rust)
        self.run_tool("check", "demo", "--require-verified", environment=new_qt)

        self.replace_in_registry('toolchains = ["rust"]', 'toolchains = ["bazel"]')
        refused = self.run_tool("check-inputs", expect=1)
        self.assertIn("demo: toolchains must be a list drawn from", refused.stderr)

    def test_verification_reads_only_the_projects_slice_of_shared_inputs(self) -> None:
        # One project's ratchet decrease or registry edit re-verified and
        # redeployed every project (TOOL-9).
        self.replace_in_registry('path = "demo"\n', 'path = "demo"\ncommit_roots = ["demo/"]\n')
        self.replace_in_registry(
            'path = "library"\n', 'path = "library"\ncommit_roots = ["library/"]\n'
        )
        baseline = self.root / "scripts/architecture-baseline.tsv"
        baseline.write_text(
            "# debt\nlines\tdemo/src/main.rs\t40\nlines\tlibrary/src/lib.rs\t30\n",
            encoding="utf-8",
        )
        lint = self.root / "scripts/qmllint-baseline.tsv"
        lint.write_text("# warnings\n4\tdemo\n2\tlibrary\n", encoding="utf-8")
        self.run_build()
        self.run_verification()

        baseline.write_text(
            "# debt\nlines\tdemo/src/main.rs\t40\nlines\tlibrary/src/lib.rs\t29\n",
            encoding="utf-8",
        )
        lint.write_text("# warnings\n4\tdemo\n1\tlibrary\n", encoding="utf-8")
        self.replace_in_registry(
            'verification_inputs = ["library/tests/*.txt"]',
            'verification_inputs = ["library/tests/*.txt", "library/src"]',
        )
        self.run_tool("check", "demo", "--require-verified")

        # The architecture ratchet is the landing's guard, no project's
        # verification input: not even the project's own row counts.
        baseline.write_text(
            "# debt\nlines\tdemo/src/main.rs\t39\nlines\tlibrary/src/lib.rs\t29\n",
            encoding="utf-8",
        )
        self.run_tool("check", "demo", "--require-verified")

        lint.write_text("# warnings\n3\tdemo\n1\tlibrary\n", encoding="utf-8")
        stale = self.run_tool("check", "demo", "--require-verified", expect=1)
        self.assertIn("tests or rules changed", stale.stderr)
        self.assertIn("changed verification input: scripts/qmllint-baseline.tsv", stale.stderr)

    def test_the_shared_qml_module_reads_every_qml_root(self) -> None:
        # The style guard the shared module's verification runs derives its
        # QML roots from every project's table, so a new QML root elsewhere
        # re-verifies the module, and nothing else of another table does.
        sys.path.insert(0, str(TOOL.parent))
        import production_artifact

        style = {"id": "library", "kind": "qml-module"}
        registry = (
            'schema_version = 1\n[[projects]]\nid = "library"\nkind = "qml-module"\n'
            '[[projects]]\nid = "demo"\nkind = "cxx-qt-application"\npath = "demo"\n'
            'source_roots = ["demo/src"]\nnote = "a"\n'
        )
        slice_of = lambda text: production_artifact.input_slice(  # noqa: E731
            "docs/projects.toml", text.encode(), style
        )
        other = {"id": "demo", "kind": "cxx-qt-application"}
        self.assertNotEqual(
            slice_of(registry), slice_of(registry.replace('["demo/src"]', '["demo/src", "demo/qml"]'))
        )
        self.assertEqual(slice_of(registry), slice_of(registry.replace('note = "a"', 'note = "b"')))
        self.assertEqual(
            production_artifact.input_slice("docs/projects.toml", registry.encode(), other),
            production_artifact.input_slice(
                "docs/projects.toml",
                registry.replace('id = "library"\nkind = "qml-module"', 'id = "library"\nkind = "qml-module"\nx = 1').encode(),
                other,
            ),
        )

    def test_toolchain_change_makes_the_artifact_stale(self) -> None:
        old = self.fake_rustc("1.0.0")
        self.run_tool("run-build", "demo", environment=old)
        self.run_tool("run-verification", "demo", environment=old)
        self.run_tool("check", "demo", "--require-verified", environment=old)

        new = self.fake_rustc("2.0.0")
        result = self.run_tool("check", "demo", "--require-verified", expect=1, environment=new)
        first, *details = result.stderr.splitlines()
        self.assertEqual(
            first,
            "production-artifact: the toolchain changed since the build; run build-production.sh",
        )
        self.assertIn(
            "production-artifact:   toolchain rustc: 'rustc 1.0.0' -> 'rustc 2.0.0'", details
        )
        # The binary itself came from the other compiler, so a verification
        # alone cannot clear it.
        reseal = self.run_tool("run-verification", "demo", expect=1, environment=new)
        self.assertIn("the toolchain changed since the build", reseal.stderr)
        self.run_tool("run-build", "demo", environment=new)
        self.run_tool("run-verification", "demo", environment=new)
        self.run_tool("check", "demo", "--require-verified", environment=new)

    def test_failed_check_names_the_changed_inputs(self) -> None:
        self.run_build()
        self.run_verification()
        (self.root / "demo/src/main.rs").write_text("fn main() { loop {} }\n", encoding="utf-8")
        (self.root / "demo/tests/new.txt").write_text("case v2\n", encoding="utf-8")

        result = self.run_tool("check", "demo", "--require-verified", expect=1)
        first, *details = result.stderr.splitlines()
        self.assertEqual(
            first,
            "production-artifact: production inputs changed; run build-production.sh; "
            "tests or rules changed; run verify-production.sh again",
        )
        self.assertIn("production-artifact:   changed production input: demo/src", details)
        self.assertIn(
            "production-artifact:   new verification input: demo/tests/new.txt", details
        )

    def test_repository_registry_declares_every_linked_cargo_package(self) -> None:
        # The registry guard over the real tree: every app's production inputs
        # hold the whole path-package closure Cargo reports for it.
        result = subprocess.run(
            [sys.executable, str(TOOL), "check-inputs"],
            check=False,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        self.assertEqual(result.returncode, 0, msg=result.stderr)

    def test_session_worktree_refuses_build_verify_and_status(self) -> None:
        (self.root / ".celestina-worktree").write_text(
            'project = "demo"\n', encoding="utf-8"
        )
        for command in ("run-build", "run-verification", "status"):
            with self.subTest(command=command):
                process = self.run_tool(command, "demo", expect=1)
                self.assertIn(
                    "production-artifact: this is a session worktree; production "
                    "runs happen at landing (scripts/land-unit.py)",
                    process.stderr,
                )
        self.assertFalse((self.root / ".fixture-demo-build-ran").exists())
        self.assertFalse((self.root / ".fixture-demo-verify-ran").exists())

    # The check stamp (DEV-4-D): a session's passed fast checks, keyed by a
    # digest of the inputs that ignores only the owner's version.

    def write_stamp_fixture(self) -> dict[str, str]:
        """`demo` declares its version source and lock mirror, and only Rust."""
        self.write_file(
            "demo/Cargo.toml",
            '[package]\nname = "demo"\nversion = "0.1.0"\nedition = "2021"\n',
        )
        self.write_file(
            "demo/Cargo.lock",
            'version = 4\n\n[[package]]\nname = "demo"\nversion = "0.1.0"\n\n'
            '[[package]]\nname = "other"\nversion = "0.1.0"\n',
        )
        self.replace_in_registry(
            'production_inputs = ["demo/src"]',
            'version_source = { kind = "cargo-package", path = "demo/Cargo.toml", package = "demo" }\n'
            'version_mirrors = [{ kind = "cargo-lock", path = "demo/Cargo.lock", package = "demo" }]\n'
            'toolchains = ["rust"]\n'
            'production_inputs = ["demo/Cargo.toml", "demo/Cargo.lock", "demo/src"]',
        )
        return self.fake_rustc("1.0.0")

    def stamp_digest(self, root: Path | None = None, environment: dict[str, str] | None = None) -> str:
        sys.path.insert(0, str(TOOL.parent))
        import production_artifact
        from unittest import mock

        root = self.root if root is None else root
        registry_root, registry, projects = production_artifact.load_registry(
            root / "docs/projects.toml"
        )
        with mock.patch.dict(os.environ, environment or {}):
            return production_artifact.stamp_digest(registry_root, registry, projects["demo"])

    def test_stamp_digest_ignores_only_the_owner_version(self) -> None:
        environment = self.write_stamp_fixture()
        before = self.stamp_digest(environment=environment)
        self.assertRegex(before, r"^[0-9a-f]{64}$")
        self.assertEqual(self.stamp_digest(environment=environment), before)

        # The bump of a bug: the source and its lock mirror, and nothing else.
        for relative in ("demo/Cargo.toml", "demo/Cargo.lock"):
            path = self.root / relative
            path.write_text(
                path.read_text(encoding="utf-8").replace(
                    'name = "demo"\nversion = "0.1.0"', 'name = "demo"\nversion = "0.1.1"'
                ),
                encoding="utf-8",
            )
        self.assertIn('version = "0.1.1"', (self.root / "demo/Cargo.lock").read_text())
        self.assertEqual(self.stamp_digest(environment=environment), before)
        bumped = before

        def restore(relative: str, text: str) -> None:
            (self.root / relative).write_text(text, encoding="utf-8")

        # Any other byte counts: the source's other fields, another lock
        # package's version, a source file, a verification input, the toolchain.
        for relative, old, new in (
            ("demo/Cargo.toml", 'edition = "2021"', 'edition = "2024"'),
            ("demo/Cargo.toml", "\n", "\n\n"),
            ("demo/Cargo.lock", 'name = "other"\nversion = "0.1.0"', 'name = "other"\nversion = "0.2.0"'),
            ("demo/src/main.rs", "fn main() {}", "fn main() { }"),
            ("demo/tests/case.txt", "case v1", "case v2"),
            ("scripts/production_artifact.py", "contract v1", "contract v2"),
        ):
            with self.subTest(relative=relative, old=old):
                original = (self.root / relative).read_text(encoding="utf-8")
                self.assertIn(old, original)
                restore(relative, original.replace(old, new, 1))
                self.assertNotEqual(self.stamp_digest(environment=environment), bumped)
                restore(relative, original)
                self.assertEqual(self.stamp_digest(environment=environment), bumped)
        self.assertNotEqual(self.stamp_digest(environment=self.fake_rustc("2.0.0")), bumped)

    def test_stamp_digest_is_the_same_in_another_checkout(self) -> None:
        # The session computes it in its worktree, the landing in the canonical
        # checkout: nothing path- or checkout-specific may count.
        environment = self.write_stamp_fixture()
        before = self.stamp_digest(environment=environment)
        other = Path(self.temporary.name).parent / f"{Path(self.temporary.name).name}-other"
        shutil.copytree(self.root, other, symlinks=True)
        self.addCleanup(shutil.rmtree, other, True)
        (other / ".celestina-worktree").write_text('project = "demo"\n', encoding="utf-8")
        self.assertEqual(self.stamp_digest(other, environment), before)

    def test_stamp_digest_reads_the_scripts_that_define_the_checks_and_the_slice(self) -> None:
        # The commands a stamp vouches for live in session-checks.py, and the
        # version slice in the version tool and contract.
        environment = self.write_stamp_fixture()
        for name in ("session-checks.py", "version_tool.py", "version_contract.py"):
            self.write_file(f"scripts/{name}", f"{name} v1\n")
        before = self.stamp_digest(environment=environment)
        for name in ("session-checks.py", "version_tool.py", "version_contract.py"):
            with self.subTest(name=name):
                self.write_file(f"scripts/{name}", f"{name} v2\n")
                self.assertNotEqual(self.stamp_digest(environment=environment), before)
                self.write_file(f"scripts/{name}", f"{name} v1\n")
                self.assertEqual(self.stamp_digest(environment=environment), before)

    def test_the_shells_lint_and_format_configs_are_verification_inputs(self) -> None:
        # A stricter clippy.toml must move the verification fingerprint, and
        # with it the check stamp.
        registry = tomllib.loads((SUITE_ROOT / "docs/projects.toml").read_text(encoding="utf-8"))
        shell = next(project for project in registry["projects"] if project["id"] == "celestina")
        present = [
            f"celestina/{name}"
            for name in ("clippy.toml", ".clippy.toml", "rustfmt.toml", ".rustfmt.toml", ".cargo/config.toml")
            if (SUITE_ROOT / "celestina" / name).exists()
        ]
        self.assertIn("celestina/clippy.toml", present)
        for path in present:
            self.assertIn(path, shell["verification_inputs"])

    def test_stamp_subcommand_finds_and_misses(self) -> None:
        environment = self.write_stamp_fixture()
        stamps = self.root.parent / f"{self.root.name}-stamps"
        self.addCleanup(shutil.rmtree, stamps, True)
        environment = {**environment, "CELESTINA_CHECK_STAMPS": str(stamps)}
        missed = self.run_tool("stamp", "demo", expect=1, environment=environment)
        self.assertEqual(missed.stdout, "")
        digest = self.stamp_digest(environment=environment)
        (stamps / "demo").mkdir(parents=True)
        (stamps / "demo" / digest).write_bytes(b"")
        found = self.run_tool("stamp", "demo", environment=environment)
        self.assertEqual(found.stdout, f"stamp:{digest}\n")
        # Another project's stamp, or the right one under another project, misses.
        self.run_tool("stamp", "library", expect=1, environment=environment)
        (self.root / "demo/src/main.rs").write_text("fn main() { }\n", encoding="utf-8")
        self.run_tool("stamp", "demo", expect=1, environment=environment)

    def test_stamp_directory_defaults_under_the_state_home(self) -> None:
        sys.path.insert(0, str(TOOL.parent))
        import production_artifact
        from unittest import mock

        state = self.root / "state"
        with mock.patch.dict(os.environ, {"XDG_STATE_HOME": str(state)}):
            os.environ.pop("CELESTINA_CHECK_STAMPS", None)
            self.assertEqual(
                production_artifact.stamp_directory("demo"),
                state / "celestina/check-stamps/demo",
            )
        with mock.patch.dict(os.environ, {"HOME": str(self.root)}):
            os.environ.pop("CELESTINA_CHECK_STAMPS", None)
            os.environ.pop("XDG_STATE_HOME", None)
            self.assertEqual(
                production_artifact.stamp_directory("demo"),
                self.root / ".local/state/celestina/check-stamps/demo",
            )
        with mock.patch.dict(os.environ, {"CELESTINA_CHECK_STAMPS": str(self.root / "fx")}):
            self.assertEqual(production_artifact.stamp_directory("demo"), self.root / "fx/demo")

    def test_session_worktree_still_answers_check(self) -> None:
        self.run_build()
        (self.root / ".celestina-worktree").write_text(
            'project = "demo"\n', encoding="utf-8"
        )
        process = self.run_tool("check", "demo")
        self.assertIn("artifact: demo current", process.stdout)


class CupritaScriptText(unittest.TestCase):
    """Cuprita builds, verifies and deploys on the shell's target (BLD-1-C)."""

    SCRIPTS = Path(__file__).resolve().parent.parent / "cuprita" / "scripts"
    REGISTRY = Path(__file__).resolve().parent.parent / "docs" / "projects.toml"

    def script(self, name: str) -> str:
        return (self.SCRIPTS / name).read_text(encoding="utf-8")

    def test_the_build_and_the_clippy_run_use_the_shells_release_target(self) -> None:
        shared = 'shared_target=$suite_root/celestina/target'
        build = self.script("build-production.sh")
        self.assertIn(shared, build)
        self.assertIn('CARGO_TARGET_DIR="$shared_target" cargo build --release --locked', build)
        verify = self.script("verify-production.sh")
        self.assertIn(shared, verify)
        self.assertIn('CARGO_TARGET_DIR="$shared_target" cargo clippy --release', verify)

    def test_the_tests_run_in_dev_in_the_shells_test_target(self) -> None:
        verify = self.script("verify-production.sh")
        self.assertIn("test_target=$shared_target/tests", verify)
        self.assertIn('CARGO_TARGET_DIR="$test_target" cargo', verify)
        self.assertIn("profile.dev.debug=\"line-tables-only\"", verify)

    def test_deploy_and_status_read_the_shared_artifact(self) -> None:
        self.assertIn(
            '"$suite_root/celestina/target/release/cuprita"',
            self.script("deploy-production.sh"),
        )
        self.assertIn("celestina/target/release/cuprita=", self.script("status-production.sh"))
        for name in ("deploy-production.sh", "status-production.sh", "build-production.sh"):
            self.assertNotIn("cuprita/target/release", self.script(name), name)

    def test_the_registry_names_the_shared_paths(self) -> None:
        registry = tomllib.loads(self.REGISTRY.read_text(encoding="utf-8"))
        cuprita = next(item for item in registry["projects"] if item["id"] == "cuprita")
        self.assertEqual(cuprita["artifact_paths"], ["celestina/target/release/cuprita"])
        self.assertEqual(cuprita["test_target"], "celestina/target/tests")
        self.assertEqual(cuprita["artifact_manifest"], "cuprita/target/production-artifact.toml")


class ShellScopeText(unittest.TestCase):
    """The lint values the shell's verify entry records are the ones the landing reads."""

    def test_every_lint_value_the_entry_writes_is_one_the_landing_parses(self) -> None:
        # A value the landing cannot read would verify the shell again on every landing.
        sys.path.insert(0, str(TOOL.parent))
        import landing

        entry = SUITE_ROOT / "celestina/scripts/verify-production.sh"
        written = set(re.findall(r"^\s*lint=(\S+)$", entry.read_text(encoding="utf-8"), re.M))
        self.assertEqual(written, {"ran", "$stamp", "dependent", "narrowed"})
        for value in written - {"$stamp"}:
            self.assertNotEqual(
                landing.parse_verify_scope(f"tier=critical\nlint={value}\nsmoke=none\n"),
                landing.UNREADABLE_SCOPE,
                value,
            )


if __name__ == "__main__":
    unittest.main()
