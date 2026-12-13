#!/usr/bin/env python3
"""Refuse a commit that adds a source file without a header comment.

    check-code-headers.py --root ROOT

The code map (scripts/code_map.py) describes each file by the first sentence
of its header, so a file added without one is a hole in every later session's
map. Only additions are checked, as staged in ROOT's index: a renamed or
edited file keeps whatever it had, and today's files without a header can
gain one in any later unit. Symlinks, submodules, files under
`.code-map.toml`'s `skip` globs and files that are not source are ignored.
Exit 0 when every addition has a header, 1 otherwise with one line per file,
2 when Git or the configuration fails.
"""

from __future__ import annotations

import argparse
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))

import code_map  # noqa: E402  (the scripts directory is not a package)

# Index modes that hold no text of their own.
LINK_MODES = {"120000", "160000"}


def added_blobs(root: Path) -> list[tuple[str, str, str]]:
    """(path, mode, blob) of each file the index adds against HEAD; a rename is no addition."""
    result = code_map.git(
        root,
        "diff",
        "--cached",
        "--raw",
        "-z",
        "--full-index",
        "--find-renames",
        "--diff-filter=A",
    )
    if result.returncode != 0:
        raise code_map.MapError(f"git diff --cached failed: {result.stderr.strip()}")
    fields = result.stdout.split("\0")
    added = []
    for meta, path in zip(fields[0::2], fields[1::2]):
        _old_mode, mode, _old_blob, blob, _status = meta.lstrip(":").split(" ")
        added.append((path, mode, blob))
    return added


def staged_head(root: Path, blob: str) -> list[str]:
    """The first lines of a staged blob, decoded as the map decodes a file."""
    content = subprocess.run(
        ["git", "-C", str(root), "cat-file", "blob", blob],
        check=True,
        stdin=subprocess.DEVNULL,
        capture_output=True,
    ).stdout
    text = content.decode("utf-8-sig", errors="replace")
    return text.splitlines()[: code_map.HEAD_LINES]


def missing_headers(root: Path) -> list[str]:
    config = code_map.load_config(root)
    missing: list[str] = []
    for relative, mode, blob in added_blobs(root):
        if mode in LINK_MODES or code_map.skipped(relative, config):
            continue
        suffix = Path(relative).suffix
        if suffix and suffix not in code_map.SUFFIX_KINDS:
            continue
        if not suffix and mode != "100755":
            continue
        lines = staged_head(root, blob)
        kind = code_map.kind_for(relative, lines[0] if lines else "")
        if kind is not None and code_map.header_of(lines, kind) is None:
            missing.append(relative)
    return missing


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--root", type=Path, default=Path.cwd())
    args = parser.parse_args(argv)
    try:
        missing = missing_headers(args.root.resolve())
    except (code_map.MapError, subprocess.CalledProcessError, OSError, UnicodeError, ValueError) as error:
        print(f"code header: {error}", file=sys.stderr)
        return 2
    for relative in missing:
        print(
            f"code header: {relative} starts with no header comment; "
            "add one line that says what the file is",
            file=sys.stderr,
        )
    return 1 if missing else 0


if __name__ == "__main__":
    raise SystemExit(main())
