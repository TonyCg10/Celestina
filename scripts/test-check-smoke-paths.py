#!/usr/bin/env python3
"""Fixture trees for scripts/check-smoke-paths.py: the guard of the smoke's path map."""

from __future__ import annotations

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parent
GUARD = SCRIPTS / "check-smoke-paths.py"

TIERS = """sensitive = ["a"]
documents = ["**/*.md"]
uncounted = ["**/*.md"]
landing_written = ["docs/version-history.tsv"]
zone_roots = ["celestina/src/*"]
zoneless = ["celestina/tests/**"]
not_small = ["**/Cargo.lock"]
shared = {shared}
security = ["celestina/src/lock/"]
blocking_phases = {blocking}
full_smoke = ["celestina/scripts/smoke*.sh", "celestina/scripts/smoke/"]
"""


class Tree:
    """A fixture tree with a smoke driver, phase files, zones and a `shared` list."""

    def __init__(self, root: Path) -> None:
        self.root = root

    def write(self, path: str, text: str = "") -> None:
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")

    def build(
        self,
        phases: dict[str, str | None],
        zones: tuple[str, ...],
        shared: tuple[str, ...],
        listed: tuple[str, ...] | None = None,
        blocking: tuple[str, ...] | None = None,
    ) -> None:
        """`phases` maps an id to its `smoke-paths` globs (None: no such line)."""
        names = " ".join(phases if listed is None else listed)
        self.write("celestina/scripts/smoke.sh", f'#!/bin/sh\nphases="{names}"\n')
        self.write("celestina/scripts/smoke/common.sh", "# shared helpers\n")
        for phase, paths in phases.items():
            claim = "" if paths is None else f"# smoke-paths: {paths}\n"
            self.write(f"celestina/scripts/smoke/{phase}.sh", f"#!/bin/sh\nset -eu\n\n# Phase.\n{claim}\n. x\n")
        for zone in zones:
            if zone.endswith("/"):
                self.write(f"{zone}mod.rs")
            else:
                self.write(zone)
        quoted = ", ".join(f'"{item}"' for item in shared)
        blocking_ids = tuple(phases)[:1] if blocking is None else blocking
        listed_blocking = ", ".join(f'"{item}"' for item in blocking_ids)
        self.write(
            "scripts/landing-tiers.toml",
            TIERS.format(shared=f"[{quoted}]", blocking=f"[{listed_blocking}]"),
        )

    def run(self) -> subprocess.CompletedProcess[str]:
        environment = {k: v for k, v in os.environ.items() if k != "LAND_UNIT_TIERS"}
        return subprocess.run(
            [sys.executable, str(GUARD), "--root", str(self.root)],
            capture_output=True,
            text=True,
            env=environment,
            check=False,
        )


class CheckSmokePaths(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.tree = Tree(Path(self.temporary.name))

    def test_check_smoke_paths_passes_when_every_zone_is_claimed(self) -> None:
        self.tree.build(
            {"osd": "celestina/src/osd/", "bar": "celestina/src/bar/ celestina/src/glance.rs"},
            ("celestina/src/osd/", "celestina/src/bar/", "celestina/src/glance.rs",
             "celestina/src/app.rs", "celestina/crates/celestina-ui/"),
            ("celestina/src/app.rs", "celestina/crates/celestina-ui/"),
        )
        result = self.tree.run()
        self.assertEqual(result.returncode, 0, msg=result.stderr)

    def test_check_smoke_paths_names_an_unclaimed_zone(self) -> None:
        self.tree.build(
            {"osd": "celestina/src/osd/"},
            ("celestina/src/osd/", "celestina/src/clipboard/", "celestina/crates/celestina-ui/"),
            (),
        )
        result = self.tree.run()
        self.assertEqual(result.returncode, 1)
        self.assertIn("celestina/src/clipboard", result.stderr)
        self.assertIn("celestina/crates/celestina-ui", result.stderr)
        self.assertNotIn("celestina/src/osd:", result.stderr)

    def test_check_smoke_paths_refuses_a_path_claimed_by_a_missing_phase_file(self) -> None:
        # The driver lists `ghost`, whose file does not exist.
        self.tree.build(
            {"osd": "celestina/src/osd/"},
            ("celestina/src/osd/",),
            (),
            listed=("osd", "ghost"),
        )
        result = self.tree.run()
        self.assertEqual(result.returncode, 1)
        self.assertIn("ghost", result.stderr)

    def test_check_smoke_paths_refuses_a_phase_file_the_driver_does_not_list(self) -> None:
        self.tree.build(
            {"osd": "celestina/src/osd/", "stray": "celestina/src/stray/"},
            ("celestina/src/osd/", "celestina/src/stray/"),
            (),
            listed=("osd",),
        )
        result = self.tree.run()
        self.assertEqual(result.returncode, 1)
        self.assertIn("stray", result.stderr)

    def test_check_smoke_paths_refuses_a_phase_without_a_claim_line(self) -> None:
        self.tree.build(
            {"osd": "celestina/src/osd/", "bar": None},
            ("celestina/src/osd/",),
            (),
        )
        result = self.tree.run()
        self.assertEqual(result.returncode, 1)
        self.assertIn("bar", result.stderr)
        self.assertIn("smoke-paths", result.stderr)

    def test_check_smoke_paths_refuses_a_claim_that_names_no_path(self) -> None:
        self.tree.build(
            {"osd": "celestina/src/osd/ celestina/src/gone/"},
            ("celestina/src/osd/",),
            ("celestina/src/missing.rs",),
        )
        result = self.tree.run()
        self.assertEqual(result.returncode, 1)
        self.assertIn("celestina/src/gone/", result.stderr)
        self.assertIn("celestina/src/missing.rs", result.stderr)

    def test_check_smoke_paths_refuses_a_claim_line_without_paths(self) -> None:
        self.tree.build({"osd": "celestina/src/osd/", "bar": ""}, ("celestina/src/osd/",), ())
        result = self.tree.run()
        self.assertEqual(result.returncode, 1)
        self.assertIn("bar", result.stderr)

    def test_check_smoke_paths_accepts_a_glob_claim(self) -> None:
        self.tree.build(
            {"osd": "celestina/src/osd*"},
            ("celestina/src/osd/", "celestina/src/osd_extra.rs"),
            (),
        )
        result = self.tree.run()
        self.assertEqual(result.returncode, 0, msg=result.stderr)

    def test_check_smoke_paths_refuses_a_blocking_phase_with_no_phase_file(self) -> None:
        self.tree.build(
            {"osd": "celestina/src/osd/"},
            ("celestina/src/osd/",),
            (),
            blocking=("osd", "ghost"),
        )
        result = self.tree.run()
        self.assertEqual(result.returncode, 1)
        self.assertIn("`blocking_phases`", result.stderr)
        self.assertIn("`ghost`", result.stderr)
        self.assertNotIn("`osd`", result.stderr)

    def test_check_smoke_paths_refuses_a_smoke_helper_left_out_of_full_smoke(self) -> None:
        self.tree.build({"osd": "celestina/src/osd/"}, ("celestina/src/osd/",), ())
        self.tree.write("celestina/scripts/smoke/common.sh", 'sh "$here/probe.sh"\n')
        self.tree.write("celestina/scripts/probe.sh", "#!/bin/sh\n")
        self.tree.write("celestina/scripts/deploy-production.sh", "#!/bin/sh\n")
        result = self.tree.run()
        self.assertEqual(result.returncode, 1)
        self.assertIn("celestina/scripts/probe.sh is run by the smoke", result.stderr)
        self.assertNotIn("deploy-production.sh", result.stderr)

    def test_check_smoke_paths_passes_on_this_repository(self) -> None:
        environment = {k: v for k, v in os.environ.items() if k != "LAND_UNIT_TIERS"}
        result = subprocess.run(
            [sys.executable, str(GUARD), "--root", str(SCRIPTS.parent)],
            capture_output=True,
            text=True,
            env=environment,
            check=False,
        )
        self.assertEqual(result.returncode, 0, msg=result.stderr)

    def build_uses(self, osd_text: str, osd_claim: str = "celestina/src/osd/") -> None:
        self.tree.build(
            {"osd": osd_claim, "bar": "celestina/src/bar/"},
            ("celestina/src/osd/", "celestina/src/bar/", "celestina/src/copy.rs"),
            ("celestina/src/copy.rs",),
        )
        self.tree.write("celestina/src/osd/mod.rs", osd_text)

    def test_check_smoke_paths_refuses_a_use_the_running_phase_does_not_claim(self) -> None:
        self.build_uses("use crate::bar::Level;\n")
        result = self.tree.run()
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn(
            "celestina/src/osd/mod.rs uses crate::bar, but phase `osd`, which runs it, "
            "does not claim `celestina/src/bar/`",
            result.stderr,
        )

    def test_check_smoke_paths_reads_grouped_uses(self) -> None:
        self.build_uses("use crate::{\n    bar::Level,\n    copy,\n};\n")
        result = self.tree.run()
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("uses crate::bar", result.stderr)
        # A shared module needs no claim: it runs the full smoke.
        self.assertNotIn("uses crate::copy", result.stderr)

    def test_check_smoke_paths_accepts_a_claimed_use_and_ignores_test_code(self) -> None:
        self.build_uses(
            "use crate::bar::Level;\n", "celestina/src/osd/ celestina/src/bar/"
        )
        self.assertEqual(self.tree.run().returncode, 0)
        self.build_uses("fn a() {}\n#[cfg(test)]\nmod tests {\n    use crate::bar::Level;\n}\n")
        result = self.tree.run()
        self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
