#!/usr/bin/env python3
"""Run a project's fast checks in a session worktree and stamp the inputs they passed on.

`python3 scripts/session-checks.py celestina` runs the shell's three fast
checks from `celestina/` (fmt, clippy, the tests, in the dev profile) and
`... cuprita`, `... hematita` and `... selenita` the same three from
`cuprita/`, `hematita/` and `selenita/` (and `... magnetita`, `... grafita`,
`... calcita`, `... pirita`, `... turmalina`, `... barita`, `... malaquita`, `... fluorita` and `... siderita`
from `magnetita/`, `grafita/`, `calcita/`, `pirita/`, `turmalina/`, `barita/`, `malaquita/`, `fluorita/`
and `siderita/`; Fluorita's on its whole workspace), in the worktree's own
`target/session-checks` and without inherited Rust flags. When every one exits 0 and the inputs did not move while they ran, it writes an
empty stamp named by the inputs' digest (`production_artifact.stamp_digest`)
under `$XDG_STATE_HOME/celestina/check-stamps/<project>/`. A small landing
whose tip has the same digest skips clippy and the tests
(`verify-production.sh`). Stamps older than 14 days are deleted on every run.

It refuses to run outside a session worktree and in the canonical checkout,
so a stamp always comes from a session's own run.

Every run is recorded, passed or failed, in `target/session-checks-runs.jsonl`
of the worktree, and the last line it prints says how many runs the worktree
has had. A record that cannot be written is a warning, never a failure.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import time
import tomllib

from production_artifact import (
    STAMP_DIRECTORY_ENV,
    ContractError,
    default_stamp_store,
    project_contract,
    stamp_digest,
    stamp_directory,
    session_worktree_marker,
)


PREFIX = "session-checks: "
# The three checks of a Rust application that is one package.
PACKAGE_CHECKS: tuple[tuple[str, ...], ...] = (
    ("cargo", "fmt", "--all", "--", "--check"),
    ("cargo", "clippy", "--all-targets", "--locked", "--", "-D", "warnings"),
    ("cargo", "test", "--locked"),
)
# The fast checks each project's AGENTS.md names, run from its directory.
FAST_CHECKS: dict[str, tuple[tuple[str, ...], ...]] = {
    "celestina": (
        ("cargo", "fmt", "--all", "--", "--check"),
        ("cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"),
        ("cargo", "test", "--workspace", "--locked"),
    ),
    "cuprita": PACKAGE_CHECKS,
    "hematita": PACKAGE_CHECKS,
    "selenita": PACKAGE_CHECKS,
    "magnetita": PACKAGE_CHECKS,
    "grafita": PACKAGE_CHECKS,
    "calcita": PACKAGE_CHECKS,
    "pirita": PACKAGE_CHECKS,
    "turmalina": PACKAGE_CHECKS,
    # The window and `barita-parts` are one workspace, so `--workspace`.
    "barita": (
        ("cargo", "fmt", "--all", "--", "--check"),
        ("cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"),
        ("cargo", "test", "--workspace", "--locked"),
    ),
    "malaquita": PACKAGE_CHECKS,
    # The window and the `edit` package are one workspace, so `--workspace`.
    "fluorita": (
        ("cargo", "fmt", "--all", "--", "--check"),
        ("cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"),
        ("cargo", "test", "--workspace", "--locked"),
    ),
    # The browser's packages are one workspace; its pure domain, `berilo-core`,
    # lives in `celestina-rs/`. Both lists cover what
    # `berilo/scripts/verify-production.sh` checks (test-session-checks.py
    # compares them). The security harness (CEF and the vault against a local
    # Vaultwarden) is part of the battery (plan chunk 20). The CEF header link
    # comes first: git cannot hold it, and a fresh worktree has none.
    "berilo": (
        ("scripts/cef-sistema.sh",),
        ("cargo", "fmt", "--all", "--", "--check"),
        ("cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"),
        ("cargo", "test", "--workspace", "--locked"),
        ("scripts/security-harness.sh",),
        ("env", "-C", "../celestina-rs", "cargo", "fmt", "--all", "--", "--check"),
        ("env", "-C", "../celestina-rs", "cargo", "clippy", "--locked", "-p", "berilo-core",
         "--all-targets", "--", "-D", "warnings"),
        ("env", "-C", "../celestina-rs", "cargo", "test", "--locked", "-p", "berilo-core"),
    ),
    # The window, the `model` and the `parts` packages, so `--workspace`.
    "siderita": (
        ("cargo", "fmt", "--all", "--", "--check"),
        ("cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"),
        ("cargo", "test", "--workspace", "--locked"),
    ),
}
# Fixtures replace the commands with a JSON list of argument lists; honoured
# only together with a fixture stamp store other than the real one, so a stray
# variable never stamps the real store without the real checks.
COMMANDS_ENV = "CELESTINA_SESSION_CHECKS_COMMANDS"
STAMP_MAX_AGE_DAYS = 14
# Where the checks build, under the worktree: never the shared session target,
# whose crates another worktree may have built from other sources (Cargo
# judges freshness by mtime, so older files here would reuse them).
# `worktree.sh close` removes it with the worktree.
SESSION_TARGET = "target/session-checks"
# One JSON line per run, appended when a run ends for any reason once its
# commands could start (a refusal is not a run): {"project", "tip", "exit", "seconds", "stamped"}. It
# is under target/, which is no input of the stamp. The landing counts its
# valid lines and prints the count, so a unit that ran the checks many times
# says so.
RUNS_FILE = "target/session-checks-runs.jsonl"
# Variables that change what the checks compile, with which tools, or how they
# run (another compiler, flags, a profile, a target, a test runner, another
# clippy.toml); the child runs without any of them.
DROPPED_PREFIXES = ("CARGO_BUILD_", "CARGO_PROFILE_", "CARGO_TARGET_", "CARGO_ENCODED_", "CLIPPY_", "RUSTC_")
DROPPED_VARIABLES = ("RUSTC", "RUSTDOC", "RUSTFLAGS", "RUSTDOCFLAGS")


def dropped(name: str) -> bool:
    return name in DROPPED_VARIABLES or name.startswith(DROPPED_PREFIXES)


class Refusal(RuntimeError):
    pass


def check_worktree(root: Path) -> None:
    marker = session_worktree_marker(root)
    if marker is None:
        raise Refusal(
            "run it in a session worktree (scripts/worktree.sh open); a stamp "
            "must come from a session's own run"
        )
    try:
        canonical = tomllib.loads(marker.read_text(encoding="utf-8")).get("canonical")
    except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
        raise Refusal(f"cannot read {marker.name}: {error}") from error
    if isinstance(canonical, str) and canonical and Path(canonical).resolve() == root.resolve():
        raise Refusal("this is the canonical checkout; run it in a session worktree")


def fast_checks(project_id: str) -> list[list[str]]:
    override = os.environ.get(COMMANDS_ENV)
    if override is not None:
        store = os.environ.get(STAMP_DIRECTORY_ENV)
        if not store:
            raise Refusal(f"{COMMANDS_ENV} needs {STAMP_DIRECTORY_ENV} (fixtures only)")
        if Path(store).resolve() == default_stamp_store().resolve():
            raise Refusal(f"{COMMANDS_ENV} cannot stamp the real stamp store")
        try:
            commands = json.loads(override)
        except json.JSONDecodeError as error:
            raise Refusal(f"{COMMANDS_ENV} is not JSON: {error}") from error
        if not isinstance(commands, list) or not commands or not all(
            isinstance(command, list) and command and all(isinstance(part, str) for part in command)
            for command in commands
        ):
            raise Refusal(f"{COMMANDS_ENV} must be a non-empty list of argument lists")
        return commands
    if project_id not in FAST_CHECKS:
        raise Refusal(f"{project_id} has no fast checks; known: {', '.join(sorted(FAST_CHECKS))}")
    return [list(command) for command in FAST_CHECKS[project_id]]


def prune(directory: Path) -> None:
    if not directory.is_dir():
        return
    cutoff = time.time() - STAMP_MAX_AGE_DAYS * 24 * 60 * 60
    for stamp in directory.iterdir():
        try:
            if stamp.is_file() and stamp.stat().st_mtime < cutoff:
                stamp.unlink()
        except OSError:
            continue


def run(project_id: str, registry_path: Path) -> int:
    root, registry, project = project_contract(registry_path, project_id)
    check_worktree(root)
    commands = fast_checks(project_id)
    directory = stamp_directory(project_id)
    prune(directory)
    cwd = root / project.get("path", ".")
    environment = {
        name: value for name, value in os.environ.items() if not dropped(name)
    }
    if (root / "target").is_symlink():
        raise Refusal(
            "target/ is a link, so the checks' target would not be this worktree's own; "
            "remove the link and run again"
        )
    environment["CARGO_TARGET_DIR"] = str(root / SESSION_TARGET)

    before = stamp_digest(root, registry, project)
    started = time.monotonic()
    code = 1
    stamped = False
    try:
        for command in commands:
            shown = shlex.join(command)
            print(f">> {shown}", flush=True)
            step = time.monotonic()
            code = subprocess.run(command, cwd=cwd, env=environment, check=False).returncode
            print(f">> {shown}: exit {code} in {time.monotonic() - step:.1f} s", flush=True)
            if code != 0:
                print(f"{PREFIX}{shown} failed (exit {code}); no stamp", file=sys.stderr)
                return code
        after = stamp_digest(root, registry, project)
        if after != before:
            print(f"{PREFIX}the inputs changed during the checks; no stamp", file=sys.stderr)
            return 1

        directory.mkdir(parents=True, exist_ok=True)
        stamp = directory / after
        stamp.write_bytes(b"")
        stamped = True
        print(f"{PREFIX}stamp {stamp} ({time.monotonic() - started:.1f} s)")
        return 0
    finally:
        record_run(root, project_id, 0 if stamped else code or 1, time.monotonic() - started, stamped)


def tip(root: Path) -> str:
    try:
        result = subprocess.run(
            ["git", "rev-parse", "HEAD"], cwd=root, check=False, capture_output=True, text=True
        )
    except OSError:
        return ""
    return result.stdout.strip() if result.returncode == 0 else ""


def record_run(root: Path, project_id: str, code: int, seconds: float, stamped: bool) -> None:
    """Appends this run to the worktree's record and prints how many runs it holds."""
    line = json.dumps(
        {"project": project_id, "tip": tip(root), "exit": code, "seconds": round(seconds, 1), "stamped": stamped}
    )
    path = root / RUNS_FILE
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("a", encoding="utf-8") as record:
            record.write(line + "\n")
        count = sum(1 for text in path.read_text(encoding="utf-8").splitlines() if valid_record(text))
    except (OSError, UnicodeDecodeError) as error:
        print(f"{PREFIX}cannot record this run: {error}", file=sys.stderr)
        return
    print(f"{PREFIX}run {count} in this worktree")


def valid_record(text: str) -> bool:
    try:
        return isinstance(json.loads(text), dict)
    except json.JSONDecodeError:
        return False


def main() -> int:
    default_registry = Path(__file__).resolve().parent.parent / "docs" / "projects.toml"
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--registry", type=Path, default=default_registry)
    parser.add_argument("project")
    args = parser.parse_args()
    try:
        return run(args.project, args.registry)
    except Refusal as error:
        print(f"{PREFIX}{error}", file=sys.stderr)
        return 2
    except ContractError as error:
        print(f"{PREFIX}{error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
