#!/usr/bin/env python3
"""Guards that two lockfiles that share one Cargo target pick the same versions.

Cuprita, Hematita, Selenita, Magnetita and Grafita build on the shell's target (`BLD-1-C`). A dependency at two versions
still builds right on a shared target, only twice, so the cost is silent. This
guard lists every registry or git package that both lockfiles hold where the
other lockfile has a version the base lacks: that version is compiled on its
own. A subset is fine (the shell holds `winnow` at 0.7 and 1.0, Cuprita only at
1.0, and 1.0 is built once). Path packages (no `source`) are the workspaces' own
crates and are ignored; a package in only one lockfile is not a difference.

Usage: check-lock-alignment.py [--root DIR]

Exits 1 and prints one line per row.
"""

from __future__ import annotations

import argparse
import sys
import tomllib
from pathlib import Path

# (base lockfile, other lockfile), relative to the suite root. A pair whose
# other lockfile does not exist (a tree from before that package) is skipped.
PAIRS = (
    ("celestina/Cargo.lock", "cuprita/Cargo.lock"),
    ("celestina/Cargo.lock", "hematita/Cargo.lock"),
    ("celestina/Cargo.lock", "selenita/Cargo.lock"),
    ("celestina/Cargo.lock", "magnetita/Cargo.lock"),
    ("celestina/Cargo.lock", "grafita/Cargo.lock"),
    ("celestina/Cargo.lock", "fluorita/rust/Cargo.lock"),
)


def versions(lock: Path) -> dict[str, set[str]]:
    """Version set of every package with a `source` in `lock`."""
    found: dict[str, set[str]] = {}
    for package in tomllib.loads(lock.read_text(encoding="utf-8")).get("package", []):
        if "source" in package:
            found.setdefault(package["name"], set()).add(package["version"])
    return found


def misaligned(base: Path, other: Path) -> list[tuple[str, str, str]]:
    """`(package, versions in base, versions in other)` for every package both hold
    where `other` has a version `base` lacks, sorted by name."""
    first, second = versions(base), versions(other)
    return [
        (name, ", ".join(sorted(first[name])), ", ".join(sorted(second[name])))
        for name in sorted(first.keys() & second.keys())
        if second[name] - first[name]
    ]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    args = parser.parse_args(argv)
    status = 0
    for base, other in PAIRS:
        if not (args.root / other).is_file():
            continue
        for name, in_base, in_other in misaligned(args.root / base, args.root / other):
            print(f"{other} vs {base}: {name} {in_other} against {in_base}")
            status = 1
    return status


if __name__ == "__main__":
    sys.exit(main())
