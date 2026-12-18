#!/usr/bin/env python3
"""Print the cargo package selection a change needs: `--workspace` or `-p <crate> ...`.

`python3 scripts/affected-crates.py celestina/Cargo.toml` reads the changed
paths, repository-relative and one per line, from the file that
`CELESTINA_CHANGED_PATHS` names (land-unit.py writes it for each verify entry)
and prints the workspace members that hold one of them plus every member that
depends on a changed local crate, by any kind of dependency and at any depth
(`cargo metadata`). It prints `--workspace` when it cannot narrow: no list,
an empty one, a path in no local crate, a file at the workspace root (the
manifest, the lockfile, `clippy.toml`, the toolchain) or under its `.cargo/`,
every member affected, or `cargo metadata` failing. It always exits 0: the
wider answer is the safe one.

`--always <crate>` (repeatable) adds a member to every narrowed selection: a
crate whose tests read the sources of crates it does not depend on, which the
dependency graph cannot see.

When `CELESTINA_CRATES_NOTE` names a file, each answer is also appended to it
as `<workspace directory>: <selection>`, for the landing's evidence.
"""

from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
import sys

WORKSPACE = "--workspace"
CHANGED_ENV = "CELESTINA_CHANGED_PATHS"
NOTE_ENV = "CELESTINA_CRATES_NOTE"


def answer(chosen: str, manifest: str | None = None) -> int:
    """Print the selection and note it for the landing; a note that cannot be written is skipped."""
    print(chosen)
    note = os.environ.get(NOTE_ENV, "")
    if note and manifest:
        try:
            with open(note, "a") as notes:
                notes.write(f"{Path(manifest).resolve().parent.name}: {chosen}\n")
        except (OSError, ValueError):
            pass
    return 0


def selection(
    metadata: dict, repo: Path, changed: list[str], always: tuple[str, ...] = ()
) -> str:
    """The selection for `changed` (repository-relative) in the workspace `metadata` describes."""
    if not changed:
        return WORKSPACE
    workspace_root = Path(metadata["workspace_root"]).resolve()
    # Local crates: the members and the path dependencies outside the workspace.
    directories = {
        package["id"]: Path(package["manifest_path"]).resolve().parent
        for package in metadata["packages"]
        if package.get("source") is None
    }
    seeds: set[str] = set()
    for path in changed:
        absolute = repo / path
        if absolute.parent == workspace_root or workspace_root / ".cargo" in absolute.parents:
            return WORKSPACE
        holders = [
            (len(directory.parts), package)
            for package, directory in directories.items()
            if directory == absolute or directory in absolute.parents
        ]
        if not holders:
            return WORKSPACE
        seeds.add(max(holders)[1])
    dependents: dict[str, set[str]] = {}
    for node in metadata["resolve"]["nodes"]:
        for dependency in node["dependencies"]:
            dependents.setdefault(dependency, set()).add(node["id"])
    affected = set(seeds)
    pending = list(seeds)
    while pending:
        for dependent in dependents.get(pending.pop(), ()):
            if dependent not in affected:
                affected.add(dependent)
                pending.append(dependent)
    members = set(metadata["workspace_members"])
    names = {package["id"]: package["name"] for package in metadata["packages"]}
    chosen = affected & members
    if not chosen:
        return WORKSPACE
    chosen |= {member for member in members if names[member] in always}
    if chosen == members:
        return WORKSPACE
    return " ".join(f"-p {name}" for name in sorted(names[package] for package in chosen))


def main() -> int:
    arguments = sys.argv[1:]
    always = tuple(arguments[i + 1] for i in range(1, len(arguments) - 1, 2))
    if len(arguments) % 2 != 1 or any(flag != "--always" for flag in arguments[1::2]):
        print(
            "usage: affected-crates.py <workspace Cargo.toml> [--always <crate>]...",
            file=sys.stderr,
        )
        return answer(WORKSPACE)
    listed = os.environ.get(CHANGED_ENV, "")
    try:
        changed = [line for line in Path(listed).read_text().splitlines() if line] if listed else []
        if not changed:
            return answer(WORKSPACE, arguments[0])
        raw = subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--offline",
             "--manifest-path", arguments[0]],
            check=True,
            capture_output=True,
            text=True,
        ).stdout
        repo = Path(__file__).resolve().parent.parent
        return answer(selection(json.loads(raw), repo, changed, always), arguments[0])
    except (OSError, subprocess.CalledProcessError, ValueError, KeyError) as error:
        print(f"affected-crates: cannot narrow, checking the workspace: {error}", file=sys.stderr)
        return answer(WORKSPACE, arguments[0])


if __name__ == "__main__":
    raise SystemExit(main())
