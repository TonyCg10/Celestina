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
    ("celestina/Cargo.lock", "calcita/Cargo.lock"),
    ("celestina/Cargo.lock", "pirita/Cargo.lock"),
    ("celestina/Cargo.lock", "fluorita/Cargo.lock"),
    ("celestina/Cargo.lock", "siderita/Cargo.lock"),
)

# `(other lockfile, package, version)` held on purpose. Calcita: the version is
# the only one its dependent accepts, so aligning is impossible. `lopdf` (via
# `calcita-core`) needs `nom` 8 and `weezl` 0.2; the shell's tree holds `nom` 7
# and `weezl` 0.1. `hayro` 0.10 (via `calcita-render`) needs `read-fonts`
# 0.46/0.47, `skrifa` 0.49/0.50 and `zune-jpeg` 0.5 with `zune-core` 0.5; the
# shell's tree holds older lines of each. Siderita's archives (`siderita-archive`,
# zip 2.4.2 with `aes-crypto`) hold ten rows the shell's
# tree lacks. Author approval 2026-12-18: the duplicate build cost is accepted.
# Pirita: `evdev` =0.13.2 (approved with the Pirita plan on 2026-12-20, the
# version `magnetitad` already uses) needs `nix` 0.29; the shell's tree holds
# 0.31. Pirita also links `siderita-archive`, so it holds Siderita's ten rows,
# and `yaml-rust2` (approved the same day) needs `hashbrown` 0.15.
_SIDERITA = "siderita/Cargo.lock"
KNOWN = {
    (lock, name, version)
    for lock in (_SIDERITA, "pirita/Cargo.lock")
    for name, version in (
        ("aes", "0.8.4"),
        ("block-buffer", "0.10.4"),
        ("cipher", "0.4.4"),
        ("cpufeatures", "0.2.17"),
        ("crypto-common", "0.1.7"),
        ("digest", "0.10.7"),
        ("hmac", "0.12.1"),
        ("inout", "0.1.4"),
        ("getrandom", "0.3.4"),
        ("r-efi", "5.3.0"),
    )
} | {
    ("calcita/Cargo.lock", "nom", "8.0.0"),
    ("calcita/Cargo.lock", "weezl", "0.2.1"),
    ("calcita/Cargo.lock", "read-fonts", "0.46.0"),
    ("calcita/Cargo.lock", "read-fonts", "0.47.0"),
    ("calcita/Cargo.lock", "skrifa", "0.49.0"),
    ("calcita/Cargo.lock", "skrifa", "0.50.0"),
    ("calcita/Cargo.lock", "zune-core", "0.5.5"),
    ("calcita/Cargo.lock", "zune-jpeg", "0.5.17"),
    ("pirita/Cargo.lock", "nix", "0.29.0"),
    ("pirita/Cargo.lock", "hashbrown", "0.15.5"),
} | {
    # Siderita and Pirita draw PDF pages too (`celestina-fileart` over
    # `calcita-render`, file art plan): the same rows as Calcita.
    (lock, name, version)
    for lock in (_SIDERITA, "pirita/Cargo.lock")
    for name, version in (
        ("nom", "8.0.0"),
        ("weezl", "0.2.1"),
        ("read-fonts", "0.46.0"),
        ("read-fonts", "0.47.0"),
        ("skrifa", "0.49.0"),
        ("skrifa", "0.50.0"),
        ("zune-core", "0.5.5"),
        ("zune-jpeg", "0.5.17"),
    )
}


def versions(lock: Path) -> dict[str, set[str]]:
    """Version set of every package with a `source` in `lock`."""
    found: dict[str, set[str]] = {}
    for package in tomllib.loads(lock.read_text(encoding="utf-8")).get("package", []):
        if "source" in package:
            found.setdefault(package["name"], set()).add(package["version"])
    return found


def misaligned(base: Path, other: Path, label: str = "") -> list[tuple[str, str, str]]:
    """`(package, versions in base, versions in other)` for every package both hold
    where `other` has a version `base` lacks, sorted by name."""
    first, second = versions(base), versions(other)
    return [
        (name, ", ".join(sorted(first[name])), ", ".join(sorted(second[name])))
        for name in sorted(first.keys() & second.keys())
        if {v for v in second[name] - first[name] if (label, name, v) not in KNOWN}
    ]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    args = parser.parse_args(argv)
    status = 0
    for base, other in PAIRS:
        if not (args.root / other).is_file():
            continue
        for name, in_base, in_other in misaligned(args.root / base, args.root / other, other):
            print(f"{other} vs {base}: {name} {in_other} against {in_base}")
            status = 1
    return status


if __name__ == "__main__":
    sys.exit(main())
