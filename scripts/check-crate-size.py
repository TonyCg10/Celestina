#!/usr/bin/env python3
"""Guards the size of every Rust crate (BLD-1-D, ADR 0017).

A crate holds at most `CRATE_LINE_CAP` lines of Rust, tests included. The
crates already over it are listed in `scripts/crate-size-baseline.tsv` as
`path<TAB>lines`; that list only goes down. This guard refuses:

- a crate over the cap that has no row;
- a row whose crate is gone, or is now at or under the cap.

Growth of a listed crate is printed and never refused. `--update` rewrites the
recorded lines of the rows that exist; it adds none.

A crate is every tracked `Cargo.toml` with a `[package]`, keyed by its
directory; its lines are those of the tracked `*.rs` files below it that are
not below a nested package. Packages and files under a halted project are
left out. A manifest or baseline the guard cannot read is an error that names
it; a symlink or a tracked file missing from the tree is not counted.

Usage: check-crate-size.py [--root DIR] [--update]
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tomllib
from pathlib import Path, PurePosixPath

SCRIPTS = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS))

import project_registry  # noqa: E402  (the scripts directory is not a package)

CRATE_LINE_CAP = 20000
BASELINE = "scripts/crate-size-baseline.tsv"


def tracked(root: Path) -> list[str]:
    ran = subprocess.run(
        ["git", "ls-files", "-z"], cwd=root, check=True, capture_output=True
    )
    return [item for item in ran.stdout.decode("utf-8").split("\0") if item]


def halted_roots(root: Path) -> tuple[project_registry.HaltedProject, ...]:
    registry = root / project_registry.REGISTRY_PATH
    if not registry.is_file():
        return ()
    return project_registry.halted_projects(project_registry.load_registry(registry))


class GuardError(RuntimeError):
    """A tracked file the guard cannot read; it names the file."""


def has_package(manifest: Path) -> bool:
    try:
        return "package" in tomllib.loads(manifest.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise GuardError(f"{manifest.name} of {manifest.parent}: {error}") from error


def crate_sizes(root: Path) -> dict[str, int]:
    """Lines of tracked Rust per package directory, nested packages apart."""
    files = tracked(root)
    halted = halted_roots(root)
    packages = sorted(
        PurePosixPath(item).parent.as_posix()
        for item in files
        if PurePosixPath(item).name == "Cargo.toml"
        and has_package(root / item)
        and project_registry.halted_owner(item, halted) is None
    )
    sizes = dict.fromkeys(packages, 0)
    for item in files:
        path = root / item
        if not item.endswith(".rs") or path.is_symlink() or not path.is_file():
            continue
        if project_registry.halted_owner(item, halted) is not None:
            continue
        parents = [PurePosixPath(item).parent, *PurePosixPath(item).parents]
        owner = next((p.as_posix() for p in parents if p.as_posix() in sizes), None)
        if owner is not None:
            sizes[owner] += len(path.read_bytes().splitlines())
    return sizes


def read_baseline(path: Path) -> dict[str, int]:
    rows: dict[str, int] = {}
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip():
            continue
        name, _, lines = line.partition("\t")
        lines = lines.strip()
        if not lines.isdigit():
            raise GuardError(f"{path}:{number}: expected `path<TAB>lines`")
        rows[name] = int(lines)
    return rows


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=SCRIPTS.parent)
    parser.add_argument("--update", action="store_true")
    args = parser.parse_args(argv)
    path = args.root / BASELINE
    try:
        recorded = read_baseline(path) if path.is_file() else {}
        sizes = crate_sizes(args.root)
    except GuardError as error:
        print(f"check-crate-size: {error}", file=sys.stderr)
        return 1
    problems: list[str] = []
    row_problems: list[str] = []
    for name, lines in sorted(sizes.items()):
        if lines > CRATE_LINE_CAP and name not in recorded:
            problems.append(f"{name}: {lines} lines is over the cap of {CRATE_LINE_CAP} and has no baseline row")
    for name, before in sorted(recorded.items()):
        now = sizes.get(name)
        if now is None:
            row_problems.append(f"{name}: baseline row for a crate that is gone; delete the row")
        elif now <= CRATE_LINE_CAP:
            row_problems.append(f"{name}: {now} lines is under the cap of {CRATE_LINE_CAP}; delete the row")
        elif now != before:
            print(f"{name}: {before} -> {now} ({now - before:+d})")
    if args.update and row_problems:
        print("check-crate-size: --update wrote nothing: fix the rows first", file=sys.stderr)
    elif args.update:
        path.write_text(
            "".join(f"{name}\t{sizes[name]}\n" for name in recorded),
            encoding="utf-8",
        )
    for problem in (*problems, *row_problems):
        print(problem, file=sys.stderr)
    return 1 if problems or row_problems else 0


if __name__ == "__main__":
    sys.exit(main())
