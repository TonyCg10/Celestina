#!/usr/bin/env python3
"""Reusable scanners for the suite architecture guard.

Each command prints findings to stdout. Scanner/configuration failures are
reported on stderr and return a non-zero status so the Bash caller can fail
closed instead of mistaking a broken scanner for a clean checkout.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import subprocess
import sys
import tomllib
from collections.abc import Iterable
from typing import Any


class ScannerError(RuntimeError):
    """A scanner could not inspect its complete declared input."""


def _normalized_project_path(raw: object, label: str) -> str:
    if not isinstance(raw, str):
        raise ScannerError(f"{label} must be a relative project path")
    path = pathlib.PurePosixPath(raw)
    if (
        path.is_absolute()
        or str(path) != raw
        or raw in {"", "."}
        or any(part in {"", ".", ".."} for part in path.parts)
    ):
        raise ScannerError(f"{label} is not a normalized project path: {raw}")
    return raw


def _normalized_commit_roots(raw: object, label: str) -> tuple[str, ...]:
    if not isinstance(raw, list) or not raw:
        raise ScannerError(f"{label} must contain directory roots")
    roots: list[str] = []
    for value in raw:
        if not isinstance(value, str) or not value.endswith("/"):
            raise ScannerError(f"{label} requires roots ending in '/': {value}")
        path = pathlib.PurePosixPath(value)
        if (
            path.is_absolute()
            or str(path) + "/" != value
            or any(part in {"", ".", ".."} for part in path.parts)
        ):
            raise ScannerError(f"{label} contains a non-normalized root: {value}")
        roots.append(value)
    return tuple(dict.fromkeys(roots))


def canonical_evidence_root_for_prefix(
    registry: dict[str, Any], prefix: str
) -> str | None:
    """Return the only evidence root allowed to close debt for a prefix.

    Suite and primary project prefixes own durable evidence. Component prefixes
    intentionally return ``None`` because their narrow atomic scope cannot own
    a ledger/evidence record.
    """

    suite = registry.get("suite")
    if not isinstance(suite, dict) or not isinstance(suite.get("commit_prefix"), str):
        raise ScannerError("registry suite.commit_prefix is missing or invalid")
    if prefix == suite["commit_prefix"]:
        return "docs/evidence"

    projects = registry.get("projects", [])
    if not isinstance(projects, list):
        raise ScannerError("registry projects must be a list")
    matches: list[str] = []
    for index, project in enumerate(projects):
        if not isinstance(project, dict):
            raise ScannerError(f"registry projects[{index}] must be a table")
        if project.get("commit_prefix") != prefix:
            continue
        owner = _normalized_project_path(
            project.get("path"), f"projects[{index}].path"
        )
        matches.append(f"{owner}/docs/evidence")
    if len(matches) > 1:
        raise ScannerError(f'registry prefix "{prefix}:" has multiple owners')
    return matches[0] if matches else None


def canonical_evidence_roots_for_source(
    registry: dict[str, Any], source: str
) -> tuple[str, ...]:
    """Return suite evidence plus registered project evidence owning source."""

    roots = ["docs/evidence"]
    projects = registry.get("projects", [])
    if not isinstance(projects, list):
        raise ScannerError("registry projects must be a list")
    for index, project in enumerate(projects):
        if not isinstance(project, dict):
            raise ScannerError(f"registry projects[{index}] must be a table")
        commit_roots = _normalized_commit_roots(
            project.get("commit_roots"), f"projects[{index}].commit_roots"
        )
        if not any(source.startswith(root) for root in commit_roots):
            continue
        owner = _normalized_project_path(
            project.get("path"), f"projects[{index}].path"
        )
        roots.append(f"{owner}/docs/evidence")
    return tuple(dict.fromkeys(roots))


def is_canonical_evidence_path(path: str, roots: Iterable[str]) -> bool:
    candidate = pathlib.PurePosixPath(path)
    if (
        candidate.is_absolute()
        or str(candidate) != path
        or candidate.suffix != ".md"
        or any(part in {"", ".", ".."} for part in candidate.parts)
    ):
        return False
    return any(path.startswith(f"{root}/") for root in roots)


def parse_architecture_baseline(
    text: str, source: str
) -> dict[tuple[str, str], int]:
    result: dict[tuple[str, str], int] = {}
    for number, raw in enumerate(text.splitlines(), 1):
        if not raw or raw.startswith("#"):
            continue
        parts = raw.split("\t")
        if (
            len(parts) != 3
            or parts[0] != "lines"
            or not parts[2].isdigit()
            or int(parts[2]) <= 0
        ):
            raise ScannerError(f"{source}:{number}: invalid architecture baseline row")
        key = (parts[0], parts[1])
        if key in result:
            raise ScannerError(f"{source}:{number}: duplicate architecture baseline row")
        result[key] = int(parts[2])
    return result


def check_architecture_baseline_history(
    root: pathlib.Path,
    compare_ref: str,
    current_path: pathlib.Path,
    registry_path: pathlib.Path,
) -> None:
    """Reject new/raised debt and non-canonical resolution evidence."""

    try:
        old_text = subprocess.run(
            ["git", "show", f"{compare_ref}:scripts/architecture-baseline.tsv"],
            cwd=root,
            check=True,
            capture_output=True,
            text=True,
        ).stdout
        changed_paths = set(
            subprocess.run(
                ["git", "diff", "--name-only", "--no-renames", compare_ref, "--"],
                cwd=root,
                check=True,
                capture_output=True,
                text=True,
            ).stdout.splitlines()
        )
        changed_paths.update(
            subprocess.run(
                ["git", "ls-files", "--others", "--exclude-standard"],
                cwd=root,
                check=True,
                capture_output=True,
                text=True,
            ).stdout.splitlines()
        )
        current_text = current_path.read_text(encoding="utf-8")
        with registry_path.open("rb") as handle:
            registry = tomllib.load(handle)
    except (OSError, UnicodeError, subprocess.CalledProcessError, tomllib.TOMLDecodeError) as error:
        raise ScannerError(f"could not inspect architecture baseline history: {error}") from error

    old = parse_architecture_baseline(old_text, compare_ref)
    current = parse_architecture_baseline(current_text, str(current_path))

    def has_resolution_evidence(source: str) -> bool:
        marker = f"- **Resolved architecture debt:** `{source}`"
        roots = canonical_evidence_roots_for_source(registry, source)
        for path in sorted(changed_paths):
            if not is_canonical_evidence_path(path, roots):
                continue
            candidate = root / path
            if candidate.is_symlink() or not candidate.is_file():
                continue
            try:
                lines = candidate.read_text(encoding="utf-8").splitlines()
            except (OSError, UnicodeError):
                continue
            if marker in (line.strip() for line in lines):
                return True
        return False

    errors: list[str] = []
    for key, maximum in current.items():
        kind, name = key
        if key not in old:
            errors.append(f"new baseline debt {kind}: {name} ({maximum})")
        elif maximum > old[key]:
            errors.append(f"baseline raised: {kind} {name} {old[key]} -> {maximum}")
    for kind, name in sorted(set(old) - set(current)):
        if kind == "lines" and (
            name not in changed_paths or not has_resolution_evidence(name)
        ):
            errors.append(
                "baseline row removed without a changed source and canonical "
                f"resolution evidence: {name}"
            )
    if errors:
        raise ScannerError("\n".join(errors))


def scan_dependency_metadata() -> None:
    raw = sys.stdin.read()
    if not raw.strip():
        raise ScannerError("cargo metadata produced no JSON")
    try:
        data = json.loads(raw)
    except json.JSONDecodeError as error:
        raise ScannerError(f"cargo metadata produced invalid JSON: {error}") from error

    banned = re.compile(
        r"^(?:cxx[-_]qt.*|qmetaobject.*|qml.*|qt(?:6)?(?:[-_].*|types)?|"
        r"niri(?:[-_].*)?|gtk4?(?:[-_].*)?|gdk4?(?:[-_].*)?|libadwaita.*|"
        r"iced(?:[-_].*)?|slint(?:[-_].*)?|egui(?:[-_].*)?|eframe(?:[-_].*)?|"
        r"winit(?:[-_].*)?|tao(?:[-_].*)?|relm4(?:[-_].*)?|smithay(?:[-_].*)?|"
        r"wayland[-_]client|wayland[-_]protocols(?:[-_].*)?)$"
    )
    for package in data.get("packages", []):
        package_name = package.get("name", "<unknown>")
        for dependency in package.get("dependencies", []):
            name = dependency.get("name", "")
            if banned.match(name):
                alias = dependency.get("rename")
                suffix = f" (alias {alias})" if alias else ""
                print(f"{package_name}: {name}{suffix}")


def load_registry(registry_raw: str) -> dict[str, Any]:
    try:
        with pathlib.Path(registry_raw).open("rb") as handle:
            return tomllib.load(handle)
    except tomllib.TOMLDecodeError as error:
        raise ScannerError(f"{registry_raw}: invalid registry: {error}") from error


RUST_APPLICATION_KIND = "rust-application"
# Kinds whose Rust sources no application guard reads. Any other kind is
# unknown, and the guard fails on it instead of skipping the project in silence.
OTHER_KINDS = frozenset(
    {"rust-shell", "rust-workspace", "android-application", "data-package"}
)


def registry_rust_applications(registry: dict[str, Any]) -> list[tuple[str, str]]:
    """Return (id, path) for every registered Rust application.

    The guards that read an application's Rust sources (the activation
    contract) take it from here. A project whose kind is neither a Rust
    application nor a known other kind is an error, and so is an id
    registered twice.
    """

    rows: list[tuple[str, str]] = []
    seen: set[str] = set()
    for index, project in enumerate(registry.get("projects", [])):
        label = f"projects[{index}]"
        if not isinstance(project, dict):
            raise ScannerError(f"{label} must be a table")
        kind = project.get("kind")
        if not isinstance(kind, str) or not kind:
            raise ScannerError(f"{label}.kind is missing or invalid")
        if kind != RUST_APPLICATION_KIND:
            if kind not in OTHER_KINDS:
                raise ScannerError(f"{label}: kind '{kind}' is not known to the guards")
            continue
        identifier = project.get("id")
        if not isinstance(identifier, str) or not identifier:
            raise ScannerError(f"{label}.id is missing or invalid")
        if identifier in seen:
            raise ScannerError(f"{label}.id is registered twice: {identifier}")
        seen.add(identifier)
        rows.append((identifier, _normalized_project_path(project.get("path"), f"{label}.path")))
    return rows


def print_registry_rust_applications(registry_raw: str) -> None:
    registry = load_registry(registry_raw)
    for row in registry_rust_applications(registry):
        print("\t".join(row))


def parse_arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser()
    subparsers = parser.add_subparsers(dest="command", required=True)

    history = subparsers.add_parser("baseline-history")
    history.add_argument("compare_ref")
    history.add_argument("baseline", type=pathlib.Path)
    history.add_argument("registry", type=pathlib.Path)
    history.add_argument("--root", type=pathlib.Path, default=pathlib.Path.cwd())

    rust_applications = subparsers.add_parser("registry-rust-applications")
    rust_applications.add_argument("registry")

    subparsers.add_parser("dependency-metadata")
    return parser.parse_args()


def main() -> int:
    arguments = parse_arguments()
    try:
        if arguments.command == "baseline-history":
            check_architecture_baseline_history(
                arguments.root.resolve(),
                arguments.compare_ref,
                arguments.baseline.resolve(),
                arguments.registry.resolve(),
            )
        elif arguments.command == "registry-rust-applications":
            print_registry_rust_applications(arguments.registry)
        else:
            scan_dependency_metadata()
    except (OSError, UnicodeError, ScannerError) as error:
        print(f"architecture scanner: ERROR: {error}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
