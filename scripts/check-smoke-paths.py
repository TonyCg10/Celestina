#!/usr/bin/env python3
"""Guards the smoke's path to phase map (landing tiers design §4).

Each smoke phase file (`celestina/scripts/smoke/ID.sh`) declares in its head
the paths it exercises, `# smoke-paths: GLOB GLOB`. A medium or large landing
runs only the phases its paths reach, so a zone nobody claims would reach no
phase at all. This guard refuses:

- a phase the driver lists whose file is missing, and a phase file the driver
  does not list;
- a phase file without a `smoke-paths` line;
- an id of `blocking_phases` in `scripts/landing-tiers.toml` that is no
  phase file the driver lists;
- a zone under `celestina/src` or `celestina/crates` that no phase claims and
  `shared` in `scripts/landing-tiers.toml` does not list (a shared path runs
  the full smoke);
- a claimed or shared path that names nothing in the tree;
- a file of `celestina/scripts` that a `full_smoke` file names (a helper the
  smoke runs) and `full_smoke` does not list: a critical landing that changes
  it would skip the phases that run it;
- a module under `celestina/src` that uses another (`crate::other`, also in a
  grouped `use crate::{...}`, test code left out) while some phase that
  claims a file of the first does not claim the second whole, unless either
  is `shared`: a change to the used module must run every phase that runs
  its users.

Usage: check-smoke-paths.py [--root DIR]
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS))

import landing  # noqa: E402  (the scripts directory is not a package)

DRIVER = "celestina/scripts/smoke.sh"
ZONE_DIRECTORIES = ("celestina/src", "celestina/crates")
GLOB_CHARACTERS = "*?["


def driver_phases(text: str) -> list[str] | None:
    """The ids on the driver's `phases="..."` line, or None when it has none."""
    found = re.search(r'^phases="([^"]*)"', text, re.MULTILINE)
    return None if found is None else found.group(1).split()


def names_something(root: Path, pattern: str) -> bool:
    """Whether `pattern` names a path of the tree; a glob names one when its fixed head exists."""
    literal = pattern.rstrip("/")
    cut = min((literal.find(c) for c in GLOB_CHARACTERS if c in literal), default=-1)
    if cut < 0:
        return (root / literal).exists()
    head = literal[:cut].rpartition("/")[0]
    return any(landing.glob_match(str(p.relative_to(root)), pattern) for p in (root / head).rglob("*"))


def zones(root: Path) -> list[str]:
    found: list[str] = []
    for directory in ZONE_DIRECTORIES:
        base = root / directory
        if base.is_dir():
            found.extend(f"{directory}/{entry.name}" for entry in sorted(base.iterdir()))
    return found


SMOKE_SCRIPTS = "celestina/scripts"


def helper_errors(root: Path, full_smoke: tuple[str, ...]) -> list[str]:
    """Files of celestina/scripts that the smoke names but `full_smoke` leaves out."""
    base = root / SMOKE_SCRIPTS
    if not base.is_dir():
        return []
    smoke_texts = [
        path.read_text(encoding="utf-8", errors="replace")
        for path in sorted(base.rglob("*"))
        if path.is_file() and landing.matches_any(str(path.relative_to(root)), full_smoke)
    ]
    return [
        f"{SMOKE_SCRIPTS}/{entry.name} is run by the smoke but `full_smoke` in "
        "scripts/landing-tiers.toml does not list it: a critical landing that changes "
        "it would skip the phases that use it"
        for entry in sorted(base.iterdir())
        if entry.is_file()
        and not landing.matches_any(f"{SMOKE_SCRIPTS}/{entry.name}", full_smoke)
        and any(entry.name in text for text in smoke_texts)
    ]


SOURCE = "celestina/src"
TEST_MODULE = re.compile(r"#\[cfg\(test\)\]\s*mod\s+tests\s*\{.*", re.S)
GROUPED_USE = re.compile(r"use\s+crate::\{([^;]*)\}\s*;", re.S)


def source_modules(root: Path) -> dict[str, str]:
    """Each top module of the shell's source: its name and the path a whole claim uses."""
    base = root / SOURCE
    if not base.is_dir():
        return {}
    modules = {}
    for entry in sorted(base.iterdir()):
        if entry.is_dir():
            modules[entry.name] = f"{SOURCE}/{entry.name}/"
        elif entry.suffix == ".rs":
            modules[entry.stem] = f"{SOURCE}/{entry.name}"
    return modules


def used_modules(text: str, names: set[str]) -> set[str]:
    """The top modules `text` names through `crate::`, test modules left out."""
    text = TEST_MODULE.sub("", text)
    found = set(re.findall(r"crate::([a-z_][a-z0-9_]*)", text))
    for group in GROUPED_USE.findall(text):
        found.update(re.findall(r"(?:^|[,{\s])([a-z_][a-z0-9_]*)\b", group))
    return found & names


def module_files(root: Path, claim: str) -> list[str]:
    path = root / claim.rstrip("/")
    if path.is_dir():
        return sorted(str(p.relative_to(root)) for p in path.rglob("*.rs"))
    return [claim] if path.exists() else []


def use_errors(root: Path, claims: dict[str, list[str]], shared: tuple[str, ...]) -> list[str]:
    modules = source_modules(root)
    names = set(modules)
    errors = []

    def phases_of(path: str) -> set[str]:
        return {
            phase for phase, globs in claims.items()
            if globs and landing.matches_any(path, globs)
        }

    for name, claim in modules.items():
        for path in module_files(root, claim):
            if landing.matches_any(path, shared) or path.endswith("/tests.rs") or "/tests/" in path:
                continue
            try:
                text = (root / path).read_text(encoding="utf-8")
            except OSError:
                continue
            running = phases_of(path)
            for used in sorted(used_modules(text, names) - {name}):
                whole = modules[used]
                if landing.matches_any(whole + "x.rs" if whole.endswith("/") else whole, shared):
                    continue
                for phase in sorted(running):
                    held = claims[phase] or []
                    if not any(
                        claim == whole or (claim.endswith("/") and whole.startswith(claim))
                        for claim in held
                    ):
                        errors.append(
                            f"{path} uses crate::{used}, but phase `{phase}`, which runs it, "
                            f"does not claim `{whole}`: add it to that phase's smoke-paths line"
                        )
    return errors


def check(root: Path) -> list[str]:
    errors: list[str] = []
    try:
        rules = landing.tier_rules(root)
    except landing.LandingError as error:
        return [str(error)]
    driver = root / DRIVER
    try:
        listed = driver_phases(driver.read_text(encoding="utf-8"))
    except OSError as error:
        return [f"cannot read {DRIVER}: {error}"]
    if listed is None:
        return [f"{DRIVER} has no `phases=\"...\"` line"]
    claims = landing.phase_claims(root, DRIVER)
    for phase in listed:
        if phase not in claims:
            errors.append(f"phase `{phase}` is listed by {DRIVER} but celestina/scripts/smoke/{phase}.sh is missing")
    for phase, claim in claims.items():
        if phase not in listed:
            errors.append(
                f"celestina/scripts/smoke/{phase}.sh is not a phase of {DRIVER} "
                "(a phase file that never runs claims nothing)"
            )
        elif not claim:
            errors.append(
                f"celestina/scripts/smoke/{phase}.sh has no `# smoke-paths:` line in its head"
            )
    for phase in rules.blocking_phases:
        if phase not in listed or phase not in claims:
            errors.append(
                f"`blocking_phases` in scripts/landing-tiers.toml names `{phase}`, "
                f"which is no phase file of {DRIVER}"
            )
    patterns: list[tuple[str, str]] = []
    for phase, claim in claims.items():
        if phase in listed and claim is not None:
            patterns.extend((f"phase `{phase}`", pattern) for pattern in claim)
    patterns.extend(("`shared`", pattern) for pattern in rules.shared)
    for owner, pattern in patterns:
        if not names_something(root, pattern):
            errors.append(f"{owner} claims `{pattern}`, which names no path of the tree")
    claimed = [pattern for _owner, pattern in patterns]
    for zone in zones(root):
        if not landing.matches_any(zone, claimed):
            errors.append(
                f"zone {zone} is claimed by no phase and is not `shared` in "
                "scripts/landing-tiers.toml: add it to the `smoke-paths` line of the phase "
                "that starts it, or to `shared`"
            )
    errors.extend(use_errors(root, claims, rules.shared))
    errors.extend(helper_errors(root, rules.full_smoke))
    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--root", type=Path, default=SCRIPTS.parent)
    args = parser.parse_args()
    errors = check(args.root.resolve())
    for error in errors:
        print(f"smoke-paths: ERROR: {error}", file=sys.stderr)
    if errors:
        return 1
    print("smoke-paths: every zone is claimed by a phase or shared")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
