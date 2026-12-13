#!/usr/bin/env python3
"""Print a one-line-per-file map of a repository's code, from its header comments.

    code_map.py [PATH ...] [--symbols]

Each source file under PATH (default: the `roots` of the repository's
`.code-map.toml`, else the whole repository) is listed by directory with the
first sentence of its header comment; a file without one shows its public
items instead, and `--symbols` adds them to every file. With `fork_base` in
`.code-map.toml`, a `*` marks the files changed since that revision. The map
is generated from the code each time, so it is never stale.

Installed as `~/.local/bin/code-map` by scripts/install-code-map.sh, it maps
whichever repository PATH (or the current directory) is in. Exit 0 with the
map, 1 on a configuration or Git error, 2 on a usage error or a PATH
outside the repository.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field
import fnmatch
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib

CONFIG = ".code-map.toml"
SENTENCE_LIMIT = 160
SYMBOL_LIMIT = 8
HEAD_LINES = 80

SUFFIX_KINDS = {
    ".rs": "rust",
    ".py": "python",
    ".qml": "qml",
    ".sh": "shell",
    ".cpp": "c",
    ".cc": "c",
    ".h": "c",
    ".hpp": "c",
    ".kt": "kotlin",
}
SKIPPED_DIRECTORIES = {".git", "target", "build", "node_modules", "__pycache__", "dist", ".landing"}

# Lines that may precede a header without being one.
PREAMBLE = {
    "rust": re.compile(r"#!\[|#\["),
    "python": re.compile(r"#!|# -\*-|# vim:|# type:|from __future__ "),
    "shell": re.compile(r"#!|set -|# shellcheck |# vim:"),
    "qml": re.compile(r"import |pragma "),
    "c": re.compile(r"#pragma |#ifndef |#define |#if |#endif"),
    "kotlin": re.compile(r"package |import |@file:"),
}
# A one-line license tag, and the words that open a license paragraph.
LICENSE_TAG = re.compile(r"SPDX-License-Identifier", re.IGNORECASE)
LICENSE = re.compile(
    r"SPDX-License-Identifier|Copyright\b|\(c\) \d{4}|Licensed under|All rights reserved"
    r"|Permission is hereby granted",
    re.IGNORECASE,
)
# The suite's language marker on a file's first lines, not a description.
MARKER = re.compile(r"\s*language-contract:")
# A banner: a comment made of rule characters, around an optional title.
BANNER_RULE = "-=─━═*#_~"
BANNER = re.compile(rf"\s*[{BANNER_RULE}]{{2,}}(?:\s+(.*?)\s+[{BANNER_RULE}]{{2,}})?\s*")
SENTENCE_END = re.compile(r"(?<=[.!?])\s+(?=[A-Z`(\[\"'])")
ABBREVIATIONS = {"e.g.", "i.e.", "etc.", "vs.", "cf.", "approx."}

SYMBOL_PATTERNS = {
    "rust": re.compile(
        r"pub (?:(?:async|const|unsafe|extern \"C\")\s+)*"
        r"(fn|struct|enum|trait|mod|const|static|type|union)\s+([A-Za-z_]\w*)"
    ),
    "python": re.compile(r"(?:async\s+)?(def|class)\s+([A-Za-z]\w*)"),
    "shell": re.compile(r"([A-Za-z_][\w-]*)\s*\(\)\s*\{"),
    "c": re.compile(r"(class|struct)\s+([A-Za-z_]\w*)(?![\w\s]*;)"),
    "kotlin": re.compile(
        r"(?:(?:public|private|internal|protected|data|sealed|abstract|open|enum|annotation"
        r"|inline|value|suspend|override|fun)\s+)*?(class|object|interface|fun)\s+"
        r"(?:<[^>]*>\s*)?([A-Za-z_]\w*)"
    ),
}
QML_ROOT = re.compile(r"([A-Z][\w.]*)\s*\{")
QML_SIGNAL = re.compile(r" {4}signal\s+(\w+)")


class MapError(Exception):
    """A configuration or Git failure, reported on one line."""


@dataclass
class Config:
    roots: list[str] = field(default_factory=lambda: ["."])
    skip: list[str] = field(default_factory=list)
    fork_base: str | None = None


def _head(path: Path) -> list[str]:
    try:
        with path.open(encoding="utf-8-sig", errors="replace") as source:
            return [line.rstrip("\n") for _, line in zip(range(HEAD_LINES), source)]
    except OSError:
        return []


def kind_for(name: str, first_line: str) -> str | None:
    """The language of a file named `name` whose first line is `first_line`."""
    suffix = Path(name).suffix
    if suffix:
        return SUFFIX_KINDS.get(suffix)
    if not first_line.startswith("#!"):
        return None
    if "python" in first_line:
        return "python"
    return "shell" if re.search(r"\b(ba|da|z)?sh\b", first_line) else None


def kind_of(path: Path) -> str | None:
    first = [""] if path.suffix else _head(path)[:1]
    return kind_for(path.name, first[0] if first else "")


def is_source(path: Path) -> bool:
    if path.suffix:
        return path.suffix in SUFFIX_KINDS
    return os.access(path, os.X_OK) and kind_of(path) is not None


def first_sentence(parts: list[str]) -> str | None:
    text = " ".join(" ".join(parts).split())
    if not text:
        return None
    for end in SENTENCE_END.finditer(text):
        last = text[: end.start()].rsplit(" ", 1)[-1].lower()
        if last in ABBREVIATIONS or re.fullmatch(r"(?:[a-z]\.){2,}", last):
            continue
        text = text[: end.start()]
        break
    if len(text) > SENTENCE_LIMIT:
        text = text[: SENTENCE_LIMIT - 1].rstrip() + "…"
    return text


def banner_title(text: str) -> str | None:
    """The title of a banner comment ('' for a bare rule), or None when it is no banner."""
    match = BANNER.fullmatch(text)
    if match is None:
        return None
    return (match.group(1) or "").strip()


def _python_docstring(lines: list[str], start: int) -> str | None:
    opening = lines[start].lstrip()
    match = re.match(r"[rRuU]?(\"\"\"|''')", opening)
    if not match:
        return None
    quote = match.group(1)
    body = opening[match.end():]
    parts: list[str] = []
    for line in [body, *lines[start + 1 :]]:
        if quote in line:
            parts.append(line.split(quote, 1)[0])
            break
        if not line.strip() and parts:
            break
        parts.append(line)
    return first_sentence(parts)


def _paragraph(texts: list[str]) -> list[str]:
    """The first paragraph of a comment's lines, banners left out."""
    paragraph: list[str] = []
    for text in texts:
        if not text.strip() or banner_title(text) is not None:
            if paragraph:
                break
            continue
        paragraph.append(text)
    return paragraph


def _comment_text(kind: str, line: str) -> str | None:
    """The text of a header comment line, or None when the line is no comment."""
    if kind == "rust":
        return line[3:] if line.startswith("//!") else None
    if kind in ("python", "shell"):
        return line[1:] if line.startswith("#") and not line.startswith("#!") else None
    if line.startswith("//"):
        return line.lstrip("/").removeprefix("!")
    return None


def _block_header(texts: list[str], kind: str, is_doc: bool) -> list[str]:
    """A closed `/* */` block's header lines, or [] when it is a license or, in Rust, no doc."""
    if LICENSE.search(" ".join(texts)) or (kind == "rust" and not is_doc):
        return []
    return _paragraph(texts)


def header_of(lines: list[str], kind: str) -> str | None:
    """The first sentence of the header comment in a file's first `lines`, or None.

    The header is the first comment before code. Each language's preamble
    (shebangs, attributes, imports, pragmas), license lines and banners are
    passed over; in Rust only `//!` and `/*!` are documentation, so plain
    comments before them (a language-contract marker, a provenance note) are
    passed over too. A banner's title is the header when nothing else is.
    """
    parts: list[str] = []
    fallback: str | None = None
    block: list[str] | None = None
    block_is_doc = False
    in_attribute = False
    in_license = False
    for index, raw in enumerate(lines):
        line = raw.strip()
        if in_attribute:
            in_attribute = not line.split("//", 1)[0].rstrip().endswith("]")
            continue
        if block is not None:
            block.append(line.split("*/", 1)[0].lstrip("*").strip())
            if "*/" in line:
                parts, block = _block_header(block, kind, block_is_doc), None
                if parts:
                    break
            continue
        if not line:
            if parts:
                break
            in_license = False
            continue
        if not parts and PREAMBLE[kind].match(line):
            in_attribute = kind == "rust" and not line.split("//", 1)[0].rstrip().endswith("]")
            continue
        if kind == "python" and not parts:
            docstring = _python_docstring(lines, index)
            if docstring is not None:
                return docstring
        if kind not in ("python", "shell") and line.startswith("/*"):
            if parts:
                break
            block_is_doc = line.startswith(("/*!", "/**"))
            rest = line[3:] if block_is_doc else line[2:]
            first = rest.split("*/", 1)[0].lstrip("*").strip()
            if "*/" in rest:
                parts = _block_header([first], kind, block_is_doc)
                if parts:
                    break
                continue
            block = [first]
            continue
        if kind == "rust" and line.startswith("//") and not line.startswith("//!"):
            if parts:
                break
            continue
        text = _comment_text(kind, line)
        if text is None:
            break
        if not parts and MARKER.match(text):
            continue
        if LICENSE.search(text):
            if parts:
                break
            in_license = not LICENSE_TAG.search(text)
            continue
        if in_license:
            # The rest of a license paragraph, up to an empty comment line.
            in_license = bool(text.strip())
            continue
        title = banner_title(text)
        if title is not None:
            if parts:
                break
            fallback = fallback or title or None
            continue
        if not text.strip():
            if parts:
                break
            continue
        parts.append(text)
    return first_sentence(parts) or fallback


def header(path: Path) -> str | None:
    """The first sentence of the file's header comment, or None."""
    kind = kind_of(path)
    return None if kind is None else header_of(_head(path), kind)


def symbols(path: Path) -> list[str]:
    """The file's top-level public items, at most SYMBOL_LIMIT then `…`."""
    kind = kind_of(path)
    if kind is None:
        return []
    try:
        lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    except OSError:
        return []
    found: list[str] = []
    if kind == "qml":
        root = next((m.group(1) for line in lines if (m := QML_ROOT.match(line))), None)
        found = ([root] if root else []) + [
            f"signal {m.group(1)}" for line in lines if (m := QML_SIGNAL.match(line))
        ]
    elif kind == "shell":
        found = [f"{m.group(1)}()" for line in lines if (m := SYMBOL_PATTERNS[kind].match(line))]
    else:
        found = [
            f"{m.group(1)} {m.group(2)}"
            for line in lines
            if (m := SYMBOL_PATTERNS[kind].match(line))
        ]
    if len(found) > SYMBOL_LIMIT:
        found = found[:SYMBOL_LIMIT] + ["…"]
    return found


def load_config(repo: Path) -> Config:
    path = repo / CONFIG
    if not path.is_file():
        return Config()
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise MapError(f"cannot read {path}: {error}") from error
    config = Config()
    for key in ("roots", "skip"):
        value = data.get(key, getattr(config, key))
        if not isinstance(value, list) or not all(isinstance(item, str) for item in value):
            raise MapError(f"{path}: `{key}` must be a list of strings")
        setattr(config, key, value)
    base = data.get("fork_base")
    if base is not None and not isinstance(base, str):
        raise MapError(f"{path}: `fork_base` must be a string")
    config.fork_base = base
    return config


def skipped(relative: str, config: Config) -> bool:
    return any(
        fnmatch.fnmatchcase(relative, glob) or fnmatch.fnmatchcase("/" + relative, glob)
        for glob in config.skip
    )


def source_files(repo: Path, paths: list[Path], config: Config) -> list[Path]:
    """Every source file under `paths`, sorted by repository path."""
    found: set[Path] = set()
    for start in paths:
        candidates = [start] if start.is_file() else []
        for directory, names, files in os.walk(start):
            names[:] = [
                name
                for name in names
                if name not in SKIPPED_DIRECTORIES and not name.startswith(".cargo-target")
            ]
            candidates.extend(Path(directory) / name for name in files)
        for path in candidates:
            relative = path.relative_to(repo).as_posix()
            if path.is_file() and not path.is_symlink() and is_source(path) and not skipped(relative, config):
                found.add(path)
    return sorted(found, key=lambda path: path.relative_to(repo).as_posix())


def git(repo: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", "-C", str(repo), *args],
        check=False,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        errors="surrogateescape",
    )


def changed_since(repo: Path, base: str) -> set[str]:
    """Repository paths that differ from `base`, committed or not, and untracked ones."""
    if git(repo, "rev-parse", "--verify", "--quiet", f"{base}^{{commit}}").returncode != 0:
        raise MapError(f"fork_base `{base}` is not a commit of {repo}")
    diff = git(repo, "diff", "--name-only", "--no-renames", "-z", base)
    untracked = git(repo, "ls-files", "-z", "--others", "--exclude-standard")
    for result in (diff, untracked):
        if result.returncode != 0:
            raise MapError(f"git failed: {result.stderr.strip()}")
    return set((diff.stdout + untracked.stdout).split("\0")) - {""}


def render(
    repo: Path, files: list[Path], changed: set[str], base: str | None, *, with_symbols: bool
) -> str:
    title = f"# code map: {len(files)} files"
    if base:
        title += f"; * = changed since {base}"
    lines = [title]
    groups: dict[str, list[Path]] = {}
    for path in files:
        groups.setdefault(path.parent.relative_to(repo).as_posix(), []).append(path)
    for directory, members in groups.items():
        lines.append(f"{'' if directory == '.' else directory}/")
        width = max(len(path.name) for path in members)
        for path in members:
            relative = path.relative_to(repo).as_posix()
            marker = "* " if relative in changed else "  "
            text = header(path)
            items = symbols(path) if with_symbols or text is None else []
            if text is None:
                text = "[no header]" + (f" {', '.join(items)}" if items else "")
            elif items:
                text += f"  {{{', '.join(items)}}}"
            lines.append(f"  {marker}{path.name:<{width}}  {text}")
    return "\n".join(lines) + "\n"


def repository_of(start: Path) -> Path | None:
    directory = start if start.is_dir() else start.parent
    result = git(directory, "rev-parse", "--show-toplevel")
    return Path(result.stdout.strip()).resolve() if result.returncode == 0 else None


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("paths", nargs="*", metavar="PATH")
    parser.add_argument("--symbols", action="store_true", help="add public items to every file")
    args = parser.parse_args(argv)
    starts = [Path(path).resolve() for path in args.paths]
    repo = repository_of(starts[0] if starts else Path.cwd())
    if repo is None:
        print(f"code-map: {starts[0] if starts else Path.cwd()} is not in a Git repository", file=sys.stderr)
        return 2
    try:
        config = load_config(repo)
        targets = starts or [(repo / root).resolve() for root in config.roots]
        for target in targets:
            if not target.exists() or not target.is_relative_to(repo):
                print(f"code-map: {target} is not a path of {repo}", file=sys.stderr)
                return 2
        changed = changed_since(repo, config.fork_base) if config.fork_base else set()
    except MapError as error:
        print(f"code-map: {error}", file=sys.stderr)
        return 1
    files = source_files(repo, targets, config)
    sys.stdout.write(render(repo, files, changed, config.fork_base, with_symbols=args.symbols))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
