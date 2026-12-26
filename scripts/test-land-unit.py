#!/usr/bin/env python3
"""Unit tests for scripts/landing.py and fixture landings of scripts/land-unit.py."""

from __future__ import annotations

import hashlib
import http.client
import importlib.util
import json
import os
from pathlib import Path
import posixpath
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import tomllib
import types
import unittest
from unittest import mock


SCRIPTS = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS))

import landing  # noqa: E402  (the scripts directory is not a package)


# Upper bound for waiting on a child process; polling returns as soon as the
# condition holds, so a generous limit costs nothing when the test passes.
# Slow CI runners need headroom; override with CELESTINA_TEST_TIMEOUT.
CHILD_TIMEOUT = float(os.environ.get("CELESTINA_TEST_TIMEOUT", "240"))


def setUpModule() -> None:
    # Fixture repositories must not read the author's Git configuration:
    # signing, push negotiation or hooks there would change what they record.
    os.environ["GIT_CONFIG_GLOBAL"] = os.devnull
    os.environ["GIT_CONFIG_NOSYSTEM"] = "1"


REGISTRY_TOML = """schema_version = 1

[suite]
id = "suite"
commit_prefix = "suite"
active_plans = "docs/plans/active"
allow_all_commit_paths = true

[commit_policy]
workspace_manifests = ["ws/Cargo.lock"]
shared_ratchet_files = ["scripts/architecture-baseline.tsv"]

[version_policy]
history_file = "docs/version-history.tsv"
tag_format = "<project>-v<version>"
bug_increment = "patch"
milestone_increment = "minor"
release_increment = "major"
maintenance_increment = "none"

[[projects]]
id = "app"
commit_prefix = "app"
# worktree.sh close finds the owner's inventory root through it.
path = "app"
version_source = { kind = "cargo-package", path = "app/Cargo.toml", package = "app" }
version_mirrors = [{ kind = "cargo-lock", path = "app/Cargo.lock", package = "app" }]
active_plans = "app/docs/plans/active"
commit_roots = ["app/"]
include_workspace_manifests = true
deployable = true
build_script = "app/scripts/build-production.sh"
verify_script = "app/scripts/verify-production.sh"
deploy_script = "app/scripts/deploy-production.sh"
status_script = "app/scripts/status-production.sh"
complete_script = "app/scripts/complete-production.sh"
artifact_manifest = "app/target/production-artifact.toml"
artifact_paths = ["app/target/release/app"]
production_inputs = ["app/Cargo.toml", "app/src", "lib/src"]
verification_inputs = ["app/tests"]

[[projects]]
id = "lib"
commit_prefix = "lib"
# worktree.sh close finds the owner's inventory root through it.
path = "lib"
versioned = false
active_plans = "lib/docs/plans/active"
commit_roots = ["lib/"]
include_workspace_manifests = false
deployable = false
build_script = "lib/scripts/build-production.sh"
verify_script = "lib/scripts/verify-production.sh"
status_script = "lib/scripts/status-production.sh"
artifact_manifest = "lib/target/production-artifact.toml"
artifact_paths = ["lib/target/release/lib"]
production_inputs = ["lib/src"]
"""
REGISTRY = tomllib.loads(REGISTRY_TOML)
PLAN = "app/docs/plans/active/2026-09-25-fixture.md"
LEDGER_HEADER = (
    "| Unit | Commit prefix | Status | Files / areas | Diffstat | Intended change "
    "| Automated evidence | Author validation |\n"
    "|---|---|---|---|---|---|---|---|\n"
)


def ledger_row(
    unit: str,
    status: str,
    *,
    prefix: str = "`app:`",
    files: str = "`app/src/main.rs`",
    diffstat: str = "—",
    evidence: str = "`cargo test`",
) -> str:
    return (
        f"| {unit} | {prefix} | {status} | {files} | {diffstat} | Change {unit} "
        f"| {evidence} | None |\n"
    )


def plan_text(*rows: str, prose: str = "The fixture plan.") -> str:
    return (
        "# FX — fixture\n\n- **Plan ID:** fixture\n\n"
        f"{prose}\n\n## Change and commit ledger\n\n{LEDGER_HEADER}"
        + "".join(rows)
        + "\n## Notes\n\nTrailing prose.\n"
    )


def cargo_toml(version: str, dependencies: str = "") -> str:
    return (
        f'[package]\nname = "app"\nversion = "{version}"\nedition = "2021"\n\n'
        f"[dependencies]\n{dependencies}"
    )


def cargo_lock(version: str, *extra: str) -> str:
    blocks = [f'[[package]]\nname = "app"\nversion = "{version}"\n', *extra]
    return "version = 4\n\n" + "\n".join(blocks)


def lock_package(name: str, version: str, checksum: str) -> str:
    return (
        f'[[package]]\nname = "{name}"\nversion = "{version}"\n'
        'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
        f'checksum = "{checksum}"\n'
    )


def no_base(_path: str) -> bytes | None:
    """A base that lacks every path, as for a file the unit adds."""
    return None


def git(root: Path, *args: str) -> str:
    return subprocess.run(
        ["git", "-C", str(root), *args],
        check=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    ).stdout


class LandingFunctions(unittest.TestCase):
    def test_discover_unit_requires_exactly_one_open_row(self) -> None:
        done_with_link = ledger_row(
            "FX-A",
            "done",
            files="[inventory](../../inventories/2026-09-25-fixture/FX-A.numstat.tsv)",
            diffstat="2 files, +3/-0",
            evidence="[evidence](../../evidence/2026-09-25-fx-a.md)",
        )
        open_row = ledger_row(
            "FX-B", "active", evidence="[evidence](../../evidence/2026-09-25-fx-b.md)"
        )
        changed = {PLAN, "app/src/main.rs", "app/docs/plans/active/README.md"}

        def discover(text: str, paths: set[str] = changed) -> landing.UnitRef:
            return landing.discover_unit(REGISTRY, paths, {PLAN: text}.get)

        unit = discover(plan_text(done_with_link, open_row))
        self.assertEqual(
            unit,
            landing.UnitRef(
                project_id="app",
                prefix="app",
                plan_path=PLAN,
                unit="FX-B",
                summary="Change FX-B",
                evidence_path="app/docs/evidence/2026-09-25-fx-b.md",
            ),
        )
        # `done` without an inventory link is a unit the session closed by
        # hand without sealing it; it is still open for the landing.
        unsealed = discover(plan_text(ledger_row("FX-C", "done", diffstat="—")))
        self.assertEqual((unsealed.unit, unsealed.evidence_path), ("FX-C", None))

        cases = {
            "two open rows": (
                plan_text(open_row, ledger_row("FX-C", "done")),
                "found 2",
            ),
            "zero open rows": (
                plan_text(done_with_link, ledger_row("FX-B", "planned")),
                "found 0",
            ),
            "done row with a link": (plan_text(done_with_link), "found 0"),
            "unregistered prefix": (
                plan_text(ledger_row("FX-B", "active", prefix="`other:`")),
                "`other:` is not a registered prefix",
            ),
        }
        for case, (text, message) in cases.items():
            with self.subTest(case=case):
                with self.assertRaises(landing.LandingStop) as raised:
                    discover(text)
                self.assertEqual(raised.exception.step, "preflight")
                self.assertIn(message, str(raised.exception))
                if case != "unregistered prefix":
                    self.assertIn("`active`, or `done` without", str(raised.exception))
        with self.assertRaises(landing.LandingStop) as raised:
            discover(plan_text(open_row), {"app/src/main.rs"})
        self.assertIn("exactly one active plan; found 0", str(raised.exception))

    def test_merge_plan_replaces_own_row_and_keeps_main(self) -> None:
        done_a = ledger_row("X-A", "done", diffstat="1 files, +1/-0")
        planned_b = ledger_row("X-B", "planned")
        done_b = ledger_row("X-B", "done", diffstat="3 files, +9/-1")
        base_text = plan_text(done_a, planned_b)
        main_text = plan_text(done_a, planned_b, prose="Main prose moved on.")
        branch_text = plan_text(done_a, done_b)

        merged = landing.merge_plan(base_text, main_text, branch_text, "X-B", PLAN)
        self.assertEqual(merged, plan_text(done_a, done_b, prose="Main prose moved on."))

        # A row the branch added: the base has every other line of the branch.
        added_base = plan_text(done_a)
        other = ledger_row("X-Z", "done", diffstat="1 files, +2/-0")
        merged = landing.merge_plan(added_base, plan_text(done_a, other), branch_text, "X-B", PLAN)
        self.assertEqual(merged, plan_text(done_a, done_b, other))
        merged = landing.merge_plan(added_base, plan_text(other), branch_text, "X-B", PLAN)
        self.assertEqual(merged, plan_text(done_b, other))

        with self.assertRaises(landing.LandingStop):
            landing.merge_plan(base_text, "# No ledger\n", branch_text, "X-B", PLAN)
        with self.assertRaises(landing.LandingStop):
            landing.merge_plan(base_text, main_text, "# No ledger\n", "X-B", PLAN)

    def test_merge_plan_stops_on_edits_beyond_own_row(self) -> None:
        done_a = ledger_row("X-A", "done", diffstat="1 files, +1/-0")
        planned_b = ledger_row("X-B", "planned")
        done_b = ledger_row("X-B", "done", diffstat="3 files, +9/-1")
        base_text = plan_text(done_a, planned_b)
        main_text = plan_text(done_a, planned_b, prose="Main prose moved on.")
        cases = {
            "prose edit": plan_text(done_a, done_b, prose="The session edited prose."),
            "extra row": plan_text(done_a, done_b, ledger_row("X-C", "planned")),
            "another row edited": plan_text(
                ledger_row("X-A", "done", diffstat="2 files, +4/-0"), done_b
            ),
        }
        # The first line that differs once the unit's row is masked, as
        # (line on the branch, line at the fork point).
        first_lines = {"prose edit": (5, 5), "extra row": (13, 13), "another row edited": (11, 11)}
        for case, branch_text in cases.items():
            with self.subTest(case=case):
                with self.assertRaises(landing.LandingStop) as raised:
                    landing.merge_plan(base_text, main_text, branch_text, "X-B", PLAN)
                self.assertEqual(raised.exception.step, "rebase")
                self.assertEqual(raised.exception.path, PLAN)
                self.assertIn(
                    f"{PLAN}: the branch changed the plan beyond its own row X-B",
                    str(raised.exception),
                )
                branch_line, base_line = first_lines[case]
                self.assertIn(
                    f"the plan differs outside that row, first at line {branch_line} on the "
                    f"branch and line {base_line} at the fork point",
                    str(raised.exception),
                )

    def test_discover_unit_sets_aside_rows_main_closed(self) -> None:
        # A branch stacked on FX-A carries FX-A's row as FX-A's session left it.
        dependency = ledger_row(
            "FX-A", "active", evidence="[evidence](../../evidence/2026-09-25-fx-a.md)"
        )
        own = ledger_row("FX-B", "active", evidence="[evidence](../../evidence/2026-09-25-fx-b.md)")
        landed = ledger_row(
            "FX-A",
            "done",
            files="[inventory](../../inventories/2026-09-25-fixture/FX-A.numstat.tsv)",
            diffstat="2 files, +3/-0",
            evidence="[evidence](../../evidence/2026-09-25-fx-a.md)",
        )
        branch = plan_text(dependency, own)
        changed = {PLAN, "app/src/main.rs"}

        def discover(main: str | None, stacked: bool = True) -> landing.UnitRef:
            return landing.discover_unit(
                REGISTRY,
                changed,
                {PLAN: branch}.get,
                {PLAN: main}.get,
                "FX-B",
                stacked_on=lambda unit: stacked and unit == "FX-A",
            )

        self.assertEqual(discover(plan_text(landed, ledger_row("FX-B", "planned"))).unit, "FX-B")
        # The unit's own row closed on main is still the unit: preflight then
        # reports that it already landed.
        own_landed = ledger_row(
            "FX-B",
            "done",
            files="[inventory](../../inventories/2026-09-25-fixture/FX-B.numstat.tsv)",
        )
        alone = landing.discover_unit(
            REGISTRY, changed, {PLAN: plan_text(own)}.get, {PLAN: plan_text(own_landed)}.get
        )
        self.assertEqual(alone.unit, "FX-B")
        for main in (plan_text(ledger_row("FX-A", "planned"), ledger_row("FX-B", "planned")), None):
            with self.subTest(main="no plan on main" if main is None else "dependency open"):
                with self.assertRaises(landing.LandingStop) as raised:
                    discover(main)
                message = str(raised.exception)
                self.assertEqual(raised.exception.step, "preflight")
                self.assertIn("found 2: FX-A, FX-B", message)
                self.assertIn(
                    "origin/main has not closed FX-A: a stacked branch lands after the unit "
                    "it is stacked on, so land FX-A first",
                    message,
                )
                # Without a FX-A branch under unit/, the rows are only named.
                with self.assertRaises(landing.LandingStop) as raised:
                    discover(main, stacked=False)
                self.assertIn("found 2: FX-A, FX-B; origin/main has not closed FX-A", str(raised.exception))
                self.assertNotIn("first", str(raised.exception))

        # The branch's own row closed on main is the unit, whatever main did
        # with the other open row, so preflight refuses it as landed.
        for dependency_on_main in (landed, ledger_row("FX-A", "planned")):
            with self.subTest(dependency_on_main=dependency_on_main.split(" | ")[2]):
                unit = discover(plan_text(dependency_on_main, own_landed))
                self.assertEqual(unit.unit, "FX-B")

    def test_discover_unit_sets_aside_plans_of_landed_dependencies(self) -> None:
        library_plan = "lib/docs/plans/active/2026-09-25-lib.md"
        planned = ledger_row("LIB-A", "planned", prefix="`lib:`")
        active = ledger_row(
            "LIB-A", "active", prefix="`lib:`", evidence="[evidence](../../evidence/lib-a.md)"
        )
        closed = ledger_row(
            "LIB-A",
            "done",
            prefix="`lib:`",
            files="[inventory](../../inventories/2026-09-25-lib/LIB-A.numstat.tsv)",
            diffstat="3 files, +4/-0",
            evidence="[evidence](../../evidence/lib-a.md)",
        )
        own = ledger_row("FX-B", "active", evidence="[evidence](../../evidence/2026-09-25-fx-b.md)")
        branch = {PLAN: plan_text(own), library_plan: plan_text(active)}
        base = {PLAN: plan_text(ledger_row("FX-B", "planned")), library_plan: plan_text(planned)}
        changed = {PLAN, library_plan, "lib/src/lib.rs", "app/src/main.rs"}

        def discover(library_on_main: str) -> landing.UnitRef:
            main = dict(base, **{library_plan: plan_text(library_on_main)})
            return landing.discover_unit(
                REGISTRY,
                changed,
                branch.get,
                main.get,
                "FX-B",
                read_base_plan=base.get,
                stacked_on=lambda unit: unit == "LIB-A",
            )

        unit = discover(closed)
        self.assertEqual((unit.unit, unit.plan_path), ("FX-B", PLAN))
        self.assertEqual(unit.settled_plans, (library_plan,))
        with self.assertRaises(landing.LandingStop) as raised:
            discover(planned)
        self.assertIn(
            f"the branch must change exactly one active plan; found 2: {PLAN}, {library_plan}; "
            "origin/main has not closed LIB-A: a stacked branch lands after the unit it is "
            "stacked on, so land LIB-A first",
            str(raised.exception),
        )
        # A settled plan with other lines the branch changed is not set aside.
        edited = dict(branch, **{library_plan: plan_text(active, prose="Edited by the branch.")})
        with self.assertRaises(landing.LandingStop) as raised:
            landing.discover_unit(
                REGISTRY, changed, edited.get, dict(base, **{library_plan: plan_text(closed)}).get,
                "FX-B", read_base_plan=base.get,
            )
        self.assertIn("exactly one active plan; found 2", str(raised.exception))

    def test_merge_plan_accepts_rows_main_already_has(self) -> None:
        planned_a = ledger_row("X-A", "planned")
        planned_b = ledger_row("X-B", "planned")
        planned_c = ledger_row("X-C", "planned")
        active_a = ledger_row("X-A", "active", evidence="[evidence](../../evidence/x-a.md)")
        closed_a = ledger_row(
            "X-A",
            "done",
            files="[inventory](../../inventories/fixture/X-A.numstat.tsv)",
            diffstat="3 files, +9/-1",
            evidence="[evidence](../../evidence/x-a.md)",
        )
        active_b = ledger_row("X-B", "active", evidence="[evidence](../../evidence/x-b.md)")
        base_text = plan_text(planned_a, planned_b, planned_c)
        main_text = plan_text(closed_a, planned_b, planned_c, prose="Main prose moved on.")

        # The dependency landed: main closed the row the branch carries open.
        merged = landing.merge_plan(
            base_text, main_text, plan_text(active_a, active_b, planned_c), "X-B", PLAN
        )
        self.assertEqual(merged, plan_text(closed_a, active_b, planned_c, prose="Main prose moved on."))
        # A row equal to main's, even one the fork point lacks, is main's already.
        other = ledger_row("X-Z", "done", diffstat="1 files, +2/-0")
        merged = landing.merge_plan(
            plan_text(planned_a, planned_b),
            plan_text(planned_a, planned_b, other),
            plan_text(planned_a, active_b, other),
            "X-B",
            PLAN,
        )
        self.assertEqual(merged, plan_text(planned_a, active_b, other))

        cases = {
            # The dependency's row differs from main's beyond the cells the seal writes.
            "dependency row reworded": plan_text(
                active_a.replace("Change X-A", "Change X-A again"), active_b, planned_c
            ),
            # A row the branch closed itself is not a dependency's open row.
            "closed row differs from main": plan_text(
                closed_a.replace("3 files, +9/-1", "4 files, +9/-1"), active_b, planned_c
            ),
            # A row of a unit that did not land.
            "foreign row edited": plan_text(
                active_a, active_b, planned_c.replace("Change X-C", "Change X-C elsewhere")
            ),
        }
        # An extra trailing cell on the dependency's row.
        cases["extra cell"] = plan_text(
            active_a.replace(" | None |\n", " | None | extra |\n"), active_b, planned_c
        )
        for case, branch_text in cases.items():
            with self.subTest(case=case):
                with self.assertRaises(landing.LandingStop) as raised:
                    landing.merge_plan(base_text, main_text, branch_text, "X-B", PLAN)
                self.assertEqual(raised.exception.step, "rebase")
                self.assertIn(
                    f"{PLAN}: the branch changed the plan beyond its own row X-B",
                    str(raised.exception),
                )
                row = "X-C" if case == "foreign row edited" else "X-A"
                self.assertIn(f"(ledger row {row})", str(raised.exception))

        # A row the fork point had closed, which the branch reopened, is an edit.
        landed_base = plan_text(closed_a, planned_b, planned_c)
        with self.assertRaises(landing.LandingStop) as raised:
            landing.merge_plan(
                landed_base, main_text, plan_text(active_a, active_b, planned_c), "X-B", PLAN
            )
        self.assertIn("(ledger row X-A)", str(raised.exception))

    def test_merge_other_evidence_accepts_only_the_landing_section(self) -> None:
        record = "app/docs/evidence/2026-09-25-fx-a.md"
        session = "# Evidence: FX-A\n\n## Result\n\nThe unit works.\n"
        section = landing.landing_section("a" * 40, "artifact: app current", None)
        # The seal's own bytes: the record without trailing newlines, a blank
        # line, then the section.
        landed = session.rstrip("\n") + "\n\n" + section
        self.assertEqual(landing.merge_other_evidence(landed, session, record), landed)
        self.assertEqual(landing.merge_other_evidence(landed, session + "\n\n", record), landed)
        for branch in (session + "\nA note of another session.\n", session.replace("works", "worked")):
            with self.subTest(branch=branch):
                with self.assertRaises(landing.LandingStop) as raised:
                    landing.merge_other_evidence(landed, branch, record)
                self.assertEqual((raised.exception.step, raised.exception.path), ("rebase", record))
                self.assertIn(
                    f"{record}: the branch edited another unit's evidence record", str(raised.exception)
                )
        # A record main holds without a landing section differs from the branch's.
        with self.assertRaises(landing.LandingStop):
            landing.merge_other_evidence(session + "More.\n", session, record)

    def test_discover_unit_checks_the_branch_name(self) -> None:
        library_plan = "lib/docs/plans/active/2026-09-25-lib.md"
        own = ledger_row("FX-B", "active", evidence="[evidence](../../evidence/2026-09-25-fx-b.md)")
        own_landed = ledger_row(
            "FX-B",
            "done",
            files="[inventory](../../inventories/2026-09-25-fixture/FX-B.numstat.tsv)",
            evidence="[evidence](../../evidence/2026-09-25-fx-b.md)",
        )
        library_active = ledger_row(
            "LIB-B", "active", prefix="`lib:`", evidence="[evidence](../../evidence/lib-b.md)"
        )
        library_planned = ledger_row("LIB-B", "planned", prefix="`lib:`")
        branch = {PLAN: plan_text(own), library_plan: plan_text(library_active)}
        base = {PLAN: plan_text(ledger_row("FX-B", "planned")), library_plan: plan_text(library_planned)}
        main = {PLAN: plan_text(own_landed), library_plan: plan_text(library_planned)}
        changed = {PLAN, library_plan}

        # FX-B closed on main in its plan is the unit even beside an open plan
        # of another unit, so preflight refuses it as landed.
        unit = landing.discover_unit(
            REGISTRY, changed, branch.get, main.get, "FX-B", read_base_plan=base.get
        )
        self.assertEqual((unit.unit, unit.plan_path), ("FX-B", PLAN))

        # A branch named for another unit than its one open row stops.
        with self.assertRaises(landing.LandingStop) as raised:
            landing.discover_unit(REGISTRY, {PLAN}, {PLAN: plan_text(own)}.get, None, "FX-C")
        self.assertEqual(raised.exception.step, "preflight")
        self.assertIn(
            f"{PLAN}: the branch is named for FX-C, but its open row is FX-B", str(raised.exception)
        )

        # A dependency plan main archived is named as such, not as unclosed.
        archived = dict(main, **{PLAN: plan_text(ledger_row("FX-B", "planned"))})
        del archived[library_plan]
        with self.assertRaises(landing.LandingStop) as raised:
            landing.discover_unit(
                REGISTRY,
                changed,
                dict(branch, **{PLAN: plan_text(own)}).get,
                archived.get,
                "FX-B",
                read_base_plan=base.get,
                stacked_on=lambda _unit: True,
            )
        message = str(raised.exception)
        self.assertIn(f"{library_plan} is no longer under active/ on origin/main", message)
        self.assertNotIn("has not closed LIB-B", message)

    def test_moved_plan_paths_pairs_only_unchanged_moves_of_a_renamed_halted_owner(self) -> None:
        main_registry = {"projects": [{"id": "app", "active_plans": "app/docs/plans/active"}]}
        renamed = {
            "id": "app-qt",
            "history_owner": "app",
            "halted": "2026-09-27",
            "active_plans": "app-qt/docs/plans/active",
        }
        branch_registry = {
            "projects": [renamed, {"id": "app", "active_plans": "app/docs/plans/active"}]
        }
        moved, edited, tracked = (
            f"docs/plans/active/2026-08-20-{name}.md" for name in ("carriers", "edited", "tracked")
        )
        main = {
            f"app/{moved}": "carriers\n",
            f"app/{edited}": "edited\n",
            f"app/{tracked}": "tracked\n",
            f"app-qt/{tracked}": "tracked\n",
            "app/docs/plans/active/README.md": "readme\n",
        }
        branch = {
            f"app-qt/{moved}": "carriers\n",
            f"app-qt/{edited}": "edited by the branch\n",
            f"app-qt/{tracked}": "tracked\n",
            "app-qt/docs/plans/active/README.md": "readme\n",
        }
        changed = set(main) | set(branch) | {"app/src/main.rs"}
        self.assertEqual(
            landing.renamed_owner_roots(main_registry, branch_registry),
            {"app/docs/plans/active": "app-qt/docs/plans/active"},
        )
        self.assertEqual(
            landing.moved_plan_paths(main_registry, branch_registry, changed, branch.get, main.get),
            {f"app/{moved}"},
        )
        # Without `halted`, or without a former owner on main, nothing moved.
        for case, owner in {
            "not halted": {key: value for key, value in renamed.items() if key != "halted"},
            "unknown former owner": dict(renamed, history_owner="other"),
            "former owner renamed before": renamed,
        }.items():
            with self.subTest(case=case):
                former = dict(main_registry["projects"][0])
                if case == "former owner renamed before":
                    former["history_owner"] = "older"
                self.assertEqual(
                    landing.moved_plan_paths(
                        {"projects": [former]}, {"projects": [owner]}, changed, branch.get, main.get
                    ),
                    set(),
                )
        self.assertEqual(
            landing.moved_plan_paths(main_registry, main_registry, changed, branch.get, main.get),
            set(),
        )

    def test_moved_inventory_paths_pairs_only_unchanged_moves_of_a_renamed_halted_owner(
        self,
    ) -> None:
        main_registry = {"projects": [{"id": "app", "active_plans": "app/docs/plans/active"}]}
        renamed = {
            "id": "app-qt",
            "history_owner": "app",
            "halted": "2026-09-27",
            "active_plans": "app-qt/docs/plans/active",
        }
        branch_registry = {
            "projects": [renamed, {"id": "app", "active_plans": "app/docs/plans/active"}]
        }
        moved, edited, tracked = (
            f"docs/inventories/2026-08-20-carriers/{name}.numstat.tsv"
            for name in ("APP-A", "APP-B", "APP-C")
        )
        # Inventory-shaped, but not under the inventory root.
        stray = "docs/evidence/APP-D.numstat.tsv"
        main = {
            f"app/{moved}": b"1\t0\tapp/src/main.rs\n",
            f"app/{edited}": b"2\t0\tapp/src/lib.rs\n",
            f"app/{tracked}": b"3\t0\tapp/src/ui.rs\n",
            f"app-qt/{tracked}": b"3\t0\tapp/src/ui.rs\n",
            f"app/{stray}": b"4\t0\tapp/src/bus.rs\n",
        }
        branch = {
            f"app-qt/{moved}": b"1\t0\tapp/src/main.rs\n",
            f"app-qt/{edited}": b"2\t1\tapp/src/lib.rs\n",
            f"app-qt/{tracked}": b"3\t0\tapp/src/ui.rs\n",
            f"app-qt/{stray}": b"4\t0\tapp/src/bus.rs\n",
        }
        changed = set(main) | set(branch) | {"app/src/main.rs"}
        self.assertEqual(
            landing.moved_inventory_paths(
                main_registry, branch_registry, changed, branch.get, main.get
            ),
            {f"app/{moved}"},
        )
        # Without `halted`, or without a former owner on main, nothing moved.
        for case, owner in {
            "not halted": {key: value for key, value in renamed.items() if key != "halted"},
            "unknown former owner": dict(renamed, history_owner="other"),
            "former owner renamed before": renamed,
        }.items():
            with self.subTest(case=case):
                former = dict(main_registry["projects"][0])
                if case == "former owner renamed before":
                    former["history_owner"] = "older"
                self.assertEqual(
                    landing.moved_inventory_paths(
                        {"projects": [former]}, {"projects": [owner]}, changed, branch.get, main.get
                    ),
                    set(),
                )
        self.assertEqual(
            landing.moved_inventory_paths(
                main_registry, main_registry, changed, branch.get, main.get
            ),
            set(),
        )

    def test_discover_unit_leaves_out_the_plans_a_renamed_owner_moved(self) -> None:
        moved = "lib/docs/plans/active/2026-08-20-carriers.md"
        own = ledger_row("FX-B", "active", evidence="[evidence](../../evidence/2026-09-25-fx-b.md)")
        branch = {PLAN: plan_text(own)}
        main = {PLAN: plan_text(ledger_row("FX-B", "planned")), moved: plan_text()}
        new_path = "lib-qt/docs/plans/active/2026-08-20-carriers.md"
        changed = {PLAN, moved, new_path, "app/src/main.rs"}

        with self.assertRaises(landing.LandingStop) as raised:
            landing.discover_unit(REGISTRY, changed, branch.get, main.get, "FX-B")
        self.assertEqual(str(raised.exception), f"the branch deletes its plan {moved}")
        unit = landing.discover_unit(
            REGISTRY, changed, branch.get, main.get, "FX-B", moved_plans={moved}
        )
        self.assertEqual((unit.unit, unit.plan_path, unit.settled_plans), ("FX-B", PLAN, ()))

    def test_discover_unit_sets_aside_a_new_plan_without_open_rows(self) -> None:
        new_plan = "lib/docs/plans/active/2026-10-14-island.md"
        own = ledger_row("FX-B", "active", evidence="[evidence](../../evidence/2026-09-25-fx-b.md)")
        planned_only = plan_text(
            ledger_row("LIB-B", "planned", prefix="`lib:`"),
            ledger_row("LIB-D", "planned", prefix="`lib:`"),
        )
        main = {PLAN: plan_text(ledger_row("FX-B", "planned"))}
        changed = {PLAN, new_plan, "lib/src/lib.rs"}
        roots = {"app/docs/plans/active": "app-qt/docs/plans/active"}

        unit = landing.discover_unit(
            REGISTRY,
            changed,
            {PLAN: plan_text(own), new_plan: planned_only}.get,
            main.get,
            "FX-B",
            renamed_roots=roots,
        )
        self.assertEqual(
            (unit.unit, unit.plan_path, unit.settled_plans), ("FX-B", PLAN, (new_plan,))
        )
        # The rule is dormant without a renamed halted owner, and a new plan
        # with an open row or with a `done` row the seal has not closed is a
        # candidate either way; one without a ledger stops as before.
        found_two = f"exactly one active plan; found 2: {PLAN}, {new_plan}"
        cases = {
            "no renamed owner": (planned_only, {}, found_two),
            "open row": (
                plan_text(ledger_row("LIB-B", "active", prefix="`lib:`")), roots, found_two
            ),
            "done without an inventory link": (
                plan_text(ledger_row("LIB-B", "done", prefix="`lib:`", diffstat="—")),
                roots,
                found_two,
            ),
            "no ledger": (
                "# A plan without a ledger\n",
                roots,
                f"{new_plan} has no single `Change and commit ledger` table",
            ),
        }
        for case, (text, renamed_roots, message) in cases.items():
            with self.subTest(case=case):
                with self.assertRaises(landing.LandingStop) as raised:
                    landing.discover_unit(
                        REGISTRY,
                        changed,
                        {PLAN: plan_text(own), new_plan: text}.get,
                        main.get,
                        "FX-B",
                        renamed_roots=renamed_roots,
                    )
                self.assertIn(message, str(raised.exception))
        # A plan the fork point had and main lacks was archived on main, which
        # the stop still names.
        with self.assertRaises(landing.LandingStop) as raised:
            landing.discover_unit(
                REGISTRY,
                changed,
                {PLAN: plan_text(own), new_plan: planned_only}.get,
                main.get,
                "FX-B",
                read_base_plan={new_plan: planned_only}.get,
                renamed_roots=roots,
            )
        self.assertIn(
            f"{new_plan} is no longer under active/ on origin/main", str(raised.exception)
        )

    def test_discover_unit_sets_aside_a_plan_that_only_follows_a_renamed_owner(self) -> None:
        library_plan = "lib/docs/plans/active/2026-09-25-lib.md"
        roots = {"app/docs/plans/active": "app-qt/docs/plans/active"}
        own = ledger_row("FX-B", "active", evidence="[evidence](../../evidence/2026-09-25-fx-b.md)")
        old_link = ledger_row(
            "LIB-K", "active", prefix="`lib:`", evidence="[k](../../../../app/docs/evidence/k.md)"
        )
        new_link = ledger_row(
            "LIB-K",
            "active",
            prefix="`lib:`",
            evidence="[k](../../../../app-qt/docs/evidence/k.md)",
        )
        main = {PLAN: plan_text(ledger_row("FX-B", "planned")), library_plan: plan_text(old_link)}
        branch = {PLAN: plan_text(own), library_plan: plan_text(new_link)}
        changed = {PLAN, library_plan, "app/src/main.rs"}

        followed = landing.follow_renamed_links(plan_text(old_link), library_plan, roots)
        self.assertEqual(
            followed, landing.follow_renamed_links(plan_text(new_link), library_plan, roots)
        )
        self.assertIn("](app-qt/docs/evidence/k.md)", followed)
        self.assertEqual(
            landing.follow_renamed_links(plan_text(old_link), library_plan, {}), plan_text(old_link)
        )
        # A target that is a prefix of another link's target rewrites only
        # its own link.
        prefixed = "[d](../../../../app/docs) and [o](../../../../app/docs-other/x.md)\n"
        self.assertEqual(
            landing.follow_renamed_links(prefixed, library_plan, roots),
            "[d](app-qt/docs) and [o](../../../../app/docs-other/x.md)\n",
        )
        unit = landing.discover_unit(
            REGISTRY, changed, branch.get, main.get, "FX-B", renamed_roots=roots
        )
        self.assertEqual(
            (unit.unit, unit.plan_path, unit.settled_plans), ("FX-B", PLAN, (library_plan,))
        )
        # Without a renamed owner the edited row of LIB-K is the branch's.
        with self.assertRaises(landing.LandingStop) as raised:
            landing.discover_unit(REGISTRY, changed, branch.get, main.get, "FX-B")
        self.assertIn("exactly one active plan; found 2", str(raised.exception))
        self.assertIn("origin/main has not closed LIB-K", str(raised.exception))
        # Any other difference keeps the plan a candidate: edited prose, or
        # the row's status changed along with its link.
        closed_link = ledger_row(
            "LIB-K",
            "done",
            prefix="`lib:`",
            diffstat="—",
            evidence="[k](../../../../app-qt/docs/evidence/k.md)",
        )
        for case, text in {
            "prose edit": plan_text(new_link, prose="Edited by the branch."),
            "status change with the retarget": plan_text(closed_link),
        }.items():
            with self.subTest(case=case):
                edited = dict(branch, **{library_plan: text})
                with self.assertRaises(landing.LandingStop) as raised:
                    landing.discover_unit(
                        REGISTRY, changed, edited.get, main.get, "FX-B", renamed_roots=roots
                    )
                self.assertIn("exactly one active plan; found 2", str(raised.exception))

    def test_retired_owner_deletions_are_the_plans_and_inventories_of_a_retired_halted_owner(
        self,
    ) -> None:
        halted = {
            "id": "app-qt",
            "halted": "2026-09-27",
            "active_plans": "app-qt/docs/plans/active",
            "commit_roots": ["app-qt/", "core/app-qt-core/"],
        }
        app = {"id": "app", "active_plans": "app/docs/plans/active", "commit_roots": ["app/"]}
        main_registry = {"projects": [halted, app]}
        retired = {
            "id": "app-qt",
            "retired": "2026-10-23",
            "commit_prefixes": ["app-qt"],
            "commit_roots": ["app-qt/", "core/app-qt-core/"],
        }
        branch_registry = {"projects": [app], "retired_projects": [retired]}
        active = "app-qt/docs/plans/active/2026-08-20-carriers.md"
        archived = "app-qt/docs/plans/archive/2026-07-01-older.md"
        inventory = "app-qt/docs/inventories/2026-08-20-carriers/QT-A.numstat.tsv"
        main = {
            active: "carriers\n",
            archived: "older\n",
            inventory: b"1\t0\tapp-qt/src/main.rs\n",
            "app-qt/docs/plans/active/README.md": "readme\n",
            # Inventory-shaped, but not under the inventory root.
            "app-qt/docs/evidence/QT-B.numstat.tsv": b"2\t0\tapp-qt/src/lib.rs\n",
            "app-qt/src/main.rs": "fn main() {}\n",
            "core/app-qt-core/src/lib.rs": "\n",
            # Another owner's deleted plan and inventory are no retirement's.
            "app/docs/plans/active/2026-08-01-app.md": "app\n",
            "app/docs/inventories/2026-08-01-app/APP-A.numstat.tsv": b"3\t0\tapp/src/a.rs\n",
        }
        kept = "app-qt/docs/plans/active/2026-08-21-kept.md"
        branch = {kept: "kept\n"}
        changed = set(main) | {kept}
        self.assertEqual(
            landing.retired_owner_roots(main_registry, branch_registry),
            ("app-qt/", "core/app-qt-core/"),
        )
        self.assertEqual(
            landing.retired_owner_deletions(main_registry, branch_registry, changed, branch.get),
            ({active, archived}, {inventory}),
        )
        # The pairing holds only in the commit that retires a halted owner.
        cases = {
            "not halted on main": (
                {"projects": [{k: v for k, v in halted.items() if k != "halted"}, app]},
                branch_registry,
            ),
            "still registered on the branch": (
                main_registry,
                {"projects": [halted, app], "retired_projects": [retired]},
            ),
            "no retired entry": (main_registry, {"projects": [app]}),
            "a retired entry for another id": (
                main_registry,
                {"projects": [app], "retired_projects": [dict(retired, id="other")]},
            ),
            "retired before": (
                {"projects": [app], "retired_projects": [retired]},
                branch_registry,
            ),
        }
        for case, (main_side, branch_side) in cases.items():
            with self.subTest(case=case):
                self.assertEqual(landing.retired_owner_roots(main_side, branch_side), ())
                self.assertEqual(
                    landing.retired_owner_deletions(main_side, branch_side, changed, branch.get),
                    (set(), set()),
                )

    def test_discover_unit_leaves_out_the_plans_a_retired_owner_deletes(self) -> None:
        registry = tomllib.loads(
            REGISTRY_TOML
            + '\n[[projects]]\nid = "old"\ncommit_prefix = "old"\nversioned = false\n'
            'halted = "2026-09-27"\nactive_plans = "old/docs/plans/active"\n'
            'commit_roots = ["old/"]\n'
        )
        branch_registry = dict(REGISTRY)
        branch_registry["retired_projects"] = [
            {"id": "old", "retired": "2026-10-23", "commit_prefixes": ["old"], "commit_roots": ["old/"]}
        ]
        deleted = "old/docs/plans/active/2026-08-20-old.md"
        own = ledger_row("FX-B", "active", evidence="[evidence](../../evidence/2026-09-25-fx-b.md)")
        branch = {PLAN: plan_text(own)}
        main = {PLAN: plan_text(ledger_row("FX-B", "planned")), deleted: plan_text()}
        changed = {PLAN, deleted, "old/src/main.rs"}

        with self.assertRaises(landing.LandingStop) as raised:
            landing.discover_unit(registry, changed, branch.get, main.get, "FX-B")
        self.assertEqual(str(raised.exception), f"the branch deletes its plan {deleted}")
        plans, _inventories = landing.retired_owner_deletions(
            registry, branch_registry, changed, branch.get
        )
        self.assertEqual(plans, {deleted})
        unit = landing.discover_unit(
            registry, changed, branch.get, main.get, "FX-B", moved_plans=plans
        )
        self.assertEqual((unit.unit, unit.plan_path, unit.settled_plans), ("FX-B", PLAN, ()))

    def test_discover_unit_sets_aside_a_plan_that_only_drops_links_to_a_retired_owner(
        self,
    ) -> None:
        library_plan = "lib/docs/plans/active/2026-09-25-lib.md"
        roots = ("app-qt/",)
        own = ledger_row("FX-B", "active", evidence="[evidence](../../evidence/2026-09-25-fx-b.md)")
        linked = ledger_row(
            "LIB-K", "active", prefix="`lib:`", evidence="[k](../../../../app-qt/docs/evidence/k.md)"
        )
        unlinked = ledger_row(
            "LIB-K",
            "active",
            prefix="`lib:`",
            evidence="k (`app-qt/docs/evidence/k.md`, removed by the retirement)",
        )
        prose_link = "See [the old shell](../../../../app-qt/README.md#history) for history."
        prose_plain = "See the old shell (`app-qt/README.md`, removed) for history."
        main = {
            PLAN: plan_text(ledger_row("FX-B", "planned")),
            library_plan: plan_text(linked, prose=prose_link),
        }
        branch = {PLAN: plan_text(own), library_plan: plan_text(unlinked, prose=prose_plain)}
        changed = {PLAN, library_plan, "app-qt/README.md"}

        self.assertTrue(
            landing.only_drops_retired_links(
                main[library_plan], branch[library_plan], library_plan, roots
            )
        )
        unit = landing.discover_unit(
            REGISTRY, changed, branch.get, main.get, "FX-B", retired_roots=roots
        )
        self.assertEqual(
            (unit.unit, unit.plan_path, unit.settled_plans), ("FX-B", PLAN, (library_plan,))
        )
        # Without a retired owner the edited row of LIB-K is the branch's.
        with self.assertRaises(landing.LandingStop) as raised:
            landing.discover_unit(REGISTRY, changed, branch.get, main.get, "FX-B")
        self.assertIn("exactly one active plan; found 2", str(raised.exception))
        # Only the lines that stop linking the retired tree may change, and in
        # a row only the cells that held such a link.
        closed = ledger_row(
            "LIB-K",
            "done",
            prefix="`lib:`",
            diffstat="—",
            evidence="k (`app-qt/docs/evidence/k.md`, removed by the retirement)",
        )
        renamed_unit = unlinked.replace("Change LIB-K", "Change LIB-K again")
        relinked = ledger_row(
            "LIB-K", "active", prefix="`lib:`", evidence="[k](../../../../app-qt/docs/evidence/j.md)"
        )
        elsewhere = ledger_row(
            "LIB-K", "active", prefix="`lib:`", evidence="[k](../../evidence/k.md)"
        )
        cases = {
            "prose edit elsewhere": plan_text(unlinked, prose=prose_plain).replace(
                "Trailing prose.", "Edited by the branch."
            ),
            "status change with the dropped link": plan_text(closed, prose=prose_plain),
            "another cell of the row": plan_text(renamed_unit, prose=prose_plain),
            "still links the retired tree": plan_text(relinked, prose=prose_plain),
            "a line added": plan_text(unlinked, prose=prose_plain + "\n\nMore."),
        }
        for case, text in cases.items():
            with self.subTest(case=case):
                self.assertFalse(
                    landing.only_drops_retired_links(main[library_plan], text, library_plan, roots)
                )
                edited = dict(branch, **{library_plan: text})
                with self.assertRaises(landing.LandingStop) as raised:
                    landing.discover_unit(
                        REGISTRY, changed, edited.get, main.get, "FX-B", retired_roots=roots
                    )
                self.assertIn("exactly one active plan; found 2", str(raised.exception))
        # A link retargeted to a live owner is not a dropped link: the cell
        # held a retired link, so it may change, as long as the new target is
        # outside the retired roots.
        self.assertTrue(
            landing.only_drops_retired_links(
                main[library_plan], plan_text(elsewhere, prose=prose_plain), library_plan, roots
            )
        )
        for case, (before, after) in {
            "no retired owner": (main[library_plan], branch[library_plan]),
            "unchanged": (main[library_plan], main[library_plan]),
        }.items():
            with self.subTest(case=case):
                self.assertFalse(
                    landing.only_drops_retired_links(
                        before, after, library_plan, () if case == "no retired owner" else roots
                    )
                )
        self.assertFalse(
            landing.only_drops_retired_links(None, branch[library_plan], library_plan, roots)
        )

    def test_merge_settled_plan_takes_main_or_stops(self) -> None:
        path = "lib/docs/plans/active/2026-09-25-lib.md"
        planned = ledger_row("LIB-A", "planned", prefix="`lib:`")
        active = ledger_row("LIB-A", "active", prefix="`lib:`", evidence="[evidence](x.md)")
        closed = ledger_row(
            "LIB-A",
            "done",
            prefix="`lib:`",
            files="[inventory](../../inventories/fixture/LIB-A.numstat.tsv)",
            diffstat="2 files, +2/-0",
            evidence="[evidence](x.md)",
        )
        main_text = plan_text(closed, prose="Main prose moved on.")
        self.assertEqual(
            landing.merge_settled_plan(plan_text(planned), main_text, plan_text(active), path),
            main_text,
        )
        # A plan the dependency created: the branch's text equals main's once masked.
        self.assertEqual(
            landing.merge_settled_plan(None, plan_text(closed), plan_text(active), path),
            plan_text(closed),
        )
        for branch_text in (
            plan_text(active, prose="The branch edited prose."),
            plan_text(active, ledger_row("LIB-B", "active", prefix="`lib:`")),
        ):
            with self.subTest(branch=branch_text):
                with self.assertRaises(landing.LandingStop) as raised:
                    landing.merge_settled_plan(plan_text(planned), main_text, branch_text, path)
                self.assertEqual((raised.exception.step, raised.exception.path), ("rebase", path))
                self.assertIn(
                    f"{path}: the branch changed another unit's plan beyond the rows origin/main "
                    "closed",
                    str(raised.exception),
                )

    def test_other_unit_record_names_evidence_and_added_inventories(self) -> None:
        own = {"app/docs/evidence/2026-09-25-fx-b.md", INVENTORY.replace("FX-A", "FX-B")}
        cases = {
            ("app/docs/evidence/2026-09-25-fx-a.md", True): "evidence record",
            # A record the fork point had: main's copy would drop the branch's edit.
            ("app/docs/evidence/2026-09-25-fx-a.md", False): None,
            ("docs/evidence/2026-09-25-su-a.md", True): "evidence record",
            (INVENTORY, True): "inventory",
            ("docs/inventories/2026-09-25-suite/SU-A.numstat.tsv", True): "inventory",
            # A modified inventory is an edit of an immutable file.
            (INVENTORY, False): None,
            # The unit's own records, an index, and paths outside a record root.
            ("app/docs/evidence/2026-09-25-fx-b.md", True): None,
            (INVENTORY.replace("FX-A", "FX-B"), True): None,
            ("app/docs/evidence/README.md", True): None,
            ("app/docs/evidence/nested/fx-a.md", True): None,
            ("app/docs/evidence/fx-a.txt", True): None,
            ("app/docs/inventories/FX-A.numstat.tsv", True): None,
            ("app/STATUS.md", True): None,
            ("other/docs/evidence/2026-09-25-fx-a.md", True): None,
        }
        for (path, added), expected in cases.items():
            with self.subTest(path=path, added=added):
                self.assertEqual(landing.other_unit_record(REGISTRY, path, own, added), expected)

    def test_affected_projects_puts_the_owner_first(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for path in (
                "app/Cargo.toml",
                "app/src/main.rs",
                "app/scripts/build-production.sh",
                "lib/src/lib.rs",
                "lib/scripts/build-production.sh",
                "ws/Cargo.lock",
                "scripts/production-common.sh",
            ):
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_text("fixture\n", encoding="utf-8")

            def affected(paths: set[str], owner: str) -> list[str]:
                projects = landing.affected_projects(root, REGISTRY, paths, owner, no_base)
                return [str(project["id"]) for project in projects]

            # The library's source is an input of app, its consumer.
            self.assertEqual(affected({"lib/src/lib.rs"}, "lib"), ["lib", "app"])
            self.assertEqual(affected({"app/src/main.rs"}, "app"), ["app"])
            # The owner is checked even when the unit touches none of its inputs.
            self.assertEqual(affected({"app/docs/notes.md"}, "app"), ["app"])
            self.assertEqual(affected({"lib/src/lib.rs"}, "suite"), ["app", "lib"])
            self.assertEqual(affected({"docs/notes.md"}, "suite"), [])
            # A changed verification input affects its project, for verification.
            self.assertEqual(affected({"app/tests/case.txt"}, "suite"), ["app"])
            # So do the registered scripts and the shared paths the verification
            # fingerprint covers: a shared script marks every project.
            self.assertEqual(affected({"scripts/production-common.sh"}, "suite"), ["app", "lib"])
            self.assertEqual(affected({"app/scripts/deploy-production.sh"}, "suite"), ["app"])
            self.assertEqual(affected({"scripts/complete-production.py"}, "suite"), ["app"])
            # The suite's guards and the artifact tool are the landing's own
            # checks, so a change to one verifies no project again.
            for guard in (
                "scripts/check-architecture-contract.sh",
                "scripts/architecture_scanners.py",
                "scripts/production_artifact.py",
                "scripts/test-production-artifacts.py",
            ):
                (root / guard).write_text("fixture\n", encoding="utf-8")
                self.assertEqual(affected({guard}, "suite"), [], guard)

            # A frozen project is left out of a shared change and built only
            # as the owner or for a path under its own roots.
            frozen = tomllib.loads(
                REGISTRY_TOML.replace('id = "app"\n', 'id = "app"\nfrozen = "2026-12-18"\n', 1)
            )

            def frozen_affected(paths: set[str], owner: str) -> list[str]:
                projects = landing.affected_projects(root, frozen, paths, owner, no_base)
                return [str(project["id"]) for project in projects]

            self.assertEqual(frozen_affected({"lib/src/lib.rs"}, "lib"), ["lib"])
            self.assertEqual(frozen_affected({"scripts/production-common.sh"}, "suite"), ["lib"])
            self.assertEqual(frozen_affected({"app/src/main.rs"}, "suite"), ["app"])
            self.assertEqual(frozen_affected({"lib/src/lib.rs"}, "app"), ["app", "lib"])

            # What each verify entry is told about the unit.
            by_id = {str(project["id"]): project for project in REGISTRY["projects"]}

            def reach(paths: set[str], project: str, owner: str) -> tuple[bool, list[str]]:
                return landing.verification_reach(root, REGISTRY, by_id[project], paths, owner)

            self.assertEqual(
                reach({"lib/src/lib.rs", "docs/notes.md"}, "app", "lib"), (True, ["lib/src/lib.rs"])
            )
            self.assertEqual(reach({"lib/src/lib.rs"}, "lib", "lib"), (False, ["lib/src/lib.rs"]))
            # Its own code, a verification input or the ownership of the unit
            # make the verification whole.
            self.assertFalse(reach({"lib/src/lib.rs", "app/src/main.rs"}, "app", "lib")[0])
            self.assertFalse(reach({"lib/src/lib.rs", "app/tests/case.txt"}, "app", "lib")[0])
            self.assertFalse(reach({"lib/src/lib.rs", "scripts/production-common.sh"}, "app", "lib")[0])
            self.assertFalse(reach({"lib/src/lib.rs"}, "app", "app")[0])
            # A path under the project's roots reaches it even when it is no input.
            self.assertEqual(
                reach({"app/examples/demo.rs", "lib/docs/a.md"}, "app", "app")[1],
                ["app/examples/demo.rs"],
            )
            with self.assertRaisesRegex(landing.LandingStop, "app.frozen must be a date"):
                landing.affected_projects(
                    root,
                    tomllib.loads(
                        REGISTRY_TOML.replace('id = "app"\n', 'id = "app"\nfrozen = true\n', 1)
                    ),
                    {"lib/src/lib.rs"},
                    "lib",
                    no_base,
                )

            # A deleted file under a glob input no longer expands, yet still
            # marks its projects.
            globbed = tomllib.loads(
                REGISTRY_TOML.replace('production_inputs = ["lib/src"]', 'production_inputs = ["lib/src/*.rs"]')
            )
            projects = landing.affected_projects(root, globbed, {"lib/src/gone.rs"}, "suite", no_base)
            self.assertEqual([project["id"] for project in projects], ["app", "lib"])

            missing = tomllib.loads(
                REGISTRY_TOML.replace('production_inputs = ["lib/src"]', 'production_inputs = ["lib/missing"]')
            )
            with self.assertRaises(landing.LandingStop) as raised:
                landing.affected_projects(root, missing, {"docs/notes.md"}, "suite", no_base)
            self.assertEqual(raised.exception.step, "build_if_stale")
            self.assertIn("lib", str(raised.exception))
            self.assertIn("`lib/missing`", str(raised.exception))

    def test_affected_projects_never_include_a_halted_project(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for path in (
                "app/Cargo.toml",
                "app/src/main.rs",
                "app/scripts/build-production.sh",
                "lib/src/lib.rs",
                "lib/scripts/build-production.sh",
                "ws/Cargo.lock",
                "scripts/production-common.sh",
            ):
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_text("fixture\n", encoding="utf-8")

            def halted(project_id: str, since: str = "2026-09-27") -> dict:
                return tomllib.loads(
                    REGISTRY_TOML.replace(
                        f'commit_prefix = "{project_id}"\n',
                        f'commit_prefix = "{project_id}"\nhalted = "{since}"\n',
                    )
                )

            def affected(registry: dict, paths: set[str], owner: str) -> list[str]:
                projects = landing.affected_projects(root, registry, paths, owner, no_base)
                return [str(project["id"]) for project in projects]

            # A halted consumer of a shared input is not rebuilt for it.
            self.assertEqual(affected(halted("app"), {"lib/src/lib.rs"}, "lib"), ["lib"])
            self.assertEqual(affected(halted("app"), {"lib/src/lib.rs"}, "suite"), ["lib"])
            # A shared script that marks every project skips the halted one.
            self.assertEqual(
                affected(halted("app"), {"scripts/production-common.sh"}, "suite"), ["lib"]
            )
            # Not even as the owner: a halted project is never built.
            self.assertEqual(affected(halted("lib"), {"lib/src/lib.rs"}, "lib"), ["app"])
            self.assertEqual(affected(halted("app"), {"app/src/main.rs"}, "app"), [])

            with self.assertRaises(landing.LandingStop) as raised:
                landing.affected_projects(
                    root, halted("app", "someday"), {"lib/src/lib.rs"}, "lib", no_base
                )
            self.assertEqual(raised.exception.step, "build_if_stale")
            self.assertIn("projects[0].halted", str(raised.exception))

    def test_affected_projects_read_only_their_slice_of_shared_inputs(self) -> None:
        # A ratchet decrease or a registry edit for one project used to
        # re-verify every project and redeploy every app (TOOL-9).
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for path in (
                "app/Cargo.toml",
                "app/src/main.rs",
                "app/scripts/build-production.sh",
                "lib/src/lib.rs",
                "lib/scripts/build-production.sh",
                "ws/Cargo.lock",
            ):
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_text("fixture\n", encoding="utf-8")
            base = {
                "docs/projects.toml": REGISTRY_TOML.encode(),
                "scripts/architecture-baseline.tsv": (
                    b"# debt\nlines\tapp/src/main.rs\t40\nlines\tlib/src/lib.rs\t30\n"
                ),
            }

            def affected(tip: dict[str, bytes], registry: dict) -> list[str]:
                for path, raw in {**base, **tip}.items():
                    (root / path).parent.mkdir(parents=True, exist_ok=True)
                    (root / path).write_bytes(raw)
                projects = landing.affected_projects(
                    root, registry, set(tip), "suite", lambda path: base.get(path)
                )
                return [str(project["id"]) for project in projects]

            # The architecture ratchet is the landing's guard, no project's input.
            lib_row = {
                "scripts/architecture-baseline.tsv": base[
                    "scripts/architecture-baseline.tsv"
                ].replace(b"lib.rs\t30", b"lib.rs\t29")
            }
            self.assertEqual(affected(lib_row, REGISTRY), [])
            edited = REGISTRY_TOML.replace(
                'production_inputs = ["lib/src"]',
                'production_inputs = ["lib/src"]\nverification_inputs = ["lib/src"]',
            )
            self.assertEqual(
                affected({"docs/projects.toml": edited.encode()}, tomllib.loads(edited)),
                ["lib"],
            )
            policy = REGISTRY_TOML.replace(
                'shared_ratchet_files = ["scripts/architecture-baseline.tsv"]',
                'shared_ratchet_files = ["scripts/architecture-baseline.tsv", "x.tsv"]',
            )
            self.assertEqual(
                affected({"docs/projects.toml": policy.encode()}, tomllib.loads(policy)),
                ["app", "lib"],
            )
            # A scoped input that cannot be parsed counts whole.
            self.assertEqual(
                affected({"docs/projects.toml": b"not valid toml ["}, REGISTRY),
                ["app", "lib"],
            )

    def test_affected_projects_skip_apps_for_a_shared_lock_change(self) -> None:
        # One shared Cargo.lock edit used to re-verify every app that inherits
        # the workspace manifests (DEV-4-A).
        workspace = (
            '[workspace]\nmembers = ["a"]\n\n[workspace.dependencies]\nserde = "1.0.1"\n'
        )
        registry_toml = (
            REGISTRY_TOML.replace(
                'workspace_manifests = ["ws/Cargo.lock"]',
                'workspace_manifests = ["ws/Cargo.toml", "ws/Cargo.lock"]',
            )
            .replace(
                'production_inputs = ["app/Cargo.toml", "app/src", "lib/src"]',
                'cargo_manifests = ["app/Cargo.toml"]\n'
                'production_inputs = ["app/Cargo.toml", "app/Cargo.lock", "app/src", "lib/src"]',
            )
            .replace(
                'production_inputs = ["lib/src"]',
                'production_inputs = ["lib/src", "ws/Cargo.toml", "ws/Cargo.lock"]',
            )
            .replace(
                "include_workspace_manifests = false", "include_workspace_manifests = true"
            )
        )
        registry = tomllib.loads(registry_toml)
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            base = {
                "ws/Cargo.toml": workspace.encode(),
                "ws/Cargo.lock": b"version = 4\n",
            }
            for path in (
                "app/Cargo.toml",
                "app/Cargo.lock",
                "app/src/main.rs",
                "app/scripts/build-production.sh",
                "lib/src/lib.rs",
                "lib/scripts/build-production.sh",
            ):
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_text("fixture\n", encoding="utf-8")

            def affected(tip: dict[str, bytes]) -> list[str]:
                for path, raw in {**base, **tip}.items():
                    (root / path).parent.mkdir(parents=True, exist_ok=True)
                    (root / path).write_bytes(raw)
                projects = landing.affected_projects(
                    root, registry, set(tip), "suite", lambda path: base.get(path)
                )
                return [str(project["id"]) for project in projects]

            # `lib` lists both manifests itself, so it reads them whole.
            self.assertEqual(affected({"ws/Cargo.lock": b"version = 4\n# more\n"}), ["lib"])
            members = workspace.replace('["a"]', '["a", "b"]').encode()
            self.assertEqual(affected({"ws/Cargo.toml": members}), ["lib"])
            versions = workspace.replace("1.0.1", "1.0.2").encode()
            self.assertEqual(affected({"ws/Cargo.toml": versions}), ["app", "lib"])
            self.assertEqual(affected({"ws/Cargo.toml": b"[workspace\nbroken"}), ["app", "lib"])

    def test_merge_ratchet_takes_lower_and_drops_removed(self) -> None:
        layouts = {
            "class, key, value": lambda key, value: f"lines\t{key}\t{value}\n",
            "value, key": lambda key, value: f"{value}\t{key}\n",
        }
        for layout, row in layouts.items():
            with self.subTest(layout=layout):
                base = "# base comment\n" + row("a", 10) + row("b", 20) + row("c", 30)
                main = "# main comment\n" + row("a", 8) + "\n# b stays\n" + row("b", 20)
                branch = (
                    "# branch comment\n" + row("a", 9) + row("b", 15) + row("c", 30)
                    + row("d", 5)
                )
                self.assertEqual(
                    landing.merge_ratchet(base, main, branch),
                    "# main comment\n" + row("a", 8) + "\n# b stays\n" + row("b", 15)
                    + row("d", 5),
                )
        for broken in ("lines\tpath\n", "lines\t12\t10\n"):
            with self.subTest(broken=broken):
                with self.assertRaises(landing.LandingStop):
                    landing.merge_ratchet("", broken, "")

    def test_merge_ratchet_moves_each_comment_with_its_row(self) -> None:
        head = (
            "# Temporary known-debt ratchets.\n#\n"
            "# Format: class<TAB>key<TAB>current maximum\n"
        )

        def entry(comment: str, key: str, value: int) -> str:
            return f"# {comment}\n" + f"lines\t{key}\t{value}\n"

        base = head + entry("A debt", "a.rs", 10) + entry("B debt", "b.rs", 20) + entry(
            "C debt", "c.rs", 30
        )
        # main lowers a, removes b with its comment and rewords the file head.
        main = head.replace("Temporary", "Main's") + entry("A debt", "a.rs", 8) + entry(
            "C debt", "c.rs", 30
        )
        # The branch rewords a's comment, removes c and adds d with a comment.
        branch = (
            head.replace("Temporary", "Branch's")
            + entry("A debt, reworded", "a.rs", 9)
            + entry("B debt", "b.rs", 20)
            + entry("D debt", "d.rs", 5)
        )
        self.assertEqual(
            landing.merge_ratchet(base, main, branch),
            head.replace("Temporary", "Main's")
            + entry("A debt, reworded", "a.rs", 8)
            + entry("D debt", "d.rs", 5),
        )

    def test_lockfile_blockers_are_the_workspace_manifests(self) -> None:
        unresolved = ["app/Cargo.toml", "app/src/x.rs", "lib/Cargo.toml", "app/sub/Cargo.toml"]
        self.assertEqual(
            landing.lockfile_blockers("app/Cargo.lock", unresolved),
            ["app/Cargo.toml", "app/sub/Cargo.toml"],
        )
        self.assertEqual(
            landing.lockfile_blockers("Cargo.lock", unresolved),
            ["app/Cargo.toml", "app/sub/Cargo.toml", "lib/Cargo.toml"],
        )
        self.assertEqual(landing.lockfile_blockers("lib/Cargo.lock", ["app/Cargo.toml"]), [])

    def test_kind_refusal_needs_a_versioned_owner(self) -> None:
        self.assertIsNone(landing.kind_refusal(REGISTRY, "app", "bug"))
        self.assertIsNone(landing.kind_refusal(REGISTRY, "lib", "maintenance"))
        self.assertIsNone(landing.kind_refusal(REGISTRY, "suite", "maintenance"))
        self.assertIn("lib is not versioned", landing.kind_refusal(REGISTRY, "lib", "bug") or "")
        self.assertIn(
            "suite-milestone bumps products", landing.kind_refusal(REGISTRY, "suite", "milestone") or ""
        )

    def test_verification_only_reads_the_check_errors(self) -> None:
        cases = {
            "production-artifact: artifact is not verified yet; run verify-production.sh": True,
            "production-artifact: tests or rules changed; run verify-production.sh again": True,
            "production-artifact: artifact is not verified yet; run verify-production.sh; "
            "tests or rules changed; run verify-production.sh again": True,
            "production-artifact: production inputs changed; run build-production.sh; "
            "tests or rules changed; run verify-production.sh again": False,
            "production-artifact: missing app/target/production-artifact.toml; "
            "run app/scripts/build-production.sh first": False,
            "production-artifact: artifact digest or set does not match the recorded build": False,
            "artifact: app current": False,
            "": False,
        }
        for output, expected in cases.items():
            with self.subTest(output=output):
                self.assertIs(landing.verification_only(output), expected)

    def test_owner_paths_subject_and_sealed_diffstat(self) -> None:
        unit = landing.UnitRef("app", "app", PLAN, "FX-A", "Change FX-A", None)
        app = next(project for project in REGISTRY["projects"] if project["id"] == "app")
        self.assertEqual(landing.owner_docs_root(app), "app/docs")
        self.assertEqual(landing.owner_docs_root(REGISTRY["suite"]), "docs")
        self.assertEqual(landing.inventory_path(app, unit), INVENTORY)
        with self.assertRaises(landing.LandingError):
            landing.owner_docs_root({"id": "nowhere"})
        self.assertEqual(landing.subject("app", "bug", "Change FX-A"), "app-bug: Change FX-A")
        rows = [
            landing.InventoryRow("3", "1", "0" * 64, "app/src/main.rs"),
            landing.InventoryRow("-", "-", "1" * 64, "app/icon.png"),
        ]
        lines = len(landing.render_inventory("FX-A", "b" * 40, rows, INVENTORY).splitlines())
        self.assertEqual(
            landing.sealed_diffstat("FX-A", "b" * 40, rows, INVENTORY),
            f"3 files, +{3 + lines}/-1",
        )

    def test_final_digest_names_an_unreadable_path(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            blocker = Path(temporary) / "file"
            blocker.write_text("not a directory\n", encoding="utf-8")
            with self.assertRaises(landing.LandingError) as raised:
                landing.final_digest(blocker / "child")
        self.assertIn(str(blocker / "child"), str(raised.exception))

    def test_lockfile_upgrades_names_moved_packages(self) -> None:
        main_lock = cargo_lock(
            "0.1.0",
            lock_package("serde", "1.0.1", "a" * 64),
            lock_package("syn", "2.0.0", "b" * 64),
        )
        merged_lock = cargo_lock(
            "0.1.0",
            lock_package("serde", "1.0.2", "c" * 64),
            lock_package("syn", "2.0.0", "b" * 64),
            lock_package("newdep", "0.3.0", "d" * 64),
        )
        self.assertEqual(landing.lockfile_upgrades(main_lock, merged_lock), ["serde"])
        self.assertEqual(landing.lockfile_upgrades(main_lock, main_lock), [])
        rechecked = main_lock.replace("b" * 64, "e" * 64)
        self.assertEqual(landing.lockfile_upgrades(main_lock, rechecked), ["syn"])

    def test_numstat_rows_and_render_inventory(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            git(root, "init", "-q")
            git(root, "config", "user.name", "Landing Fixture")
            git(root, "config", "user.email", "fixture@example.invalid")
            (root / "mod.txt").write_text("one\ntwo\nthree\n", encoding="utf-8")
            (root / "gone.txt").write_text("a\nb\n", encoding="utf-8")
            git(root, "add", ".")
            git(root, "commit", "-qm", "base")
            base = git(root, "rev-parse", "HEAD").strip()

            (root / "mod.txt").write_text("one\nTWO\nthree\nfour\nfive\n", encoding="utf-8")
            (root / "new.txt").write_text("fresh\nlines\n", encoding="utf-8")
            (root / "gone.txt").unlink()
            (root / "blob.bin").write_bytes(b"\x00\x01binary\x00")
            paths = ["new.txt", "mod.txt", "gone.txt", "blob.bin"]
            rows = landing.numstat_rows(root, base, paths)
        self.assertEqual(
            rows,
            [
                landing.InventoryRow(
                    "-", "-", hashlib.sha256(b"\x00\x01binary\x00").hexdigest(), "blob.bin"
                ),
                landing.InventoryRow("0", "2", "deleted", "gone.txt"),
                landing.InventoryRow(
                    "3",
                    "1",
                    hashlib.sha256(b"one\nTWO\nthree\nfour\nfive\n").hexdigest(),
                    "mod.txt",
                ),
                landing.InventoryRow(
                    "2", "0", hashlib.sha256(b"fresh\nlines\n").hexdigest(), "new.txt"
                ),
            ],
        )

        inventory = "docs/inventories/2026-09-25-fixture/FX-A.numstat.tsv"
        text = landing.render_inventory("FX-A", base, rows, inventory)
        lines = text.splitlines()
        self.assertEqual(lines[0], "# FX-A exact change inventory")
        self.assertIn(f"Base revision\t{base}", lines)
        header = lines.index("added\tdeleted\tcontent\tpath")
        table = [line.split("\t") for line in lines[header + 1 :]]
        self.assertEqual([cells[3] for cells in table], sorted(cells[3] for cells in table))
        self_rows = [cells for cells in table if cells[2] == "self"]
        self.assertEqual(self_rows, [[str(len(lines)), "0", "self", inventory]])
        pathspecs = {line.split("\t")[1] for line in lines if line.startswith("Pathspec\t")}
        self.assertEqual(pathspecs, {row.path for row in rows} | {inventory})
        self.assertTrue(text.endswith("\n"))

    def test_numstat_rows_of_a_mode_change_and_symlinks(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            git(root, "init", "-q")
            git(root, "config", "user.name", "Landing Fixture")
            git(root, "config", "user.email", "fixture@example.invalid")
            (root / "run.sh").write_text("echo run\n", encoding="utf-8")
            (root / "old-link").symlink_to("run.sh")
            git(root, "add", ".")
            git(root, "commit", "-qm", "base")
            base = git(root, "rev-parse", "HEAD").strip()

            (root / "run.sh").chmod(0o755)
            (root / "new-link").symlink_to("target/file")
            (root / "shared").mkdir()
            (root / "dir-link").symlink_to("shared")
            (root / "old-link").unlink()
            (root / "old-link").symlink_to("elsewhere")
            calls: list[dict] = []
            real_run = subprocess.run

            def recording_run(*args, **kwargs):
                calls.append(kwargs)
                return real_run(*args, **kwargs)

            with mock.patch.object(landing.subprocess, "run", recording_run):
                rows = landing.numstat_rows(root, base, ["run.sh", "new-link", "old-link", "dir-link"])
        self.assertEqual(
            rows,
            [
                landing.InventoryRow("1", "0", hashlib.sha256(b"shared").hexdigest(), "dir-link"),
                landing.InventoryRow("1", "0", hashlib.sha256(b"target/file").hexdigest(), "new-link"),
                landing.InventoryRow("1", "1", hashlib.sha256(b"elsewhere").hexdigest(), "old-link"),
                landing.InventoryRow("0", "0", hashlib.sha256(b"echo run\n").hexdigest(), "run.sh"),
            ],
        )
        # Every Git call, `cat-file -e` included, reads no terminal and keeps
        # its diagnostics; the two new links ask Git nothing beyond `cat-file`.
        self.assertEqual(len(calls), 6)
        for kwargs in calls:
            self.assertIs(kwargs.get("stdin"), subprocess.DEVNULL)
            self.assertIs(kwargs.get("stderr"), subprocess.PIPE)

    def test_diffstat_ignores_binary_lines(self) -> None:
        rows = [
            landing.InventoryRow("3", "1", "0" * 64, "a"),
            landing.InventoryRow("-", "-", "1" * 64, "b"),
            landing.InventoryRow("0", "0", "2" * 64, "c"),
        ]
        self.assertEqual(landing.diffstat(rows), "3 files, +3/-1")

    def test_close_ledger_row_writes_relative_links(self) -> None:
        inventory = "app/docs/inventories/2026-09-25-fixture/FX-B.numstat.tsv"
        evidence = "app/docs/evidence/2026-09-25-fx-b.md"
        plan_directory = posixpath.dirname(PLAN)
        done_a = ledger_row("FX-A", "done", diffstat="1 files, +1/-0")
        text = plan_text(done_a, ledger_row("FX-B", "active"))

        closed = landing.close_ledger_row(
            text,
            "FX-B",
            posixpath.relpath(inventory, plan_directory),
            "4 files, +10/-2",
            posixpath.relpath(evidence, plan_directory),
        )
        self.assertEqual(
            closed,
            plan_text(
                done_a,
                "| FX-B | `app:` | done "
                "| [inventory](../../inventories/2026-09-25-fixture/FX-B.numstat.tsv) "
                "| 4 files, +10/-2 | Change FX-B "
                "| [evidence](../../evidence/2026-09-25-fx-b.md) | None |\n",
            ),
        )
        with self.assertRaises(landing.LandingStop):
            landing.close_ledger_row(text, "FX-Q", "a", "1 files, +1/-0", "b")

    def test_landing_section_two_shapes(self) -> None:
        base = "a" * 40
        built = landing.landing_section(
            base,
            "production-artifact: production inputs changed; run build-production.sh",
            f"complete-production.sh exit 0, manifest git_revision {'b' * 40}",
        )
        self.assertTrue(built.startswith("## Landing\n\n"))
        self.assertIn(f"- **Base revision:** `{base}`\n", built)
        self.assertIn(
            "- **Check:** production-artifact: production inputs changed; "
            "run build-production.sh\n",
            built,
        )
        self.assertIn(
            f"- **Build:** complete-production.sh exit 0, manifest git_revision {'b' * 40}\n",
            built,
        )
        current = landing.landing_section(base, "artifact: app current", None)
        self.assertIn("- **Check:** artifact: app current\n", current)
        self.assertIn("- **Build:** artifact current; no build\n", current)
        self.assertNotIn("Deploy", current)
        self.assertNotIn("CI", current)
        extended = landing.landing_section(
            base, "artifact: app current", None, deploy="app: deploy-production.sh",
            red_ci="celestina.yml https://example.invalid/runs/1",
        )
        self.assertIn("- **Deploy:** after the push: app: deploy-production.sh\n", extended)
        self.assertIn(
            "- **CI:** GitHub workflows had failed on main (celestina.yml https://example.invalid/runs/1); "
            "landed with `--accept-red-ci`\n",
            extended,
        )

    def test_land_state_round_trip(self) -> None:
        state = landing.LandState(
            step="rebase",
            branch="unit/app/FX-A",
            kind="bug",
            summary='Fix the "quoted" path \\ and tab\tsafely',
            project_id="app",
            unit="FX-A",
            attempts=2,
        )
        self.assertEqual(landing.LandState.load(state.dump()), state)
        with self.assertRaises(landing.LandingError):
            landing.LandState.load('step = "rebase"\n')
        state.snapshot = "0123456789abcdef0123456789abcdef01234567"
        self.assertEqual(landing.LandState.load(state.dump()), state)
        # A state file written before the field existed still loads.
        older = "".join(
            line for line in state.dump().splitlines(keepends=True)
            if not line.startswith("snapshot = ")
        )
        self.assertEqual(landing.LandState.load(older).snapshot, "")

    def test_land_state_keeps_the_smoke_and_loads_older_states_without_it(self) -> None:
        state = landing.LandState(
            step="build_if_stale",
            branch="unit/app/FX-A",
            kind="bug",
            summary="Fix it",
            project_id="app",
            unit="FX-A",
            attempts=0,
            smoke="osd,bar",
        )
        self.assertEqual(landing.LandState.load(state.dump()).smoke, "osd,bar")
        older = "".join(
            line for line in state.dump().splitlines(keepends=True)
            if not line.startswith("smoke = ")
        )
        self.assertEqual(landing.LandState.load(older).smoke, "")

    def test_parse_smoke_refuses_empty_unknown_and_repeated_ids(self) -> None:
        known = ["osd", "bar", "media"]
        self.assertEqual(landing.parse_smoke("osd", known), "osd")
        self.assertEqual(landing.parse_smoke("bar,osd", known), "bar,osd")
        for value, reason in (
            ("osd,", "an empty phase id"),
            ("", "an empty phase id"),
            ("nope", "unknown phase `nope`"),
            ("osd,osd", "`osd` twice"),
        ):
            with self.subTest(value=value):
                with self.assertRaises(landing.LandingError) as raised:
                    landing.parse_smoke(value, known)
                self.assertIn(reason, str(raised.exception))

    def test_verify_scope_reads_three_lines(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            phased = {"app": ("app/scripts/smoke.sh", "app/target/release/verify-scope")}
            with mock.patch.dict(landing.SMOKE_PHASES, phased, clear=True):
                self.assertIsNone(landing.verify_scope(root, "lib"))
                scope = root / "app/target/release/verify-scope"
                scope.parent.mkdir(parents=True)
                scope.write_text("tier=small\nlint=stamp:abc\nsmoke=bar,osd\n", encoding="utf-8")
                self.assertEqual(
                    landing.verify_scope(root, "app"),
                    landing.VerifyScope("small", "stamp:abc", "bar,osd"),
                )
                scope.write_text("tier=critical\nlint=ran\nsmoke=full\n", encoding="utf-8")
                self.assertEqual(
                    landing.verify_scope(root, "app"), landing.VerifyScope("critical", "ran", "full")
                )

    def test_verify_scope_missing_file_is_full(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            phased = {"app": ("app/scripts/smoke.sh", "app/target/release/verify-scope")}
            with mock.patch.dict(landing.SMOKE_PHASES, phased, clear=True):
                self.assertEqual(
                    landing.verify_scope(Path(temporary), "app"),
                    landing.VerifyScope("critical", "ran", "full"),
                )

    def test_verify_scope_reads_the_old_smoke_scope(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            phased = {"app": ("app/scripts/smoke.sh", "app/target/release/verify-scope")}
            old = root / "app/target/release/smoke-scope"
            old.parent.mkdir(parents=True)
            with mock.patch.dict(landing.SMOKE_PHASES, phased, clear=True):
                old.write_text("osd\n", encoding="utf-8")
                self.assertEqual(
                    landing.verify_scope(root, "app"), landing.VerifyScope("critical", "ran", "osd")
                )
                old.write_text("full\n", encoding="utf-8")
                self.assertEqual(
                    landing.verify_scope(root, "app"), landing.VerifyScope("critical", "ran", "full")
                )
                old.write_text("", encoding="utf-8")
                self.assertEqual(landing.verify_scope(root, "app"), landing.VerifyScope("", "", ""))

    def test_verify_scope_unreadable_covers_nothing(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            phased = {"app": ("app/scripts/smoke.sh", "app/target/release/verify-scope")}
            scope = root / "app/target/release/verify-scope"
            scope.parent.mkdir(parents=True)
            with mock.patch.dict(landing.SMOKE_PHASES, phased, clear=True):
                for text in (
                    "tier=small\n",
                    "tier=small\nlint=ran\n",
                    "tier=tiny\nlint=ran\nsmoke=full\n",
                    "tier=small\nlint=maybe\nsmoke=none\n",
                    "tier=small\nlint=stamp:\nsmoke=none\n",
                    "tier=small\nlint=ran\nsmoke=\n",
                    "tier=small\nlint=ran\nsmoke=osd,,bar\n",
                    "tier=small\nlint=ran\nsmoke=none\nsmoke=full\n",
                    "tier=small\nlint=ran\nsmoke=none\nextra=1\n",
                    "not a scope\n",
                    "",
                ):
                    with self.subTest(text=text):
                        scope.write_text(text, encoding="utf-8")
                        recorded = landing.verify_scope(root, "app")
                        self.assertEqual(recorded, landing.VerifyScope("", "", ""))
                        for tier in ("small", "medium", "large", "critical"):
                            self.assertFalse(landing.scope_covers(recorded, tier, frozenset()))

    def test_scope_covers_by_tier(self) -> None:
        scope = landing.VerifyScope
        none, osd, full = frozenset(), frozenset({"osd"}), None
        cases = [
            # recorded, tier, needed phases, covers
            (scope("critical", "ran", "full"), "critical", full, True),
            (scope("critical", "ran", "osd"), "critical", full, False),
            # Only a critical verification ran the artifact tool's tests.
            (scope("large", "ran", "full"), "critical", full, False),
            (scope("medium", "ran", "full"), "critical", full, False),
            (scope("critical", "stamp:abc", "full"), "critical", full, False),
            (scope("small", "ran", "none"), "critical", full, False),
            (scope("critical", "ran", "full"), "medium", full, True),
            (scope("medium", "ran", "bar,osd"), "medium", osd, True),
            (scope("medium", "ran", "bar"), "medium", osd, False),
            (scope("medium", "ran", "bar,osd"), "large", full, False),
            (scope("small", "stamp:abc", "full"), "medium", full, False),
            (scope("small", "stamp:abc", "none"), "small", none, True),
            (scope("small", "stamp:abc", "osd"), "small", osd, True),
            (scope("small", "ran", "none"), "small", osd, False),
            (scope("small", "ran", "full"), "small", osd, True),
            (scope("critical", "ran", "none"), "small", none, True),
            (scope("", "", ""), "small", none, False),
            (scope("", "", ""), "documents", None, True),
            (scope("small", "ran", "none"), "unknown", none, False),
        ]
        for recorded, tier, phases, covers in cases:
            with self.subTest(recorded=recorded, tier=tier, phases=phases):
                self.assertEqual(landing.scope_covers(recorded, tier, phases), covers)

    # The path to phase map (design §4).

    PHASE_MAP = {
        "osd": ("celestina/src/osd/",),
        "bar": ("celestina/src/bar/", "celestina/src/pieces/"),
        "overview": ("celestina/src/overview/", "celestina/src/scrolling.rs"),
        "notify": ("celestina/src/notifications/",),
    }

    def smoke_for(self, *paths: str, extra=frozenset()):
        rules = landing.tier_rules(SCRIPTS.parent)
        return landing.smoke_phases_for(set(paths), self.PHASE_MAP, rules, extra)

    def real_smoke(self, *paths: str, extra=frozenset()):
        rules = landing.tier_rules(SCRIPTS.parent)
        real = landing.phase_paths(SCRIPTS.parent, "celestina/scripts/smoke.sh")
        return landing.smoke_phases_for(set(paths), real, rules, extra)

    # No landing smokes of its own accord (SMK-2-A).

    BLOCKING = frozenset({"polkit", "keyring", "access", "clipboard", "energy", "cutover", "notify", "bar"})

    def test_no_path_but_a_security_one_runs_a_smoke(self) -> None:
        for path in (
            # A path a phase claims, a shared one, an unclaimed shell input.
            "celestina/src/osd/x.rs",
            "celestina/src/app.rs",
            "celestina/crates/celestina-ui/src/lib.rs",
            "celestina-style/tokens.toml",
            "celestina/src/radio/mod.rs",
            # The smoke itself, the landing's tools and the rules.
            "celestina/scripts/smoke.sh",
            "celestina/scripts/smoke/osd.sh",
            "scripts/land-unit.py",
            "docs/standards/verification.md",
            "AGENTS.md",
        ):
            with self.subTest(path=path):
                self.assertEqual(self.real_smoke(path), frozenset())

    def test_the_phases_smoke_names_always_run(self) -> None:
        self.assertEqual(
            self.smoke_for("celestina/src/app.rs", extra=frozenset({"bar"})), frozenset({"bar"})
        )
        self.assertEqual(self.smoke_for(extra=frozenset({"osd", "notify"})), {"osd", "notify"})

    def test_a_security_path_runs_the_blocking_phases(self) -> None:
        for path in (
            "celestina/src/lock/session.rs",
            "celestina/crates/celestina-lock/src/main.rs",
            "celestina/src/polkit/agent.rs",
            "celestina/src/keyring/duty.rs",
            "celestina/crates/celestina-ui/src/secret.rs",
            "celestina/contrib/pam.d/celestina-lock",
            "celestina/crates/celestina-greeter/src/app.rs",
            "celestina/tests/lock_closure.rs",
        ):
            with self.subTest(path=path):
                self.assertEqual(self.real_smoke(path, "celestina/src/osd/x.rs"), self.BLOCKING)
        self.assertEqual(
            self.real_smoke("celestina/src/polkit/agent.rs", extra=frozenset({"media"})),
            self.BLOCKING | {"media"},
        )

    def test_every_security_path_is_sensitive(self) -> None:
        rules = landing.tier_rules(SCRIPTS.parent)
        self.assertTrue(rules.security)
        for pattern in rules.security:
            with self.subTest(pattern=pattern):
                self.assertIn(pattern, rules.sensitive)

    def test_a_blocking_phase_with_no_phase_file_is_refused(self) -> None:
        rules = landing.tier_rules(SCRIPTS.parent)
        phase_map = {phase: ("x/",) for phase in self.BLOCKING - {"energy", "notify"}}
        with self.assertRaises(landing.LandingError) as raised:
            landing.smoke_phases_for({"celestina/src/lock/x.rs"}, phase_map, rules)
        self.assertIn("`energy`", str(raised.exception))
        self.assertIn("`notify`", str(raised.exception))
        # Without a security path the list is not read.
        self.assertEqual(
            landing.smoke_phases_for({"scripts/land-unit.py"}, phase_map, rules), frozenset()
        )

    def test_tier_rules_read_the_blocking_phases_and_the_full_smoke_paths(self) -> None:
        rules = landing.tier_rules(SCRIPTS.parent)
        self.assertEqual(frozenset(rules.blocking_phases), self.BLOCKING)
        self.assertEqual(len(rules.blocking_phases), len(self.BLOCKING))
        for path in (
            "celestina/scripts/smoke*.sh",
            "celestina/scripts/smoke/",
            "celestina/scripts/nest-run.sh",
            "celestina/scripts/dev-session.sh",
        ):
            self.assertIn(path, rules.full_smoke)
        # Every blocking phase is a phase of the driver.
        claims = landing.phase_claims(SCRIPTS.parent, "celestina/scripts/smoke.sh")
        self.assertLessEqual(self.BLOCKING, set(claims))

    def test_scope_covers_a_critical_landing_only_with_its_phases(self) -> None:
        scope = landing.VerifyScope
        partial = scope("critical", "ran", "bar,polkit")
        self.assertTrue(landing.scope_covers(partial, "critical", frozenset({"polkit"})))
        self.assertTrue(landing.scope_covers(partial, "critical", frozenset({"bar", "polkit"})))
        self.assertFalse(
            landing.scope_covers(partial, "critical", frozenset({"polkit", "overview"}))
        )
        # A landing that needs the full smoke needs a full one recorded.
        self.assertFalse(landing.scope_covers(partial, "critical", None))
        self.assertTrue(landing.scope_covers(scope("critical", "ran", "full"), "critical", None))
        # A narrowed or dependent run covers what a whole one does: the rest
        # passed in the verification of the code it left out.
        for lint in ("narrowed", "dependent"):
            self.assertEqual(
                landing.parse_verify_scope(f"tier=medium\nlint={lint}\nsmoke=none\n"),
                scope("medium", lint, "none"),
            )
            for tier in ("small", "medium", "large", "critical"):
                self.assertTrue(landing.scope_covers(scope("critical", lint, "full"), tier, None), tier)
        self.assertEqual(
            landing.parse_verify_scope("tier=medium\nlint=some\nsmoke=none\n"), landing.UNREADABLE_SCOPE
        )
        self.assertTrue(
            landing.scope_covers(scope("critical", "ran", "full"), "critical", frozenset({"bar"}))
        )
        # Below critical, or a stamped lint, never covers a critical landing.
        self.assertFalse(
            landing.scope_covers(scope("large", "ran", "full"), "critical", frozenset({"bar"}))
        )
        self.assertFalse(
            landing.scope_covers(scope("critical", "stamp:ab", "full"), "critical", frozenset({"bar"}))
        )
        self.assertFalse(landing.scope_covers(scope("critical", "ran", "none"), "critical", frozenset({"bar"})))
        # An unknown tier still needs the full smoke, whatever phases are passed.
        self.assertFalse(landing.scope_covers(partial, "unknown", frozenset({"polkit"})))

    def test_scope_covers_treats_none_as_no_phases(self) -> None:
        scope = landing.VerifyScope
        self.assertTrue(landing.scope_covers(scope("medium", "ran", "none"), "medium", frozenset()))
        self.assertFalse(
            landing.scope_covers(scope("medium", "ran", "none"), "medium", frozenset({"osd"}))
        )
        self.assertFalse(landing.scope_covers(scope("medium", "ran", "none"), "large", None))

    def test_tier_rules_read_the_shared_list(self) -> None:
        rules = landing.tier_rules(SCRIPTS.parent)
        self.assertIn("celestina/src/app.rs", rules.shared)
        self.assertIn("celestina-style/", rules.shared)

    def test_phase_paths_read_each_phase_head(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            smoke = root / "app/scripts/smoke"
            smoke.mkdir(parents=True)
            (root / "app/scripts/smoke.sh").write_text("#!/bin/sh\n", encoding="utf-8")
            (smoke / "common.sh").write_text("# smoke-paths: nothing/\n", encoding="utf-8")
            (smoke / "osd.sh").write_text(
                "#!/bin/sh\n# Phase osd.\n# smoke-paths: app/src/osd/ app/src/a.rs\n. x\n",
                encoding="utf-8",
            )
            (smoke / "bar.sh").write_text("#!/bin/sh\n# no claim\n", encoding="utf-8")
            (smoke / "late.sh").write_text(
                "#!/bin/sh\n\n. x\n# smoke-paths: app/src/late/\n", encoding="utf-8"
            )
            self.assertEqual(
                landing.phase_paths(root, "app/scripts/smoke.sh"),
                {"osd": ("app/src/osd/", "app/src/a.rs")},
            )

    def tier(
        self,
        lines: dict[str, tuple[int, int]],
        kind: str = "bug",
        *,
        base_has=lambda _zone: True,
        inputs_touched: bool = True,
    ) -> landing.Tier:
        return landing.landing_tier(
            set(lines), lines, kind, base_has, landing.tier_rules(SCRIPTS.parent), inputs_touched
        )

    def test_landing_tier_is_critical_for_any_sensitive_path(self) -> None:
        tier = self.tier(
            {
                "celestina/src/glance.rs": (2, 1),
                "celestina/src/lock/surface.rs": (1, 0),
                "README.md": (3, 0),
            }
        )
        self.assertEqual(tier.name, "critical")
        self.assertIn("celestina/src/lock/surface.rs", tier.reason)
        self.assertEqual(self.tier({"scripts/landing.py": (1, 1)}, "maintenance").name, "critical")
        self.assertEqual(self.tier({"celestina/AGENTS.md": (1, 0)}).name, "critical")

    def test_landing_tier_documents_needs_only_documents_and_no_input(self) -> None:
        documents = {"README.md": (4, 1), "docs/evidence/x.md": (20, 0)}
        tier = self.tier(documents, "maintenance", inputs_touched=False)
        self.assertEqual(tier.name, "documents")
        self.assertNotEqual(self.tier(documents, "maintenance", inputs_touched=True).name, "documents")
        mixed = {**documents, "celestina/src/glance.rs": (1, 0)}
        self.assertNotEqual(self.tier(mixed, "maintenance", inputs_touched=False).name, "documents")
        images = {"celestina/docs/evidence/shot.png": (0, 0), "docs/inventories/x.numstat.tsv": (3, 0)}
        self.assertEqual(self.tier(images, "bug", inputs_touched=False).name, "documents")

    def test_landing_tier_small_bug_one_zone_at_most_150_lines(self) -> None:
        tier = self.tier({"celestina/src/glance.rs": (2, 1)})
        self.assertEqual(tier, landing.Tier("small", "bug, 3 lines, zone celestina/src/glance"))
        self.assertEqual(self.tier({"celestina/src/bar/mod.rs": (100, 50)}).name, "small")
        self.assertEqual(self.tier({"celestina/src/bar/mod.rs": (100, 51)}).name, "medium")
        # A ratchet baseline's lines are not counted, and it adds no zone.
        lowered = {"celestina/src/bar/mod.rs": (100, 0), "scripts/architecture-baseline.tsv": (400, 0)}
        self.assertEqual(
            self.tier(lowered), landing.Tier("small", "bug, 100 lines, zone celestina/src/bar")
        )
        self.assertEqual(self.tier({"celestina/src/glance.rs": (2, 1)}, "maintenance").name, "small")
        self.assertEqual(self.tier({"celestina/src/glance.rs": (2, 1)}, "milestone").name, "medium")
        two = {"celestina/src/glance.rs": (2, 1), "celestina/src/osd/mod.rs": (1, 0)}
        self.assertEqual(self.tier(two).name, "medium")

    def test_landing_tier_a_lockfile_change_is_never_small(self) -> None:
        locked = {"celestina/crates/foo/src/lib.rs": (1, 0), "celestina/crates/foo/Cargo.lock": (4, 0)}
        tier = self.tier(locked, "maintenance")
        self.assertEqual(tier.name, "medium")
        self.assertIn("celestina/crates/foo/Cargo.lock", tier.reason)
        self.assertEqual(self.tier({"celestina/Cargo.lock": (400, 380)}).name, "medium")
        # Above small the list changes nothing.
        self.assertEqual(self.tier({"celestina/src/lock/x.rs": (1, 0), **locked}).name, "critical")

    def test_landing_tier_small_ignores_zoneless_and_landing_written(self) -> None:
        tier = self.tier(
            {
                "celestina/src/glance.rs": (2, 1),
                "celestina/tests/glance.rs": (10, 0),
                "celestina/examples/fake.rs": (5, 0),
                "docs/version-history.tsv": (1, 0),
                "celestina/docs/evidence/fix.md": (30, 0),
            }
        )
        self.assertEqual(tier, landing.Tier("small", "bug, 18 lines, zone celestina/src/glance"))

    def test_landing_tier_large_on_new_zone_or_three_zones(self) -> None:
        added = self.tier(
            {"celestina/src/radio/mod.rs": (40, 0)},
            "milestone",
            base_has=lambda zone: zone != "celestina/src/radio",
        )
        self.assertEqual(added.name, "large")
        self.assertIn("celestina/src/radio", added.reason)
        # The zone's path on the base is the file itself for a one-file module.
        asked: list[str] = []
        self.tier(
            {"celestina/src/glance.rs": (1, 0)},
            "milestone",
            base_has=lambda zone: asked.append(zone) or True,
        )
        self.assertEqual(asked, ["celestina/src/glance.rs"])
        three = {
            "celestina/src/glance.rs": (1, 0),
            "celestina/src/osd/mod.rs": (1, 0),
            "celestina-style/tokens.toml": (1, 0),
        }
        self.assertEqual(self.tier(three, "release").name, "large")
        self.assertEqual(self.tier(three, "maintenance").name, "medium")
        two = {"celestina/src/glance.rs": (1, 0), "celestina-style/icons/bar/wifi.svg": (1, 0)}
        self.assertEqual(self.tier(two, "milestone").name, "medium")
        # A new zone on a bug is not large: the kind decides.
        self.assertEqual(
            self.tier({"celestina/src/radio.rs": (1, 0)}, "bug", base_has=lambda _zone: False).name,
            "small",
        )

    def test_zone_of_roots_and_first_two_segments(self) -> None:
        rules = landing.tier_rules(SCRIPTS.parent)
        for path, zone in (
            ("celestina/src/glance.rs", "celestina/src/glance"),
            ("celestina/src/bar/clock.rs", "celestina/src/bar"),
            ("celestina/crates/celestina-ui/src/lib.rs", "celestina/crates/celestina-ui"),
            ("celestina-rs/crates/celestina-shell/src/x.rs", "celestina-rs/crates/celestina-shell"),
            ("celestina-style/icons/bar/wifi.svg", "celestina-style/icons"),
            ("celestina-style/fonts/inter.ttf", "celestina-style/fonts"),
            ("celestina-style/tokens.toml", "celestina-style/tokens.toml"),
            ("siderita/src/main.rs", "siderita/src"),
            ("celestina/Cargo.toml", "celestina/Cargo.toml"),
            ("celestina/tests/glance.rs", None),
            ("celestina/examples/fake.rs", None),
            ("celestina/README.md", None),
            ("docs/inventories/x.numstat.tsv", None),
        ):
            with self.subTest(path=path):
                self.assertEqual(landing.zone_of(path, rules), zone)

    def test_glob_match_segments_and_directories(self) -> None:
        for path, pattern, matches in (
            ("scripts/landing.py", "scripts/*.py", True),
            ("scripts/sub/landing.py", "scripts/*.py", False),
            ("celestina/scripts/smoke.sh", "**/smoke*.sh", True),
            ("smoke.sh", "**/smoke*.sh", True),
            ("a/b/c/build-production.sh", "**/*-production.sh", True),
            ("celestina/scripts/smoke/bar.sh", "celestina/scripts/", True),
            ("celestina/scriptsx/bar.sh", "celestina/scripts/", False),
            ("celestina/scripts", "celestina/scripts/", True),
            ("celestina/scripts/smoke/bar.sh", "**/scripts/smoke/", True),
            ("docs/evidence/x.md", "**/docs/evidence/**", True),
            ("celestina/docs/evidence/sub/x.png", "**/docs/evidence/**", True),
            ("celestina/docs/a/b/shot.png", "**/docs/**/*.png", True),
            ("celestina/docs/shot.png", "**/docs/**/*.png", True),
            ("celestina/shot.png", "**/docs/**/*.png", False),
            ("celestina/tests/lock_auth.rs", "celestina/tests/lock_*.rs", True),
            ("celestina/tests/unlock_auth.rs", "celestina/tests/lock_*.rs", False),
            ("AGENTS.md", "**/AGENTS.md", True),
            ("celestina/AGENTS.md", "**/AGENTS.md", True),
            ("celestina/NOTAGENTS.md", "**/AGENTS.md", False),
        ):
            with self.subTest(path=path, pattern=pattern):
                self.assertEqual(landing.glob_match(path, pattern), matches)

    def test_tier_rules_take_the_fixture_override_and_refuse_a_bad_file(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            tiers = Path(temporary) / "tiers.toml"
            tiers.write_text(FIXTURE_TIERS, encoding="utf-8")
            with mock.patch.dict(os.environ, {"LAND_UNIT_TIERS": str(tiers)}):
                self.assertEqual(landing.tier_rules(Path("/nonexistent")).zone_roots, ("app/src/*", "lib/src/*"))
                tiers.write_text('sensitive = ["a"]\n', encoding="utf-8")
                with self.assertRaises(landing.LandingError):
                    landing.tier_rules(Path("/nonexistent"))
                tiers.write_text(FIXTURE_TIERS.replace('"app/src/lock/"', "3"), encoding="utf-8")
                with self.assertRaises(landing.LandingError):
                    landing.tier_rules(Path("/nonexistent"))

    def test_rank_orders_the_tiers_and_an_unknown_one_is_critical(self) -> None:
        self.assertEqual(landing.TIERS, ("documents", "small", "medium", "large", "critical"))
        self.assertEqual(
            [landing.rank(name) for name in landing.TIERS], list(range(len(landing.TIERS)))
        )
        self.assertEqual(landing.rank("tiny"), landing.rank("critical"))
        self.assertEqual(landing.rank(""), landing.rank("critical"))

    def test_tier_rules_match_the_verification_standard(self) -> None:
        """Every path the standard's "Sensitive paths" names is a `sensitive` pattern, and back.

        Each backquoted token of the section is a path: a glob (`*` becomes a
        sample name), a directory (a trailing `/`, or a directory on disk: a
        file below it is the sample) or a file. A bare name in an item that
        says "any project", or after "any " or "a project's ", must also match
        inside a project. A token followed by "beside it" is resolved against
        the token before it. The paragraph that says "are not sensitive" must
        match no pattern. Back: each pattern matches some sample.
        """
        rules = landing.tier_rules(SCRIPTS.parent)
        text = (SCRIPTS.parent / "docs/standards/verification.md").read_text(encoding="utf-8")
        section = text.split("\n## Sensitive paths\n", 1)[1].split("\n## ", 1)[0]
        items = re.split(r"\n(?=- )|\n\n", section)
        sensitive: list[str] = []
        exempt: list[str] = []
        previous = ""
        for item in items:
            item = " ".join(item.split())
            for found in re.finditer(r"`([^`]+)`", item):
                token = found.group(1)
                before = item[: found.start()]
                if item[found.end() :].startswith(" beside it"):
                    head = previous.split("/")
                    first = token.split("/")[0]
                    cut = len(head) - 1 - head[::-1].index(first)
                    token = "/".join(head[:cut]) + "/" + token
                previous = token
                sample = token.replace("*", "x")
                if token.endswith("/") or (
                    "*" not in token and (SCRIPTS.parent / token).is_dir()
                ):
                    sample = sample.rstrip("/") + "/x"
                samples = [sample]
                if ("/" not in token and ("any project" in item or before.endswith("any "))) or (
                    before.endswith("a project's ")
                ):
                    samples.append(f"someproject/{sample}")
                (exempt if "are not sensitive" in item else sensitive).extend(samples)
        self.assertGreater(len(sensitive), 30)
        for sample in sensitive:
            with self.subTest(sample=sample):
                self.assertTrue(
                    any(landing.glob_match(sample, pattern) for pattern in rules.sensitive),
                    f"{sample} matches no sensitive pattern",
                )
        self.assertEqual(exempt, ["scripts/x-baseline.tsv"])
        for sample in exempt:
            self.assertFalse(any(landing.glob_match(sample, p) for p in rules.sensitive))
        for pattern in rules.sensitive:
            with self.subTest(pattern=pattern):
                self.assertTrue(
                    any(landing.glob_match(sample, pattern) for sample in sensitive),
                    f"{pattern} names no path of the standard",
                )

    def test_landing_section_writes_the_tier(self) -> None:
        section = landing.landing_section(
            "abc", "check", None, tier=landing.Tier("small", "bug, 3 lines, zone app/src/main")
        )
        self.assertIn("- **Tier:** small (bug, 3 lines, zone app/src/main)\n", section)
        self.assertNotIn("Tier", landing.landing_section("abc", "check", None))

    def test_land_state_keeps_the_tier_and_loads_older_states_without_it(self) -> None:
        state = landing.LandState(
            step="build_if_stale", branch="b", kind="bug", summary="s", project_id="app",
            unit="FX-A", attempts=0, tier="critical", tier_reason="--tier critical",
        )
        loaded = landing.LandState.load(state.dump())
        self.assertEqual((loaded.tier, loaded.tier_reason), ("critical", "--tier critical"))
        older = "".join(
            line for line in state.dump().splitlines(keepends=True)
            if not line.startswith(("tier = ", "tier_reason = "))
        )
        self.assertEqual(landing.LandState.load(older).tier, "")

    def test_smoke_phases_take_the_fixture_override(self) -> None:
        with mock.patch.dict(
            os.environ, {"LAND_UNIT_SMOKE_PHASES": "app:app/scripts/smoke.sh:app/scope"}
        ):
            self.assertEqual(
                landing.smoke_phases(), {"app": ("app/scripts/smoke.sh", "app/scope")}
            )
        with mock.patch.dict(os.environ, {}, clear=False):
            os.environ.pop("LAND_UNIT_SMOKE_PHASES", None)
            self.assertIn("celestina", landing.smoke_phases())

    def test_land_state_round_trip_outside_the_bmp(self) -> None:
        state = landing.LandState(
            step="seal",
            branch="unit/app/FX-A",
            kind="maintenance",
            summary="Ship the rocket \U0001F680 past DEL \x7f and caf\u00e9",
            project_id="app",
            unit="FX-A",
            attempts=0,
        )
        self.assertEqual(landing.LandState.load(state.dump()), state)

    def test_unbumped_files_restore_only_versions(self) -> None:
        history = "# history\napp\t0.1.0\tbaseline\tFX-0\tAdopt the fixture baseline\n"
        base = {
            "app/Cargo.toml": cargo_toml("0.1.0", 'serde = "1"\n'),
            "app/Cargo.lock": cargo_lock("0.1.0"),
            "docs/version-history.tsv": history,
        }
        branch = {
            "app/Cargo.toml": cargo_toml("0.1.1", 'serde = "1"\nsyn = "2"\n'),
            "app/Cargo.lock": cargo_lock("0.1.1", lock_package("syn", "2.0.0", "b" * 64)),
            "docs/version-history.tsv": history + "app\t0.1.1\tbug\tFX-A\tFix it\n",
        }

        def reader(files: dict[str, str]):
            return lambda path: files[path].encode("utf-8") if path in files else None

        rewrites = landing.unbumped_files(REGISTRY, REGISTRY, reader(base), reader(branch))
        self.assertEqual(
            rewrites,
            {
                "app/Cargo.toml": cargo_toml("0.1.0", 'serde = "1"\nsyn = "2"\n').encode(),
                "app/Cargo.lock": cargo_lock(
                    "0.1.0", lock_package("syn", "2.0.0", "b" * 64)
                ).encode(),
                "docs/version-history.tsv": history.encode(),
            },
        )
        # Dependency-only changes to a version source are the session's work.
        dependency_only = dict(branch)
        dependency_only["app/Cargo.toml"] = cargo_toml("0.1.0", 'serde = "1"\nsyn = "2"\n')
        dependency_only["app/Cargo.lock"] = base["app/Cargo.lock"]
        dependency_only["docs/version-history.tsv"] = history
        self.assertEqual(
            landing.unbumped_files(REGISTRY, REGISTRY, reader(base), reader(dependency_only)), {}
        )

    def test_unbumped_files_keep_a_new_owner_s_baseline(self) -> None:
        """A project the branch registers keeps its baseline row; bumps still drop."""
        history = "# history\napp\t0.1.0\tbaseline\tFX-0\tAdopt the fixture baseline\n"
        base = {
            "app/Cargo.toml": cargo_toml("0.1.0"),
            "app/Cargo.lock": cargo_lock("0.1.0"),
            "docs/version-history.tsv": history,
        }
        branch = dict(base)
        branch["docs/version-history.tsv"] = (
            history
            + "app\t0.1.1\tbug\tFX-A\tFix it\n"
            + "new\t0.1.0\tbaseline\tFX-A\tAdopt the new baseline\n"
        )
        branch_registry = tomllib.loads(
            REGISTRY_TOML
            + '\n[[projects]]\nid = "new"\ncommit_prefix = "new"\n'
            'version_source = { kind = "cargo-package", path = "new/Cargo.toml", package = "new" }\n'
        )

        def reader(files: dict[str, str]):
            return lambda path: files[path].encode("utf-8") if path in files else None

        self.assertEqual(
            landing.unbumped_files(REGISTRY, branch_registry, reader(base), reader(branch)),
            {
                "docs/version-history.tsv": (
                    history + "new\t0.1.0\tbaseline\tFX-A\tAdopt the new baseline\n"
                ).encode()
            },
        )
        # A renamed owner's id registered again keeps its new baseline row,
        # and the former owner's own baseline is not copied a second time.
        renamed = REGISTRY_TOML.replace(
            'id = "app"\ncommit_prefix = "app"\n',
            'id = "app-qt"\ncommit_prefix = "app-qt"\nhistory_owner = "app"\n',
        )
        reused = dict(base)
        reused["docs/version-history.tsv"] = (
            history + "app\t0.0.1\tbaseline\tFX-A\tAdopt the new app\n"
        )
        branch_registry = tomllib.loads(
            renamed
            + '\n[[projects]]\nid = "app"\ncommit_prefix = "app"\n'
            'version_source = { kind = "cargo-package", path = "new/Cargo.toml", package = "app" }\n'
        )
        self.assertEqual(
            landing.unbumped_files(REGISTRY, branch_registry, reader(base), reader(reused)),
            {},
        )

    def test_unbumped_files_follow_a_renamed_owner(self) -> None:
        """A renamed halted owner is unbumped at its new paths against the former's."""
        history = "# history\napp\t0.1.0\tbaseline\tFX-0\tAdopt the fixture baseline\n"
        base = {
            "app/Cargo.toml": cargo_toml("0.1.0", 'serde = "1"\n'),
            "app/Cargo.lock": cargo_lock("0.1.0"),
            "docs/version-history.tsv": history,
        }
        renamed = REGISTRY_TOML.replace(
            'id = "app"\ncommit_prefix = "app"\n',
            'id = "app-qt"\ncommit_prefix = "app-qt"\nhistory_owner = "app"\n'
            'halted = "2026-09-27"\n',
        ).replace("app/Cargo.toml", "app-qt/Cargo.toml").replace(
            "app/Cargo.lock", "app-qt/Cargo.lock"
        )
        self.assertNotEqual(renamed, REGISTRY_TOML)
        new_unversioned = '[[projects]]\nid = "app"\ncommit_prefix = "app"\nversioned = false\n'
        new_versioned = (
            '[[projects]]\nid = "app"\ncommit_prefix = "app"\n'
            'version_source = { kind = "cargo-package", path = "app/Cargo.toml", package = "app" }\n'
        )

        def reader(files: dict[str, str]):
            return lambda path: files[path].encode("utf-8") if path in files else None

        # (a) Moved with the version kept: nothing to rewrite, no error.
        moved = {
            "app-qt/Cargo.toml": cargo_toml("0.1.0", 'serde = "1"\n'),
            "app-qt/Cargo.lock": cargo_lock("0.1.0"),
            "docs/version-history.tsv": history,
        }
        branch_registry = tomllib.loads(renamed)
        self.assertEqual(
            landing.unbumped_files(REGISTRY, branch_registry, reader(base), reader(moved)), {}
        )
        # (b) Moved and bumped: the new paths return to the base version.
        bumped = dict(moved)
        bumped["app-qt/Cargo.toml"] = cargo_toml("0.1.1", 'serde = "1"\nsyn = "2"\n')
        bumped["app-qt/Cargo.lock"] = cargo_lock("0.1.1")
        self.assertEqual(
            landing.unbumped_files(REGISTRY, branch_registry, reader(base), reader(bumped)),
            {
                "app-qt/Cargo.toml": cargo_toml("0.1.0", 'serde = "1"\nsyn = "2"\n').encode(),
                "app-qt/Cargo.lock": cargo_lock("0.1.0").encode(),
            },
        )
        # (c) The old id re-registered as a new unversioned owner is ignored,
        # whatever the branch holds at the old paths.
        reused = dict(moved)
        reused["app/Cargo.toml"] = 'name = "app"\nversion = "0.0.1"\n'
        branch_registry = tomllib.loads(renamed + "\n" + new_unversioned)
        self.assertEqual(
            landing.unbumped_files(REGISTRY, branch_registry, reader(base), reader(reused)), {}
        )
        # (d) The old id re-registered as a new versioned owner has no base:
        # its version is the session's, even where the former owner's manifest
        # stood with the same package name.
        reused["app/Cargo.toml"] = cargo_toml("0.0.1")
        branch_registry = tomllib.loads(renamed + "\n" + new_versioned)
        self.assertEqual(
            landing.unbumped_files(REGISTRY, branch_registry, reader(base), reader(reused)), {}
        )
        # Read with main's registry alone, as before, the former owner's paths
        # would take the new project's manifest for the former's.
        self.assertEqual(
            landing.unbumped_files(REGISTRY, REGISTRY, reader(base), reader(reused)),
            {"app/Cargo.toml": cargo_toml("0.1.0").encode()},
        )

    def test_unbumped_files_read_a_listed_owner_by_main_s_sources(self) -> None:
        """A branch forked before an owner adopted a version still has its bump dropped."""
        base = {
            "app/Cargo.toml": cargo_toml("0.1.0"),
            "app/Cargo.lock": cargo_lock("0.1.0"),
        }
        bumped = {
            "app/Cargo.toml": cargo_toml("0.1.1"),
            "app/Cargo.lock": cargo_lock("0.1.1"),
        }
        stale = REGISTRY_TOML.replace(
            'version_source = { kind = "cargo-package", path = "app/Cargo.toml", package = "app" }\n'
            'version_mirrors = [{ kind = "cargo-lock", path = "app/Cargo.lock", package = "app" }]\n',
            "versioned = false\n",
        )
        self.assertNotEqual(stale, REGISTRY_TOML)

        def reader(files: dict[str, str]):
            return lambda path: files[path].encode("utf-8") if path in files else None

        expected = {
            "app/Cargo.toml": cargo_toml("0.1.0").encode(),
            "app/Cargo.lock": cargo_lock("0.1.0").encode(),
        }
        self.assertEqual(
            landing.unbumped_files(REGISTRY, tomllib.loads(stale), reader(base), reader(bumped)),
            expected,
        )
        self.assertEqual(
            landing.unbumped_files(REGISTRY, REGISTRY, reader(base), reader(bumped)), expected
        )


# The fixture's tier rules (LAND_UNIT_TIERS): its guards and registry are
# sensitive, `app/src/<x>` names a zone and `app/tests` adds none.
FIXTURE_TIERS = """sensitive = ["scripts/*.py", "scripts/*.sh", "docs/projects.toml", "app/src/lock/"]
documents = ["**/*.md", "**/docs/evidence/**", "**/docs/inventories/**", "**/*.numstat.tsv", "**/docs/**/*.png"]
uncounted = ["**/*.md", "**/Cargo.lock", "scripts/*-baseline.tsv"]
landing_written = ["docs/version-history.tsv"]
zone_roots = ["app/src/*", "lib/src/*"]
zoneless = ["app/tests/**"]
not_small = ["**/Cargo.lock"]
shared = ["app/src/shared/"]
security = ["app/src/lock/"]
blocking_phases = ["bar"]
full_smoke = ["**/smoke*.sh", "**/scripts/smoke/"]
"""


COPIED_SCRIPTS = (
    "project_registry.py",
    "repo_git.py",
    "documentation_contract.py",
    "version_contract.py",
    "version_tool.py",
    "production_artifact.py",
    "cargo_closure.py",
    "complete-production.py",
    "landing.py",
    "build_trees.py",
    "land-unit.py",
    # The prune step closes the landed unit's session worktree through it.
    "worktree.sh",
)
PYTHON_GUARDS = (
    "check-staged-units.py",
    "commit_scope.py",
    "check-language-contract.py",
    "test-version-contract.py",
)
SHELL_GUARDS = (
    "check-architecture-contract.sh",
    "check-documentation-contract.sh",
    "test-architecture-scanners.sh",
)
# The guards that run before the build, then the full chain after the seal;
# version_tool.py is the real tool, so it records nothing.
PRE_GUARD_ORDER = [
    "commit_scope.py",
    "check-language-contract.py",
    "check-architecture-contract.sh",
]
GUARD_ORDER = [
    "check-staged-units.py",
    "commit_scope.py",
    "check-architecture-contract.sh",
    "check-language-contract.py",
    "check-documentation-contract.sh",
]
HISTORY = (
    "# owner\tversion\tkind\tunit\tsummary\n"
    "app\t0.1.0\tbaseline\tFX-0\tAdopt the fixture baseline\n"
)
RATCHET = "# Fixture debt ratchet.\nlines\tapp/src/main.rs\t10\n"
INVENTORY = "app/docs/inventories/2026-09-25-fixture/FX-A.numstat.tsv"
EVIDENCE = "app/docs/evidence/2026-09-25-fx-a.md"
STATUS_LINE = "- **Focus:** fixture baseline\n"
RESUME_HINT = "resolve it, then run land-unit.py --continue"
SEALED_REMEDY = (
    "run land-unit.py --abort, fix the branch in its session worktree, and land it again"
)


def ratchet(value: int) -> str:
    return RATCHET.replace("\t10\n", f"\t{value}\n")


def described(result: subprocess.CompletedProcess[str]) -> str:
    return f"stdout:\n{result.stdout}\nstderr:\n{result.stderr}"


def load_production_fixture() -> types.ModuleType:
    """Import test-production-artifacts.py to reuse its fixture entry scripts."""
    path = SCRIPTS / "test-production-artifacts.py"
    spec = importlib.util.spec_from_file_location("production_artifact_fixture", path)
    if spec is None or spec.loader is None:
        raise ImportError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


PRODUCTION_FIXTURE = load_production_fixture()


def load_land_unit() -> types.ModuleType:
    """Import land-unit.py, whose name is not a module name."""
    path = SCRIPTS / "land-unit.py"
    spec = importlib.util.spec_from_file_location("land_unit", path)
    if spec is None or spec.loader is None:
        raise ImportError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    # Its dataclasses look their module up while they are defined.
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


LAND_UNIT = load_land_unit()


class BumpDetection(unittest.TestCase):
    def test_a_new_owner_s_baseline_is_not_a_bump(self) -> None:
        head = "--- a/docs/version-history.tsv\n+++ b/docs/version-history.tsv\n@@ -3,0 +4 @@\n"
        baseline = head + "+new\t0.1.0\tbaseline\tFX-A\tAdopt it\n"
        self.assertFalse(LAND_UNIT.adds_delivery_row(baseline))
        self.assertTrue(LAND_UNIT.adds_delivery_row(baseline + "+app\t0.1.1\tbug\tFX-A\tFix it\n"))
        self.assertFalse(LAND_UNIT.adds_delivery_row(""))


class LandUnitFiles(unittest.TestCase):
    def test_smoke_is_refused_with_continue_or_abort(self) -> None:
        for mode in ("--continue", "--abort"):
            with self.subTest(mode=mode), mock.patch("sys.stderr"):
                with self.assertRaises(SystemExit):
                    LAND_UNIT.parse_arguments([mode, "--smoke", "osd"])
        with mock.patch("sys.stderr"), self.assertRaises(SystemExit):
            LAND_UNIT.parse_arguments(["unit/app/FX-A", "--kind", "bug", "--smoke", ""])
        parsed = LAND_UNIT.parse_arguments(["unit/app/FX-A", "--kind", "bug", "--smoke", "osd"])
        self.assertEqual(parsed.smoke, "osd")

    def test_file_errors_name_the_path(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            blocker = Path(temporary) / "file"
            blocker.write_text("not a directory\n", encoding="utf-8")
            below = blocker / "child"
            operations = {
                "write": lambda: LAND_UNIT.write_file(below, b"bytes"),
                "read": lambda: LAND_UNIT.read_file(below),
                "remove": lambda: LAND_UNIT.remove_file(below),
                "directory": lambda: LAND_UNIT.make_directory(below / "inner"),
            }
            for name, operation in operations.items():
                with self.subTest(operation=name):
                    with self.assertRaises(LAND_UNIT.LandingError) as raised:
                        operation()
                    self.assertIn(str(below), str(raised.exception))
            LAND_UNIT.write_file(Path(temporary) / "text", "text\n")
            self.assertEqual(LAND_UNIT.read_file(Path(temporary) / "text"), b"text\n")
            LAND_UNIT.remove_file(Path(temporary) / "text")
            LAND_UNIT.remove_file(Path(temporary) / "text")
            self.assertFalse((Path(temporary) / "text").exists())


def python_guard(name: str) -> str:
    return f"""#!/usr/bin/env python3
\"\"\"Fixture double of {name}: record the call and its stdin, and pass unless told to fail.

LAND_FIXTURE_FAIL_AFTER_SEAL=1 limits the failure to a run with staged
changes, which only the guards after the seal see.
\"\"\"
import os
import subprocess
import sys

records = os.environ["LAND_FIXTURE_RECORDS"]
with open(os.path.join(records, ".guards-ran"), "a") as log:
    log.write("{name}\\n")
if not sys.stdin.isatty():
    with open(os.path.join(records, ".{name}-stdin"), "a", encoding="utf-8") as log:
        log.write(sys.stdin.read() + "\\n--\\n")
if os.environ.get("LAND_FIXTURE_FAIL_GUARD") == "{name}" and (
    os.environ.get("LAND_FIXTURE_FAIL_AFTER_SEAL") != "1"
    or subprocess.run(["git", "diff", "--cached", "--quiet"]).returncode != 0
):
    print("fixture guard {name} failed", file=sys.stderr)
    sys.exit(1)
"""


def shell_guard(name: str) -> str:
    return f"""#!/bin/sh
set -eu
# Fixture double of {name}: record the call and pass unless told to fail;
# LAND_FIXTURE_FAIL_AFTER_SEAL=1 limits the failure to a run with staged changes.
printf '%s\\n' '{name}' >> "$LAND_FIXTURE_RECORDS/.guards-ran"
if [ "${{LAND_FIXTURE_FAIL_GUARD:-}}" = '{name}' ]; then
    if [ "${{LAND_FIXTURE_FAIL_AFTER_SEAL:-}}" != 1 ] || ! git diff --cached --quiet; then
        printf '%s\\n' 'fixture guard {name} failed' >&2
        exit 1
    fi
fi
"""


def production_entry(project: str, phase: str) -> str:
    """A build or verify entry in the real entries' shape over the artifact runner."""
    command = "run-build" if phase == "build" else "run-verification"
    # The verify double writes the verify scope as the shell's entry does:
    # an unknown tier is critical, an empty phase list is the full smoke
    # except at small, where it is no smoke, and small with the session's check stamp
    # for these inputs skips clippy and the tests (recorded when they run).
    work = (
        f"mkdir -p {project}/target/release\n"
        f"printf '%s\\n' '{project} release' > {project}/target/release/{project}"
        if phase == "build"
        else f"""tier=${{CELESTINA_VERIFY_TIER:-critical}}
case $tier in small|medium|large|critical) ;; *) tier=critical ;; esac
smoke=${{CELESTINA_SMOKE_ONLY:-}}
if [ -z "$smoke" ]; then
    if [ "$tier" = small ]; then smoke=none; else smoke=full; fi
fi
lint=ran
if [ "$tier" = small ] && stamp=$(python3 scripts/production_artifact.py stamp {project} 2>/dev/null); then
    lint=$stamp
else
    printf '%s\\n' clippy test >> "$LAND_FIXTURE_RECORDS/.{project}-lint-ran"
fi
{{ printf 'dependent=%s\\n' "${{CELESTINA_VERIFY_DEPENDENT:-}}"; cat "${{CELESTINA_CHANGED_PATHS:-/dev/null}}"; }} \\
    > "$LAND_FIXTURE_RECORDS/.{project}-reach"
# The library's entry narrows its crates, as scripts/affected-crates.py notes them; twice is one.
if [ '{project}' = lib ] && [ -n "${{CELESTINA_CRATES_NOTE:-}}" ]; then
    printf '%s\\n' 'lib: -p lib' 'lib: -p lib' 'tools: --workspace' >> "$CELESTINA_CRATES_NOTE"
fi
rm -f {project}/target/release/smoke-scope
printf 'tier=%s\\nlint=%s\\nsmoke=%s\\n' "$tier" "$lint" "$smoke" > {project}/target/release/verify-scope"""
    )
    return f"""#!/bin/sh
set -eu
# Fixture double of {project}'s {phase}-production.sh: without arguments,
# record the run and delegate to the artifact runner, which calls back in
# internal mode.
suite_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$suite_root"
if [ "$#" -eq 0 ]; then
    printf '%s\\n' '{phase}' >> "$LAND_FIXTURE_RECORDS/.{project}-entries-ran"
    python3 scripts/production_artifact.py {command} {project}
    # LAND_FIXTURE_AFTER_ENTRY=<project>-<phase> changes a verification input
    # once the entry passed, so the artifact is stale when the landing checks.
    if [ "${{LAND_FIXTURE_AFTER_ENTRY:-}}" = '{project}-{phase}' ]; then
        printf '%s\\n' 'changed after the entry' >> {project}/tests/case.txt
    fi
    exit 0
fi
[ "$1" = --production-runner-internal ] || exit 64
[ "${{CELESTINA_PRODUCTION_RUNNER_PHASE:-}}" = {phase} ] || exit 64
{work}
"""


def recording_entry(project: str, phase: str) -> str:
    """A deploy or status entry that only records its run."""
    return f"""#!/bin/sh
set -eu
# Fixture double of {project}'s {phase}-production.sh: record the run, and fail
# once when LAND_FIXTURE_FAIL_ENTRY names this phase.
printf '%s\\n' '{phase}' >> "$LAND_FIXTURE_RECORDS/.{project}-entries-ran"
if [ "${{LAND_FIXTURE_FAIL_ENTRY:-}}" = '{phase}' ]; then
    printf '%s\\n' 'fixture {phase} failed' >&2
    exit 3
fi
"""


COMPLETE_ENTRY = """#!/bin/sh
set -eu
# Fixture double of complete-production.sh: build and verify through the real
# artifact runner with the fixture entries, and record that it ran.
printf '%s\\n' "$(git rev-parse HEAD)" >> "$LAND_FIXTURE_RECORDS/.builds-ran"
if [ "${LAND_FIXTURE_BUILD_BEHAVIOR:-success}" = hang ]; then
    sleep 60
fi
python3 scripts/production_artifact.py run-build app > /dev/null
python3 scripts/production_artifact.py run-verification app > /dev/null
"""

APP_BUILD_ENTRY = """#!/bin/sh
set -eu
# Fixture double of app's build-production.sh: without arguments, record the
# build the landing runs and delegate to the artifact runner, which calls back
# in internal mode to write the release artifact.
suite_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$suite_root"
if [ "$#" -eq 0 ]; then
    printf '%s\\n' "$(git rev-parse HEAD)" >> "$LAND_FIXTURE_RECORDS/.builds-ran"
    if [ "${LAND_FIXTURE_BUILD_BEHAVIOR:-success}" = hang ]; then
        sleep 60
    fi
    exec python3 scripts/production_artifact.py run-build app
fi
[ "$1" = --production-runner-internal ] || exit 64
[ "${CELESTINA_PRODUCTION_RUNNER_PHASE:-}" = build ] || exit 64
mkdir -p app/target/release
printf '%s\\n' 'app release' > app/target/release/app
"""

FIXTURE_GIT = """#!/bin/sh
# Fixture wrapper of git, selected through LAND_UNIT_GIT:
# - LAND_FIXTURE_STOP_AFTER=seal-write turns the seal's `git add --all` into a
#   Ctrl-C of the landing, after the inventory exists and before it is staged;
# - LAND_FIXTURE_STOP_AFTER=fast-forward turns the checkout of main that
#   follows the fast-forward into a Ctrl-C;
# - LAND_FIXTURE_PUSH=offline moves origin away before the push, as if the
#   network went down;
# - LAND_FIXTURE_PUSH=reports-failure pushes, then reports a failure;
# - LAND_FIXTURE_PUSH=local-commit commits on local main from elsewhere,
#   records that commit, then pushes.
if [ "${LAND_FIXTURE_STOP_AFTER:-}" = fast-forward ] \
    && [ "$*" = '--literal-pathspecs checkout --quiet main' ]; then
    kill -INT "$PPID"
    exit 130
fi
for argument in "$@"; do
    case "$argument:${LAND_FIXTURE_STOP_AFTER:-}:${LAND_FIXTURE_PUSH:-}" in
        --all:seal-write:*)
            kill -INT "$PPID"
            exit 130
            ;;
        push::offline)
            mv "$LAND_FIXTURE_ORIGIN" "$LAND_FIXTURE_ORIGIN.away"
            ;;
        push::reports-failure)
            git "$@" || exit
            printf '%s\\n' 'fatal: the remote end hung up unexpectedly' >&2
            exit 128
            ;;
        push::local-commit)
            tree=$(git rev-parse 'refs/heads/main^{tree}')
            local=$(git commit-tree "$tree" -p refs/heads/main -m 'Local work')
            git update-ref refs/heads/main "$local"
            printf '%s\\n' "$local" > "$LAND_FIXTURE_RECORDS/local-commit"
            ;;
    esac
done
exec git "$@"
"""


FOLLOWUP_LAUNCH = """#!/bin/sh
# Fixture launcher of the follow-up verification (CELESTINA_FOLLOWUP_LAUNCH):
# record the command and the order after the deploy entries, run nothing.
printf '%s\\n' followup >> "$LAND_FIXTURE_RECORDS/.app-entries-ran"
printf '%s\\n' "$*" >> "$LAND_FIXTURE_RECORDS/.followup-launches"
"""


def repository_hook(name: str) -> str:
    return f"""#!/bin/sh
set -eu
# Fixture repository hook {name}: record the run and pass unless told to fail.
printf '%s\\n' '{name}' >> "$LAND_FIXTURE_RECORDS/.hooks-ran"
# LAND_FIXTURE_SESSION_COMMIT=<branch>: the session commits on <branch> while
# the landing seals, after unbump took its snapshot; the commit keeps the tree,
# so the session worktree stays clean.
if [ '{name}' = pre-commit ] && [ -n "${{LAND_FIXTURE_SESSION_COMMIT:-}}" ]; then
    branch=refs/heads/$LAND_FIXTURE_SESSION_COMMIT
    late=$(git commit-tree "$branch^{{tree}}" -p "$branch" -m 'Late session work')
    git update-ref "$branch" "$late"
    printf '%s\\n' "$late" > "$LAND_FIXTURE_RECORDS/session-commit"
fi
if [ "${{LAND_FIXTURE_FAIL_HOOK:-}}" = '{name}' ]; then
    printf '%s\\n' 'fixture hook {name} failed' >&2
    exit 1
fi
"""


FAKE_CARGO = """#!/bin/sh
set -eu
# Fixture double of cargo: record the call; fail like an offline resolver when
# LAND_FIXTURE_CARGO_OFFLINE_FAILS=1, and like cargo on a manifest that still
# holds conflict markers; with LAND_FIXTURE_CARGO_LOCK, write that file's bytes
# as the resolved Cargo.lock.
printf '%s\\n' "$*" >> "$LAND_FIXTURE_RECORDS/cargo-calls"
if [ "${LAND_FIXTURE_CARGO_OFFLINE_FAILS:-0}" = 1 ]; then
    printf '%s\\n' 'error: no matching package found; the network is needed' >&2
    exit 101
fi
if grep -q '^<<<<<<<' Cargo.toml 2>/dev/null; then
    printf '%s\\n' 'error: failed to parse manifest' >&2
    exit 101
fi
if [ -n "${LAND_FIXTURE_CARGO_LOCK:-}" ]; then
    cat "$LAND_FIXTURE_CARGO_LOCK" > Cargo.lock
fi
printf '%s\\n' '{}'
"""


def pre_receive_hook(
    counter: Path, accept_after: int | None, racer_file: str | None = None
) -> str:
    """A hook that counts pushes, and moves main before each rejection.

    A rejected landing push means another landing won the race, so the double
    advances main by one commit whenever it rejects: an empty one, or one that
    adds `racer_file`, as when another clone landed the same unit.
    """
    accept = "false" if accept_after is None else f'[ "$count" -gt {accept_after} ]'
    if racer_file is None:
        tree = "tree=$(git rev-parse 'refs/heads/main^{tree}')"
    else:
        tree = f"""export GIT_INDEX_FILE="$(mktemp -d)/index"
git read-tree refs/heads/main
blob=$(printf '%s\\n' '# landed elsewhere' | git hash-object -w --stdin)
git update-index --add --cacheinfo "100644,$blob,{racer_file}"
tree=$(git write-tree)"""
    return f"""#!/bin/sh
set -eu
count=$(( $(cat '{counter}' 2>/dev/null || printf 0) + 1 ))
printf '%s\\n' "$count" > '{counter}'
if {accept}; then
    exit 0
fi
unset GIT_QUARANTINE_PATH GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES
export GIT_AUTHOR_NAME=Racer GIT_AUTHOR_EMAIL=racer@example.invalid
export GIT_COMMITTER_NAME=Racer GIT_COMMITTER_EMAIL=racer@example.invalid
{tree}
racer=$(git commit-tree "$tree" -p refs/heads/main -m "Race $count")
git update-ref refs/heads/main "$racer"
printf '%s\\n' 'fixture: main moved; push rejected' >&2
exit 1
"""


class LandUnitFixture(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.top = Path(self.temporary.name)
        self.origin = self.top / "origin.git"
        self.repo = self.top / "repo"
        self.worktrees = self.top / "repo.worktrees"
        self.landing_dir = self.worktrees / ".landing"
        self.records = self.top / "records"
        self.bin = self.top / "bin"
        for directory in (self.records, self.bin):
            directory.mkdir()
        cargo = self.bin / "cargo"
        cargo.write_text(FAKE_CARGO, encoding="utf-8")
        cargo.chmod(0o755)
        self.fixture_git = self.bin / "fixture-git"
        self.fixture_git.write_text(FIXTURE_GIT, encoding="utf-8")
        self.fixture_git.chmod(0o755)
        hooks = self.top / "hooks"
        hooks.mkdir()
        for name in ("pre-commit", "commit-msg"):
            (hooks / name).write_text(repository_hook(name), encoding="utf-8")
            (hooks / name).chmod(0o755)
        tiers = self.top / "landing-tiers.toml"
        tiers.write_text(FIXTURE_TIERS, encoding="utf-8")
        self.followup = self.top / "followup"
        launcher = self.bin / "followup-launch"
        launcher.write_text(FOLLOWUP_LAUNCH, encoding="utf-8")
        launcher.chmod(0o755)
        self.environment = dict(os.environ)
        self.environment.update(
            {
                "LAND_UNIT_TIERS": str(tiers),
                "LAND_FIXTURE_RECORDS": str(self.records),
                "LAND_FIXTURE_ORIGIN": str(self.origin),
                "LAND_UNIT_CARGO": str(cargo),
                # The verify double asks for the session's check stamp here,
                # never in the author's store.
                "CELESTINA_CHECK_STAMPS": str(self.top / "check-stamps"),
                "PATH": f"{self.bin}{os.pathsep}{os.environ.get('PATH', '')}",
                "PYTHONDONTWRITEBYTECODE": "1",
                # A fixture never asks GitHub for the state of main.
                "LAND_UNIT_CI_STATUS": "off",
                "GIT_EDITOR": "true",
                # The follow-up verification's state stays in the fixture, and
                # its launch only records itself: never systemd-run.
                "CELESTINA_FOLLOWUP_DIR": str(self.followup),
                "CELESTINA_FOLLOWUP_LAUNCH": str(launcher),
            }
        )

        self.git(self.top, "init", "--quiet", "--bare", "--initial-branch=main", str(self.origin))
        self.git(self.top, "clone", "--quiet", str(self.origin), str(self.repo))
        self.configure(self.repo)
        # Hooks are repository configuration, so the session worktrees and the
        # landing worktree share them, as in the real clone.
        self.git(self.repo, "config", "core.hooksPath", str(hooks))
        self.git(self.repo, "checkout", "--quiet", "-b", "main")
        self.write_tree(self.repo)
        self.git(self.repo, "add", "--all")
        self.git(self.repo, "commit", "--quiet", "-m", "Establish the fixture")
        self.git(self.repo, "push", "--quiet", "--set-upstream", "origin", "main")
        (self.repo / "app/target/release").mkdir(parents=True)
        (self.repo / "app/target/release/app").write_bytes(b"fixture release\n")

    def tearDown(self) -> None:
        self.temporary.cleanup()

    # Repository construction.

    def git(self, cwd: Path, *args: str, check: bool = True) -> str:
        result = subprocess.run(
            ["git", *args],
            cwd=cwd,
            check=False,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=self.environment,
        )
        if check and result.returncode != 0:
            self.fail(f"git {' '.join(args)} failed:\n{result.stderr}")
        return result.stdout

    def configure(self, clone: Path) -> None:
        self.git(clone, "config", "user.name", "Landing Fixture")
        self.git(clone, "config", "user.email", "fixture@example.invalid")

    def write(self, root: Path, relative: str, text: str, mode: int | None = None) -> None:
        path = root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        if mode is not None:
            path.chmod(mode)

    def write_tree(self, root: Path) -> None:
        self.write(root, ".gitignore", "target/\n/.fixture-*\n__pycache__/\n")
        self.write(root, "docs/projects.toml", REGISTRY_TOML)
        self.write(root, "docs/version-history.tsv", HISTORY)
        self.write(root, "docs/notes.md", "# Notes\n\nSuite notes.\n")
        self.write(root, "ws/Cargo.lock", "version = 4\n")
        (root / "scripts").mkdir()
        for name in COPIED_SCRIPTS:
            shutil.copy2(SCRIPTS / name, root / "scripts" / name)
        for name in PYTHON_GUARDS:
            self.write(root, f"scripts/{name}", python_guard(name), 0o755)
        for name in SHELL_GUARDS:
            self.write(root, f"scripts/{name}", shell_guard(name), 0o755)
        self.write(root, "scripts/architecture-baseline.tsv", RATCHET)
        self.write(root, "app/Cargo.toml", cargo_toml("0.1.0"))
        self.write(root, "app/Cargo.lock", cargo_lock("0.1.0"))
        self.write(root, "app/src/main.rs", "fn main() {}\n")
        self.write(root, "app/tests/case.txt", "case\n")
        self.write(root, "app/STATUS.md", f"# App status\n\n{STATUS_LINE}")
        self.write(root, "app/docs/evidence/README.md", "# Evidence\n")
        self.write(root, PLAN, plan_text(ledger_row("FX-A", "planned")))
        (root / "app/scripts").mkdir(parents=True)
        self.write(root, "app/scripts/build-production.sh", APP_BUILD_ENTRY, 0o755)
        self.write(root, "app/scripts/verify-production.sh", production_entry("app", "verify"), 0o755)
        self.write(root, "app/scripts/complete-production.sh", COMPLETE_ENTRY, 0o755)
        self.write(
            root,
            "app/scripts/smoke.sh",
            '#!/bin/sh\n[ "$1" = --list ] && printf \'%s\\n\' osd bar overview\n',
            0o755,
        )
        for phase, claim in (
            ("osd", "app/src/osd/"),
            ("bar", "app/src/bar/ app/src/pieces/"),
            ("overview", "app/src/overview/"),
        ):
            self.write(
                root,
                f"app/scripts/smoke/{phase}.sh",
                f"#!/bin/sh\nset -eu\n\n# Smoke phase `{phase}`.\n# smoke-paths: {claim}\n",
                0o755,
            )
        for phase in ("deploy", "status"):
            self.write(root, f"app/scripts/{phase}-production.sh", recording_entry("app", phase), 0o755)
        self.write(root, "lib/src/lib.rs", "pub fn lib() {}\n")
        self.write(root, "lib/docs/evidence/README.md", "# Evidence\n")
        for phase in ("build", "verify"):
            self.write(root, f"lib/scripts/{phase}-production.sh", production_entry("lib", phase), 0o755)
        self.write(root, "lib/scripts/status-production.sh", "#!/bin/sh\n# status\n", 0o755)

    # Sessions and other landings.

    def open_branch(self, unit: str, project: str = "app") -> Path:
        worktree = self.worktrees / f"{project}-{unit}"
        self.git(self.repo, "fetch", "--quiet", "origin", "main")
        self.git(
            self.repo,
            "worktree",
            "add",
            "--quiet",
            "-b",
            f"unit/{project}/{unit}",
            str(worktree),
            "origin/main",
        )
        return worktree

    def commit_all(self, root: Path, message: str) -> None:
        self.git(root, "add", "--all")
        self.git(root, "commit", "--quiet", "-m", message)

    def set_ratchet(self, root: Path, value: int) -> None:
        self.write(root, "scripts/architecture-baseline.tsv", ratchet(value))

    def write_unit(
        self,
        worktree: Path,
        unit: str,
        *,
        bump: bool = False,
        touch_ratchet: int | None = None,
        edit_status: bool = False,
        touch_source: bool = True,
    ) -> None:
        evidence = f"app/docs/evidence/2026-09-25-{unit.lower()}.md"
        if touch_source:
            with (worktree / "app/src/main.rs").open("a", encoding="utf-8") as source:
                source.write(f"// {unit}\n")
        plan = (worktree / PLAN).read_text(encoding="utf-8")
        self.write(
            worktree,
            PLAN,
            plan.replace(
                ledger_row(unit, "planned"),
                ledger_row(
                    unit, "active", evidence=f"[evidence](../../evidence/{Path(evidence).name})"
                ),
            ),
        )
        self.write(
            worktree,
            evidence,
            f"# Evidence: {unit}\n\n- **Date:** 2026-09-25\n\n## Result\n\nThe unit works.\n",
        )
        if touch_ratchet is not None:
            self.set_ratchet(worktree, touch_ratchet)
        if edit_status:
            status = (worktree / "app/STATUS.md").read_text(encoding="utf-8")
            focus = status.replace(STATUS_LINE, f"- **Focus:** {unit}\n")
            self.write(worktree, "app/STATUS.md", focus)
        if bump:
            self.write(worktree, "app/Cargo.toml", cargo_toml("0.1.1"))
            self.write(worktree, "app/Cargo.lock", cargo_lock("0.1.1"))
            with (worktree / "docs/version-history.tsv").open("a", encoding="utf-8") as history:
                history.write(f"app\t0.1.1\tbug\t{unit}\tChange {unit}\n")
        self.commit_all(worktree, f"Work on {unit}")

    def advance_main(self, change, message: str) -> str:
        """Land `change(clone)` on origin/main from another clone; return the new main."""
        other = self.top / "other"
        if not other.exists():
            self.git(self.top, "clone", "--quiet", str(self.origin), str(other))
            self.configure(other)
        self.git(other, "pull", "--quiet", "--ff-only", "origin", "main")
        change(other)
        self.commit_all(other, message)
        self.git(other, "push", "--quiet", "origin", "main")
        return self.git(other, "rev-parse", "HEAD").strip()

    def build_main(self) -> None:
        """Build and verify the artifact of repo/'s current tree, then forget it ran."""
        result = subprocess.run(
            ["sh", "app/scripts/complete-production.sh"],
            cwd=self.repo,
            check=False,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=self.environment,
        )
        self.assertEqual(result.returncode, 0, msg=result.stderr)
        (self.records / ".builds-ran").unlink()

    def land(self, *arguments: str, **environment: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [sys.executable, str(self.repo / "scripts/land-unit.py"), *arguments],
            cwd=self.repo,
            check=False,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env={**self.environment, **environment},
        )

    # Observations.

    def forget_hooks(self) -> None:
        """Drop the hook runs of the session's own commits."""
        (self.records / ".hooks-ran").unlink(missing_ok=True)

    def records_of(self, name: str) -> list[str]:
        path = self.records / name
        return path.read_text(encoding="utf-8").splitlines() if path.exists() else []

    def origin_main(self) -> str:
        return self.git(self.origin, "rev-parse", "refs/heads/main").strip()

    def show_main(self, path: str) -> str:
        return self.git(self.origin, "show", f"refs/heads/main:{path}")

    def assert_landed(self, result: subprocess.CompletedProcess[str], before: str) -> str:
        self.assertEqual(result.returncode, 0, msg=described(result))
        head = self.origin_main()
        self.assertEqual(self.git(self.origin, "rev-parse", f"{head}^").strip(), before)
        self.assertEqual(self.git(self.repo, "rev-parse", "HEAD").strip(), head)
        self.assertEqual(self.git(self.repo, "symbolic-ref", "--short", "HEAD").strip(), "main")
        self.assertFalse(self.landing_dir.exists())
        return head

    def assert_not_landed(self, result: subprocess.CompletedProcess[str], before: str) -> None:
        self.assertEqual(result.returncode, 1, msg=described(result))
        self.assertEqual(self.origin_main(), before)

    def test_fast_forward_landing(self) -> None:
        before = self.origin_main()
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        self.forget_hooks()

        result = self.land("unit/app/FX-A", "--kind", "bug")
        head = self.assert_landed(result, before)

        # One sealed commit through the hooks; the landing worktree's temporary
        # commits and the rebase run none.
        self.assertEqual(self.records_of(".hooks-ran"), ["pre-commit", "commit-msg"])
        subject = self.git(self.origin, "log", "-1", "--format=%s", head).strip()
        self.assertEqual(subject, "app-bug: Change FX-A")
        inventory = self.show_main(INVENTORY)
        self.assertIn(f"Base revision\t{before}\n", inventory)
        self.assertEqual(self.git(self.origin, "rev-parse", f"{head}^").strip(), before)
        numstat = [
            line.split("\t")
            for line in self.git(self.origin, "show", "--numstat", "--format=", head).splitlines()
            if line
        ]
        expected = (
            f"{len(numstat)} files, +{sum(int(cells[0]) for cells in numstat)}"
            f"/-{sum(int(cells[1]) for cells in numstat)}"
        )
        plan = self.show_main(PLAN)
        self.assertIn(
            "| FX-A | `app:` | done "
            "| [inventory](../../inventories/2026-09-25-fixture/FX-A.numstat.tsv) "
            f"| {expected} | Change FX-A "
            "| [evidence](../../evidence/2026-09-25-fx-a.md) | None |\n",
            plan,
        )
        table = inventory.split("added\tdeleted\tcontent\tpath\n", 1)[1]
        inventory_paths = {line.split("\t")[3] for line in table.splitlines()}
        self.assertEqual(inventory_paths, {cells[2] for cells in numstat})
        evidence = self.show_main(EVIDENCE)
        landing_section = evidence[evidence.index("\n## Landing\n") :]
        self.assertIn(f"- **Base revision:** `{before}`\n", landing_section)
        self.assertRegex(
            landing_section,
            r"- \*\*Build:\*\* app build: build-production\.sh exit 0, verify-production\.sh "
            r"exit 0, \d+ s, manifest "
            r"source_fingerprint sha256:[0-9a-f]{64}, verification_fingerprint sha256:[0-9a-f]{64}"
            r"\n- \*\*Deploy:\*\* after the push: app: deploy-production\.sh, status-production\.sh\n$",
        )
        self.assertIn('version = "0.1.1"', self.show_main("app/Cargo.toml"))
        self.assertEqual(
            self.show_main("docs/version-history.tsv"),
            HISTORY + "app\t0.1.1\tbug\tFX-A\tChange FX-A\n",
        )
        self.assertEqual(self.records_of(".guards-ran"), PRE_GUARD_ORDER + GUARD_ORDER)
        self.assertEqual(len(self.records_of(".builds-ran")), 1)
        self.assertEqual(self.records_of(".lib-entries-ran"), [])
        # The build and verify entries ran before the seal, the deploy and
        # status entries only after the push (TOOL-8).
        self.assertEqual(self.records_of(".app-entries-ran"), ["verify", "deploy", "status"])


    def test_other_product_advanced_needs_no_build(self) -> None:
        worktree = self.open_branch("FX-A")
        # Not only documents, or the documents tier would skip the check.
        self.write_note(worktree, "FX-A")
        self.write_unit(worktree, "FX-A", touch_source=False)
        self.build_main()
        before = self.advance_main(
            lambda clone: self.write(clone, "docs/notes.md", "# Notes\n\nAnother unit.\n"),
            "suite-maintenance: Change the suite notes",
        )

        result = self.land("unit/app/FX-A", "--kind", "maintenance")
        head = self.assert_landed(result, before)

        self.assertEqual(
            self.git(self.origin, "log", "-1", "--format=%s", head).strip(),
            "app-maintenance: Change FX-A",
        )
        self.assertEqual(self.records_of(".builds-ran"), [])
        self.assertEqual(self.show_main("app/Cargo.toml"), cargo_toml("0.1.0"))
        evidence = self.show_main(EVIDENCE)
        self.assertIn(
            "- **Check:** `production_artifact.py check app --require-verified` exit 0", evidence
        )
        self.assertIn("- **Build:** artifact current; no build\n", evidence)
        # A current artifact may never have been installed, so the owner is
        # deployed after the push all the same.
        self.assertTrue(
            evidence.endswith(
                "- **Deploy:** after the push: app: deploy-production.sh, status-production.sh\n"
            )
        )
        self.assertEqual(self.records_of(".app-entries-ran"), ["deploy", "status"])

    def test_same_product_advanced_rebumps_and_merges(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A", touch_ratchet=8)
        fx_z = ledger_row(
            "FX-Z",
            "done",
            files="[inventory](../../inventories/2026-09-25-fixture/FX-Z.numstat.tsv)",
            diffstat="5 files, +9/-3",
            evidence="[evidence](../../evidence/2026-09-25-fx-z.md)",
        )
        fx_z_history = "app\t0.1.1\tbug\tFX-Z\tChange FX-Z\n"

        def land_fx_z(clone: Path) -> None:
            self.write(clone, "app/Cargo.toml", cargo_toml("0.1.1"))
            self.write(clone, "app/Cargo.lock", cargo_lock("0.1.1"))
            self.write(clone, "docs/version-history.tsv", HISTORY + fx_z_history)
            self.set_ratchet(clone, 9)
            plan = (clone / PLAN).read_text(encoding="utf-8")
            planned = ledger_row("FX-A", "planned")
            self.write(clone, PLAN, plan.replace(planned, planned + fx_z))

        before = self.advance_main(land_fx_z, "app-bug: Change FX-Z")
        result = self.land("unit/app/FX-A", "--kind", "bug")
        self.assert_landed(result, before)

        self.assertEqual(self.show_main("app/Cargo.toml"), cargo_toml("0.1.2"))
        self.assertEqual(
            self.show_main("docs/version-history.tsv"),
            HISTORY + fx_z_history + "app\t0.1.2\tbug\tFX-A\tChange FX-A\n",
        )
        self.assertEqual(self.show_main("scripts/architecture-baseline.tsv"), ratchet(8))
        # A unit that changes scripts/ runs the registry-coupled fixture tests
        # before anything is built (TOOL-13).
        self.assertEqual(
            self.records_of(".guards-ran")[: len(PRE_GUARD_ORDER) + 2],
            PRE_GUARD_ORDER + ["test-architecture-scanners.sh", "test-version-contract.py"],
        )
        plan = self.show_main(PLAN)
        self.assertIn(fx_z, plan)
        self.assertIn("| FX-A | `app:` | done | [inventory](", plan)
        self.assertLess(plan.index("| FX-A |"), plan.index("| FX-Z |"))
        self.assertEqual(len(self.records_of(".builds-ran")), 1)

    def test_branch_bump_is_stripped_and_warned(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A", bump=True)
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug")
        self.assert_landed(result, before)

        self.assertIn("the session bumped", result.stderr)
        self.assertEqual(self.show_main("app/Cargo.toml"), cargo_toml("0.1.1"))
        self.assertEqual(self.show_main("app/Cargo.lock"), cargo_lock("0.1.1"))
        self.assertEqual(
            self.show_main("docs/version-history.tsv"),
            HISTORY + "app\t0.1.1\tbug\tFX-A\tChange FX-A\n",
        )
        self.assertEqual(len(self.records_of(".builds-ran")), 1)

    def test_plan_archived_on_main_stops(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        archived = PLAN.replace("/active/", "/archive/")

        def archive(clone: Path) -> None:
            (clone / archived).parent.mkdir(parents=True)
            (clone / PLAN).rename(clone / archived)

        before = self.advance_main(archive, "app-maintenance: Archive the fixture plan")
        result = self.land("unit/app/FX-A", "--kind", "bug")

        self.assert_not_landed(result, before)
        self.assertIn(f"stopped at rebase: {PLAN} is no longer an active plan", result.stderr)
        self.assertTrue((self.landing_dir / ".land-state.toml").is_file())
        self.assertEqual(self.records_of(".builds-ran"), [])

    def test_prose_conflict_stops_and_continue_lands(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A", edit_status=True)
        before = self.advance_main(
            lambda clone: self.write(
                clone, "app/STATUS.md", f"# App status\n\n- **Focus:** another unit\n"
            ),
            "app-maintenance: Record another focus",
        )

        stopped = self.land("unit/app/FX-A", "--kind", "bug")
        self.assert_not_landed(stopped, before)
        self.assertIn("stopped at rebase: conflict in app/STATUS.md", stopped.stderr)
        self.assertTrue((self.landing_dir / ".land-state.toml").is_file())
        self.assertEqual(self.git(self.repo, "symbolic-ref", "--short", "HEAD").strip(), "main")

        resolved = "# App status\n\n- **Focus:** FX-A after another unit\n"
        self.write(self.landing_dir, "app/STATUS.md", resolved)
        self.git(self.landing_dir, "add", "app/STATUS.md")
        self.git(self.landing_dir, "rebase", "--continue")
        result = self.land("--continue")

        head = self.assert_landed(result, before)
        self.assertEqual(self.git(self.origin, "rev-parse", f"{head}^").strip(), before)
        self.assertEqual(self.show_main("app/STATUS.md"), resolved)
        self.assertIn(f"Base revision\t{before}\n", self.show_main(INVENTORY))
        self.assertEqual(len(self.records_of(".builds-ran")), 1)

    def test_lockfile_needing_network_stops(self) -> None:
        worktree = self.open_branch("FX-A")
        branch_lock = cargo_lock("0.1.0", lock_package("newdep", "0.3.0", "d" * 64))
        main_lock = cargo_lock("0.1.0", lock_package("otherdep", "1.0.0", "e" * 64))
        self.write(worktree, "app/Cargo.lock", branch_lock)
        self.write_unit(worktree, "FX-A")
        before = self.advance_main(
            lambda clone: self.write(clone, "app/Cargo.lock", main_lock),
            "app-maintenance: Lock another dependency",
        )

        result = self.land(
            "unit/app/FX-A", "--kind", "maintenance", LAND_FIXTURE_CARGO_OFFLINE_FAILS="1"
        )

        self.assert_not_landed(result, before)
        self.assertIn(
            "stopped at rebase: app/Cargo.lock: `cargo metadata --offline` failed", result.stderr
        )
        self.assertEqual(self.records_of("cargo-calls"), ["metadata --offline --format-version 1"])
        self.assertEqual(self.records_of(".builds-ran"), [])
        self.assertIn(
            f"`git add` app/Cargo.lock in {self.landing_dir}, then run land-unit.py --continue",
            result.stderr,
        )

    def install_pre_receive(self, accept_after: int | None, racer_file: str | None = None) -> Path:
        counter = self.top / "pushes"
        self.write(
            self.origin,
            "hooks/pre-receive",
            pre_receive_hook(counter, accept_after, racer_file),
            0o755,
        )
        return counter

    def test_push_rejected_retries_then_stops(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        counter = self.install_pre_receive(accept_after=1)

        result = self.land("unit/app/FX-A", "--kind", "bug")

        racer = self.git(self.origin, "rev-parse", "refs/heads/main^").strip()
        head = self.assert_landed(result, racer)
        self.assertEqual(counter.read_text(encoding="utf-8"), "2\n")
        self.assertEqual(self.git(self.origin, "log", "-1", "--format=%s", racer).strip(), "Race 1")
        self.assertEqual(self.git(self.origin, "rev-parse", f"{racer}^").strip(), before)
        self.assertIn(f"Base revision\t{racer}\n", self.show_main(INVENTORY))
        self.assertEqual(self.show_main("app/Cargo.toml"), cargo_toml("0.1.1"))
        # The racer did not move the product's inputs, so the retry reuses the
        # artifact the first attempt built, and still deploys it once the push
        # lands: the lost attempt installed nothing.
        self.assertEqual(len(self.records_of(".builds-ran")), 1)
        self.assertEqual(self.records_of(".app-entries-ran"), ["verify", "deploy", "status"])

        # A fresh fixture where every push loses the race.
        self.tearDown()
        self.setUp()
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        counter = self.install_pre_receive(accept_after=None)

        result = self.land("unit/app/FX-A", "--kind", "bug")

        self.assertEqual(result.returncode, 1, msg=result.stderr)
        self.assertIn("stopped at push: the push was rejected", result.stderr)
        self.assertEqual(counter.read_text(encoding="utf-8"), "4\n")
        self.assertEqual(len(self.records_of(".builds-ran")), 1)
        # No push landed, so nothing was installed.
        self.assertEqual(self.records_of(".app-entries-ran"), ["verify"])
        self.assertEqual(
            self.git(self.repo, "rev-parse", "HEAD").strip(), self.origin_main()
        )
        self.assertEqual(self.git(self.repo, "symbolic-ref", "--short", "HEAD").strip(), "main")
        self.assertTrue((self.landing_dir / ".land-state.toml").is_file())

    def test_push_offline_keeps_main_and_resumes(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        away = self.top / "origin.git.away"
        offline = {"LAND_UNIT_GIT": str(self.fixture_git), "LAND_FIXTURE_PUSH": "offline"}

        def assert_stopped_with_main_kept(result: subprocess.CompletedProcess[str]) -> None:
            self.assertEqual(result.returncode, 1, msg=described(result))
            self.assertIn(
                "stopped at push: the push failed and origin cannot be fetched", result.stderr
            )
            self.assertEqual(self.git(self.repo, "rev-parse", "refs/heads/main").strip(), before)
            self.assertEqual(self.git(self.repo, "symbolic-ref", "--short", "HEAD").strip(), "main")
            self.assertEqual(self.git(self.repo, "status", "--porcelain"), "")
            state = (self.landing_dir / ".land-state.toml").read_text(encoding="utf-8")
            self.assertIn('step = "commit_and_push"', state)

        assert_stopped_with_main_kept(self.land("unit/app/FX-A", "--kind", "bug", **offline))
        self.assertEqual(self.records_of(".app-entries-ran"), ["verify"])
        aborted = self.land("--abort")
        self.assertEqual(aborted.returncode, 0, msg=described(aborted))
        self.assertEqual(self.git(self.repo, "rev-parse", "refs/heads/main").strip(), before)
        self.assertEqual(self.git(self.repo, "status", "--porcelain", "--untracked-files=all"), "")
        self.assertFalse(self.landing_dir.exists())

        away.rename(self.origin)
        self.forget_hooks()
        assert_stopped_with_main_kept(self.land("unit/app/FX-A", "--kind", "bug", **offline))
        away.rename(self.origin)
        result = self.land("--continue")

        head = self.assert_landed(result, before)
        self.assertEqual(
            self.git(self.origin, "log", "-1", "--format=%s", head).strip(), "app-bug: Change FX-A"
        )
        # The resumed run pushed the commit sealed before the outage.
        self.assertEqual(self.records_of(".hooks-ran"), ["pre-commit", "commit-msg"])
        # The artifact built before the abort is current for the relanding, and
        # the deploy follows the push that finally landed it.
        self.assertEqual(self.records_of(".app-entries-ran"), ["verify", "deploy", "status"])

    def test_abort_before_the_push_then_reland_deploys(self) -> None:
        # The reviewer's probe: the first landing built and verified, lost its
        # push and was aborted; the relanding finds the artifact current and
        # must still install it.
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        away = self.top / "origin.git.away"
        offline = {"LAND_UNIT_GIT": str(self.fixture_git), "LAND_FIXTURE_PUSH": "offline"}
        first = self.land("unit/app/FX-A", "--kind", "bug", **offline)
        self.assertEqual(first.returncode, 1, msg=described(first))
        self.assertEqual(self.land("--abort").returncode, 0)
        away.rename(self.origin)
        self.forget_hooks()

        result = self.land("unit/app/FX-A", "--kind", "bug")

        self.assert_landed(result, before)
        self.assertEqual(len(self.records_of(".builds-ran")), 1)
        self.assertEqual(self.records_of(".app-entries-ran"), ["verify", "deploy", "status"])

    def test_push_reported_failed_but_landed(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        self.forget_hooks()

        result = self.land(
            "unit/app/FX-A",
            "--kind",
            "bug",
            LAND_UNIT_GIT=str(self.fixture_git),
            LAND_FIXTURE_PUSH="reports-failure",
        )

        head = self.assert_landed(result, before)
        self.assertIn(f"land-unit: landed {head} app-bug: Change FX-A", result.stdout)
        self.assertEqual(self.records_of(".hooks-ran"), ["pre-commit", "commit-msg"])
        self.assertEqual(len(self.records_of(".builds-ran")), 1)

    def test_review_focus_preflight_stops(self) -> None:
        inventory_on_main = "app/docs/inventories/2026-09-25-fixture/FX-0.numstat.tsv"

        def row_already_sealed(worktree: Path) -> None:
            plan = (worktree / PLAN).read_text(encoding="utf-8")
            active = ledger_row(
                "FX-A", "active", evidence="[evidence](../../evidence/2026-09-25-fx-a.md)"
            )
            sealed = ledger_row(
                "FX-A",
                "done",
                files="[inventory](../../inventories/2026-09-25-fixture/FX-A.numstat.tsv)",
                diffstat="3 files, +5/-0",
                evidence="[evidence](../../evidence/2026-09-25-fx-a.md)",
            )
            self.write(worktree, PLAN, plan.replace(active, sealed))

        def edits_inventory(worktree: Path) -> None:
            self.write(worktree, inventory_on_main, "# FX-0 exact change inventory, edited\n")

        def evidence_unlinked(worktree: Path) -> None:
            plan = (worktree / PLAN).read_text(encoding="utf-8")
            self.write(
                worktree,
                PLAN,
                plan.replace("[evidence](../../evidence/2026-09-25-fx-a.md)", "`cargo test`"),
            )

        def evidence_elsewhere(worktree: Path) -> None:
            plan = (worktree / PLAN).read_text(encoding="utf-8")
            self.write(worktree, "app/notes/fx-a.md", "# Evidence kept elsewhere\n")
            self.write(
                worktree,
                PLAN,
                plan.replace("../../evidence/2026-09-25-fx-a.md", "../../../notes/fx-a.md"),
            )

        def evidence_missing(worktree: Path) -> None:
            (worktree / EVIDENCE).unlink()

        def dirty_checkout() -> None:
            self.write(self.repo, "scratch.txt", "left behind\n")

        def other_branch() -> None:
            self.git(self.repo, "checkout", "--quiet", "-b", "elsewhere")

        cases = {
            "row already sealed": (
                row_already_sealed,
                None,
                "`active`, or `done` without an inventory link; found 0",
            ),
            "tracked inventory edited": (
                edits_inventory,
                None,
                f"inventories, which are immutable: {inventory_on_main}",
            ),
            "evidence link missing": (evidence_unlinked, None, "must link its evidence record"),
            "evidence outside the owner": (
                evidence_elsewhere,
                None,
                "app/notes/fx-a.md is not under app/docs/evidence/",
            ),
            "evidence record missing": (
                evidence_missing,
                None,
                f"the evidence record {EVIDENCE} does not exist on unit/app/FX-A",
            ),
            "dirty canonical checkout": (
                None,
                dirty_checkout,
                "must be a clean main; it is on main with changes:\n?? scratch.txt",
            ),
            "canonical checkout elsewhere": (
                None,
                other_branch,
                "must be a clean main; it is on elsewhere",
            ),
        }
        for index, (case, (edit_branch, edit_canonical, message)) in enumerate(cases.items()):
            with self.subTest(case=case):
                if index:
                    self.tearDown()
                    self.setUp()
                self.advance_main(
                    lambda clone: self.write(
                        clone, inventory_on_main, "# FX-0 exact change inventory\n"
                    ),
                    "app-maintenance: Record an earlier inventory",
                )
                worktree = self.open_branch("FX-A")
                self.write_unit(worktree, "FX-A")
                if edit_branch is not None:
                    edit_branch(worktree)
                    self.commit_all(worktree, f"Break the unit: {case}")
                if edit_canonical is not None:
                    edit_canonical()
                before = self.origin_main()

                result = self.land("unit/app/FX-A", "--kind", "bug")

                self.assert_not_landed(result, before)
                self.assertIn("stopped at preflight: ", result.stderr)
                self.assertIn(message, result.stderr)
                self.assertEqual(self.records_of(".builds-ran"), [])
                self.assertFalse(self.landing_dir.exists())

    def test_interrupted_build_abort_restores_main(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        process = subprocess.Popen(
            [sys.executable, str(self.repo / "scripts/land-unit.py"), "unit/app/FX-A"]
            + ["--kind", "bug"],
            cwd=self.repo,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
            env={**self.environment, "LAND_FIXTURE_BUILD_BEHAVIOR": "hang"},
            start_new_session=True,
            # A test runner may start with SIGINT ignored, which children
            # inherit; Ctrl-C needs its default disposition back.
            preexec_fn=lambda: signal.signal(signal.SIGINT, signal.SIG_DFL),
        )
        try:
            deadline = time.monotonic() + CHILD_TIMEOUT
            while not (self.records / ".builds-ran").exists():
                if process.poll() is not None or time.monotonic() > deadline:
                    self.fail("the fixture build never started")
                time.sleep(0.05)
            # Ctrl-C reaches the whole foreground process group.
            os.killpg(process.pid, signal.SIGINT)
            try:
                _stdout, stderr = process.communicate(timeout=CHILD_TIMEOUT)
            except subprocess.TimeoutExpired:
                os.killpg(process.pid, signal.SIGKILL)
                _stdout, captured = process.communicate()
                self.fail(
                    f"land-unit.py ignored SIGINT for {CHILD_TIMEOUT:g}s; "
                    f"stderr:\n{captured}"
                )
        finally:
            if process.poll() is None:
                os.killpg(process.pid, signal.SIGKILL)
                process.communicate()

        self.assertEqual(process.returncode, 1, msg=stderr)
        self.assertIn("interrupted during build_if_stale", stderr)
        self.assertEqual(self.git(self.repo, "symbolic-ref", "--quiet", "HEAD", check=False), "")
        self.assertTrue((self.landing_dir / ".land-state.toml").is_file())
        self.assertEqual(self.origin_main(), before)

        aborted = self.land("--abort")

        self.assertEqual(aborted.returncode, 0, msg=aborted.stderr)
        self.assertEqual(self.git(self.repo, "symbolic-ref", "--short", "HEAD").strip(), "main")
        self.assertEqual(self.git(self.repo, "status", "--porcelain"), "")
        self.assertFalse(self.landing_dir.exists())
        self.assertEqual(self.origin_main(), before)

    def test_suite_unit_lands_without_build(self) -> None:
        plan = "docs/plans/active/2026-09-25-suite.md"
        suite_row = ledger_row("SU-A", "planned", prefix="`suite:`")
        self.advance_main(
            lambda clone: self.write(clone, plan, plan_text(suite_row)),
            "suite-maintenance: Open the suite plan",
        )
        worktree = self.open_branch("SU-A", project="suite")
        active = ledger_row(
            "SU-A",
            "active",
            prefix="`suite:`",
            evidence="[evidence](../../evidence/2026-09-25-su-a.md)",
        )
        self.write(worktree, plan, plan_text(active))
        self.write(worktree, "docs/notes.md", "# Notes\n\nSuite work.\n")
        # Not only documents, or the documents tier would decide.
        self.write(worktree, "docs/suite.txt", "Suite work.\n")
        self.write(worktree, "docs/evidence/2026-09-25-su-a.md", "# Evidence: SU-A\n")
        self.commit_all(worktree, "Work on SU-A")
        before = self.origin_main()

        refused = self.land("unit/suite/SU-A", "--kind", "bug")
        self.assert_not_landed(refused, before)
        self.assertIn("suite-bug bumps products", refused.stderr)

        result = self.land("unit/suite/SU-A", "--kind", "maintenance")
        head = self.assert_landed(result, before)
        self.assertEqual(
            self.git(self.origin, "log", "-1", "--format=%s", head).strip(),
            "suite-maintenance: Change SU-A",
        )
        self.assertIn(
            f"Base revision\t{before}\n",
            self.show_main("docs/inventories/2026-09-25-suite/SU-A.numstat.tsv"),
        )
        self.assertIn(
            "| SU-A | `suite:` | done "
            "| [inventory](../../inventories/2026-09-25-suite/SU-A.numstat.tsv) |",
            self.show_main(plan),
        )
        self.assertTrue(
            self.show_main("docs/evidence/2026-09-25-su-a.md").endswith(
                "- **Build:** none; no registered production input changed\n"
            )
        )
        self.assertEqual(self.records_of(".builds-ran"), [])

    def test_suite_unit_changing_product_inputs_builds_once(self) -> None:
        plan = "docs/plans/active/2026-09-25-suite.md"
        self.advance_main(
            lambda clone: self.write(
                clone, plan, plan_text(ledger_row("SU-B", "planned", prefix="`suite:`"))
            ),
            "suite-maintenance: Open the suite plan",
        )
        worktree = self.open_branch("SU-B", project="suite")
        active = ledger_row(
            "SU-B",
            "active",
            prefix="`suite:`",
            evidence="[evidence](../../evidence/2026-09-25-su-b.md)",
        )
        self.write(worktree, plan, plan_text(active))
        with (worktree / "app/src/main.rs").open("a", encoding="utf-8") as source:
            source.write("// shared change\n")
        self.write(worktree, "docs/evidence/2026-09-25-su-b.md", "# Evidence: SU-B\n")
        self.commit_all(worktree, "Work on SU-B")
        self.build_main()
        before = self.origin_main()

        result = self.land("unit/suite/SU-B", "--kind", "maintenance")

        self.assert_landed(result, before)
        self.assertEqual(len(self.records_of(".builds-ran")), 1)
        evidence = self.show_main("docs/evidence/2026-09-25-su-b.md")
        self.assertIn(
            "- **Check:** `production_artifact.py check app --require-verified` exit 1", evidence
        )
        self.assertRegex(
            evidence,
            r"- \*\*Build:\*\* app build: build-production\.sh exit 0, verify-production\.sh "
            r"exit 0, \d+ s, manifest "
            r"source_fingerprint sha256:[0-9a-f]{64}, verification_fingerprint sha256:[0-9a-f]{64}"
            r"\n- \*\*Deploy:\*\* after the push: app: deploy-production\.sh, status-production\.sh\n$",
        )

    def test_interrupted_seal_abort_removes_inventory(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A",
            "--kind",
            "bug",
            LAND_UNIT_GIT=str(self.fixture_git),
            LAND_FIXTURE_STOP_AFTER="seal-write",
        )

        self.assert_not_landed(result, before)
        self.assertIn("interrupted during seal", result.stderr)
        status = self.git(self.repo, "status", "--porcelain", "--untracked-files=all")
        self.assertIn(f"?? {INVENTORY}\n", status)
        state = (self.landing_dir / ".land-state.toml").read_text(encoding="utf-8")
        self.assertIn(f'inventory = "{INVENTORY}"', state)

        aborted = self.land("--abort")

        self.assertEqual(aborted.returncode, 0, msg=described(aborted))
        self.assertEqual(self.git(self.repo, "symbolic-ref", "--short", "HEAD").strip(), "main")
        self.assertEqual(self.git(self.repo, "status", "--porcelain", "--untracked-files=all"), "")
        self.assertFalse((self.repo / INVENTORY).exists())
        self.assertFalse(self.landing_dir.exists())
        self.assertEqual(self.origin_main(), before)

    def test_hook_failure_stops_without_commit(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        branch_tip = self.git(self.repo, "rev-parse", "refs/heads/unit/app/FX-A").strip()
        self.forget_hooks()

        result = self.land("unit/app/FX-A", "--kind", "bug", LAND_FIXTURE_FAIL_HOOK="pre-commit")

        self.assert_not_landed(result, before)
        self.assertIn(
            "stopped at commit: the repository hooks rejected the sealed commit", result.stderr
        )
        self.assertIn("fixture hook pre-commit failed", result.stderr)
        self.assertIn(SEALED_REMEDY, result.stderr)
        self.assertNotIn(RESUME_HINT, result.stderr)
        self.assertEqual(self.records_of(".hooks-ran"), ["pre-commit"])
        self.assertEqual(self.git(self.repo, "rev-parse", "HEAD").strip(), before)
        self.assertEqual(self.git(self.repo, "rev-parse", "refs/heads/main").strip(), before)
        self.assertEqual(
            self.git(self.repo, "rev-parse", "refs/heads/unit/app/FX-A").strip(), branch_tip
        )
        self.assertTrue((self.landing_dir / ".land-state.toml").is_file())
        # Built and verified, but not installed: the deploy waits for the push.
        self.assertEqual(self.records_of(".app-entries-ran"), ["verify"])
        aborted = self.land("--abort")
        self.assertEqual(aborted.returncode, 0, msg=described(aborted))
        self.assertIn("nothing was deployed", aborted.stdout)

    def test_deploy_runs_after_the_push_and_resumes(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug", LAND_FIXTURE_FAIL_ENTRY="deploy")

        # The unit is on main before anything is installed.
        self.assertEqual(result.returncode, 1, msg=described(result))
        head = self.origin_main()
        self.assertEqual(self.git(self.origin, "rev-parse", f"{head}^").strip(), before)
        self.assertIn(f"land-unit: landed {head} ", result.stdout)
        self.assertIn("stopped at deploy: app/scripts/deploy-production.sh failed with exit 3", result.stderr)
        self.assertEqual(self.records_of(".app-entries-ran"), ["verify", "deploy"])
        self.assertTrue((self.landing_dir / ".land-state.toml").is_file())

        resumed = self.land("--continue")
        self.assertEqual(resumed.returncode, 0, msg=described(resumed))
        self.assertEqual(
            self.records_of(".app-entries-ran"), ["verify", "deploy", "deploy", "status"]
        )
        self.assertEqual(self.origin_main(), head)
        self.assertEqual(self.git(self.repo, "rev-parse", "refs/heads/main").strip(), head)
        self.assertFalse(self.landing_dir.exists())

    def test_abort_after_the_push_reports_the_pending_deploy(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        self.land("unit/app/FX-A", "--kind", "bug", LAND_FIXTURE_FAIL_ENTRY="deploy")
        head = self.origin_main()

        aborted = self.land("--abort")

        self.assertEqual(aborted.returncode, 0, msg=described(aborted))
        self.assertIn("aborted after the push; main keeps the landed unit", aborted.stdout)
        self.assertIn(
            "app is not deployed; run app/scripts/deploy-production.sh, then "
            "app/scripts/status-production.sh",
            aborted.stderr,
        )
        self.assertEqual(self.git(self.repo, "rev-parse", "refs/heads/main").strip(), head)
        self.assertEqual(self.git(self.repo, "symbolic-ref", "--short", "HEAD").strip(), "main")
        self.assertFalse(self.landing_dir.exists())

    SMOKE_PHASES = {"LAND_UNIT_SMOKE_PHASES": "app:app/scripts/smoke.sh:app/target/release/verify-scope"}

    def verify_scope(self) -> str:
        return (self.repo / "app/target/release/verify-scope").read_text(encoding="utf-8")

    def scope_of(self, tier: str, smoke: str) -> str:
        return f"tier={tier}\nlint=ran\nsmoke={smoke}\n"

    def write_note(self, worktree: Path, unit: str) -> None:
        """A change in the owner's tree that is neither a document nor a production input."""
        with (worktree / "app/notes.txt").open("a", encoding="utf-8") as notes:
            notes.write(f"{unit}\n")

    def test_a_landing_with_smoke_verifies_with_only_those_phases(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug", "--smoke", "osd", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assertEqual(self.verify_scope(), self.scope_of("small", "osd"))
        evidence = self.show_main("app/docs/evidence/2026-09-25-fx-a.md")
        self.assertIn("tier small, smoke phases osd only", evidence)
        self.assertNotIn("the last landing of the series", evidence)

    def test_a_landing_without_smoke_accepts_a_partially_smoked_artifact(self) -> None:
        # The shell's artifact is current, and its last verification ran one phase.
        self.environment.update(
            {"CELESTINA_VERIFY_TIER": "small", "CELESTINA_SMOKE_ONLY": "osd", **self.SMOKE_PHASES}
        )
        self.build_main()
        self.assertEqual(self.verify_scope(), self.scope_of("small", "osd"))
        (self.records / ".app-entries-ran").unlink(missing_ok=True)
        worktree = self.open_branch("FX-A")
        self.write_note(worktree, "FX-A")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        # No tier asks for a smoke, so the lint that ran is enough for large.
        result = self.land("unit/app/FX-A", "--kind", "maintenance", "--tier", "large")

        self.assert_landed(result, before)
        self.assertNotIn("verify", self.records_of(".app-entries-ran"))
        self.assertEqual(self.verify_scope(), self.scope_of("small", "osd"))

    def test_a_medium_unit_that_reaches_no_phase_needs_no_smoke_of_the_artifact(self) -> None:
        self.environment.update(
            {"CELESTINA_VERIFY_TIER": "small", "CELESTINA_SMOKE_ONLY": "osd", **self.SMOKE_PHASES}
        )
        self.build_main()
        (self.records / ".app-entries-ran").unlink(missing_ok=True)
        worktree = self.open_branch("FX-A")
        self.write_note(worktree, "FX-A")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "maintenance", "--tier", "medium")

        self.assert_landed(result, before)
        self.assertNotIn("verify", self.records_of(".app-entries-ran"))

    def test_a_partially_smoked_artifact_is_enough_for_another_series_unit(self) -> None:
        self.environment.update(
            {"CELESTINA_VERIFY_TIER": "small", "CELESTINA_SMOKE_ONLY": "osd", **self.SMOKE_PHASES}
        )
        self.build_main()
        (self.records / ".app-entries-ran").unlink(missing_ok=True)
        worktree = self.open_branch("FX-A")
        self.write_note(worktree, "FX-A")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "maintenance", "--smoke", "osd")

        self.assert_landed(result, before)
        self.assertNotIn("verify", self.records_of(".app-entries-ran"))

    def test_a_small_unit_whose_phases_were_not_smoked_verifies_again(self) -> None:
        self.environment.update(
            {"CELESTINA_VERIFY_TIER": "small", "CELESTINA_SMOKE_ONLY": "osd", **self.SMOKE_PHASES}
        )
        self.build_main()
        (self.records / ".app-entries-ran").unlink(missing_ok=True)
        worktree = self.open_branch("FX-A")
        self.write_note(worktree, "FX-A")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "maintenance", "--smoke", "bar")

        self.assert_landed(result, before)
        self.assertEqual(self.records_of(".app-entries-ran")[0], "verify")
        self.assertEqual(self.verify_scope(), self.scope_of("small", "bar"))

    def test_tier_is_printed_and_written_into_the_evidence(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug")

        self.assert_landed(result, before)
        # The bump of app/Cargo.toml, its lock and the history row are the landing's.
        self.assertIn("land-unit: tier small (bug, 1 line, zone app/src/main)", result.stdout)
        evidence = self.show_main("app/docs/evidence/2026-09-25-fx-a.md")
        self.assertIn("- **Tier:** small (bug, 1 line, zone app/src/main)\n", evidence)

    def test_lower_tier_is_refused_at_preflight(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "milestone", "--tier", "small")

        self.assert_not_landed(result, before)
        self.assertIn(
            "stopped at preflight: --tier small is below the unit's tier medium "
            "(milestone, 1 line, zone app/src/main)",
            result.stderr,
        )
        self.assertFalse(self.landing_dir.exists())
        self.assertEqual(self.records_of(".builds-ran"), [])
        self.assertEqual(self.records_of(".app-entries-ran"), [])

    def test_higher_tier_is_kept_and_survives_continue(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        stopped = self.land(
            "unit/app/FX-A",
            "--kind",
            "bug",
            "--tier",
            "critical",
            "--smoke",
            "osd",
            LAND_FIXTURE_FAIL_GUARD="check-language-contract.py",
            **self.SMOKE_PHASES,
        )
        self.assert_not_landed(stopped, before)
        self.assertIn("stopped at guard", stopped.stderr)
        self.assertEqual(self.records_of(".app-entries-ran"), [])

        result = self.land("--continue", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assertIn("land-unit: tier critical (--tier critical; computed small", result.stdout)
        self.assertEqual(self.verify_scope(), self.scope_of("critical", "osd"))

    def test_documents_tier_runs_no_entry_and_deploys_nothing(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "maintenance")

        self.assert_landed(result, before)
        self.assertIn("land-unit: tier documents", result.stdout)
        self.assertEqual(self.records_of(".app-entries-ran"), [])
        self.assertEqual(self.records_of(".builds-ran"), [])
        evidence = self.show_main("app/docs/evidence/2026-09-25-fx-a.md")
        self.assertIn("- **Check:** documents tier: no production input changed\n", evidence)
        self.assertIn("- **Build:** none\n", evidence)
        self.assertNotIn("**Deploy:**", evidence)

    def test_a_versioned_kind_never_lands_in_the_documents_tier(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug")

        self.assert_landed(result, before)
        self.assertIn("land-unit: tier small", result.stdout)
        self.assertEqual(len(self.records_of(".builds-ran")), 1)
        checked = subprocess.run(
            [sys.executable, "scripts/production_artifact.py", "check", "app", "--require-verified"],
            cwd=self.repo,
            check=False,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=self.environment,
        )
        self.assertEqual(checked.returncode, 0, msg=described(checked))

    def test_a_lockfile_change_never_lands_small(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write(
            worktree, "app/Cargo.lock", cargo_lock("0.1.0", lock_package("dep", "1.0.0", "ab" * 32))
        )
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        refused = self.land("unit/app/FX-A", "--kind", "maintenance", "--tier", "small")
        self.assert_not_landed(refused, before)
        self.assertIn("below the unit's tier medium", refused.stderr)
        self.assertIn("app/Cargo.lock", refused.stderr)

    def test_smoke_is_ignored_under_the_documents_tier(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A", "--kind", "maintenance", "--smoke", "osd", **self.SMOKE_PHASES
        )

        self.assert_landed(result, before)
        self.assertIn(
            "land-unit: --smoke ignored: the documents tier runs no verification", result.stderr
        )
        self.assertEqual(self.records_of(".app-entries-ran"), [])

    def test_documents_tier_cannot_be_asked_for(self) -> None:
        with self.assertRaises(SystemExit):
            LAND_UNIT.parse_arguments(["unit/app/FX-A", "--kind", "bug", "--tier", "documents"])
        for mode in ("--continue", "--abort"):
            with self.assertRaises(SystemExit):
                LAND_UNIT.parse_arguments([mode, "--tier", "critical"])

    # The follow-up verification (docs/contracts/landing.md).

    def followup_result(self, sha: str, status: str, step: str = "run-verification") -> str:
        self.followup.mkdir(exist_ok=True)
        log = self.followup / f"{sha}.log"
        (self.followup / f"{sha}.result").write_text(
            f'status = "{status}"\nlog = "{log}"\nstep = "{step}"\n'
            'finished = "2026-12-03T10:00:00Z"\n',
            encoding="utf-8",
        )
        return str(log)

    def assert_no_followup(self, result: subprocess.CompletedProcess[str]) -> None:
        self.assertFalse((self.followup / "requested").exists(), msg=described(result))
        self.assertEqual(self.records_of(".followup-launches"), [])
        self.assertNotIn("full verification", result.stdout + result.stderr)

    def test_no_landing_requests_the_followup(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assertEqual(self.verify_scope(), self.scope_of("small", "none"))
        self.assertEqual(self.records_of(".app-entries-ran")[-2:], ["deploy", "status"])
        self.assert_no_followup(result)

    def test_followup_start_requests_the_verification_of_main(self) -> None:
        head = self.origin_main()

        result = self.land("--followup-start")

        self.assertEqual(result.returncode, 0, msg=described(result))
        self.assertEqual((self.followup / "requested").read_text(encoding="utf-8"), f"{head}\n")
        self.assertEqual(
            self.records_of(".followup-launches"), [str(self.repo / "scripts/followup-verify.sh")]
        )
        self.assertIn(
            f"land-unit: started a full verification of main {head} in the background",
            result.stdout,
        )

    def test_a_critical_landing_runs_no_smoke_and_requests_no_followup(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug", "--tier", "critical", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assertEqual(self.verify_scope(), self.scope_of("critical", "none"))
        self.assert_no_followup(result)

    def test_a_landing_that_changes_a_security_path_smokes_the_blocking_phases(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write(worktree, "app/src/lock/guard.rs", "// FX-A\n")
        self.write(worktree, "app/src/osd/view.rs", "// FX-A\n")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        # The fixture's blocking phase alone: the phase the other path reaches does not run.
        self.assertEqual(self.verify_scope(), self.scope_of("critical", "bar"))
        evidence = self.show_main("app/docs/evidence/2026-09-25-fx-a.md")
        self.assertIn("tier critical, smoke phases bar only", evidence)
        self.assert_no_followup(result)

    def test_a_critical_landing_that_changes_a_phase_file_runs_no_smoke(self) -> None:
        worktree = self.open_branch("FX-A")
        with (worktree / "app/scripts/smoke/osd.sh").open("a", encoding="utf-8") as phase:
            phase.write("# FX-A\n")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug", "--tier", "critical", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assertEqual(self.verify_scope(), self.scope_of("critical", "none"))
        evidence = self.show_main("app/docs/evidence/2026-09-25-fx-a.md")
        self.assertIn("tier critical, no smoke", evidence)
        self.assert_no_followup(result)

    def test_a_partial_critical_artifact_does_not_cover_a_landing_that_needs_another_phase(self) -> None:
        # main's artifact was verified at critical with one phase only.
        self.environment.update(
            {"CELESTINA_VERIFY_TIER": "critical", "CELESTINA_SMOKE_ONLY": "bar", **self.SMOKE_PHASES}
        )
        self.build_main()
        self.assertEqual(self.verify_scope(), self.scope_of("critical", "bar"))
        (self.records / ".app-entries-ran").unlink(missing_ok=True)
        worktree = self.open_branch("FX-A")
        # No production input changes, so the current artifact's scope decides.
        self.write_note(worktree, "FX-A")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A", "--kind", "maintenance", "--tier", "critical", "--smoke", "overview"
        )

        self.assert_landed(result, before)
        self.assertEqual(self.records_of(".app-entries-ran")[0], "verify")
        self.assertEqual(self.verify_scope(), self.scope_of("critical", "overview"))
        evidence = self.show_main("app/docs/evidence/2026-09-25-fx-a.md")
        self.assertIn("verify-scope `critical/ran/bar` does not cover tier critical", evidence)

    def test_followup_not_requested_after_a_documents_landing(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "maintenance", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assert_no_followup(result)

    def test_followup_not_requested_when_no_phased_shell_was_verified(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        # Without the fixture's phase table, app is not the shell.
        result = self.land("unit/app/FX-A", "--kind", "bug")

        self.assert_landed(result, before)
        self.assert_no_followup(result)

    def test_followup_start_tries_an_inconclusive_commit_again_and_refuses_a_settled_one(self) -> None:
        head = self.origin_main()
        self.followup_result(head, "inconclusive", step="environment")

        again = self.land("--followup-start")

        self.assertEqual(again.returncode, 0, msg=described(again))
        self.assertFalse((self.followup / f"{head}.result").exists())
        self.assertEqual(len(self.records_of(".followup-launches")), 1)

        self.followup_result(head, "failed", step="run-verification")
        settled = self.land("--followup-start")

        self.assertEqual(settled.returncode, 1, msg=described(settled))
        self.assertIn(f"main {head} already has a full verification result (failed)", settled.stderr)
        self.assertEqual(len(self.records_of(".followup-launches")), 1)

    def test_followup_start_is_refused_in_a_session_worktree(self) -> None:
        worktree = self.open_branch("FX-A")
        (worktree / ".celestina-worktree").write_text("", encoding="utf-8")
        result = subprocess.run(
            [sys.executable, str(worktree / "scripts/land-unit.py"), "--followup-start"],
            cwd=worktree, env=self.environment, capture_output=True, text=True,
        )
        self.assertEqual(result.returncode, 1, msg=described(result))
        self.assertIn("land from the canonical checkout", result.stderr)
        self.assert_no_followup(result)

    def test_followup_start_failure_prints_the_command(self) -> None:
        head = self.origin_main()
        missing = str(self.bin / "no-such-launcher")

        result = self.land("--followup-start", CELESTINA_FOLLOWUP_LAUNCH=missing)

        self.assertEqual(result.returncode, 0, msg=described(result))
        self.assertEqual((self.followup / "requested").read_text(encoding="utf-8"), f"{head}\n")
        self.assertIn(
            "the full verification of main could not start", result.stderr
        )
        self.assertIn(f"run: {missing} {self.repo / 'scripts/followup-verify.sh'}", result.stderr)

    def test_followup_launch_is_honoured_only_with_a_fixture_directory(self) -> None:
        default = Path.home() / ".local/state/celestina/followup"
        with mock.patch.dict(
            os.environ,
            {"CELESTINA_FOLLOWUP_LAUNCH": "sh", "XDG_STATE_HOME": str(Path.home() / ".local/state")},
        ):
            for directory in (None, str(default)):
                with self.subTest(directory=directory):
                    if directory is None:
                        os.environ.pop("CELESTINA_FOLLOWUP_DIR", None)
                    else:
                        os.environ["CELESTINA_FOLLOWUP_DIR"] = directory
                    os.environ.pop("CELESTINA_FOLLOWUP_TREE", None)
                    command = LAND_UNIT.followup_command(self.repo, "a" * 40)
                    # The user manager does not inherit this shell's
                    # environment: the resolved paths always travel.
                    self.assertEqual(
                        command,
                        [
                            "systemd-run", "--user", "--collect", "--nice=19", "-p",
                            "IOSchedulingClass=idle", f"--unit=celestina-followup-{'a' * 12}",
                            f"--setenv=CELESTINA_FOLLOWUP_DIR={default}",
                            f"--setenv=CELESTINA_FOLLOWUP_TREE={self.repo.parent / 'repo.followup'}",
                            str(self.repo / "scripts/followup-verify.sh"),
                        ],
                    )
            os.environ["CELESTINA_FOLLOWUP_DIR"] = str(self.followup)
            self.assertEqual(
                LAND_UNIT.followup_command(self.repo, "a" * 40),
                ["sh", str(self.repo / "scripts/followup-verify.sh")],
            )

    def test_a_followup_that_never_finished_is_not_started_again(self) -> None:
        stale = "e" * 40
        self.followup.mkdir()
        (self.followup / "requested").write_text(f"{stale}\n", encoding="utf-8")

        shown = self.land("--followup")
        self.assertEqual(shown.returncode, 0, msg=described(shown))
        self.assertIn(f"requested: {stale}", shown.stdout)
        self.assertIn("running: no", shown.stdout)

        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        result = self.land("unit/app/FX-A", "--kind", "bug")
        self.assert_landed(result, before)
        self.assertEqual(self.records_of(".followup-launches"), [])
        self.assertEqual((self.followup / "requested").read_text(encoding="utf-8"), f"{stale}\n")

    def test_preflight_prints_unacknowledged_failures_and_lands_anyway(self) -> None:
        failed = "a" * 40
        log = self.followup_result(failed, "failed")
        self.followup_result("b" * 40, "ok", step="")
        self.followup_result("c" * 40, "inconclusive", step="run-verification")
        (self.followup / "requested").write_text("c" * 40 + "\n", encoding="utf-8")
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug")

        self.assert_landed(result, before)
        self.assertIn(
            f"land-unit: main {failed} failed its full verification at run-verification: "
            f"open a corrective unit (log {log}); land-unit.py --followup-ack {failed} "
            "once it exists\n",
            result.stdout,
        )
        self.assertIn(
            f"land-unit: main {'c' * 40} full verification inconclusive at run-verification",
            result.stdout,
        )
        self.assertNotIn("b" * 40, result.stdout)
        self.assertLess(result.stdout.index(failed), result.stdout.index("land-unit: unbump"))

    def test_followup_ack_silences_a_failure(self) -> None:
        failed = "a" * 40
        self.followup_result(failed, "failed")
        (self.followup / "requested").write_text("d" * 40 + "\n", encoding="utf-8")

        state = self.land("--followup")
        self.assertEqual(state.returncode, 0, msg=described(state))
        self.assertIn(f"requested: {'d' * 40}", state.stdout)
        self.assertIn("running: no", state.stdout)
        self.assertIn(f"{failed} failed at run-verification", state.stdout)

        unknown = self.land("--followup-ack", "f" * 40)
        self.assertEqual(unknown.returncode, 1, msg=described(unknown))
        self.assertIn("no follow-up result", unknown.stderr)

        acked = self.land("--followup-ack", failed[:12])
        self.assertEqual(acked.returncode, 0, msg=described(acked))
        self.assertEqual(
            (self.followup / "acknowledged").read_text(encoding="utf-8"), f"{failed}\n"
        )
        state = self.land("--followup")
        self.assertIn(f"{failed} failed at run-verification", state.stdout)
        self.assertIn("acknowledged", state.stdout)

        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        result = self.land("unit/app/FX-A", "--kind", "bug")
        self.assert_landed(result, before)
        self.assertNotIn(failed, result.stdout)

    def test_followup_modes_are_exclusive_with_a_landing(self) -> None:
        for arguments in (
            ["--followup", "unit/app/FX-A"],
            ["--followup", "--abort"],
            ["--followup-ack", "abc1234", "--continue"],
            ["--followup-ack", "abc1234", "--kind", "bug"],
            ["--followup", "--followup-ack", "abc1234"],
            ["--followup-start", "unit/app/FX-A"],
            ["--followup-start", "--followup"],
        ):
            with self.subTest(arguments=arguments), mock.patch("sys.stderr"):
                with self.assertRaises(SystemExit):
                    LAND_UNIT.parse_arguments(arguments)
        self.assertTrue(LAND_UNIT.parse_arguments(["--followup"]).followup)
        self.assertEqual(LAND_UNIT.parse_arguments(["--followup-ack", "abc"]).followup_ack, "abc")

    def test_small_tier_builds_and_verifies_without_smoke(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assertEqual(len(self.records_of(".builds-ran")), 1)
        self.assertIn("verify", self.records_of(".app-entries-ran"))
        self.assertEqual(self.verify_scope(), self.scope_of("small", "none"))

    def stamp_for(self, worktree: Path) -> str:
        """Stamp the session's inputs as session-checks.py does after passing checks."""
        sys.path.insert(0, str(SCRIPTS))
        import production_artifact

        root, registry, projects = production_artifact.load_registry(worktree / "docs/projects.toml")
        with mock.patch.dict(os.environ, self.environment):
            digest = production_artifact.stamp_digest(root, registry, projects["app"])
            directory = production_artifact.stamp_directory("app")
        directory.mkdir(parents=True, exist_ok=True)
        (directory / digest).write_bytes(b"")
        return digest

    def test_small_tier_with_a_stamp_skips_lint(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        # The session's stamp is taken before the landing bumps the version.
        digest = self.stamp_for(worktree)
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assertNotEqual(self.show_main("app/Cargo.toml"), cargo_toml("0.1.0"))
        self.assertEqual(self.verify_scope(), f"tier=small\nlint=stamp:{digest}\nsmoke=none\n")
        self.assertEqual(self.records_of(".app-lint-ran"), [])

    def test_small_tier_without_a_stamp_runs_lint(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        self.stamp_for(self.repo)  # main's inputs, not the unit's
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assertEqual(self.verify_scope(), self.scope_of("small", "none"))
        self.assertEqual(self.records_of(".app-lint-ran"), ["clippy", "test"])

    def test_medium_tier_ignores_the_stamp(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        self.stamp_for(worktree)
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A", "--kind", "maintenance", "--tier", "medium", **self.SMOKE_PHASES
        )

        self.assert_landed(result, before)
        self.assertEqual(self.verify_scope(), self.scope_of("medium", "none"))
        self.assertEqual(self.records_of(".app-lint-ran"), ["clippy", "test"])

    def test_critical_tier_verifies_again_a_small_scope(self) -> None:
        self.environment.update({"CELESTINA_VERIFY_TIER": "small", **self.SMOKE_PHASES})
        self.build_main()
        self.assertEqual(self.verify_scope(), self.scope_of("small", "none"))
        (self.records / ".app-entries-ran").unlink(missing_ok=True)
        worktree = self.open_branch("FX-A")
        self.write_note(worktree, "FX-A")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        # A stray CELESTINA_VERIFY_TIER in the author's shell does not lower it.
        result = self.land("unit/app/FX-A", "--kind", "maintenance", "--tier", "critical")

        self.assert_landed(result, before)
        self.assertEqual(self.records_of(".app-entries-ran")[0], "verify")
        self.assertEqual(self.verify_scope(), self.scope_of("critical", "none"))

    def test_an_unclaimed_shell_input_runs_only_the_phases_smoke_names(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        # app/src/main.rs is a production input that no phase claims.
        result = self.land(
            "unit/app/FX-A", "--kind", "milestone", "--smoke", "osd", **self.SMOKE_PHASES
        )

        self.assert_landed(result, before)
        self.assertIn("land-unit: tier medium (milestone, 1 line, zone app/src/main)", result.stdout)
        self.assertEqual(self.verify_scope(), self.scope_of("medium", "osd"))

    def test_medium_tier_runs_no_smoke_for_the_phases_its_paths_reach(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write(worktree, "app/src/osd/x.rs", "// osd\n")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A", "--kind", "maintenance", "--tier", "medium", **self.SMOKE_PHASES
        )

        self.assert_landed(result, before)
        self.assertEqual(self.verify_scope(), self.scope_of("medium", "none"))
        evidence = self.show_main("app/docs/evidence/2026-09-25-fx-a.md")
        self.assertIn("tier medium, no smoke", evidence)

    def test_medium_tier_runs_the_phases_smoke_names(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write(worktree, "app/src/osd/x.rs", "// osd\n")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A",
            "--kind", "maintenance", "--tier", "medium", "--smoke", "bar",
            **self.SMOKE_PHASES,
        )

        self.assert_landed(result, before)
        self.assertEqual(self.verify_scope(), self.scope_of("medium", "bar"))

    def test_large_tier_runs_no_smoke(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write(worktree, "app/src/osd/x.rs", "// osd\n")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        # A milestone that adds the zone app/src/osd is large.
        result = self.land("unit/app/FX-A", "--kind", "milestone", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assertIn("land-unit: tier large", result.stdout)
        self.assertEqual(self.verify_scope(), self.scope_of("large", "none"))

    def test_medium_tier_with_a_shared_path_runs_no_smoke(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write(worktree, "app/src/osd/x.rs", "// osd\n")
        self.write(worktree, "app/src/shared/x.rs", "// shared\n")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        # app/src/shared/ is `shared` in the fixture's tier rules.
        result = self.land(
            "unit/app/FX-A", "--kind", "maintenance", "--tier", "medium", **self.SMOKE_PHASES
        )

        self.assert_landed(result, before)
        self.assertEqual(self.verify_scope(), self.scope_of("medium", "none"))

    def test_medium_tier_without_a_shell_input_runs_no_smoke(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write(worktree, "app/tests/case.txt", "another case\n")
        self.write_unit(worktree, "FX-A", touch_source=False)
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A", "--kind", "maintenance", "--tier", "medium", **self.SMOKE_PHASES
        )

        self.assert_landed(result, before)
        self.assertEqual(self.verify_scope(), self.scope_of("medium", "none"))
        evidence = self.show_main("app/docs/evidence/2026-09-25-fx-a.md")
        self.assertIn("tier medium, no smoke", evidence)

    def test_smoke_adds_phases_to_a_small_tier(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A", "--kind", "maintenance", "--smoke", "osd", **self.SMOKE_PHASES
        )

        self.assert_landed(result, before)
        self.assertIn("land-unit: tier small", result.stdout)
        self.assertEqual(self.verify_scope(), self.scope_of("small", "osd"))

    def test_landing_tier_ignores_paths_main_brought(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        # Main gains a sensitive path after the branch forked.
        self.advance_main(
            lambda clone: self.write(clone, "app/src/lock/guard.rs", "// guard\n"),
            "Add the lock guard",
        )
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assertIn("land-unit: tier small (bug, 1 line, zone app/src/main)", result.stdout)
        self.assertEqual(self.verify_scope(), self.scope_of("small", "none"))

    def test_a_sensitive_path_makes_the_landing_critical(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write(worktree, "app/src/lock/guard.rs", "// guard\n")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assertIn(
            "land-unit: tier critical (sensitive path app/src/lock/guard.rs)", result.stdout
        )
        self.assertEqual(self.verify_scope(), self.scope_of("critical", "bar"))

    def test_rebase_can_only_raise_the_tier(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        stopped = self.land(
            "unit/app/FX-A",
            "--kind",
            "bug",
            LAND_FIXTURE_FAIL_GUARD="check-language-contract.py",
            **self.SMOKE_PHASES,
        )
        self.assert_not_landed(stopped, before)
        state_path = self.landing_dir / ".land-state.toml"
        state = landing.LandState.load(state_path.read_text(encoding="utf-8"))
        self.assertEqual((state.tier, state.tier_reason), ("small", "bug, 1 line, zone app/src/main"))
        # A tier the landing recorded earlier is never lowered by the tip's.
        state.tier, state.tier_reason = "large", "milestone, new zone app/src/radio"
        state_path.write_text(state.dump(), encoding="utf-8")

        result = self.land("--continue", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assertIn("land-unit: tier large (milestone, new zone app/src/radio)", result.stdout)
        self.assertEqual(self.verify_scope(), self.scope_of("large", "none"))

    def test_an_older_state_without_a_tier_computes_it_again(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        stopped = self.land(
            "unit/app/FX-A",
            "--kind",
            "bug",
            LAND_FIXTURE_FAIL_GUARD="check-language-contract.py",
            **self.SMOKE_PHASES,
        )
        self.assert_not_landed(stopped, before)
        state_path = self.landing_dir / ".land-state.toml"
        older = "".join(
            line
            for line in state_path.read_text(encoding="utf-8").splitlines(keepends=True)
            if not line.startswith(("tier = ", "tier_reason = "))
        )
        state_path.write_text(older, encoding="utf-8")

        result = self.land("--continue", **self.SMOKE_PHASES)

        self.assert_landed(result, before)
        self.assertIn("land-unit: tier small (bug, 1 line, zone app/src/main)", result.stdout)

    def test_an_unknown_smoke_phase_stops_before_any_entry(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A", "--kind", "bug", "--smoke", "osd,nope", **self.SMOKE_PHASES
        )

        self.assert_not_landed(result, before)
        self.assertIn("stopped at build_if_stale: --smoke: unknown phase `nope`", result.stderr)
        self.assertEqual(self.records_of(".app-entries-ran"), [])
        self.assertEqual(self.land("--abort").returncode, 0)

    def test_a_phase_the_unit_adds_is_known_to_its_own_landing(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write(
            worktree,
            "app/scripts/smoke.sh",
            '#!/bin/sh\n[ "$1" = --list ] && printf \'%s\\n\' osd bar fresh\n',
            0o755,
        )
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A", "--kind", "bug", "--smoke", "fresh", **self.SMOKE_PHASES
        )

        self.assert_landed(result, before)
        # The driver and the source are two zones: medium, which smokes the named phase.
        self.assertIn("land-unit: tier medium", result.stdout)
        self.assertEqual(self.verify_scope(), self.scope_of("medium", "fresh"))

    def test_stale_artifact_after_the_build_stops(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A", "--kind", "bug", LAND_FIXTURE_AFTER_ENTRY="app-verify"
        )

        self.assert_not_landed(result, before)
        self.assertIn(
            "stopped at build_if_stale: app: the artifact is not current and verified after "
            "build-production.sh, verify-production.sh",
            result.stderr,
        )
        self.assertNotIn("deploy", self.records_of(".app-entries-ran"))
        self.assertEqual(self.land("--abort").returncode, 0)

    def publish_workflows(self, *names: str) -> None:
        """Put workflow files on origin/main, as the repository's own are."""
        directory = self.repo / ".github/workflows"
        directory.mkdir(parents=True, exist_ok=True)
        for name in names:
            (directory / f"{name}.yml").write_text(f"name: {name}\n", encoding="utf-8")
        self.git(self.repo, "add", "--all")
        self.git(self.repo, "commit", "--quiet", "--no-verify", "-m", "Add the fixture workflows")
        self.git(self.repo, "push", "--quiet", "origin", "main")

    def write_runs(self, *runs: tuple[str, str, str | None]) -> str:
        """One answer file per workflow, newest run first: (workflow, status,
        conclusion) each. Returns the LAND_UNIT_CI_STATUS value."""
        directory = self.top / "ci"
        directory.mkdir(exist_ok=True)
        by_workflow: dict[str, list[dict]] = {}
        for index, (workflow, status, conclusion) in enumerate(runs):
            by_workflow.setdefault(workflow, []).append(
                {
                    "path": f".github/workflows/{workflow}.yml",
                    "name": workflow,
                    "status": status,
                    "conclusion": conclusion,
                    "html_url": f"https://example.invalid/{workflow}/{index}",
                    "head_sha": "a" * 40,
                }
            )
        for workflow, entries in by_workflow.items():
            self.write_answer(workflow, entries)
        return (directory / "{workflow}.json").as_uri().replace("%7Bworkflow%7D", "{workflow}")

    def write_answer(self, workflow: str, entries: object) -> None:
        directory = self.top / "ci"
        directory.mkdir(exist_ok=True)
        (directory / f"{workflow}.yml.json").write_text(
            json.dumps({"total_count": 1, "workflow_runs": entries}), encoding="utf-8"
        )

    def land_over(self, status: str, *arguments: str) -> tuple[str, subprocess.CompletedProcess[str]]:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        result = self.land("unit/app/FX-A", "--kind", "bug", *arguments, LAND_UNIT_CI_STATUS=status)
        return before, result

    def test_red_workflow_on_main_stops_the_preflight(self) -> None:
        self.publish_workflows("contracts")
        runs = self.write_runs(("contracts", "completed", "failure"))
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        refused = self.land("unit/app/FX-A", "--kind", "bug", LAND_UNIT_CI_STATUS=runs)

        self.assert_not_landed(refused, before)
        self.assertIn(
            "stopped at preflight: GitHub workflows failed on main: contracts.yml "
            "(https://example.invalid/contracts/0)",
            refused.stderr,
        )
        self.assertFalse(self.landing_dir.exists())
        accepted = self.land(
            "unit/app/FX-A", "--kind", "bug", "--accept-red-ci", LAND_UNIT_CI_STATUS=runs
        )
        head = self.assert_landed(accepted, before)
        self.assertIn("landing with --accept-red-ci", accepted.stderr)
        self.assertIn(
            "- **CI:** GitHub workflows had failed on main (contracts.yml "
            "https://example.invalid/contracts/0); landed with `--accept-red-ci`\n",
            self.git(self.origin, "show", f"{head}:{EVIDENCE}"),
        )

    def test_red_celestina_with_green_contracts_stops_the_preflight(self) -> None:
        self.publish_workflows("contracts", "celestina")
        runs = self.write_runs(
            ("contracts", "completed", "success"), ("celestina", "completed", "failure")
        )

        before, refused = self.land_over(runs)

        self.assert_not_landed(refused, before)
        self.assertIn("celestina.yml (https://example.invalid/celestina/1)", refused.stderr)
        self.assertNotIn("contracts.yml", refused.stderr)

    def test_two_red_workflows_are_both_named(self) -> None:
        self.publish_workflows("contracts", "celestina")
        runs = self.write_runs(
            ("contracts", "completed", "timed_out"), ("celestina", "completed", "failure")
        )

        before, refused = self.land_over(runs)

        self.assert_not_landed(refused, before)
        self.assertIn("contracts.yml (https://example.invalid/contracts/0)", refused.stderr)
        self.assertIn("celestina.yml (https://example.invalid/celestina/1)", refused.stderr)
        accepted = self.land("unit/app/FX-A", "--kind", "bug", "--accept-red-ci", LAND_UNIT_CI_STATUS=runs)
        head = self.assert_landed(accepted, before)
        evidence = self.git(self.origin, "show", f"{head}:{EVIDENCE}")
        self.assertIn("contracts.yml https://example.invalid/contracts/0", evidence)
        self.assertIn("celestina.yml https://example.invalid/celestina/1", evidence)

    def test_older_red_run_under_a_newer_green_run_does_not_stop(self) -> None:
        self.publish_workflows("celestina")
        runs = self.write_runs(
            ("celestina", "completed", "success"), ("celestina", "completed", "failure")
        )

        before, result = self.land_over(runs)

        self.assert_landed(result, before)

    def test_red_run_of_a_workflow_not_on_origin_main_does_not_stop(self) -> None:
        self.publish_workflows("contracts")
        runs = self.write_runs(
            ("contracts", "completed", "success"), ("celestina-qt", "completed", "failure")
        )

        before, result = self.land_over(runs)

        self.assert_landed(result, before)

    def test_newest_run_in_progress_does_not_stop(self) -> None:
        self.publish_workflows("celestina")
        runs = self.write_runs(
            ("celestina", "in_progress", None), ("celestina", "completed", "failure")
        )

        before, result = self.land_over(runs)

        self.assert_landed(result, before)

    def test_truncated_workflow_status_only_warns(self) -> None:
        # An HTTP response cut short raises http.client.IncompleteRead, which
        # is not an OSError; it must warn like any unreadable status.
        self.publish_workflows("contracts")
        runs = self.write_runs(("contracts", "completed", "success"))
        ctx = LAND_UNIT.LandContext(
            self.repo, self.landing_dir, {}, landing.LandState("preflight", "", "", "", "", "", 0), None
        )

        class Truncated:
            def __enter__(self):
                return self

            def __exit__(self, *_exception):
                return False

            def read(self, _limit):
                raise http.client.IncompleteRead(b"{", 10)

        with mock.patch.dict(os.environ, {"LAND_UNIT_CI_STATUS": runs}), mock.patch.object(
            LAND_UNIT.urllib.request, "urlopen", return_value=Truncated()
        ), mock.patch.object(LAND_UNIT, "say") as said:
            self.assertEqual(LAND_UNIT.red_workflow_runs(ctx), [])
        self.assertIn("cannot read the latest GitHub run of contracts.yml", said.call_args.args[0])

    def test_unreadable_workflow_status_only_warns(self) -> None:
        self.publish_workflows("contracts")
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        missing = (self.top / "no-such-ci" / "{workflow}.json").as_uri().replace("%7Bworkflow%7D", "{workflow}")

        result = self.land("unit/app/FX-A", "--kind", "bug", LAND_UNIT_CI_STATUS=missing)

        self.assert_landed(result, before)
        self.assertIn("warning: cannot read the latest GitHub run of contracts.yml", result.stderr)

    def test_each_workflow_is_read_by_itself(self) -> None:
        # A workflow whose newest run is red is found however many newer runs
        # other workflows have: nothing is read from a shared window.
        self.publish_workflows("contracts", "celestina")
        status = self.write_runs(("celestina", "completed", "failure"))
        self.write_answer(
            "contracts",
            [
                {
                    "path": ".github/workflows/contracts.yml",
                    "status": "completed",
                    "conclusion": "success",
                    "html_url": f"https://example.invalid/contracts/{index}",
                    "head_sha": "a" * 40,
                }
                for index in range(150)
            ],
        )

        before, refused = self.land_over(status)

        self.assert_not_landed(refused, before)
        self.assertIn("celestina.yml (https://example.invalid/celestina/0)", refused.stderr)

    def test_unreadable_workflow_warns_and_the_others_are_still_read(self) -> None:
        # The unreadable workflow is read first (celestina.yml sorts before
        # contracts.yml), so stopping at it would hide the red one after it.
        self.publish_workflows("contracts", "celestina")
        status = self.write_runs(("contracts", "completed", "failure"))

        before, refused = self.land_over(status)

        self.assert_not_landed(refused, before)
        self.assertIn("warning: cannot read the latest GitHub run of celestina.yml", refused.stderr)
        self.assertIn("contracts.yml (https://example.invalid/contracts/0)", refused.stderr)

    def test_only_workflow_files_are_asked_for_a_status(self) -> None:
        (self.repo / ".github/workflows").mkdir(parents=True)
        (self.repo / ".github/workflows/README.md").write_text("Notes\n", encoding="utf-8")
        self.publish_workflows("contracts")
        status = self.write_runs(("contracts", "completed", "success"))

        before, result = self.land_over(status)

        self.assert_landed(result, before)
        self.assertNotIn("README.md", result.stderr)

    def test_workflow_names_with_a_space_or_non_ascii_are_read(self) -> None:
        self.publish_workflows("a b", "\u00e9t\u00e9")
        status = self.write_runs(
            ("a b", "completed", "success"), ("\u00e9t\u00e9", "completed", "failure")
        )

        before, refused = self.land_over(status)

        self.assert_not_landed(refused, before)
        self.assertIn("\u00e9t\u00e9.yml (https://example.invalid/\u00e9t\u00e9/1)", refused.stderr)
        self.assertNotIn("cannot read", refused.stderr)

    def test_the_whole_status_read_shares_one_deadline(self) -> None:
        self.publish_workflows("contracts", "celestina", "celestina-rs")
        status = self.write_runs(("contracts", "completed", "success"))
        ctx = LAND_UNIT.LandContext(
            self.repo, self.landing_dir, {}, landing.LandState("preflight", "", "", "", "", "", 0), None
        )
        clock = [100.0]
        timeouts: list[float] = []

        def urlopen(_request, timeout):
            timeouts.append(timeout)
            clock[0] += LAND_UNIT.CI_TIMEOUT_SECONDS  # the request used all it was given
            raise TimeoutError("timed out")

        with mock.patch.dict(os.environ, {"LAND_UNIT_CI_STATUS": status}), mock.patch.object(
            LAND_UNIT, "now", lambda: clock[0]
        ), mock.patch.object(LAND_UNIT.urllib.request, "urlopen", urlopen), mock.patch.object(
            LAND_UNIT, "say"
        ) as said:
            self.assertEqual(LAND_UNIT.red_workflow_runs(ctx), [])

        self.assertEqual(timeouts, [LAND_UNIT.CI_TIMEOUT_SECONDS])
        messages = [call.args[0] for call in said.call_args_list]
        self.assertEqual(len(messages), 2, msg=messages)
        self.assertIn("cannot read the latest GitHub run of celestina-rs.yml", messages[0])
        self.assertIn("celestina.yml", messages[1])
        self.assertIn("contracts.yml", messages[1])
        self.assertIn("ran out", messages[1])

    def test_workflow_without_runs_is_a_notice_not_a_stop(self) -> None:
        self.publish_workflows("contracts", "celestina")
        status = self.write_runs(("contracts", "completed", "success"))
        self.write_answer("celestina", [])

        before, result = self.land_over(status)

        self.assert_landed(result, before)
        self.assertIn("notice: no run of celestina.yml on main; its status is not checked", result.stderr)

    def test_malformed_status_or_conclusion_is_a_warning_for_that_workflow(self) -> None:
        self.publish_workflows("contracts", "celestina")
        status = self.write_runs(("celestina", "completed", "failure"))
        self.write_answer(
            "contracts",
            [{"path": ".github/workflows/contracts.yml", "status": "completed", "conclusion": ["failure"]}],
        )

        before, refused = self.land_over(status)

        self.assert_not_landed(refused, before)
        self.assertIn("warning: cannot read the latest GitHub run of contracts.yml", refused.stderr)
        self.assertNotIn("Traceback", refused.stderr)
        self.assertIn("celestina.yml (https://example.invalid/celestina/0)", refused.stderr)

    def test_status_without_placeholder_is_read_once_per_workflow(self) -> None:
        self.publish_workflows("contracts")
        single = self.top / "single.json"
        single.write_text(
            json.dumps(
                {
                    "workflow_runs": [
                        {
                            "status": "completed",
                            "conclusion": "failure",
                            "html_url": "https://example.invalid/single/0",
                        }
                    ]
                }
            ),
            encoding="utf-8",
        )

        before, refused = self.land_over(single.as_uri())

        self.assert_not_landed(refused, before)
        self.assertIn("contracts.yml (https://example.invalid/single/0)", refused.stderr)

    def test_failing_workflow_listing_warns(self) -> None:
        self.publish_workflows("contracts")
        status = self.write_runs(("contracts", "completed", "failure"))
        ctx = LAND_UNIT.LandContext(
            self.repo, self.landing_dir, {}, landing.LandState("preflight", "", "", "", "", "", 0), None
        )
        failed = subprocess.CompletedProcess([], 128, stdout="", stderr="fatal")
        real_run = LAND_UNIT.run

        def run(ctx, *args, **options):
            return failed if "ls-tree" in args else real_run(ctx, *args, **options)

        with mock.patch.dict(os.environ, {"LAND_UNIT_CI_STATUS": status}), mock.patch.object(
            LAND_UNIT, "run", run
        ), mock.patch.object(LAND_UNIT, "say") as said:
            self.assertEqual(LAND_UNIT.red_workflow_runs(ctx), [])
        self.assertIn("cannot list the workflows on origin/main", said.call_args.args[0])

    def test_guard_failure_stops_before_commit(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A",
            "--kind",
            "bug",
            LAND_FIXTURE_FAIL_GUARD="check-language-contract.py",
            LAND_FIXTURE_FAIL_AFTER_SEAL="1",
        )

        self.assert_not_landed(result, before)
        self.assertIn(
            "stopped at guard: check-language-contract.py failed with exit 1", result.stderr
        )
        self.assertEqual(self.records_of(".guards-ran"), PRE_GUARD_ORDER + GUARD_ORDER[:4])
        self.assertEqual(self.git(self.repo, "rev-parse", "HEAD").strip(), before)
        self.assertEqual(self.git(self.repo, "rev-parse", "refs/heads/main").strip(), before)
        self.assertIn(INVENTORY, self.git(self.repo, "diff", "--cached", "--name-only"))
        self.assertEqual(len(self.records_of(".builds-ran")), 1)
        self.assertTrue((self.landing_dir / ".land-state.toml").is_file())
        self.assertIn(SEALED_REMEDY, result.stderr)
        self.assertNotIn(RESUME_HINT, result.stderr)

    def test_failing_early_guard_stops_before_the_build(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A", "--kind", "bug", LAND_FIXTURE_FAIL_GUARD="check-language-contract.py"
        )

        self.assert_not_landed(result, before)
        self.assertIn("land-unit: pre_guards\n", result.stdout)
        self.assertIn(
            "stopped at guard: check-language-contract.py failed with exit 1", result.stderr
        )
        self.assertEqual(self.records_of(".guards-ran"), PRE_GUARD_ORDER[:2])
        self.assertEqual(self.records_of(".builds-ran"), [])
        self.assertEqual(self.git(self.repo, "rev-parse", "refs/heads/main").strip(), before)
        state = (self.landing_dir / ".land-state.toml").read_text(encoding="utf-8")
        self.assertIn('step = "pre_guards"', state)

        result = self.land("--continue")

        self.assert_landed(result, before)
        self.assertEqual(len(self.records_of(".builds-ran")), 1)

    def open_rows_already_on_main(self) -> None:
        """Put two `active` rows of in-flight work of the author on main's plan."""

        def activate(clone: Path) -> None:
            text = (clone / PLAN).read_text(encoding="utf-8")
            planned = ledger_row("FX-A", "planned")
            others = ledger_row("FX-P", "active") + ledger_row("FX-Q", "active")
            self.write(clone, PLAN, text.replace(planned, others + planned))

        self.advance_main(activate, "app-maintenance: Record the author's in-flight rows")

    def test_open_rows_unchanged_from_main_are_not_the_unit(self) -> None:
        self.open_rows_already_on_main()
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "maintenance")

        self.assert_landed(result, before)
        plan = self.show_main(PLAN)
        self.assertIn(ledger_row("FX-P", "active"), plan)
        self.assertIn(ledger_row("FX-Q", "active"), plan)
        self.assertIn("| FX-A | `app:` | done | [inventory](", plan)

    def test_branch_editing_an_open_row_of_main_stops(self) -> None:
        self.open_rows_already_on_main()
        worktree = self.open_branch("FX-A")
        plan = (worktree / PLAN).read_text(encoding="utf-8")
        self.write(worktree, PLAN, plan.replace("Change FX-Q", "Change FX-Q differently"))
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "maintenance")

        self.assert_not_landed(result, before)
        self.assertIn(
            f"stopped at preflight: {PLAN} must have exactly one ledger row that is "
            "`active`, or `done` without an inventory link; found 2: FX-Q, FX-A",
            result.stderr,
        )
        self.assertIn("the branch changed FX-Q, which is open on origin/main", result.stderr)
        self.assertFalse(self.landing_dir.exists())

    def test_plan_edited_beyond_own_row_stops(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        plan = (worktree / PLAN).read_text(encoding="utf-8")
        self.write(worktree, PLAN, plan.replace("The fixture plan.", "The session's own plan."))
        self.commit_all(worktree, "Rewrite the plan prose")

        def plan_another_unit(clone: Path) -> None:
            text = (clone / PLAN).read_text(encoding="utf-8")
            planned = ledger_row("FX-A", "planned")
            self.write(clone, PLAN, text.replace(planned, planned + ledger_row("FX-Z", "planned")))

        before = self.advance_main(plan_another_unit, "app-maintenance: Plan another unit")
        result = self.land("unit/app/FX-A", "--kind", "bug")

        self.assert_not_landed(result, before)
        self.assertIn(
            f"stopped at rebase: {PLAN}: the branch changed the plan beyond its own row FX-A",
            result.stderr,
        )
        self.assertTrue((self.landing_dir / ".land-state.toml").is_file())
        self.assertEqual(self.records_of(".builds-ran"), [])

    def stack_units(self, dependency_files: dict[str, str] | None = None) -> Path:
        """Commit FX-A on its branch, then FX-B on a branch stacked on it; return FX-B's worktree.

        main plans FX-A, FX-B and FX-C. FX-A appends to app/src/main.rs, and
        writes `dependency_files`; FX-B adds app/src/stacked.rs, so its branch
        also carries FX-A's change, row and evidence record.
        """

        def plan_more(clone: Path) -> None:
            text = (clone / PLAN).read_text(encoding="utf-8")
            planned = ledger_row("FX-A", "planned")
            more = ledger_row("FX-B", "planned") + ledger_row("FX-C", "planned")
            self.write(clone, PLAN, text.replace(planned, planned + more))

        self.advance_main(plan_more, "app-maintenance: Plan the stacked units")
        dependency = self.open_branch("FX-A")
        for path, text in (dependency_files or {}).items():
            self.write(dependency, path, text)
        self.write_unit(dependency, "FX-A")
        stacked = self.worktrees / "app-FX-B"
        self.git(
            self.repo, "worktree", "add", "--quiet", "-b", "unit/app/FX-B", str(stacked),
            "unit/app/FX-A",
        )
        self.write(stacked, "app/src/stacked.rs", "pub fn stacked() {}\n")
        self.write_unit(stacked, "FX-B", touch_source=False)
        return stacked

    def land_dependency(self) -> str:
        """Land FX-A as a bug; return the new main."""
        before = self.origin_main()
        return self.assert_landed(self.land("unit/app/FX-A", "--kind", "bug"), before)

    def test_a_stacked_unit_is_classified_by_its_own_paths(self) -> None:
        self.stack_units({"app/src/lock/guard.rs": "// guard\n"})
        before = self.land_dependency()

        result = self.land("unit/app/FX-B", "--kind", "maintenance", "--tier", "small")

        self.assert_landed(result, before)
        self.assertIn(
            "land-unit: tier small (maintenance, 1 line, zone app/src/stacked)", result.stdout
        )

    def test_stacked_branch_lands_after_its_dependency(self) -> None:
        self.stack_units()
        before = self.land_dependency()
        # The dependency's landing closed its session: its branch is gone, and
        # the stacked branch keeps its commits.
        self.assertEqual(self.git(self.repo, "branch", "--list", "unit/app/FX-A"), "")
        self.assertFalse((self.worktrees / "app-FX-A").exists())

        result = self.land("unit/app/FX-B", "--kind", "maintenance")

        head = self.assert_landed(result, before)
        evidence = "app/docs/evidence/2026-09-25-fx-b.md"
        inventory = INVENTORY.replace("FX-A", "FX-B")
        changed = self.git(self.origin, "diff", "--name-only", before, head).splitlines()
        self.assertEqual(
            sorted(changed), sorted(["app/src/stacked.rs", PLAN, evidence, inventory])
        )
        # FX-A's change, on both sides, merged into one copy.
        self.assertEqual(self.show_main("app/src/main.rs"), "fn main() {}\n// FX-A\n")
        self.assertEqual(self.show_main("app/Cargo.toml"), cargo_toml("0.1.1"))
        # main's copy of FX-A's evidence record, with its landing section, stays.
        self.assertEqual(
            self.show_main(EVIDENCE), self.git(self.origin, "show", f"{before}:{EVIDENCE}")
        )
        self.assertIn(f"{EVIDENCE} is another unit's evidence record", result.stderr)
        plan_before = self.git(self.origin, "show", f"{before}:{PLAN}").splitlines()
        plan_after = self.show_main(PLAN).splitlines()
        self.assertEqual(len(plan_before), len(plan_after))
        differing = [
            (old, new) for old, new in zip(plan_before, plan_after, strict=True) if old != new
        ]
        self.assertEqual(len(differing), 1)
        self.assertTrue(differing[0][0].startswith("| FX-B | `app:` | planned |"))
        self.assertTrue(
            differing[0][1].startswith(
                "| FX-B | `app:` | done "
                "| [inventory](../../inventories/2026-09-25-fixture/FX-B.numstat.tsv) |"
            )
        )
        self.assertIn("| FX-A | `app:` | done | [inventory](", self.show_main(PLAN))
        table = self.show_main(inventory).split("added\tdeleted\tcontent\tpath\n", 1)[1]
        self.assertEqual(
            {line.split("\t")[3] for line in table.splitlines()}, set(changed)
        )
        self.assertEqual(
            self.git(self.origin, "log", "-1", "--format=%s", head).strip(),
            "app-maintenance: Change FX-B",
        )

    def test_stacked_branch_stops_until_its_dependency_lands(self) -> None:
        self.stack_units()
        before = self.origin_main()

        result = self.land("unit/app/FX-B", "--kind", "maintenance")

        self.assert_not_landed(result, before)
        self.assertIn(
            f"stopped at preflight: {PLAN} must have exactly one ledger row that is "
            "`active`, or `done` without an inventory link; found 2: FX-A, FX-B",
            result.stderr,
        )
        self.assertIn("so land FX-A first", result.stderr)
        self.assertFalse(self.landing_dir.exists())
        self.assertEqual(self.records_of(".builds-ran"), [])

    def test_stacked_branch_editing_dependency_evidence_stops(self) -> None:
        stacked = self.stack_units()
        with (stacked / EVIDENCE).open("a", encoding="utf-8") as record:
            record.write("\nA note FX-B's session added.\n")
        self.commit_all(stacked, "Annotate FX-A's evidence")
        before = self.land_dependency()

        result = self.land("unit/app/FX-B", "--kind", "maintenance")

        self.assert_not_landed(result, before)
        self.assertIn(
            f"stopped at rebase: {EVIDENCE}: the branch edited another unit's evidence record",
            result.stderr,
        )
        self.assertTrue((self.landing_dir / ".land-state.toml").is_file())
        self.assertEqual(
            self.show_main(EVIDENCE), self.git(self.origin, "show", f"{before}:{EVIDENCE}")
        )

    def test_stacked_branch_editing_another_row_stops(self) -> None:
        stacked = self.stack_units()
        plan = (stacked / PLAN).read_text(encoding="utf-8")
        self.write(stacked, PLAN, plan.replace("Change FX-C", "Change FX-C elsewhere"))
        self.commit_all(stacked, "Reword another unit's row")
        before = self.land_dependency()

        result = self.land("unit/app/FX-B", "--kind", "maintenance")

        self.assert_not_landed(result, before)
        self.assertIn(
            f"stopped at rebase: {PLAN}: the branch changed the plan beyond its own row FX-B",
            result.stderr,
        )
        self.assertTrue((self.landing_dir / ".land-state.toml").is_file())

    def test_added_inventory_of_another_unit_takes_mains_copy(self) -> None:
        other = "app/docs/inventories/2026-09-25-fixture/FX-Z.numstat.tsv"
        worktree = self.open_branch("FX-A")
        self.write(worktree, other, "# FX-Z exact change inventory, as the branch saw it\n")
        self.write_unit(worktree, "FX-A")
        # The first push loses to a racer that lands main's copy of the file,
        # so the retry rebases onto it and meets an add/add conflict.
        counter = self.install_pre_receive(accept_after=1, racer_file=other)

        result = self.land("unit/app/FX-A", "--kind", "bug")

        racer = self.git(self.origin, "rev-parse", "refs/heads/main^").strip()
        head = self.assert_landed(result, racer)
        self.assertEqual(counter.read_text(encoding="utf-8"), "2\n")
        self.assertEqual(self.show_main(other), "# landed elsewhere\n")
        self.assertNotIn(other, self.git(self.origin, "diff", "--name-only", racer, head))
        self.assertIn(
            f"warning: {other} is another unit's inventory; the landing keeps origin/main's copy",
            result.stderr,
        )

    def open_library_unit(self, change=None) -> str:
        """Commit a lib unit LIB-A on its branch; return its evidence path.

        `change(worktree)` replaces the default edit of lib's source.
        """
        plan = "lib/docs/plans/active/2026-09-25-lib.md"
        evidence = "lib/docs/evidence/2026-09-25-lib-a.md"
        self.advance_main(
            lambda clone: self.write(
                clone, plan, plan_text(ledger_row("LIB-A", "planned", prefix="`lib:`"))
            ),
            "lib-maintenance: Open the library plan",
        )
        worktree = self.open_branch("LIB-A", project="lib")
        active = ledger_row(
            "LIB-A",
            "active",
            prefix="`lib:`",
            evidence="[evidence](../../evidence/2026-09-25-lib-a.md)",
        )
        self.write(worktree, plan, plan_text(active))
        if change is None:
            with (worktree / "lib/src/lib.rs").open("a", encoding="utf-8") as source:
                source.write("// LIB-A\n")
        else:
            change(worktree)
        self.write(worktree, evidence, "# Evidence: LIB-A\n")
        self.commit_all(worktree, "Work on LIB-A")
        return evidence

    def stack_app_unit(self, *dependencies: str) -> Path:
        """Commit FX-A on a branch stacked on the `dependencies` branches; return its worktree.

        The branch starts from the first dependency and merges the others, as
        a unit that needs two unlanded units is prepared; FX-A adds
        app/src/stacked.rs.
        """
        worktree = self.worktrees / "app-FX-A"
        self.git(
            self.repo, "worktree", "add", "--quiet", "-b", "unit/app/FX-A", str(worktree),
            dependencies[0],
        )
        for dependency in dependencies[1:]:
            self.git(worktree, "merge", "--quiet", "--no-edit", dependency)
        self.write(worktree, "app/src/stacked.rs", "pub fn stacked() {}\n")
        self.write_unit(worktree, "FX-A", touch_source=False)
        return worktree

    def assert_only_the_stacked_unit_landed(self, before: str, head: str) -> None:
        changed = self.git(self.origin, "diff", "--name-only", before, head).splitlines()
        self.assertEqual(sorted(changed), sorted(["app/src/stacked.rs", PLAN, EVIDENCE, INVENTORY]))
        self.assertIn(
            "| FX-A | `app:` | done "
            "| [inventory](../../inventories/2026-09-25-fixture/FX-A.numstat.tsv) |",
            self.show_main(PLAN),
        )
        self.assertEqual(
            self.git(self.origin, "log", "-1", "--format=%s", head).strip(),
            "app-maintenance: Change FX-A",
        )

    def test_cross_prefix_stack_lands_after_its_dependency(self) -> None:
        library_evidence = self.open_library_unit()
        library_plan = "lib/docs/plans/active/2026-09-25-lib.md"
        self.stack_app_unit("unit/lib/LIB-A")
        landed = self.origin_main()
        before = self.assert_landed(self.land("unit/lib/LIB-A", "--kind", "maintenance"), landed)

        result = self.land("unit/app/FX-A", "--kind", "maintenance")

        head = self.assert_landed(result, before)
        self.assert_only_the_stacked_unit_landed(before, head)
        for path in (library_plan, library_evidence, "lib/src/lib.rs"):
            self.assertEqual(self.show_main(path), self.git(self.origin, "show", f"{before}:{path}"))
        self.assertIn("| LIB-A | `lib:` | done | [inventory](", self.show_main(library_plan))
        self.assertIn(
            f"{library_plan} holds only rows origin/main settles; the landing keeps "
            "origin/main's copy",
            result.stderr,
        )

    def test_cross_prefix_stack_stops_until_its_dependency_lands(self) -> None:
        self.open_library_unit()
        self.stack_app_unit("unit/lib/LIB-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "maintenance")

        self.assert_not_landed(result, before)
        self.assertIn(
            "stopped at preflight: the branch must change exactly one active plan; found 2: ",
            result.stderr,
        )
        self.assertIn(
            "origin/main has not closed LIB-A: a stacked branch lands after the unit it is "
            "stacked on, so land LIB-A first",
            result.stderr,
        )
        self.assertFalse(self.landing_dir.exists())

    def open_two_dependencies(self) -> None:
        """Commit LIB-A (lib plan) and SU-D (suite plan), then FX-A stacked on both."""
        self.open_library_unit()
        self.open_suite_unit(
            "SU-D", lambda worktree: self.write(worktree, "docs/notes.md", "# Notes\n\nSU-D.\n")
        )
        self.stack_app_unit("unit/lib/LIB-A", "unit/suite/SU-D")

    def test_two_dependency_stack_lands_after_both(self) -> None:
        self.open_two_dependencies()
        landed = self.origin_main()
        landed = self.assert_landed(self.land("unit/lib/LIB-A", "--kind", "maintenance"), landed)
        before = self.assert_landed(self.land("unit/suite/SU-D", "--kind", "maintenance"), landed)

        result = self.land("unit/app/FX-A", "--kind", "maintenance")

        head = self.assert_landed(result, before)
        self.assert_only_the_stacked_unit_landed(before, head)
        self.assertEqual(self.show_main("docs/notes.md"), "# Notes\n\nSU-D.\n")

    def test_two_dependency_stack_stops_naming_the_unlanded_one(self) -> None:
        self.open_two_dependencies()
        landed = self.origin_main()
        before = self.assert_landed(self.land("unit/lib/LIB-A", "--kind", "maintenance"), landed)

        result = self.land("unit/app/FX-A", "--kind", "maintenance")

        self.assert_not_landed(result, before)
        self.assertIn("exactly one active plan; found 2: ", result.stderr)
        self.assertIn(
            "origin/main has not closed SU-D: a stacked branch lands after the unit it is "
            "stacked on, so land SU-D first",
            result.stderr,
        )
        self.assertNotIn("LIB-A", result.stderr)
        self.assertFalse(self.landing_dir.exists())

    def test_library_unit_builds_the_library_and_its_consumer(self) -> None:
        evidence = self.open_library_unit()
        before = self.origin_main()

        result = self.land("unit/lib/LIB-A", "--kind", "maintenance")

        self.assert_landed(result, before)
        self.assertEqual(self.records_of(".lib-entries-ran"), ["build", "verify"])
        self.assertEqual(len(self.records_of(".builds-ran")), 1)
        # Each verify entry is told whether its project only depends on the
        # unit and which changed paths reach it.
        self.assertEqual(self.records_of(".lib-reach"), ["dependent=", "lib/src/lib.rs"])
        self.assertEqual(self.records_of(".app-reach"), ["dependent=1", "lib/src/lib.rs"])
        landed = self.show_main(evidence)
        self.assertRegex(
            landed,
            r"- \*\*Check:\*\* `production_artifact\.py check lib --require-verified` exit 1: "
            r".*; `production_artifact\.py check app --require-verified` exit 1: ",
        )
        fingerprints = (
            r"manifest source_fingerprint sha256:[0-9a-f]{64}, "
            r"verification_fingerprint sha256:[0-9a-f]{64}"
        )
        self.assertRegex(
            landed,
            r"- \*\*Build:\*\* lib build: build-production\.sh exit 0, verify-production\.sh "
            rf"exit 0, crates lib: -p lib and tools: --workspace, \d+ s, {fingerprints}; "
            r"app build: build-production\.sh exit 0, verify-production\.sh "
            rf"exit 0, told it only depends on the change, \d+ s, {fingerprints}"
            r"\n- \*\*Deploy:\*\* after the push: app: deploy-production\.sh, status-production\.sh\n$",
        )

    def test_landed_unit_is_refused_at_preflight(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        tip = self.git(self.repo, "rev-parse", "unit/app/FX-A").strip()
        head = self.assert_landed(self.land("unit/app/FX-A", "--kind", "bug"), before)
        # The landing closed the session; a branch kept elsewhere brings it back.
        self.assertEqual(self.git(self.repo, "branch", "--list", "unit/app/FX-A"), "")
        self.git(self.repo, "branch", "unit/app/FX-A", tip)

        result = self.land("unit/app/FX-A", "--kind", "bug")

        self.assert_not_landed(result, head)
        self.assertIn(
            f"stopped at preflight: FX-A already landed: origin/main tracks {INVENTORY}",
            result.stderr,
        )
        self.assertFalse(self.landing_dir.exists())
        self.assertEqual(len(self.records_of(".builds-ran")), 1)

    def test_retry_stops_when_the_unit_landed_meanwhile(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        counter = self.install_pre_receive(accept_after=None, racer_file=INVENTORY)

        result = self.land("unit/app/FX-A", "--kind", "bug")

        racer = self.origin_main()
        self.assertEqual(self.show_main(INVENTORY), "# landed elsewhere\n")
        self.assert_not_landed(result, racer)
        self.assertIn(
            f"stopped at rebase: FX-A already landed: origin/main tracks {INVENTORY}",
            result.stderr,
        )
        self.assertIn("land-unit.py --abort", result.stderr)
        self.assertNotIn(RESUME_HINT, result.stderr)
        self.assertEqual(counter.read_text(encoding="utf-8"), "1\n")
        self.assertEqual(len(self.records_of(".builds-ran")), 1)
        # main returned from the rejected seal and fast-forwarded to origin.
        self.assertEqual(self.git(self.repo, "rev-parse", "refs/heads/main").strip(), racer)
        self.assertEqual(self.git(self.repo, "symbolic-ref", "--short", "HEAD").strip(), "main")
        self.assertEqual(self.git(self.repo, "status", "--porcelain"), "")

    def test_interrupt_after_the_fast_forward_restores_main(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        self.forget_hooks()

        result = self.land(
            "unit/app/FX-A",
            "--kind",
            "bug",
            LAND_UNIT_GIT=str(self.fixture_git),
            LAND_FIXTURE_STOP_AFTER="fast-forward",
        )

        self.assert_not_landed(result, before)
        self.assertIn("interrupted during commit_and_push", result.stderr)
        self.assertEqual(self.git(self.repo, "rev-parse", "refs/heads/main").strip(), before)
        self.assertEqual(self.git(self.repo, "symbolic-ref", "--short", "HEAD").strip(), "main")
        state = (self.landing_dir / ".land-state.toml").read_text(encoding="utf-8")
        self.assertIn('step = "commit_and_push"', state)

        resumed = self.land("--continue")

        self.assert_landed(resumed, before)
        self.assertEqual(self.records_of(".hooks-ran"), ["pre-commit", "commit-msg"])

    def test_rejected_push_keeps_local_main_commits(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        counter = self.install_pre_receive(accept_after=None)

        result = self.land(
            "unit/app/FX-A",
            "--kind",
            "bug",
            LAND_UNIT_GIT=str(self.fixture_git),
            LAND_FIXTURE_PUSH="local-commit",
        )

        local = self.records_of("local-commit")
        self.assertEqual(len(local), 1)
        self.assert_not_landed(result, self.origin_main())
        self.assertIn(
            "stopped at push: the push was rejected and local main cannot fast-forward "
            "to origin/main",
            result.stderr,
        )
        self.assertEqual(counter.read_text(encoding="utf-8"), "1\n")
        self.assertEqual(self.git(self.repo, "rev-parse", "refs/heads/main").strip(), local[0])
        self.assertEqual(self.git(self.repo, "symbolic-ref", "--short", "HEAD").strip(), "main")
        # The foreign commit sits on this landing's own unpushed seal.
        sealed = self.git(self.repo, "rev-parse", f"{local[0]}^").strip()
        self.assertIn(f"on top of this landing's unpushed sealed commit {sealed}", result.stderr)
        self.assertEqual(len(self.records_of(".builds-ran")), 1)

        resumed = self.land("--continue")

        self.assertEqual(resumed.returncode, 1, msg=described(resumed))
        self.assertIn(
            "stopped at unbump: local main has commits that are not on origin/main",
            resumed.stderr,
        )
        self.assertEqual(len(self.records_of(".builds-ran")), 1)
        self.assertEqual(self.git(self.repo, "rev-parse", "refs/heads/main").strip(), local[0])

    def open_suite_unit(self, unit: str, change) -> str:
        """Commit a suite unit on its branch after `change(worktree)`; return its evidence."""
        plan = "docs/plans/active/2026-09-25-suite.md"
        evidence = f"docs/evidence/2026-09-25-{unit.lower()}.md"
        self.advance_main(
            lambda clone: self.write(
                clone, plan, plan_text(ledger_row(unit, "planned", prefix="`suite:`"))
            ),
            "suite-maintenance: Open the suite plan",
        )
        worktree = self.open_branch(unit, project="suite")
        active = ledger_row(
            unit,
            "active",
            prefix="`suite:`",
            evidence=f"[evidence](../../evidence/{posixpath.basename(evidence)})",
        )
        self.write(worktree, plan, plan_text(active))
        change(worktree)
        self.write(worktree, evidence, f"# Evidence: {unit}\n")
        self.commit_all(worktree, f"Work on {unit}")
        return evidence

    def test_suite_unit_renaming_an_input_uses_the_tip_registry(self) -> None:
        def rename_library_source(worktree: Path) -> None:
            (worktree / "lib/source").mkdir()
            (worktree / "lib/src/lib.rs").rename(worktree / "lib/source/lib.rs")
            (worktree / "lib/src").rmdir()
            registry = (worktree / "docs/projects.toml").read_text(encoding="utf-8")
            self.write(worktree, "docs/projects.toml", registry.replace('"lib/src"', '"lib/source"'))

        evidence = self.open_suite_unit("SU-R", rename_library_source)
        before = self.origin_main()

        result = self.land("unit/suite/SU-R", "--kind", "maintenance")

        self.assert_landed(result, before)
        self.assertEqual(self.records_of(".lib-entries-ran"), ["build", "verify"])
        self.assertEqual(len(self.records_of(".builds-ran")), 1)
        self.assertRegex(
            self.show_main(evidence),
            r"- \*\*Build:\*\* app build: .*; lib build: .*\n"
            r"- \*\*Deploy:\*\* after the push: app: deploy-production\.sh, "
            r"status-production\.sh\n$",
        )

    def test_suite_unit_retiring_a_halted_project_lands(self) -> None:
        """A retirement deletes the halted owner's plans and inventories and unlinks its tree."""
        old_owner = (
            '\n[[projects]]\nid = "old"\ncommit_prefix = "old"\nversioned = false\n'
            'halted = "2026-09-27"\nactive_plans = "old/docs/plans/active"\n'
            'commit_roots = ["old/"]\n'
        )
        retired_entry = (
            '\n[[retired_projects]]\nid = "old"\nretired = "2026-10-23"\n'
            'commit_prefixes = ["old"]\ncommit_roots = ["old/"]\n'
        )
        old_plan = "old/docs/plans/active/2026-08-01-old.md"
        old_archive = "old/docs/plans/archive/2026-07-01-older.md"
        old_inventory = "old/docs/inventories/2026-08-01-old/OLD-A.numstat.tsv"
        library_plan = "lib/docs/plans/active/2026-09-25-lib.md"
        linked = ledger_row(
            "LIB-K",
            "active",
            prefix="`lib:`",
            evidence="[k](../../../../old/docs/evidence/2026-08-01-old-a.md)",
        )
        unlinked = ledger_row(
            "LIB-K",
            "active",
            prefix="`lib:`",
            evidence="k (`old/docs/evidence/2026-08-01-old-a.md`, removed by SU-X)",
        )

        def halt_old(clone: Path) -> None:
            self.write(clone, "docs/projects.toml", REGISTRY_TOML + old_owner)
            self.write(clone, "old/src/main.rs", "fn main() {}\n")
            self.write(clone, old_plan, plan_text(ledger_row("OLD-A", "done", prefix="`old:`")))
            self.write(clone, old_archive, plan_text(ledger_row("OLD-0", "done", prefix="`old:`")))
            self.write(clone, old_inventory, "# OLD-A exact change inventory\n")
            self.write(clone, "old/docs/evidence/2026-08-01-old-a.md", "# Evidence: OLD-A\n")
            self.write(clone, library_plan, plan_text(linked))

        self.advance_main(halt_old, "suite-maintenance: Halt the old project")

        def retire_old(worktree: Path) -> None:
            shutil.rmtree(worktree / "old")
            self.write(worktree, "docs/projects.toml", REGISTRY_TOML + retired_entry)
            self.write(worktree, library_plan, plan_text(unlinked))

        evidence = self.open_suite_unit("SU-X", retire_old)
        before = self.origin_main()

        result = self.land("unit/suite/SU-X", "--kind", "maintenance")

        self.assert_landed(result, before)
        inventory = self.show_main("docs/inventories/2026-09-25-suite/SU-X.numstat.tsv")
        for path in (old_plan, old_archive, old_inventory, "old/src/main.rs"):
            self.assertRegex(inventory, rf"\n0\t\d+\tdeleted\t{re.escape(path)}\n")
        self.assertEqual(self.show_main(library_plan), plan_text(unlinked))
        self.assertIn("- **Build:** ", self.show_main(evidence))

    def test_a_landing_prunes_the_debug_builds(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        self.write(self.repo, "app/target/debug/deps/cache.rlib", "cache\n")
        self.write(self.repo, "lib/target/release/deps/cache.rlib", "cache\n")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "maintenance")

        self.assert_landed(result, before)
        self.assertIn("land-unit: prune", result.stdout)
        self.assertIn("land-unit: pruned the debug builds from the build trees", result.stdout)
        self.assertFalse((self.repo / "app/target/debug").exists())
        # The release profile is the next build's incremental cache.
        self.assertTrue((self.repo / "lib/target/release/deps/cache.rlib").is_file())
        self.assertTrue((self.repo / "app/target/release/app").is_file())
        self.assertTrue((self.repo / "app/target/production-artifact.toml").is_file())
        self.assertFalse(self.landing_dir.exists())
        status = subprocess.run(
            ["sh", "app/scripts/status-production.sh"],
            cwd=self.repo,
            check=False,
            capture_output=True,
            text=True,
            env=self.environment,
        )
        self.assertEqual(status.returncode, 0, msg=status.stdout + status.stderr)

    def test_a_landing_closes_the_session_worktree(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "maintenance")

        self.assert_landed(result, before)
        self.assertIn("land-unit: closed the session worktree of FX-A", result.stdout)
        self.assertFalse(worktree.exists())
        self.assertEqual(self.git(self.repo, "branch", "--list", "unit/app/FX-A"), "")
        self.assertNotIn(str(worktree), self.git(self.repo, "worktree", "list"))

    def test_a_refused_close_only_warns(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        self.write(worktree, "notes.txt", "Session notes.\n")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "maintenance")

        self.assert_landed(result, before)
        self.assertIn(
            "land-unit: warning: the session worktree stays: worktree: the worktree "
            f"{worktree} has uncommitted changes",
            result.stderr,
        )
        self.assertNotIn("closed the session worktree", result.stdout)
        self.assertEqual((worktree / "notes.txt").read_text(encoding="utf-8"), "Session notes.\n")
        self.assertNotEqual(self.git(self.repo, "branch", "--list", "unit/app/FX-A"), "")

    def test_a_branch_that_moved_during_the_landing_is_not_closed(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        snapshot = self.git(self.repo, "rev-parse", "unit/app/FX-A").strip()
        before = self.origin_main()

        result = self.land(
            "unit/app/FX-A", "--kind", "maintenance", LAND_FIXTURE_SESSION_COMMIT="unit/app/FX-A"
        )

        self.assert_landed(result, before)
        late = self.records_of("session-commit")[0]
        self.assertIn(
            "land-unit: warning: the session worktree stays: unit/app/FX-A moved during the "
            f"landing ({snapshot[:12]} -> {late[:12]})",
            result.stderr,
        )
        self.assertNotIn("closed the session worktree", result.stdout)
        self.assertTrue(worktree.is_dir())
        self.assertEqual(self.git(self.repo, "rev-parse", "unit/app/FX-A").strip(), late)
        self.assertEqual(self.git(self.repo, "rev-parse", f"{late}^").strip(), snapshot)

    def close_session_with(
        self, branch: str, snapshot: str | None = None, **environment: str
    ) -> mock.MagicMock:
        """Call close_session on a landed state for `branch`; return the mocked say.

        The recorded snapshot defaults to the branch's current commit.
        """
        state = landing.LandState("prune", branch, "maintenance", "", "app", "FX-A", 0)
        state.pushed = "yes"
        if snapshot is None:
            snapshot = self.git(
                self.repo, "rev-parse", "--verify", "--quiet", f"refs/heads/{branch}", check=False
            ).strip()
        state.snapshot = snapshot
        ctx = LAND_UNIT.LandContext(self.repo, self.landing_dir, {}, state, None)
        with mock.patch.dict(os.environ, environment), mock.patch.object(
            LAND_UNIT, "say"
        ) as said, mock.patch.object(LAND_UNIT, "print", create=True) as printed:
            LAND_UNIT.close_session(ctx)
        said.printed = printed
        return said

    def test_a_branch_outside_the_unit_namespace_is_not_closed(self) -> None:
        marker = self.top / "closed"
        stub = self.bin / "worktree-stub.sh"
        self.write(self.top, "bin/worktree-stub.sh", f"#!/bin/sh\necho \"$@\" > '{marker}'\n", 0o755)
        for branch in (
            "feature/FX-A",
            "unit/app",
            "unit/app/FX-A/extra",
            "unit//FX-A",
            "unit/app/",
            "units/app/FX-A",
        ):
            with self.subTest(branch=branch):
                said = self.close_session_with(branch, LAND_UNIT_WORKTREE=str(stub))
                self.assertFalse(marker.exists())
                said.assert_not_called()
        # The same stub runs for a unit branch, so its silence above is the parse.
        self.git(self.repo, "branch", "unit/app/FX-A")
        said = self.close_session_with("unit/app/FX-A", LAND_UNIT_WORKTREE=str(stub))
        self.assertEqual(marker.read_text(encoding="utf-8"), "close app FX-A\n")
        said.assert_not_called()
        said.printed.assert_called_once_with("land-unit: closed the session worktree of FX-A")

    def write_session_runs(self, text: str, unit: str = "FX-A") -> Path:
        """The session-checks record of the worktree `unit/app/<unit>` would have."""
        worktree = self.repo.parent / f"{self.repo.name}.worktrees" / f"app-{unit}"
        record = worktree / "target" / "session-checks-runs.jsonl"
        record.parent.mkdir(parents=True, exist_ok=True)
        record.write_text(text, encoding="utf-8")
        return worktree

    def test_session_check_runs_counts_the_valid_lines(self) -> None:
        line = '{"project": "app", "tip": "", "exit": 0, "seconds": 1.0, "stamped": true}\n'
        cases = {
            "three": (line * 3, 3),
            "a killed run left half a line": (line * 2 + '{"proj', 2),
            "a blank line and a non-object": (line + "\n[1]\n" + line, 2),
        }
        for name, (text, expected) in cases.items():
            with self.subTest(name):
                worktree = self.write_session_runs(text)
                self.assertEqual(LAND_UNIT.session_check_runs(worktree), expected)
        self.assertIsNone(LAND_UNIT.session_check_runs(self.repo.parent / "absent"))
        unreadable = self.write_session_runs("", "FX-B")
        (unreadable / "target" / "session-checks-runs.jsonl").write_bytes(b"\xff\xfe")
        self.assertIsNone(LAND_UNIT.session_check_runs(unreadable))

    def test_a_close_prints_how_many_times_the_session_ran_its_checks(self) -> None:
        stub = self.bin / "worktree-stub.sh"
        self.write(self.top, "bin/worktree-stub.sh", "#!/bin/sh\nexit 0\n", 0o755)
        self.git(self.repo, "branch", "unit/app/FX-A")
        line = '{"project": "app", "tip": "", "exit": 0, "seconds": 1.0, "stamped": true}\n'
        counted = "land-unit: session checks ran {} time(s) in this unit's worktree"
        for runs, expected in (
            (3, counted.format(3)),
            (5, counted.format(5) + " (more than 3: the evidence should say why)"),
        ):
            with self.subTest(runs=runs):
                self.write_session_runs(line * runs)
                said = self.close_session_with("unit/app/FX-A", LAND_UNIT_WORKTREE=str(stub))
                said.printed.assert_any_call(expected)
                said.printed.assert_any_call("land-unit: closed the session worktree of FX-A")

    def test_a_close_prints_no_count_without_a_record(self) -> None:
        stub = self.bin / "worktree-stub.sh"
        self.write(self.top, "bin/worktree-stub.sh", "#!/bin/sh\nexit 0\n", 0o755)
        self.git(self.repo, "branch", "unit/app/FX-A")
        said = self.close_session_with("unit/app/FX-A", LAND_UNIT_WORKTREE=str(stub))
        said.printed.assert_called_once_with("land-unit: closed the session worktree of FX-A")

    def test_a_close_needs_the_recorded_branch_commit(self) -> None:
        marker = self.top / "closed"
        stub = self.bin / "worktree-stub.sh"
        self.write(self.top, "bin/worktree-stub.sh", f"#!/bin/sh\necho \"$@\" > '{marker}'\n", 0o755)
        # No branch: nothing to close, nothing to say.
        said = self.close_session_with("unit/app/FX-A", "", LAND_UNIT_WORKTREE=str(stub))
        said.assert_not_called()
        self.assertFalse(marker.exists())
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        tip = self.git(self.repo, "rev-parse", "unit/app/FX-A").strip()
        parent = self.git(self.repo, "rev-parse", "unit/app/FX-A^").strip()
        cases = {
            "": "the landing did not record the branch commit",
            parent: f"unit/app/FX-A moved during the landing ({parent[:12]} -> {tip[:12]})",
        }
        for snapshot, detail in cases.items():
            with self.subTest(snapshot=snapshot):
                said = self.close_session_with(
                    "unit/app/FX-A", snapshot, LAND_UNIT_WORKTREE=str(stub)
                )
                said.assert_called_once_with(f"warning: the session worktree stays: {detail}")
                self.assertFalse(marker.exists())
        self.assertTrue(worktree.is_dir())

    def test_a_close_that_cannot_run_only_warns(self) -> None:
        self.git(self.repo, "branch", "unit/app/FX-A")
        hanging = self.bin / "worktree-hang.sh"
        self.write(self.top, "bin/worktree-hang.sh", "#!/bin/sh\nexec sleep 30\n", 0o755)
        cases = {
            "missing": ({"LAND_UNIT_WORKTREE": str(self.top / "absent.sh")}, "absent.sh"),
            "timeout": (
                {"LAND_UNIT_WORKTREE": str(hanging), "LAND_UNIT_NETWORK_TIMEOUT": "0.5"},
                "timed out",
            ),
        }
        for name, (environment, detail) in cases.items():
            with self.subTest(name):
                said = self.close_session_with("unit/app/FX-A", **environment)
                said.assert_called_once()
                message = said.call_args.args[0]
                self.assertTrue(
                    message.startswith("warning: the session worktree stays: "), msg=message
                )
                self.assertIn(detail, message)

    def test_missing_registered_input_stops_at_the_build(self) -> None:
        def register_a_missing_input(worktree: Path) -> None:
            registry = (worktree / "docs/projects.toml").read_text(encoding="utf-8")
            self.write(
                worktree,
                "docs/projects.toml",
                registry.replace('"app/Cargo.toml", "app/src"', '"app/Cargo.toml", "app/missing", "app/src"'),
            )

        self.open_suite_unit("SU-M", register_a_missing_input)
        before = self.origin_main()

        result = self.land("unit/suite/SU-M", "--kind", "maintenance")

        self.assert_not_landed(result, before)
        self.assertIn("stopped at build_if_stale: ", result.stderr)
        self.assertIn("app", result.stderr)
        self.assertIn("`app/missing`", result.stderr)
        self.assertEqual(self.records_of(".builds-ran"), [])

    def test_verification_input_change_verifies_without_building(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write(worktree, "app/tests/case.txt", "case\nanother case\n")
        self.write_unit(worktree, "FX-A", touch_source=False)
        self.build_main()
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "maintenance")

        self.assert_landed(result, before)
        self.assertEqual(self.records_of(".builds-ran"), [])
        self.assertEqual(self.records_of(".app-entries-ran"), ["verify", "deploy", "status"])
        evidence = self.show_main(EVIDENCE)
        self.assertIn(
            "exit 1: production-artifact: tests or rules changed; run verify-production.sh again",
            evidence,
        )
        self.assertRegex(
            evidence,
            r"- \*\*Build:\*\* app verify: verify-production\.sh exit 0, \d+ s, manifest source_fingerprint "
            r"sha256:[0-9a-f]{64}, verification_fingerprint sha256:[0-9a-f]{64}"
            r"\n- \*\*Deploy:\*\* after the push: app: deploy-production\.sh, status-production\.sh\n$",
        )

    def test_staged_names_reach_the_scope_guard_unquoted(self) -> None:
        worktree = self.open_branch("FX-A")
        # International input: a non-ASCII path, which Git quotes unless -z.
        name = "app/docs/caf" + chr(0xE9) + ".md"
        self.write(worktree, name, "# Notes\n")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()

        result = self.land("unit/app/FX-A", "--kind", "bug")

        self.assert_landed(result, before)
        runs = (self.records / ".commit_scope.py-stdin").read_text(encoding="utf-8")
        early, sealed = runs.split("\n--\n")[:2]
        self.assertIn(name, early.split("\0"))
        self.assertIn(name, sealed.split("\0"))
        self.assertIn(INVENTORY, sealed.split("\0"))

    def test_library_verification_change_verifies_only(self) -> None:
        def edit_status_entry(worktree: Path) -> None:
            with (worktree / "lib/scripts/status-production.sh").open("a", encoding="utf-8") as entry:
                entry.write("# LIB-A\n")

        evidence = self.open_library_unit(edit_status_entry)
        for phase in ("build", "verify"):
            built = subprocess.run(
                ["sh", f"lib/scripts/{phase}-production.sh"],
                cwd=self.repo,
                check=False,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                env=self.environment,
            )
            self.assertEqual(built.returncode, 0, msg=built.stderr)
        (self.records / ".lib-entries-ran").unlink()
        before = self.origin_main()

        result = self.land("unit/lib/LIB-A", "--kind", "maintenance")

        self.assert_landed(result, before)
        # A non-deployable project verifies alone: no build, deploy or status.
        self.assertEqual(self.records_of(".lib-entries-ran"), ["verify"])
        self.assertEqual(self.records_of(".builds-ran"), [])
        self.assertRegex(
            self.show_main(evidence),
            r"- \*\*Build:\*\* lib verify: verify-production\.sh exit 0, crates lib: -p lib and tools: --workspace, \d+ s, manifest "
            r"source_fingerprint sha256:[0-9a-f]{64}, verification_fingerprint "
            r"sha256:[0-9a-f]{64}\n$",
        )

    def test_unversioned_owner_refuses_a_versioned_kind(self) -> None:
        self.open_library_unit()
        before = self.origin_main()

        result = self.land("unit/lib/LIB-A", "--kind", "bug")

        self.assert_not_landed(result, before)
        self.assertIn("stopped at preflight: lib is not versioned", result.stderr)
        self.assertFalse(self.landing_dir.exists())
        self.assertEqual(self.records_of(".builds-ran"), [])

    def conflicting_lockfiles(self, *, manifests: bool = False) -> tuple[str, str]:
        """Branch and main each lock one more package; return (base, main's lock)."""
        worktree = self.open_branch("FX-A")
        branch_lock = cargo_lock("0.1.0", lock_package("newdep", "0.3.0", "d" * 64))
        main_lock = cargo_lock("0.1.0", lock_package("otherdep", "1.0.0", "e" * 64))
        self.write(worktree, "app/Cargo.lock", branch_lock)
        if manifests:
            self.write(worktree, "app/Cargo.toml", cargo_toml("0.1.0", 'newdep = "0.3"\n'))
        self.write_unit(worktree, "FX-A")

        def lock_another(clone: Path) -> None:
            self.write(clone, "app/Cargo.lock", main_lock)
            if manifests:
                self.write(clone, "app/Cargo.toml", cargo_toml("0.1.0", 'otherdep = "1"\n'))

        before = self.advance_main(lock_another, "app-maintenance: Lock another dependency")
        return before, main_lock

    def test_lockfile_merge_lands_the_branch_package(self) -> None:
        before, main_lock = self.conflicting_lockfiles()
        merged = main_lock + "\n" + lock_package("newdep", "0.3.0", "d" * 64)
        self.write(self.records, "merged.lock", merged)

        result = self.land(
            "unit/app/FX-A",
            "--kind",
            "maintenance",
            LAND_FIXTURE_CARGO_LOCK=str(self.records / "merged.lock"),
        )

        self.assert_landed(result, before)
        self.assertEqual(self.show_main("app/Cargo.lock"), merged)
        # The build's toolchain probe runs `cargo --version` as well.
        merges = [call for call in self.records_of("cargo-calls") if call.startswith("metadata")]
        self.assertEqual(merges, ["metadata --offline --format-version 1"])

    def test_lockfile_upgrade_stops_naming_the_package(self) -> None:
        before, main_lock = self.conflicting_lockfiles()
        moved = main_lock.replace('"1.0.0"', '"1.0.1"') + "\n" + lock_package(
            "newdep", "0.3.0", "d" * 64
        )
        self.write(self.records, "moved.lock", moved)

        result = self.land(
            "unit/app/FX-A",
            "--kind",
            "maintenance",
            LAND_FIXTURE_CARGO_LOCK=str(self.records / "moved.lock"),
        )

        self.assert_not_landed(result, before)
        self.assertIn(
            "stopped at rebase: app/Cargo.lock: the merged lockfile moves packages main "
            "already locks: otherdep",
            result.stderr,
        )
        self.assertIn(
            f"`git add` app/Cargo.lock in {self.landing_dir}, then run land-unit.py --continue",
            result.stderr,
        )
        self.assertEqual(self.records_of(".builds-ran"), [])

    def test_conflicted_manifest_stops_before_the_lockfile(self) -> None:
        before, main_lock = self.conflicting_lockfiles(manifests=True)

        stopped = self.land("unit/app/FX-A", "--kind", "maintenance")

        self.assert_not_landed(stopped, before)
        self.assertIn("stopped at rebase: conflict in app/Cargo.toml", stopped.stderr)
        self.assertIn("app/Cargo.lock is merged once app/Cargo.toml is resolved", stopped.stderr)
        self.assertNotIn("network", stopped.stderr)
        self.assertEqual(self.records_of("cargo-calls"), [])

        both = cargo_toml("0.1.0", 'newdep = "0.3"\notherdep = "1"\n')
        self.write(self.landing_dir, "app/Cargo.toml", both)
        self.git(self.landing_dir, "add", "app/Cargo.toml")
        merged = main_lock + "\n" + lock_package("newdep", "0.3.0", "d" * 64)
        self.write(self.records, "merged.lock", merged)
        result = self.land("--continue", LAND_FIXTURE_CARGO_LOCK=str(self.records / "merged.lock"))

        self.assert_landed(result, before)
        self.assertEqual(self.show_main("app/Cargo.toml"), both)
        self.assertEqual(self.show_main("app/Cargo.lock"), merged)

    def test_continue_after_a_sealed_guard_stop_says_to_abort(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A")
        before = self.origin_main()
        failing = {
            "LAND_FIXTURE_FAIL_GUARD": "check-documentation-contract.sh",
            "LAND_FIXTURE_FAIL_AFTER_SEAL": "1",
        }
        self.assert_not_landed(self.land("unit/app/FX-A", "--kind", "bug", **failing), before)

        result = self.land("--continue", **failing)

        self.assert_not_landed(result, before)
        self.assertIn(
            "stopped at guard: check-documentation-contract.sh failed with exit 1", result.stderr
        )
        self.assertIn(SEALED_REMEDY, result.stderr)
        self.assertNotIn(RESUME_HINT, result.stderr)
        self.assertEqual(len(self.records_of(".builds-ran")), 1)

    def test_abort_during_a_rebase_stop(self) -> None:
        worktree = self.open_branch("FX-A")
        self.write_unit(worktree, "FX-A", edit_status=True)
        before = self.advance_main(
            lambda clone: self.write(
                clone, "app/STATUS.md", "# App status\n\n- **Focus:** another unit\n"
            ),
            "app-maintenance: Record another focus",
        )
        branch_tip = self.git(self.repo, "rev-parse", "refs/heads/unit/app/FX-A").strip()
        main_before = self.git(self.repo, "rev-parse", "refs/heads/main").strip()
        self.assert_not_landed(self.land("unit/app/FX-A", "--kind", "bug"), before)

        aborted = self.land("--abort")

        self.assertEqual(aborted.returncode, 0, msg=described(aborted))
        self.assertIn("land-unit: aborted; the canonical checkout is on main", aborted.stdout)
        self.assertFalse(self.landing_dir.exists())
        self.assertNotIn(".landing", self.git(self.repo, "worktree", "list"))
        self.assertEqual(self.git(self.repo, "rev-parse", "refs/heads/main").strip(), main_before)
        self.assertEqual(self.git(self.repo, "symbolic-ref", "--short", "HEAD").strip(), "main")
        self.assertEqual(self.git(self.repo, "status", "--porcelain", "--untracked-files=all"), "")
        self.assertEqual(
            self.git(self.repo, "rev-parse", "refs/heads/unit/app/FX-A").strip(), branch_tip
        )
        self.assertEqual(self.origin_main(), before)


REAL_GUARD_UNIT = "RG-1"


def write_fixture_plan(today: str) -> str:
    """A suite plan with an empty ledger, in the shape of docs/templates/plan.md."""
    return (
        "# RG — Real-guard landing fixture\n\n"
        f"- **Opened:** {today}\n"
        "- **Plan ID:** real-guard-fixture\n"
        "- **Status:** active\n"
        "- **Scope:** suite\n"
        "- **Implementation checkpoint:** RG\n"
        "- **Author-validation checkpoint:** none\n\n"
        "## Hypothesis\n\nA suite unit lands through the real guards.\n\n"
        "## Tangible outcome\n\nOne sealed commit in a temporary clone.\n\n"
        "## Scope\n\n- The fixture unit only.\n\n"
        "## Exclusions\n\n- Everything else.\n\n"
        "## Build order\n\n1. Land the fixture unit.\n\n"
        "## Implementation exit\n\nThe landing exits 0.\n\n"
        "## Change and commit ledger\n\n"
        "| Unit | Commit prefix | Status | Files / areas | Diffstat | Intended change "
        "| Automated evidence | Author validation |\n"
        "|---|---|---|---|---|---|---|---|\n"
    )
REAL_GUARD_SUBJECT = "suite-maintenance: Record the real-guard landing fixture"


class RealGuardLanding(unittest.TestCase):
    """One landing of a suite unit through the repository's own guards and hooks.

    Every other landing test replaces the guards and hooks with doubles
    (TOOL-12). This one clones the repository with its whole history, carries
    the working tree's changes into it, and lands a documentation-only suite
    unit with the real scripts, the real registry and the real hooks, pushing
    to a local bare origin.
    """

    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.top = Path(self.temporary.name)
        self.source = SCRIPTS.parent
        self.repo = self.top / "Celestina"
        self.origin = self.top / "origin.git"
        self.environment = {
            **os.environ,
            "PYTHONDONTWRITEBYTECODE": "1",
            "GIT_EDITOR": "true",
            "LAND_UNIT_CI_STATUS": "off",
            # Never the author's follow-up state, never systemd-run.
            "CELESTINA_FOLLOWUP_DIR": str(self.top / "followup"),
            "CELESTINA_FOLLOWUP_LAUNCH": "true",
        }

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def git(self, cwd: Path, *args: str) -> str:
        result = subprocess.run(
            ["git", *args],
            cwd=cwd,
            check=False,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=self.environment,
        )
        if result.returncode != 0:
            self.fail(f"git {' '.join(args)} failed:\n{result.stdout}{result.stderr}")
        return result.stdout

    def clone_with_working_tree(self) -> None:
        head = self.git(self.source, "rev-parse", "HEAD").strip()
        self.git(self.top, "clone", "--quiet", "--no-checkout", str(self.source), str(self.repo))
        self.git(self.repo, "checkout", "--quiet", "-B", "main", head)
        self.git(self.repo, "config", "user.name", "Real Guard Fixture")
        self.git(self.repo, "config", "user.email", "fixture@example.invalid")
        self.git(self.repo, "config", "commit.gpgsign", "false")
        changed = [
            path
            for path in self.git(
                self.source, "diff", "--name-only", "-z", "--no-renames", "HEAD"
            ).split("\0")
            + self.git(self.source, "ls-files", "-z", "--others", "--exclude-standard").split("\0")
            if path and not path.startswith((".cargo/", ".celestina-worktree"))
        ]
        for path in changed:
            source, target = self.source / path, self.repo / path
            if source.is_file():
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(source, target)
            elif target.exists():
                target.unlink()
        if changed:
            self.git(self.repo, "add", "--all")
            # Setup only: the carried bytes are the change under test.
            self.git(self.repo, "commit", "--quiet", "--no-verify", "-m", "Carry the working tree")
        self.git(self.top, "clone", "--quiet", "--bare", str(self.repo), str(self.origin))
        self.git(self.repo, "remote", "set-url", "origin", str(self.origin))
        self.git(self.repo, "fetch", "--quiet", "origin")
        self.git(self.repo, "branch", "--quiet", "--set-upstream-to", "origin/main", "main")
        self.git(self.repo, "config", "core.hooksPath", ".githooks")

    def suite_plan(self, root: Path) -> Path | None:
        registry = tomllib.loads((root / "docs/projects.toml").read_text(encoding="utf-8"))
        directory = root / registry["suite"]["active_plans"]
        plans = sorted(
            path for path in directory.glob("*.md") if path.name.casefold() != "readme.md"
        )
        return plans[0] if plans else None

    def ensure_suite_plan(self, root: Path) -> Path:
        """The suite's active plan, or a fixture plan the setup opens when none is.

        With no active suite plan the root ROADMAP is idle, so the fixture
        opens a plan of its own and names its checkpoint there, in a setup
        commit of the clone, instead of skipping the landing.
        """
        plan = self.suite_plan(root)
        if plan is not None:
            return plan
        registry = tomllib.loads((root / "docs/projects.toml").read_text(encoding="utf-8"))
        roadmap = root / registry["suite"]["roadmap"]
        today = time.strftime("%Y-%m-%d")
        plan = root / registry["suite"]["active_plans"] / f"{today}-real-guard-fixture.md"
        plan.write_text(
            write_fixture_plan(today),
            encoding="utf-8",
        )
        text = roadmap.read_text(encoding="utf-8")
        lines = []
        for line in text.splitlines(keepends=True):
            if line.startswith("- **Status:**"):
                line = "- **Status:** active\n"
            elif line.startswith("- **Active implementation checkpoint:**"):
                line = "- **Active implementation checkpoint:** RG\n"
            lines.append(line)
        roadmap.write_text("".join(lines), encoding="utf-8")
        self.git(root, "add", "--all")
        # Setup only: the landing under test is the unit's, not this commit.
        self.git(root, "commit", "--quiet", "--no-verify", "-m", "Open the fixture plan")
        return plan

    def write_unit(self, worktree: Path, plan: Path, evidence: str) -> None:
        lines = plan.read_text(encoding="utf-8").splitlines(keepends=True)
        start = next(
            index
            for index, line in enumerate(lines)
            if line.strip().casefold() == "## change and commit ledger"
        )
        header = next(index for index in range(start, len(lines)) if lines[index].startswith("|"))
        columns = [
            " ".join(cell.casefold().split())
            for cell in lines[header].strip().strip("|").split("|")
        ]
        end = header
        while end + 1 < len(lines) and lines[end + 1].startswith("|"):
            end += 1
        values = {
            "unit": REAL_GUARD_UNIT,
            "commit prefix": "`suite:`",
            "status": "active",
            "files / areas": f"`{evidence}`",
            "diffstat": "—",
            "intended change": "Record the real-guard landing fixture",
            "automated evidence": f"[evidence](../../evidence/{Path(evidence).name})",
            "author validation": "None",
        }
        row = "| " + " | ".join(values[column] for column in columns) + " |\n"
        lines.insert(end + 1, row)
        plan.write_text("".join(lines), encoding="utf-8")
        today = time.strftime("%Y-%m-%d")
        (worktree / evidence).write_text(
            "# Evidence: the real-guard landing fixture\n\n"
            f"- **Date:** {today}\n"
            f"- **Scope:** `{REAL_GUARD_UNIT}`, a fixture unit of `scripts/test-land-unit.py`\n"
            "- **Environment:** a temporary clone with a local bare origin\n"
            "- **Artifact:** not applicable\n\n"
            "## Procedure\n\n```sh\npython3 scripts/land-unit.py unit/suite/RG-1 "
            "--kind maintenance\n```\n\n"
            "## Result\n\n- **Exit:** 0\n- **Observed:** the unit landed.\n\n"
            "## Limits\n\n- The unit changes documents only.\n\n"
            "## Follow-up\n\nNone.\n",
            encoding="utf-8",
        )

    def test_a_suite_unit_lands_through_the_real_guards_and_hooks(self) -> None:
        self.clone_with_working_tree()
        self.ensure_suite_plan(self.repo)
        self.git(self.repo, "push", "--quiet", "origin", "main")
        worktree = self.top / "Celestina.worktrees" / f"suite-{REAL_GUARD_UNIT}"
        self.git(
            self.repo,
            "worktree",
            "add",
            "--quiet",
            "-b",
            f"unit/suite/{REAL_GUARD_UNIT}",
            str(worktree),
            "origin/main",
        )
        plan = self.suite_plan(worktree)
        self.assertIsNotNone(plan, "the setup opened no suite plan")
        assert plan is not None
        evidence = f"docs/evidence/{time.strftime('%Y-%m-%d')}-real-guard-landing.md"
        self.write_unit(worktree, plan, evidence)
        self.git(worktree, "add", "--all")
        # The session's own commit runs the real hooks too.
        self.git(worktree, "commit", "--quiet", "-m", REAL_GUARD_SUBJECT)
        before = self.git(self.origin, "rev-parse", "refs/heads/main").strip()

        result = subprocess.run(
            [
                sys.executable,
                str(self.repo / "scripts/land-unit.py"),
                f"unit/suite/{REAL_GUARD_UNIT}",
                "--kind",
                "maintenance",
            ],
            cwd=self.repo,
            check=False,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=self.environment,
        )

        self.assertEqual(result.returncode, 0, msg=described(result))
        head = self.git(self.origin, "rev-parse", "refs/heads/main").strip()
        self.assertEqual(self.git(self.origin, "rev-parse", f"{head}^").strip(), before)
        self.assertEqual(
            self.git(self.origin, "log", "-1", "--format=%s", head).strip(), REAL_GUARD_SUBJECT
        )
        changed = set(
            self.git(self.origin, "diff", "--name-only", before, head).splitlines()
        )
        plan_path = plan.relative_to(worktree).as_posix()
        inventory = f"docs/inventories/{plan.stem}/{REAL_GUARD_UNIT}.numstat.tsv"
        self.assertEqual(changed, {plan_path, evidence, inventory})
        landed_evidence = self.git(self.origin, "show", f"{head}:{evidence}")
        self.assertIn("\n## Landing\n", landed_evidence)
        self.assertIn(f"- **Base revision:** `{before}`", landed_evidence)
        self.assertFalse((self.top / "Celestina.worktrees" / ".landing").exists())
        self.assertEqual(self.git(self.repo, "status", "--porcelain"), "")

        # A branch that still has the old main merges the landed unit through
        # the same hooks, as a stacked branch does before its own landing: the
        # sealed inventory arrives already committed on the merged side.
        side = self.top / "Celestina.worktrees" / "side"
        self.git(self.repo, "worktree", "add", "--quiet", "-b", "side", str(side), before)
        # The side has moved on, so its HEAD is not the inventory's base.
        notes = side / "docs/evidence/README.md"
        notes.write_text(
            notes.read_text(encoding="utf-8") + "\nA side branch records this note.\n",
            encoding="utf-8",
        )
        self.git(side, "add", "docs/evidence/README.md")
        # Setup only: with an idle roadmap the clone's fixture plan has an empty
        # ledger, which the documentation contract rejects on any later commit;
        # the hooks under test here are the merge's, not this commit's.
        self.git(
            side, "commit", "--quiet", "--no-verify", "-m", "suite-maintenance: Record a side note"
        )
        merged = subprocess.run(
            ["git", "merge", "--no-ff", "--no-edit", "origin/main"],
            cwd=side,
            check=False,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=self.environment,
        )
        self.assertEqual(merged.returncode, 0, msg=described(merged))
        self.assertEqual(self.git(side, "rev-parse", "HEAD^2").strip(), head)

        # A merge committed by hand runs pre-commit instead, with MERGE_HEAD
        # written, which is the path a conflict resolution takes.
        self.git(side, "reset", "--quiet", "--hard", "HEAD^")
        self.git(side, "merge", "--quiet", "--no-ff", "--no-commit", "origin/main")
        committed = subprocess.run(
            ["git", "commit", "--no-edit"],
            cwd=side,
            check=False,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=self.environment,
        )
        self.assertEqual(committed.returncode, 0, msg=described(committed))
        self.assertEqual(self.git(side, "rev-parse", "HEAD^2").strip(), head)


if __name__ == "__main__":
    unittest.main()
