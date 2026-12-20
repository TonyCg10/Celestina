#!/usr/bin/env python3
"""Land one unit branch on main from the canonical checkout.

    land-unit.py BRANCH --kind bug|milestone|release|maintenance [--summary TEXT]
                 [--accept-red-ci] [--smoke ID[,ID...]]
                 [--tier small|medium|large|critical]
    land-unit.py --continue
    land-unit.py --abort
    land-unit.py --followup
    land-unit.py --followup-start
    land-unit.py --followup-ack SHA

The steps follow docs/contracts/landing.md: preflight, unbump, rebase,
bump_version, checkout_canonical, pre_guards, build_if_stale, seal,
run_guards, commit_and_push, deploy, prune. The rebase happens in a
landing worktree at <parent>/<basename>.worktrees/.landing/, which also holds
the resumable state in .land-state.toml. Commits made there are temporary: the
only commit that reaches main is the sealed one, created in the canonical
checkout through the repository hooks.

Exit 0 when the unit landed, 1 when the landing stopped or failed, 2 on usage
errors. LAND_UNIT_GIT, LAND_UNIT_CARGO and LAND_UNIT_PYTHON override the
programs it runs; LAND_UNIT_NETWORK_TIMEOUT bounds a fetch or push (300 s);
LAND_UNIT_CI_STATUS replaces, or with `off` skips, the read of the latest
GitHub run on main of each workflow (`{workflow}` in it stands for the file name);
LAND_UNIT_WORKTREE replaces scripts/worktree.sh, whose `close` the prune step
runs on the landed unit's session worktree.

The landing's tier (landing.landing_tier: documents, small, medium, large or
critical) comes from the unit's own diff, at preflight on the branch and again
on the rebased tip, and only ever rises; `--tier` raises it, and a `--tier`
below the computed one stops at preflight. The tier is printed, kept in the
landing state and passed to the verify entries; a project whose smoke runs in
phases (landing.SMOKE_PHASES) records what it ran in its verify scope, and a
current artifact whose scope does not cover the tier is verified again.
A landing runs no smoke of its own accord. `--smoke` names phases it waits
for, and a unit that changes a security path (`security` in
scripts/landing-tiers.toml) waits for the blocking phases.

No landing starts the full verification of main either. `--followup-start`
does, on the author's word: it writes the commit of main to `requested` in
$CELESTINA_FOLLOWUP_DIR ($XDG_STATE_HOME/celestina/followup) and starts
scripts/followup-verify.sh through systemd-run at low priority, or prints the
command when that fails. CELESTINA_FOLLOWUP_LAUNCH replaces the systemd-run
prefix, only with CELESTINA_FOLLOWUP_DIR naming another directory (fixtures).
`preflight` prints every failed result not acknowledged; `--followup` prints
the state and `--followup-ack SHA` acknowledges a failure.
"""

from __future__ import annotations

import argparse
import fcntl
import http.client
from collections.abc import Callable
from dataclasses import dataclass
import json
import os
from pathlib import Path
import fnmatch
import posixpath
import shlex
import subprocess
import sys
import tempfile
import time
import tomllib
import urllib.parse
import urllib.request

from landing import (
    CHANGED_ENV,
    CRATES_NOTE_ENV,
    DEPENDENT_ENV,
    FOLLOWUP_DIR_ENV,
    NO_SMOKE,
    PLACEHOLDER_DIFFSTAT,
    SMOKE_ENV,
    TIER_ENV,
    TIERS,
    UNREADABLE_SCOPE,
    VERSIONED_KINDS,
    LandingError,
    LandingStop,
    LandState,
    Tier,
    UnitRef,
    affected_projects,
    close_ledger_row,
    discover_unit,
    followup_acknowledged,
    followup_default_directory,
    followup_directory,
    followup_report,
    followup_requested,
    followup_results,
    inputs_touched,
    inventory_path,
    kind_refusal,
    landing_section,
    landing_tier,
    lockfile_blockers,
    lockfile_upgrades,
    is_active_plan,
    merge_plan,
    merge_other_evidence,
    merge_ratchet,
    merge_settled_plan,
    moved_inventory_paths,
    moved_plan_paths,
    numstat_rows,
    other_unit_record,
    owner_docs_root,
    owner_tables,
    parse_smoke,
    phase_paths,
    rank,
    render_inventory,
    renamed_owner_roots,
    retired_owner_deletions,
    retired_owner_roots,
    scope_covers,
    scope_violations,
    sealed_diffstat,
    smoke_phases,
    smoke_phases_for,
    subject,
    tier_rules,
    unbumped_files,
    verification_only,
    verification_reach,
    verify_scope,
)
from build_trees import PruneError, prune as prune_build_trees
from production_artifact import (
    session_worktree_marker,
)


KINDS = ("bug", "milestone", "release", "maintenance")
STATE_FILE = ".land-state.toml"
MAX_RETRIES = 3
EDITOR_ENVIRONMENT = {"GIT_EDITOR": "true"}
# After the seal, the staged unit is what the guards and hooks judge, and
# --continue judges the same bytes again.
SEALED_REMEDY = (
    "the unit is sealed, so --continue only repeats this step on the same bytes, which "
    "helps only when the cause lies outside the unit, such as a missing tool; otherwise "
    "run land-unit.py --abort, fix the branch in its session worktree, and land it again"
)


@dataclass
class LandContext:
    root: Path
    landing_dir: Path
    registry: dict
    state: LandState
    unit: UnitRef | None
    # --accept-red-ci: land although a GitHub workflow is red on main, which
    # only the unit that makes it green should need.
    accept_red_ci: bool = False


# Processes.


def program(variable: str, default: str) -> str:
    return os.environ.get(variable) or default


def run_process(
    argv: list[str],
    cwd: Path,
    *,
    stdin: str | None = None,
    environment: dict[str, str] | None = None,
    check: bool = True,
    capture: bool = True,
    raw: bool = False,
    timeout: float | None = None,
) -> subprocess.CompletedProcess:
    """Run one program; with `raw`, stdout stays bytes.

    Text is decoded with `surrogateescape`, so a path that is not UTF-8 is
    reported instead of raising a traceback, and a `timeout` ends a stalled
    program with a LandingError (TOOL-19).
    """
    command = " ".join(argv)
    try:
        result = subprocess.run(
            argv,
            cwd=cwd,
            input=stdin,
            # Captured commands never read the terminal; a build may.
            stdin=subprocess.DEVNULL if stdin is None and capture else None,
            env={**os.environ, **environment} if environment else None,
            stdout=subprocess.PIPE if capture else None,
            stderr=subprocess.PIPE if capture else None,
            text=not raw,
            errors=None if raw else "surrogateescape",
            timeout=timeout,
            check=False,
        )
    except subprocess.TimeoutExpired as error:
        raise LandingError(f"`{command}` timed out after {timeout:g} s") from error
    except OSError as error:
        raise LandingError(f"cannot run `{command}`: {error}") from error
    if check and result.returncode != 0:
        stderr = result.stderr.decode("utf-8", "replace") if raw else result.stderr
        detail = ((stderr or "") + ("" if raw else result.stdout or "")).strip()
        raise LandingError(
            f"`{command}` failed with exit {result.returncode}" + (f": {detail}" if detail else "")
        )
    return result


def network_timeout() -> float:
    """Seconds a fetch or push may take before the landing gives up on the remote."""
    try:
        value = float(os.environ.get("LAND_UNIT_NETWORK_TIMEOUT", "300"))
    except ValueError:
        return 300.0
    return value if value > 0 else 300.0


def run(
    ctx: LandContext,
    *args: str,
    cwd: Path | None = None,
    check: bool = True,
    stdin: str | None = None,
    environment: dict[str, str] | None = None,
    raw: bool = False,
) -> subprocess.CompletedProcess:
    """Run one Git command; every Git call of the landing goes through here.

    A fetch or a push talks to the remote, so it ends after
    `network_timeout()` seconds instead of hanging on a stalled one.
    """
    remote = bool(args) and args[0] in {"fetch", "push", "pull", "ls-remote"}
    return run_process(
        [program("LAND_UNIT_GIT", "git"), "--literal-pathspecs", *args],
        cwd or ctx.root,
        stdin=stdin,
        environment=environment,
        check=check,
        raw=raw,
        timeout=network_timeout() if remote else None,
    )


def succeeds(ctx: LandContext, *args: str, cwd: Path | None = None) -> bool:
    return run(ctx, *args, cwd=cwd, check=False).returncode == 0


def revision(ctx: LandContext, name: str, cwd: Path | None = None) -> str:
    result = run(ctx, "rev-parse", "--verify", "--quiet", f"{name}^{{commit}}", cwd=cwd)
    return result.stdout.strip()


def blob(ctx: LandContext, spec: str, cwd: Path | None = None) -> bytes | None:
    """The bytes of `REV:PATH` or `:N:PATH`, or None when Git has no such blob."""
    result = run(ctx, "cat-file", "blob", spec, cwd=cwd, check=False, raw=True)
    return result.stdout if result.returncode == 0 else None


def text_of(raw: bytes, label: str) -> str:
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError as error:
        raise LandingError(f"{label} is not UTF-8: {error}") from error


def paths_of(output: str) -> set[str]:
    return {path for path in output.split("\0") if path}


def say(message: str) -> None:
    print(f"land-unit: {message}", file=sys.stderr)


# Files.


def write_file(path: Path, data: bytes | str) -> None:
    try:
        path.write_bytes(data.encode("utf-8") if isinstance(data, str) else data)
    except OSError as error:
        raise LandingError(f"cannot write {path}: {error}") from error


def read_file(path: Path) -> bytes:
    try:
        return path.read_bytes()
    except OSError as error:
        raise LandingError(f"cannot read {path}: {error}") from error


def remove_file(path: Path) -> None:
    """Remove `path`; a missing file is already removed."""
    try:
        path.unlink(missing_ok=True)
    except OSError as error:
        raise LandingError(f"cannot remove {path}: {error}") from error


def make_directory(path: Path) -> None:
    try:
        path.mkdir(parents=True, exist_ok=True)
    except OSError as error:
        raise LandingError(f"cannot create {path}: {error}") from error


# State and registry.


def unit_of(ctx: LandContext) -> UnitRef:
    if ctx.unit is None:
        raise LandingError("the unit has not been discovered yet")
    return ctx.unit


def save_state(ctx: LandContext) -> None:
    path = ctx.landing_dir / STATE_FILE
    temporary = path.with_name(f".{STATE_FILE}.tmp")
    try:
        temporary.write_text(ctx.state.dump(), encoding="utf-8")
        temporary.replace(path)
    except OSError as error:
        raise LandingError(f"cannot record the landing state in {path}: {error}") from error


def registry_at(ctx: LandContext, rev: str) -> dict:
    raw = blob(ctx, f"{rev}:docs/projects.toml")
    if raw is None:
        raise LandingError(f"{rev} has no docs/projects.toml")
    try:
        return tomllib.loads(text_of(raw, f"{rev}:docs/projects.toml"))
    except tomllib.TOMLDecodeError as error:
        raise LandingError(f"{rev}:docs/projects.toml is invalid: {error}") from error


def owner_table(ctx: LandContext) -> dict:
    project_id = unit_of(ctx).project_id
    for owner in owner_tables(ctx.registry):
        if owner.get("id") == project_id:
            return dict(owner)
    raise LandingError(f"the registry has no owner {project_id}")


def unit_inventory(ctx: LandContext) -> str:
    return inventory_path(owner_table(ctx), unit_of(ctx))


def unit_subject(ctx: LandContext) -> str:
    return subject(unit_of(ctx).prefix, ctx.state.kind, ctx.state.summary)


def refuse_landed(ctx: LandContext, rev: str, step: str, remedy: str | None = None) -> None:
    """Stop when `rev`, which is origin/main, already tracks the unit's inventory."""
    inventory = unit_inventory(ctx)
    if blob(ctx, f"{rev}:{inventory}") is not None:
        raise LandingStop(
            step,
            f"{unit_of(ctx).unit} already landed: origin/main tracks {inventory}",
            inventory,
            remedy=remedy,
        )


def changed_on_branch(ctx: LandContext) -> set[str]:
    return paths_of(
        run(
            ctx, "diff", "--name-only", "--no-renames", "-z", f"origin/main...{ctx.state.branch}"
        ).stdout
    )


def stacked_on(ctx: LandContext, unit: str) -> bool:
    """Whether a branch `unit/<project>/<unit>` exists and is an ancestor of the landing's branch."""
    own = f"refs/heads/{ctx.state.branch}"
    refs = run(ctx, "for-each-ref", "--format=%(refname)", f"refs/heads/unit/*/{unit}").stdout
    return any(
        ref != own and succeeds(ctx, "merge-base", "--is-ancestor", ref, own)
        for ref in refs.split()
    )


def resolve_unit(ctx: LandContext, changed: set[str], main: str) -> UnitRef:
    """The branch's unit; plans and rows that `main` (origin/main or the base) settles are set aside.

    The registry is `main`'s (`ctx.registry`); the branch's registry only says
    which halted owner the branch renames or retires, so that the plans the
    rename moved unchanged or the retirement deletes are not read as
    deletions and the links that follow the rename or stop pointing into the
    retired tree are not read as changes (`moved_plan_paths`,
    `renamed_owner_roots`, `retired_owner_deletions`, `retired_owner_roots`).
    The moved and deleted files stay in `changed`: they are the unit's
    change, in its inventory and its scope check, which the suite prefix
    allows.
    """
    branch = ctx.state.branch
    fork = run(ctx, "merge-base", main, branch).stdout.strip()

    def reader(rev: str) -> Callable[[str], str | None]:
        def read_plan(path: str) -> str | None:
            raw = blob(ctx, f"{rev}:{path}")
            return None if raw is None else text_of(raw, f"{rev}:{path}")

        return read_plan

    # worktree.sh names a unit's branch unit/<project>/<unit>; such a branch
    # must carry that unit, which tells it from the dependencies it carries.
    parts = branch.split("/")
    branch_unit = parts[2] if len(parts) == 3 and parts[0] == "unit" else None
    branch_registry = registry_at(ctx, branch)
    return discover_unit(
        ctx.registry,
        changed,
        reader(branch),
        reader(main),
        branch_unit,
        read_base_plan=reader(fork),
        stacked_on=lambda unit: stacked_on(ctx, unit),
        moved_plans=moved_plan_paths(
            ctx.registry, branch_registry, changed, reader(branch), reader(main)
        )
        | retired_owner_deletions(ctx.registry, branch_registry, changed, reader(branch))[0],
        renamed_roots=renamed_owner_roots(ctx.registry, branch_registry),
        retired_roots=retired_owner_roots(ctx.registry, branch_registry),
    )


def carried_paths(ctx: LandContext, changed: set[str]) -> set[str]:
    """The changed paths that only carry the work of units origin/main already holds.

    A stacked branch carries its dependencies' commits. A path whose bytes on
    the branch equal origin/main's, a plan `discover_unit` set aside, and
    another unit's record the rebase resolves to origin/main's copy land
    nothing of this unit, so the scope of its prefix does not judge them; the
    guards judge what the rebased tip really changes.
    """
    unit = unit_of(ctx)
    branch = ctx.state.branch
    differs = paths_of(
        run(ctx, "diff", "--name-only", "--no-renames", "-z", "origin/main", branch).stdout
    )
    fork = run(ctx, "merge-base", "origin/main", branch).stdout.strip()
    own = {unit.evidence_path or "", unit_inventory(ctx)}
    carried = set()
    for path in changed:
        if path not in differs or path in unit.settled_plans:
            carried.add(path)
            continue
        added = blob(ctx, f"{fork}:{path}") is None
        if (
            other_unit_record(ctx.registry, path, own, added) is not None
            and blob(ctx, f"origin/main:{path}") is not None
        ):
            carried.add(path)
    return carried


def rebase_in_progress(ctx: LandContext) -> bool:
    for name in ("rebase-merge", "rebase-apply"):
        raw = run(ctx, "rev-parse", "--git-path", name, cwd=ctx.landing_dir).stdout.strip()
        path = Path(raw)
        if (path if path.is_absolute() else ctx.landing_dir / path).exists():
            return True
    return False


# GitHub workflows on main (TOOL-1).

# One deadline for the whole read, shared by every request.
CI_TIMEOUT_SECONDS = 20
# One run of the REST answer is 12-25 kB (the embedded repository objects
# dominate); the read asks for one run per workflow.
CI_MAX_BYTES = 1_000_000
WORKFLOW_DIRECTORY = ".github/workflows/"
RED_CONCLUSIONS = frozenset({"failure", "timed_out", "startup_failure"})


def github_repository(url: str) -> str | None:
    """`OWNER/REPO` of a GitHub remote URL, or None for any other remote."""
    for prefix in ("https://github.com/", "http://github.com/", "git@github.com:", "ssh://git@github.com/"):
        if url.startswith(prefix):
            name = url[len(prefix) :].removesuffix("/").removesuffix(".git")
            if name.count("/") == 1 and all(name.split("/")):
                return name
    return None


def now() -> float:
    """The monotonic clock of the CI read's deadline (the tests replace it)."""
    return time.monotonic()


def workflow_status_source(ctx: LandContext, workflow: str) -> str | None:
    """Where the latest run of one workflow on main is read from, or None to skip.

    `LAND_UNIT_CI_STATUS=off` skips every read. Any other value is the URL to
    read, in which `{workflow}` is replaced by the workflow's file name,
    percent-quoted like the default URL's (a `file://` URL decodes it again;
    the tests give each workflow its own file); a value without `{workflow}`
    is read as it stands once per workflow. The public API needs no credentials
    for a public repository; a remote that is not on GitHub has no status to
    read.
    """
    configured = os.environ.get("LAND_UNIT_CI_STATUS", "")
    if configured == "off":
        return None
    quoted = urllib.parse.quote(workflow, safe="")
    if configured:
        return configured.replace("{workflow}", quoted)
    remote = run(ctx, "remote", "get-url", "origin", check=False).stdout.strip()
    repository = github_repository(remote)
    if repository is None:
        return None
    return (
        f"https://api.github.com/repos/{repository}/actions/workflows/{quoted}"
        "/runs?branch=main&event=push&per_page=1"
    )


def workflow_files_on_main(ctx: LandContext) -> list[str] | None:
    """The workflow file names tracked on origin/main, or None when not listable.

    The tree is read NUL-separated, so Git quotes and drops no name.
    """
    listing = run(
        ctx, "ls-tree", "-z", "--name-only", "origin/main", "--", WORKFLOW_DIRECTORY,
        check=False,
    )
    if listing.returncode != 0:
        return None
    names = (entry.removeprefix(WORKFLOW_DIRECTORY) for entry in listing.stdout.split("\0") if entry)
    return sorted(name for name in names if name.endswith((".yml", ".yaml")))


def latest_run_is_red(latest: object) -> str | None:
    """The run's URL when it completed red, else None; ValueError when malformed."""
    if not isinstance(latest, dict):
        raise ValueError("the run is not an object")
    status, conclusion = latest.get("status"), latest.get("conclusion")
    if not isinstance(status, str) or not (conclusion is None or isinstance(conclusion, str)):
        raise ValueError("the run has a status or conclusion that is not a string")
    if status != "completed" or conclusion not in RED_CONCLUSIONS:
        return None
    return str(latest.get("html_url") or latest.get("head_sha") or "the latest run")


def red_workflow_runs(ctx: LandContext) -> list[tuple[str, str]]:
    """(workflow file, run URL) of each workflow whose latest run on main failed.

    Each workflow file tracked on origin/main is asked for its own newest push
    run on main, so no window of other workflows' runs can push a red run out
    of sight (a retired workflow has no file and is never asked). The run is
    red only when completed with a conclusion in RED_CONCLUSIONS; one still in
    progress is not red, and a workflow with no run has no status. A status
    that cannot be read is a warning naming the workflow, not a stop, and the
    other workflows are still read: the landing must work offline, and branch
    protection on GitHub is the author's gate for what reaches main in other
    ways.
    """
    if workflow_status_source(ctx, "") is None:
        return []
    workflows = workflow_files_on_main(ctx)
    if workflows is None:
        say("warning: cannot list the workflows on origin/main; continuing without their status")
        return []
    red: list[tuple[str, str]] = []
    deadline = now() + CI_TIMEOUT_SECONDS
    for position, workflow in enumerate(workflows):
        remaining = deadline - now()
        if remaining <= 0:
            skipped = ", ".join(workflows[position:])
            say(
                f"warning: the {CI_TIMEOUT_SECONDS} s allowed for the GitHub status ran out; "
                f"cannot read the latest run of {skipped} on main; continuing without it"
            )
            break
        source = workflow_status_source(ctx, workflow)
        if source is None:
            continue
        request = urllib.request.Request(
            source,
            headers={"Accept": "application/vnd.github+json", "User-Agent": "celestina-land-unit"},
        )
        try:
            with urllib.request.urlopen(request, timeout=remaining) as response:
                payload = json.loads(response.read(CI_MAX_BYTES).decode("utf-8"))
            runs = payload.get("workflow_runs", [])
            if not isinstance(runs, list):
                raise ValueError("workflow_runs is not a list")
            url = latest_run_is_red(runs[0]) if runs else None
        except (OSError, ValueError, AttributeError, http.client.HTTPException) as error:
            say(
                f"warning: cannot read the latest GitHub run of {workflow} on main ({error}); "
                "continuing without it"
            )
            continue
        if not runs:
            say(f"notice: no run of {workflow} on main; its status is not checked")
        elif url is not None:
            red.append((workflow, url))
    return red


# Tiers.


def unit_change(
    ctx: LandContext, rev: str
) -> tuple[set[str], dict[str, tuple[int, int]], str]:
    """The unit's own paths at `rev`, their line counts and the fork they are measured from.

    The paths are the unit's diff against its fork from origin/main. Paths
    main brought are not the unit's, and the landing's own writes are left
    out: the history row, and each version source or mirror whose only
    change is the version (unbumped_files gives them back the base's bytes).
    A path whose bytes at `rev` equal origin/main's is not the unit's either:
    a stacked branch carries a dependency that landed squashed (as
    carried_paths reads it). The tier and the smoke phases read this one set.
    """
    fork = run(ctx, "merge-base", rev, "origin/main").stdout.strip()
    differs = paths_of(
        run(ctx, "diff", "--name-only", "--no-renames", "-z", "origin/main", rev).stdout
    )
    numstat: dict[str, tuple[int, int]] = {}
    output = run(ctx, "diff", "--numstat", "--no-renames", "-z", fork, rev).stdout
    for entry in output.split("\0"):
        added, tab, rest = entry.partition("\t")
        deleted, tab2, path = rest.partition("\t")
        if not (tab and tab2 and path):
            continue
        numstat[path] = (
            int(added) if added.isdigit() else 0,
            int(deleted) if deleted.isdigit() else 0,
        )

    def read_fork(path: str) -> bytes | None:
        return blob(ctx, f"{fork}:{path}")

    rewrites = unbumped_files(
        registry_at(ctx, fork),
        registry_at(ctx, rev),
        read_fork,
        lambda path: blob(ctx, f"{rev}:{path}"),
    )
    own = {
        path
        for path in numstat
        if path in differs and (path not in rewrites or rewrites[path] != read_fork(path))
    }
    return own, numstat, fork


def unit_tier(ctx: LandContext, rev: str) -> Tier:
    """The tier of the unit's own change at `rev` (unit_change).

    A landing that bumps a version changes the owner's production input, so
    it is never in the documents tier. The registry and rules are those of
    the tree checked out at the root (main at preflight, the rebased tip
    later), which inputs_touched reads.
    """
    own, numstat, fork = unit_change(ctx, rev)

    def read_fork(path: str) -> bytes | None:
        return blob(ctx, f"{fork}:{path}")

    try:
        touched = inputs_touched(
            ctx.root, registry_at(ctx, "HEAD"), own, unit_of(ctx).project_id, read_fork
        )
    except LandingStop as stop:
        raise LandingStop(ctx.state.step, str(stop), stop.path) from stop
    return landing_tier(
        own,
        numstat,
        ctx.state.kind,
        # A zone's path is a file or a directory on the fork.
        lambda path: succeeds(ctx, "cat-file", "-e", f"{fork}:{path}"),
        tier_rules(ctx.root),
        touched or ctx.state.kind in VERSIONED_KINDS,
    )


def smoke_selection(ctx: LandContext, driver: str) -> frozenset[str]:
    """The smoke phases the landing waits for: `--smoke`'s, and the blocking
    phases when the unit's own paths touch a security path (landing.smoke_phases_for)."""
    own, _numstat, _fork = unit_change(ctx, ctx.state.tip)
    try:
        return smoke_phases_for(
            own,
            phase_paths(ctx.root, driver),
            tier_rules(ctx.root),
            frozenset(ctx.state.smoke.split(",")) if ctx.state.smoke else frozenset(),
        )
    except LandingError as error:
        raise LandingStop("build_if_stale", str(error)) from error


def raise_tier(state: LandState, tier: Tier) -> None:
    """Keep the higher of the recorded tier and `tier`; an empty record takes `tier`."""
    if not state.tier or rank(tier.name) > rank(state.tier):
        state.tier, state.tier_reason = tier.name, tier.reason


# Steps.


def smoke_phase_ids(ctx: LandContext) -> list[str]:
    """Every phase id the phased projects' smoke drivers list on the rebased tip."""
    ids: list[str] = []
    for driver, _scope in smoke_phases().values():
        listed = run_process(["sh", str(ctx.root / driver), "--list"], ctx.root, check=False)
        if listed.returncode != 0:
            raise LandingStop(
                "build_if_stale", f"{driver} --list failed with exit {listed.returncode}", driver
            )
        ids.extend(listed.stdout.split())
    return ids


def preflight(ctx: LandContext) -> None:
    state = ctx.state
    report_followup(ctx.root)
    if ctx.landing_dir.exists():
        raise LandingStop(
            "preflight",
            f"a landing is already in progress in {ctx.landing_dir}; "
            "run land-unit.py --continue or --abort",
        )
    status = run(ctx, "status", "--porcelain").stdout
    head = run(ctx, "symbolic-ref", "--quiet", "--short", "HEAD", check=False).stdout.strip()
    if status.strip() or head != "main":
        where = f"on {head}" if head else "detached"
        raise LandingStop(
            "preflight",
            f"the canonical checkout must be a clean main; it is {where}"
            + (f" with changes:\n{status.rstrip()}" if status.strip() else ""),
        )
    run(ctx, "fetch", "--quiet", "origin", "main")
    if not succeeds(ctx, "merge-base", "--is-ancestor", "main", "origin/main"):
        raise LandingStop("preflight", "local main has commits that are not on origin/main")
    red = red_workflow_runs(ctx)
    if red:
        named = ", ".join(f"{workflow} ({url})" for workflow, url in red)
        if not ctx.accept_red_ci:
            raise LandingStop(
                "preflight",
                f"GitHub workflows failed on main: {named}; a red main enforces nothing, "
                "so land the unit that makes it green first, with --accept-red-ci",
            )
        say(f"warning: GitHub workflows failed on main: {named}; landing with --accept-red-ci")
        state.red_ci = "; ".join(f"{workflow} {url}" for workflow, url in red)
    if not succeeds(ctx, "rev-parse", "--verify", "--quiet", f"refs/heads/{state.branch}"):
        raise LandingStop("preflight", f"no such branch: {state.branch}")
    ctx.registry = registry_at(ctx, "origin/main")
    changed = changed_on_branch(ctx)
    if not changed:
        raise LandingStop("preflight", f"{state.branch} has no changes against origin/main")
    unit = resolve_unit(ctx, changed, "origin/main")
    ctx.unit = unit
    refuse_landed(ctx, "origin/main", "preflight")
    violations = scope_violations(
        unit.prefix, ctx.registry, changed - carried_paths(ctx, changed)
    )
    if violations:
        raise LandingStop(
            "preflight",
            f"`{unit.prefix}:` does not own: {', '.join(violations)}",
            violations[0],
        )
    # A halted owner's inventories moved byte-identically with its renamed
    # tree, or deleted with its retired tree, are the unit's change, not
    # edits of tracked inventories; the unit's inventory claims each path.
    branch_registry = registry_at(ctx, state.branch)
    moved_inventories = moved_inventory_paths(
        ctx.registry,
        branch_registry,
        changed,
        lambda path: blob(ctx, f"{state.branch}:{path}"),
        lambda path: blob(ctx, f"origin/main:{path}"),
    ) | retired_owner_deletions(
        ctx.registry, branch_registry, changed, lambda path: blob(ctx, f"{state.branch}:{path}")
    )[1]
    tracked_inventories = sorted(
        path
        for path in changed - moved_inventories
        if path.endswith(".numstat.tsv") and blob(ctx, f"origin/main:{path}") is not None
    )
    if tracked_inventories:
        raise LandingStop(
            "preflight",
            "the branch edits tracked inventories, which are immutable: "
            + ", ".join(tracked_inventories),
            tracked_inventories[0],
        )
    evidence_root = posixpath.join(owner_docs_root(owner_table(ctx)), "evidence") + "/"
    if unit.evidence_path is None:
        raise LandingStop(
            "preflight",
            f"row {unit.unit} of {unit.plan_path} must link its evidence record "
            "in `Automated evidence`",
            unit.plan_path,
        )
    if not unit.evidence_path.startswith(evidence_root):
        raise LandingStop(
            "preflight",
            f"the evidence record {unit.evidence_path} is not under {evidence_root}",
            unit.evidence_path,
        )
    if blob(ctx, f"{state.branch}:{unit.evidence_path}") is None:
        raise LandingStop(
            "preflight",
            f"the evidence record {unit.evidence_path} does not exist on {state.branch}",
            unit.evidence_path,
        )
    refusal = kind_refusal(ctx.registry, unit.project_id, state.kind)
    if refusal is not None:
        raise LandingStop("preflight", refusal)
    state.summary = state.summary or unit.summary
    if not state.summary:
        raise LandingStop("preflight", f"row {unit.unit} has no Intended change")
    state.project_id = unit.project_id
    state.unit = unit.unit
    # Until here the state's tier is the one --tier asked for.
    requested = state.tier
    computed = unit_tier(ctx, state.branch)
    if requested and rank(requested) < rank(computed.name):
        raise LandingStop(
            "preflight",
            f"--tier {requested} is below the unit's tier {computed.name} ({computed.reason})",
        )
    if requested and rank(requested) > rank(computed.name):
        state.tier = requested
        state.tier_reason = f"--tier {requested}; computed {computed.name} ({computed.reason})"
    else:
        state.tier, state.tier_reason = computed.name, computed.reason
    run(ctx, "worktree", "add", "--quiet", "--detach", str(ctx.landing_dir), state.branch)
    save_state(ctx)


def unbump(ctx: LandContext) -> None:
    """Start the landing tree from the branch as one commit without version changes."""
    state = ctx.state
    # A retry or a --continue lands on origin/main again; a local main that
    # holds other commits would reject the fast-forward only after a rebuild.
    if not succeeds(ctx, "merge-base", "--is-ancestor", "refs/heads/main", "origin/main"):
        raise LandingStop(
            "unbump",
            "local main has commits that are not on origin/main; keep them on another "
            "branch (`git branch <name> main`) and run `git reset --hard origin/main` "
            "on main before the landing rebuilds anything",
        )
    state.base = ""
    state.tip = ""
    state.sealed = ""
    state.previous = ""
    landing = ctx.landing_dir
    # One commit of the branch for the whole landing: the session may commit
    # on it meanwhile, and prune keeps a branch that moved.
    state.snapshot = revision(ctx, f"refs/heads/{state.branch}")
    snapshot = state.snapshot
    run(ctx, "checkout", "--quiet", "--force", "--detach", snapshot, cwd=landing)
    fork = run(ctx, "merge-base", "origin/main", snapshot).stdout.strip()
    rewrites = unbumped_files(
        ctx.registry,
        registry_at(ctx, snapshot),
        lambda path: blob(ctx, f"{fork}:{path}"),
        lambda path: blob(ctx, f"{snapshot}:{path}"),
    )
    for path, raw in rewrites.items():
        write_file(landing / path, raw)
    if rewrites:
        run(ctx, "add", "--", *sorted(rewrites), cwd=landing)
        say(
            "warning: the session bumped "
            + ", ".join(sorted(rewrites))
            + "; the landing drops that change and computes the version itself"
        )
    tree = run(ctx, "write-tree", cwd=landing).stdout.strip()
    squashed = run(
        ctx,
        "commit-tree",
        tree,
        "-p",
        fork,
        "-m",
        f"squash! {state.unit}: session work without version changes",
        cwd=landing,
    ).stdout.strip()
    run(ctx, "reset", "--quiet", "--soft", squashed, cwd=landing)


def merged_lockfile(ctx: LandContext, path: str, main_raw: bytes) -> bytes:
    target = ctx.landing_dir / path
    write_file(target, main_raw)
    remedy = (
        f"merge {path} by hand (Cargo with the network can), `git add` {path} in "
        f"{ctx.landing_dir}, then run land-unit.py --continue, or --abort to give up"
    )
    cargo = program("LAND_UNIT_CARGO", "cargo")
    result = run_process(
        [cargo, "metadata", "--offline", "--format-version", "1"], target.parent, check=False
    )
    if result.returncode != 0:
        raise LandingStop(
            "rebase",
            f"{path}: `cargo metadata --offline` failed, so merging the lockfile "
            f"needs the network: {result.stderr.strip()}",
            path,
            remedy=remedy,
        )
    merged = read_file(target)
    upgrades = lockfile_upgrades(text_of(main_raw, path), text_of(merged, path))
    if upgrades:
        raise LandingStop(
            "rebase",
            f"{path}: the merged lockfile moves packages main already locks: "
            + ", ".join(upgrades),
            path,
            remedy=remedy,
        )
    return merged


def hot_merge(ctx: LandContext, path: str) -> bytes | None:
    """The semantic merge of one conflicted hot file, or None for other files."""
    unit = unit_of(ctx)
    landing = ctx.landing_dir

    def stage(number: int) -> bytes | None:
        return blob(ctx, f":{number}:{path}", cwd=landing)

    base, main, branch = stage(1), stage(2), stage(3)
    own = {unit.evidence_path or "", unit_inventory(ctx)}
    record = other_unit_record(ctx.registry, path, own, base is None)
    if record == "evidence record" and main is not None and branch is not None:
        # A branch stacked on a landed unit carries that unit's record as its
        # session left it; main's copy adds only the landing section.
        merged = merge_other_evidence(text_of(main, path), text_of(branch, path), path)
        say(
            f"{path} is another unit's evidence record; the landing keeps origin/main's "
            "copy, which adds only its landing section"
        )
        return merged.encode()
    if record is not None and main is not None and branch is not None:
        say(f"warning: {path} is another unit's {record}; the landing keeps origin/main's copy")
        return main
    ratchets = ctx.registry.get("commit_policy", {}).get("shared_ratchet_files", [])
    another_plan = path != unit.plan_path and is_active_plan(ctx.registry, path)
    is_hot = (
        path == unit.plan_path
        or another_plan
        or path in ratchets
        or posixpath.basename(path) == "Cargo.lock"
    )
    if not is_hot:
        return None
    if main is None or branch is None:
        side = "main" if main is None else "the branch"
        raise LandingStop("rebase", f"{path} was deleted on {side}", path)
    if another_plan:
        # A plan of a unit this branch is stacked on, which landed meanwhile.
        merged_plan = merge_settled_plan(
            None if base is None else text_of(base, path),
            text_of(main, path),
            text_of(branch, path),
            path,
        )
        say(f"{path} holds only rows origin/main settles; the landing keeps origin/main's copy")
        return merged_plan.encode()
    if path == unit.plan_path:
        return merge_plan(
            text_of(base or b"", path), text_of(main, path), text_of(branch, path), unit.unit, path
        ).encode()
    if path in ratchets:
        return merge_ratchet(
            text_of(base or b"", path), text_of(main, path), text_of(branch, path)
        ).encode()
    return merged_lockfile(ctx, path, main)


def resolve_conflicts(ctx: LandContext) -> None:
    landing = ctx.landing_dir
    conflicted = sorted(
        paths_of(run(ctx, "diff", "--name-only", "--diff-filter=U", "-z", cwd=landing).stdout)
    )
    # Cargo rewrites a lockfile from its workspace's manifests, so every other
    # path is resolved first and each lockfile last.
    lockfiles = [path for path in conflicted if posixpath.basename(path) == "Cargo.lock"]
    unresolved = []
    for path in [path for path in conflicted if path not in lockfiles] + lockfiles:
        blockers = lockfile_blockers(path, unresolved) if path in lockfiles else []
        if blockers:
            raise LandingStop(
                "rebase",
                f"conflict in {', '.join(unresolved)}; {path} is merged once "
                f"{', '.join(blockers)} {'is' if len(blockers) == 1 else 'are'} resolved: "
                f"resolve each in {landing} and `git add` it, then run land-unit.py "
                f"--continue, which merges {path} and continues the rebase",
                blockers[0],
            )
        merged = hot_merge(ctx, path)
        if merged is None:
            unresolved.append(path)
            continue
        write_file(landing / path, merged)
        run(ctx, "add", "--", path, cwd=landing)
    if unresolved:
        raise LandingStop(
            "rebase",
            f"conflict in {', '.join(unresolved)}: resolve it in {landing}, `git add` it, "
            "run `git rebase --continue` there, then land-unit.py --continue",
            unresolved[0],
        )


def rebase(ctx: LandContext) -> None:
    state = ctx.state
    landing = ctx.landing_dir
    plan = unit_of(ctx).plan_path
    if not rebase_in_progress(ctx):
        finished = bool(state.base) and succeeds(
            ctx, "merge-base", "--is-ancestor", state.base, "HEAD", cwd=landing
        )
        if finished:
            return
        state.base = revision(ctx, "origin/main")
        save_state(ctx)
        # A retry rebases on a newer origin/main, which may carry this unit.
        refuse_landed(
            ctx, state.base, "rebase", "the unit is on main already: run land-unit.py --abort"
        )
        fork = run(ctx, "merge-base", state.base, state.snapshot or state.branch).stdout.strip()
        if blob(ctx, f"{fork}:{plan}") is not None and blob(ctx, f"{state.base}:{plan}") is None:
            raise LandingStop(
                "rebase",
                f"{plan} is no longer an active plan on main; archiving a plan "
                "while a unit is open is the author's decision",
                plan,
            )
        started = run(
            ctx,
            "rebase",
            "--quiet",
            "--no-autosquash",
            state.base,
            cwd=landing,
            check=False,
            environment=EDITOR_ENVIRONMENT,
        )
        if started.returncode != 0 and not rebase_in_progress(ctx):
            raise LandingError(f"git rebase failed: {started.stderr.strip()}")
    while rebase_in_progress(ctx):
        resolve_conflicts(ctx)
        continued = run(
            ctx,
            "rebase",
            "--continue",
            cwd=landing,
            check=False,
            environment=EDITOR_ENVIRONMENT,
        )
        if continued.returncode != 0:
            pending = run(ctx, "diff", "--name-only", "--diff-filter=U", "-z", cwd=landing)
            if not rebase_in_progress(ctx) or not paths_of(pending.stdout):
                raise LandingError(f"git rebase --continue failed: {continued.stderr.strip()}")


def bumped_history(ctx: LandContext, base: str, history: str, landing: Path) -> bool:
    """Whether HEAD's history adds a row other than a baseline to `base`'s."""
    diff = run(ctx, "diff", "--no-color", "--unified=0", base, "HEAD", "--", history, cwd=landing)
    return adds_delivery_row(diff.stdout)


def adds_delivery_row(diff: str) -> bool:
    """Whether a history diff adds a row whose kind is not `baseline`."""
    rows = [
        line[1:] for line in diff.splitlines() if line.startswith("+") and not line.startswith("+++")
    ]
    return any(row.split("\t")[2:3] != ["baseline"] for row in rows)


def bump_version(ctx: LandContext) -> None:
    state = ctx.state
    if state.kind not in VERSIONED_KINDS:
        return
    unit = unit_of(ctx)
    landing = ctx.landing_dir
    history = ctx.registry.get("version_policy", {}).get("history_file", "")
    # Unbump left the tree without a version change (a new owner's baseline
    # row is not one), so a delivery row here is the bump of an interrupted run.
    if history and bumped_history(ctx, state.base, history, landing):
        return
    run(ctx, "reset", "--quiet", "--hard", cwd=landing)
    python = program("LAND_UNIT_PYTHON", sys.executable)
    run_process(
        [
            python,
            str(landing / "scripts/version_tool.py"),
            "--root",
            str(landing),
            "bump",
            unit.project_id,
            state.kind,
            "--unit",
            unit.unit,
            "--summary",
            state.summary,
        ],
        landing,
    )
    run(ctx, "add", "--update", cwd=landing)
    tree = run(ctx, "write-tree", cwd=landing).stdout.strip()
    bumped = run(ctx, "commit-tree", tree, "-p", "HEAD", "-m", "fixup! bump", cwd=landing)
    run(ctx, "reset", "--quiet", "--soft", bumped.stdout.strip(), cwd=landing)


def checkout_canonical(ctx: LandContext) -> None:
    ctx.state.tip = revision(ctx, "HEAD", cwd=ctx.landing_dir)
    save_state(ctx)
    run(ctx, "checkout", "--quiet", "--detach", ctx.state.tip)


def landed_paths(ctx: LandContext) -> set[str]:
    """The paths the rebased tip changes against the base."""
    state = ctx.state
    return paths_of(
        run(ctx, "diff", "--name-only", "--no-renames", "-z", state.base, state.tip).stdout
    )


def run_guard_chain(ctx: LandContext, guards: tuple, remedy: str | None = None) -> None:
    """Run each guard of `(name, interpreter, arguments, stdin)`; the first failure stops."""
    root = ctx.root
    for name, interpreter, arguments, stdin in guards:
        argv = [interpreter, str(root / "scripts" / name), *arguments]
        result = run_process(argv, root, stdin=stdin, check=False)
        if result.returncode != 0:
            output = (result.stdout + result.stderr).strip()
            raise LandingStop(
                "guard",
                f"{name} failed with exit {result.returncode}:\n{output}",
                name,
                remedy=remedy,
            )


# The fixture tests that read the registry or the guards' own code: a unit
# that changes either runs them before anything is built (TOOL-13).
# Each fixture test with the changed paths (`fnmatch`, `*` crosses `/`) it runs for.
REGISTRY_READERS = ("docs/projects.toml", "scripts/*")
REGISTRY_COUPLED_TESTS = (
    (("test-architecture-scanners.sh", "bash"), REGISTRY_READERS),
    (("test-version-contract.py", "python"), REGISTRY_READERS),
    # The artifact tool's own tests: here once, not in every verify entry.
    # They also read every project's registered entries and the shell's lint rules.
    (
        ("test-production-artifacts.sh", "sh"),
        (*REGISTRY_READERS, "*/scripts/*-production.sh", "celestina/clippy.toml"),
    ),
    # The crate selection on the real workspaces reads their dependency graph.
    (("test-affected-crates.py", "python"), ("scripts/*", "*Cargo.toml", "*Cargo.lock")),
)


def pre_guards(ctx: LandContext) -> None:
    """Before any build, the guards whose verdict does not depend on the seal."""
    python = program("LAND_UNIT_PYTHON", sys.executable)
    paths = landed_paths(ctx)
    changed = "\0".join(sorted(paths))
    guards: list[tuple[str, str, list[str], str | None]] = [
        ("commit_scope.py", python, ["--check", unit_subject(ctx)], changed),
        ("version_tool.py", python, ["check"], None),
        ("check-language-contract.py", python, [], None),
        ("check-architecture-contract.sh", "bash", [], None),
    ]
    coupled = [
        test
        for test, reads in REGISTRY_COUPLED_TESTS
        if any(fnmatch.fnmatchcase(path, pattern) for path in paths for pattern in reads)
    ]
    for name, interpreter in coupled:
        if (ctx.root / "scripts" / name).is_file():
            guards.append((name, python if interpreter == "python" else interpreter, [], None))
    run_guard_chain(ctx, tuple(guards))


def artifact_check(ctx: LandContext, project_id: str) -> subprocess.CompletedProcess:
    python = program("LAND_UNIT_PYTHON", sys.executable)
    tool = str(ctx.root / "scripts/production_artifact.py")
    return run_process(
        [python, tool, "check", project_id, "--require-verified"], ctx.root, check=False
    )


def registered_entries(project: dict, keys: tuple[str, ...]) -> list[str]:
    entries = []
    for key in keys:
        entry = project.get(key)
        if not isinstance(entry, str):
            raise LandingError(f"{project.get('id')} registers no {key}")
        entries.append(entry)
    return entries


def check_and_build(
    ctx: LandContext, project: dict, registry: dict, changed: set[str]
) -> tuple[str, str | None, bool]:
    """Ask the artifact tool whether `project` is current; build only when it must.

    When the check fails only because the artifact is not verified for the
    current tests and rules, the verification runs alone: the verify_script.
    Otherwise the project runs its build_script, then its verify_script. A
    deployable project is not deployed here: its deploy_script and
    status_script, the rest of what its complete_script runs, wait for the
    push, so a unit that a later guard, a hook or a lost push race stops is
    never installed (TOOL-8). Afterwards `check --require-verified` must pass,
    so the fingerprints the evidence records are the current ones (TOOL-19).
    Returns the check line, the build line (None when nothing ran) and
    whether the project waits for the deploy step, which every affected
    deployable project does, built or not: an artifact that is already
    current may never have been installed, as after a lost push race or an
    abort before the push, and deploying verified bytes again is harmless.

    The verify entry learns what the unit changed (landing.verification_reach):
    a project that only depends on the change skips formatting and lint, and
    the changed paths that reach it narrow its tests to the crates they touch.
    The build line ends with the crates each workspace was narrowed to, as the
    entry's scripts/affected-crates.py noted them, and the seconds the entries took.
    """
    project_id = str(project.get("id"))
    checked = artifact_check(ctx, project_id)
    lines = [line for line in (checked.stdout + checked.stderr).splitlines() if line.strip()]
    check = (
        f"`production_artifact.py check {project_id} --require-verified` exit "
        f"{checked.returncode}: {lines[0] if lines else 'no output'}"
    )
    deployable = bool(project.get("deployable"))
    if deployable:
        registered_entries(project, ("deploy_script", "status_script"))
    tier = ctx.state.tier or "critical"
    # No landing smokes of its own accord: the verify entry of a phased
    # project always gets the phases to run, `none` for no smoke. They are
    # `--smoke`'s and, for a unit that touches a security path, the blocking ones.
    phased = smoke_phases().get(project_id)
    needed: frozenset[str] = frozenset()
    smoke = ""
    if phased is not None:
        needed = smoke_selection(ctx, phased[0])
        smoke = ",".join(sorted(needed)) or NO_SMOKE
    scope = verify_scope(ctx.root, project_id)
    if checked.returncode == 0:
        if scope is None or scope_covers(scope, tier, needed):
            return check, None, deployable
        recorded = (
            "unreadable"
            if scope == UNREADABLE_SCOPE
            else f"{scope.tier}/{scope.lint}/{scope.smoke}"
        )
        check += f"; verify-scope `{recorded}` does not cover tier {tier}: verify again"
    if checked.returncode == 0 or verification_only(checked.stderr):
        label = "verify"
        keys: tuple[str, ...] = ("verify_script",)
    else:
        label = "build"
        keys = ("build_script", "verify_script")
    entries = registered_entries(project, keys)
    # Always set, so a stray value in the author's shell never lowers the
    # tier or narrows the smoke.
    dependent, reaching = verification_reach(
        ctx.root, registry, project, changed, unit_of(ctx).project_id
    )
    # Outside the tree, so it is no input and leaves no file behind.
    with (
        tempfile.NamedTemporaryFile("w", prefix="land-unit-changed-", suffix=".txt") as listed,
        tempfile.NamedTemporaryFile(prefix="land-unit-crates-", suffix=".txt") as noted,
    ):
        listed.write("".join(f"{path}\n" for path in reaching))
        listed.flush()
        environment = {
            TIER_ENV: tier,
            SMOKE_ENV: smoke,
            DEPENDENT_ENV: "1" if dependent else "",
            CHANGED_ENV: listed.name,
            CRATES_NOTE_ENV: noted.name,
        }
        started = time.monotonic()
        for entry in entries:
            built = run_process(
                [str(ctx.root / entry)],
                ctx.root,
                environment=environment,
                check=False,
                capture=False,
            )
            if built.returncode != 0:
                raise LandingStop(
                    "build_if_stale", f"{entry} failed with exit {built.returncode}", entry
                )
        seconds = round(time.monotonic() - started)
        # One line per selection; an entry may ask twice for the same workspace.
        try:
            notes = Path(noted.name).read_text(errors="replace").splitlines()
        except OSError:
            notes = []
        crates = list(dict.fromkeys(line.strip() for line in notes if line.strip()))
    rechecked = artifact_check(ctx, project_id)
    if rechecked.returncode != 0:
        detail = (rechecked.stdout + rechecked.stderr).strip()
        raise LandingStop(
            "build_if_stale",
            f"{project_id}: the artifact is not current and verified after "
            f"{', '.join(posixpath.basename(entry) for entry in entries)}: {detail}",
            str(project.get("artifact_manifest", "")) or None,
        )
    manifest_path = ctx.root / str(project.get("artifact_manifest", ""))
    raw = read_file(manifest_path)
    try:
        manifest = tomllib.loads(text_of(raw, str(manifest_path)))
    except tomllib.TOMLDecodeError as error:
        raise LandingError(f"cannot read the manifest {manifest_path}: {error}") from error
    ran = ", ".join(f"{posixpath.basename(entry)} exit 0" for entry in entries)
    if dependent:
        ran += ", told it only depends on the change"
    if scope is not None:
        ran += f", tier {tier}, " + (
            "no smoke" if smoke == NO_SMOKE else f"smoke phases {smoke} only"
        )
    if crates:
        ran += ", crates " + " and ".join(crates)
    ran += f", {seconds} s"
    # The manifest's git_revision names the temporary detached tip; the
    # fingerprints name the inputs and tests the artifact was made from.
    return check, (
        f"{project_id} {label}: {ran}, manifest source_fingerprint "
        f"{manifest.get('source_fingerprint', 'unknown')}, verification_fingerprint "
        f"{manifest.get('verification_fingerprint', 'unknown')}"
    ), deployable


def build_if_stale(ctx: LandContext) -> None:
    """Run the build and verification the artifact contract needs for every affected project.

    The owner comes first, then every registered project whose production or
    verification inputs the unit changed, such as the deployable consumers of
    a library. The rebased tip's own registry names the inputs, since the unit
    may rename one and register the new name; the base names what they were.
    """
    state = ctx.state
    if state.smoke:
        # Checked on the tip, which may add or rename a phase, before any entry runs.
        known = smoke_phase_ids(ctx)
        try:
            parse_smoke(state.smoke, known)
        except LandingError as error:
            raise LandingStop("build_if_stale", str(error)) from error
    # A rebase can only raise the tier: the landing keeps the highest.
    raise_tier(state, unit_tier(ctx, state.tip))
    save_state(ctx)
    print(f"land-unit: tier {state.tier} ({state.tier_reason})")
    state.deploy = ""
    if state.tier == "documents":
        if state.smoke:
            say("--smoke ignored: the documents tier runs no verification")
        state.check = "documents tier: no production input changed"
        state.build = "none"
        return
    registry = registry_at(ctx, state.tip)
    changed = landed_paths(ctx)
    projects = affected_projects(
        ctx.root,
        registry,
        changed,
        unit_of(ctx).project_id,
        lambda path: blob(ctx, f"{state.base}:{path}"),
    )
    if not projects:
        # Only a `suite` unit has no registered project as its owner.
        state.check = (
            "not applicable: the suite unit changes no registered production or verification input"
        )
        state.build = "none; no registered production input changed"
        return
    checks: list[str] = []
    builds: list[str] = []
    deploys: list[str] = []
    for project in projects:
        check, build, deploy = check_and_build(ctx, project, registry, changed)
        checks.append(check)
        if build is not None:
            builds.append(build)
        if deploy:
            deploys.append(str(project.get("id")))
    state.check = "; ".join(checks)
    state.build = "; ".join(builds)
    state.deploy = " ".join(deploys)


def deploy_line(ctx: LandContext) -> str | None:
    """What the deploy step will run, for the evidence's Landing section."""
    pending = ctx.state.deploy.split()
    if not pending:
        return None
    registry = registry_at(ctx, ctx.state.tip)
    tables = {
        str(project.get("id")): project
        for project in registry.get("projects", [])
        if isinstance(project, dict)
    }
    return "; ".join(
        f"{project_id}: "
        + ", ".join(
            posixpath.basename(entry)
            for entry in registered_entries(tables[project_id], ("deploy_script", "status_script"))
        )
        for project_id in pending
        if project_id in tables
    )


def seal(ctx: LandContext) -> None:
    state = ctx.state
    unit = unit_of(ctx)
    root = ctx.root
    # Start from the landing tip each time so that a resumed seal writes once.
    run(ctx, "checkout", "--quiet", "--force", "--detach", state.tip)
    run(ctx, "reset", "--quiet", "--soft", state.base)
    inventory = unit_inventory(ctx)
    evidence = unit.evidence_path
    if evidence is None:
        raise LandingError(f"row {unit.unit} has no evidence record")
    paths = (landed_paths(ctx) | {unit.plan_path, evidence}) - {inventory}
    evidence_text = text_of(read_file(root / evidence), evidence)
    write_file(
        root / evidence,
        evidence_text.rstrip("\n")
        + "\n\n"
        + landing_section(
            state.base,
            state.check,
            state.build or None,
            deploy=deploy_line(ctx),
            red_ci=state.red_ci or None,
            tier=Tier(state.tier, state.tier_reason) if state.tier else None,
        ),
    )
    plan_text = text_of(read_file(root / unit.plan_path), unit.plan_path)
    plan_directory = posixpath.dirname(unit.plan_path)
    links = (
        posixpath.relpath(inventory, plan_directory),
        posixpath.relpath(evidence, plan_directory),
    )

    def write_plan(stat: str) -> None:
        write_file(
            root / unit.plan_path, close_ledger_row(plan_text, unit.unit, links[0], stat, links[1])
        )

    # Only the plan's hash moves between the placeholder and the final diffstat.
    write_plan(PLACEHOLDER_DIFFSTAT)
    rows = numstat_rows(root, state.base, paths)
    write_plan(sealed_diffstat(unit.unit, state.base, rows, inventory))
    rows = numstat_rows(root, state.base, paths)
    # Recorded before the file exists, so that --abort can remove it.
    state.inventory = inventory
    save_state(ctx)
    target = root / inventory
    make_directory(target.parent)
    write_file(target, render_inventory(unit.unit, state.base, rows, inventory))
    # The index already holds the tip, so a path the unit deletes is staged,
    # and `git add` refuses a pathspec that matches no file.
    present = sorted(path for path in paths | {inventory} if os.path.lexists(root / path))
    run(ctx, "add", "--all", "--", *present)


def run_guards(ctx: LandContext) -> None:
    python = program("LAND_UNIT_PYTHON", sys.executable)
    staged = paths_of(run(ctx, "diff", "--cached", "--name-only", "--no-renames", "-z").stdout)
    # The hooks' own commands, in the order of docs/contracts/landing.md (run_guards).
    run_guard_chain(
        ctx,
        (
            ("check-staged-units.py", python, [unit_inventory(ctx)], None),
            ("commit_scope.py", python, ["--check", unit_subject(ctx)], "\0".join(sorted(staged))),
            ("version_tool.py", python, ["check"], None),
            ("check-architecture-contract.sh", "bash", [], None),
            ("check-language-contract.py", python, [], None),
            ("check-documentation-contract.sh", "sh", [], None),
        ),
        remedy=SEALED_REMEDY,
    )


def is_sealed(ctx: LandContext, rev: str) -> bool:
    """Whether `rev` is a sealed commit of this landing: on the base, with its subject."""
    if not rev:
        return False
    shown = run(ctx, "log", "-1", "--format=%P%x00%s", rev, "--", check=False)
    parents, _, line = shown.stdout.rstrip("\n").partition("\0")
    return shown.returncode == 0 and parents == ctx.state.base and line == unit_subject(ctx)


def seal_commit(ctx: LandContext) -> str:
    """The sealed commit, created through the hooks unless a resumed run made it."""
    for candidate in (ctx.state.sealed, "HEAD"):
        if is_sealed(ctx, candidate):
            return revision(ctx, candidate)
    committed = run(ctx, "commit", "--quiet", "-m", unit_subject(ctx), check=False)
    if committed.returncode != 0:
        output = (committed.stdout + committed.stderr).strip()
        raise LandingStop(
            "commit",
            f"the repository hooks rejected the sealed commit:\n{output}",
            remedy=SEALED_REMEDY,
        )
    return revision(ctx, "HEAD")


def restore_main(ctx: LandContext) -> None:
    """Put main back where it was before the fast-forward, if it still is the sealed commit."""
    state = ctx.state
    if not state.sealed or not state.previous:
        return
    if revision(ctx, "refs/heads/main") == state.sealed:
        # Detach first, so that moving main does not leave the tree behind it.
        run(ctx, "checkout", "--quiet", "--force", "--detach", state.sealed)
        run(ctx, "update-ref", "refs/heads/main", state.previous, state.sealed)
    run(ctx, "checkout", "--quiet", "--force", "main")


def landed(ctx: LandContext) -> None:
    """Record that origin/main holds the sealed commit; the deploy step follows."""
    ctx.state.pushed = "yes"
    save_state(ctx)
    print(f"land-unit: landed {ctx.state.sealed} {unit_subject(ctx)}")


def remove_landing(ctx: LandContext) -> None:
    removed = run(ctx, "worktree", "remove", "--force", str(ctx.landing_dir), check=False)
    if removed.returncode != 0:
        say(f"warning: remove the landing worktree by hand: {removed.stderr.strip()}")


def pending_deploys(ctx: LandContext) -> list[dict]:
    wanted = ctx.state.deploy.split()
    registry = registry_at(ctx, ctx.state.sealed or "HEAD")
    tables = {
        str(project.get("id")): project
        for project in registry.get("projects", [])
        if isinstance(project, dict)
    }
    missing = [project_id for project_id in wanted if project_id not in tables]
    if missing:
        raise LandingError(f"the registry has no project {', '.join(missing)} to deploy")
    return [tables[project_id] for project_id in wanted]


def deploy(ctx: LandContext) -> None:
    """Deploy what build_if_stale built and verified, now that main holds it.

    Each deployable project runs its deploy_script, then its status_script;
    a project leaves the pending list once both passed, so --continue
    resumes with the next one.
    """
    state = ctx.state
    for project in pending_deploys(ctx):
        project_id = str(project.get("id"))
        for entry in registered_entries(project, ("deploy_script", "status_script")):
            ran = run_process([str(ctx.root / entry)], ctx.root, check=False, capture=False)
            if ran.returncode != 0:
                raise LandingStop(
                    "deploy",
                    f"{entry} failed with exit {ran.returncode}; the unit is on main as "
                    f"{state.sealed}, but {state.deploy} is not deployed",
                    entry,
                    remedy=(
                        "fix the cause and run land-unit.py --continue to deploy again, or "
                        "--abort, which leaves main as it is and names what to deploy by hand"
                    ),
                )
        state.deploy = " ".join(item for item in state.deploy.split() if item != project_id)
        save_state(ctx)


# The follow-up verification (docs/contracts/landing.md).


def followup_command(root: Path, sealed: str) -> list[str]:
    """The command that starts scripts/followup-verify.sh for `sealed`.

    systemd-run at low priority, as a transient user unit, unless
    CELESTINA_FOLLOWUP_LAUNCH names another prefix and CELESTINA_FOLLOWUP_DIR
    a directory other than the default, as only fixtures do. The user
    manager does not pass this shell's environment on, so the resolved state
    directory and tree always travel with --setenv.
    """
    script = str(root / "scripts" / "followup-verify.sh")
    launch = os.environ.get("CELESTINA_FOLLOWUP_LAUNCH")
    directory = os.environ.get(FOLLOWUP_DIR_ENV)
    if launch and directory and Path(directory).resolve() != followup_default_directory().resolve():
        return [*shlex.split(launch), script]
    command = [
        "systemd-run",
        "--user",
        "--collect",
        "--nice=19",
        "-p",
        "IOSchedulingClass=idle",
        f"--unit=celestina-followup-{sealed[:12]}",
    ]
    tree = os.environ.get("CELESTINA_FOLLOWUP_TREE") or str(
        root.parent / f"{root.name}.followup"
    )
    command.append(f"--setenv={FOLLOWUP_DIR_ENV}={followup_directory()}")
    command.append(f"--setenv=CELESTINA_FOLLOWUP_TREE={tree}")
    return [*command, script]


def request_followup(sealed: str, root: Path) -> None:
    """Request the full verification of main at `sealed` and start it (`--followup-start`).

    A request that cannot be written or started only warns, with the command.
    """
    directory = followup_directory()
    temporary = directory / ".requested.tmp"
    try:
        directory.mkdir(parents=True, exist_ok=True)
        temporary.write_text(f"{sealed}\n", encoding="utf-8")
        os.replace(temporary, directory / "requested")
    except OSError as error:
        say(f"warning: the full verification of main was not requested: {error}")
        return
    command = followup_command(root, sealed)
    try:
        started = subprocess.run(
            command,
            cwd=root,
            check=False,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            timeout=60,
        )
        problem = (
            None
            if started.returncode == 0
            else f"exit {started.returncode}: {started.stdout.strip()}"
        )
    except (OSError, subprocess.SubprocessError) as error:
        problem = str(error)
    if problem is not None:
        say(
            f"warning: the full verification of main could not start ({problem}); "
            f"run: {shlex.join(command)}"
        )
        return
    print(
        f"land-unit: started a full verification of main {sealed} in the background; "
        f"land-unit.py --followup shows its state"
    )


def report_followup(root: Path) -> None:
    """Print the follow-up results the author has not dealt with; never stops or starts one."""
    directory = followup_directory()
    try:
        lines = followup_report(directory)
    except LandingError as error:
        say(f"warning: {error}")
        lines = []
    for line in lines:
        print(f"land-unit: {line}")


def followup_running(directory: Path) -> bool:
    """Whether a run holds the state directory's lock.

    The probe takes the lock for an instant when it is free; a launch that
    meets it then exits and leaves the request without a result.
    """
    try:
        descriptor = os.open(directory / "lock", os.O_RDONLY | os.O_CLOEXEC)
    except OSError:
        return False
    try:
        fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        return True
    except OSError:
        return False
    finally:
        os.close(descriptor)
    return False


def show_followup(root: Path) -> None:
    directory = followup_directory()
    acknowledged = followup_acknowledged(directory)
    print(f"land-unit: follow-up verification state in {directory}")
    print(f"requested: {followup_requested(directory) or 'none'}")
    print(f"running: {'yes' if followup_running(directory) else 'no'}")
    results = followup_results(directory)
    if not results:
        print("results: none")
    for sha, data in results:
        step = f" at {data['step']}" if data.get("step") else ""
        step += f" ({data['reason']})" if data.get("reason") else ""
        mark = ", acknowledged" if sha in acknowledged else ""
        print(
            f"{sha} {data['status']}{step}, finished {data.get('finished', '?')}, "
            f"log {data.get('log', '?')}{mark}"
        )


def start_followup(ctx: LandContext) -> None:
    """Request the full verification of the canonical `main`, on the author's word.

    The runner skips a commit that has a result, so an inconclusive one is
    removed first; a commit that passed or failed is not verified again.
    """
    sha = revision(ctx, "main")
    directory = followup_directory()
    if followup_running(directory):
        raise LandingError("a full verification of main is running; land-unit.py --followup shows it")
    status = dict(followup_results(directory)).get(sha, {}).get("status")
    if status == "inconclusive":
        remove_file(directory / f"{sha}.result")
    elif (directory / f"{sha}.result").exists():
        raise LandingError(
            f"main {sha} already has a full verification result ({status or 'unreadable'}); "
            "land-unit.py --followup prints it"
        )
    request_followup(sha, ctx.root)


def acknowledge_followup(value: str) -> None:
    directory = followup_directory()
    matches = [sha for sha, _data in followup_results(directory) if sha.startswith(value)]
    if len(value) < 7 or len(matches) != 1:
        found = "several" if len(matches) > 1 else "no"
        raise LandingError(
            f"{found} follow-up result for `{value}` in {directory}; give the commit "
            "as `land-unit.py --followup` prints it"
        )
    sha = matches[0]
    if sha in followup_acknowledged(directory):
        print(f"land-unit: main {sha} is already acknowledged")
        return
    try:
        with (directory / "acknowledged").open("a", encoding="utf-8") as acknowledged:
            acknowledged.write(f"{sha}\n")
    except OSError as error:
        raise LandingError(f"cannot write {directory / 'acknowledged'}: {error}") from error
    print(f"land-unit: acknowledged main {sha}; preflight no longer reports it")


def prune(ctx: LandContext) -> None:
    """Prune the debug builds from every build tree, then remove the landing worktree.

    The unit is on main and its artifacts are deployed and checked, so the
    debug profiles tests and quick runs left are a cache nothing installed
    uses; the release profile stays as the next build's incremental cache. A
    failure only warns: the unit has landed.
    """
    registry = registry_at(ctx, ctx.state.sealed or "HEAD")
    try:
        report = prune_build_trees(ctx.root, registry)
    except (PruneError, OSError) as error:
        say(f"warning: the build trees were not pruned: {error}")
    else:
        gib = report.freed_bytes / 1024**3
        print(f"land-unit: pruned the debug builds from the build trees; freed {gib:.1f} GiB")
    remove_landing(ctx)
    close_session(ctx)


SESSION_CHECKS_RUNS = "target/session-checks-runs.jsonl"
SESSION_CHECKS_REPORT_ABOVE = 3


def session_check_runs(worktree: Path) -> int | None:
    """How many runs `session-checks.py` recorded in a session worktree.

    A line counts when it parses as a JSON object; a half-written last line (a
    killed run) is skipped. None when the record is missing or unreadable,
    which is the normal case of a unit that never ran the checks.
    """
    try:
        text = (worktree / SESSION_CHECKS_RUNS).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return None
    count = 0
    for line in text.splitlines():
        try:
            count += isinstance(json.loads(line), dict)
        except json.JSONDecodeError:
            continue
    return count


def close_session(ctx: LandContext) -> None:
    """Close the session worktree and branch of the unit that just landed.

    Only a branch `unit/<project>/<unit>` names a session, and only while it
    still points at the commit unbump snapshotted: a commit made during the
    landing never landed. `worktree.sh close` refuses while the session holds
    uncommitted work or a commit made after the landing, so that work stays;
    a refusal, or a close that cannot run, only warns: the unit has landed.
    """
    branch = ctx.state.branch
    parts = branch.split("/")
    if len(parts) != 3 or parts[0] != "unit" or not parts[1] or not parts[2]:
        return
    project, unit = parts[1], parts[2]
    try:
        current = run(
            ctx, "rev-parse", "--verify", "--quiet", f"refs/heads/{branch}^{{commit}}", check=False
        ).stdout.strip()
    except LandingError as error:
        say(f"warning: the session worktree stays: {error}")
        return
    if not current:
        return
    recorded = ctx.state.snapshot
    if not recorded:
        say("warning: the session worktree stays: the landing did not record the branch commit")
        return
    if recorded != current:
        say(
            f"warning: the session worktree stays: {branch} moved during the landing "
            f"({recorded[:12]} -> {current[:12]})"
        )
        return
    runs = session_check_runs(ctx.root.parent / f"{ctx.root.name}.worktrees" / f"{project}-{unit}")
    if runs is not None:
        more = (
            " (more than 3: the evidence should say why)"
            if runs > SESSION_CHECKS_REPORT_ABOVE
            else ""
        )
        print(f"land-unit: session checks ran {runs} time(s) in this unit's worktree{more}")
    script = program("LAND_UNIT_WORKTREE", str(Path(__file__).resolve().parent / "worktree.sh"))
    try:
        # close bounds its fetch by CELESTINA_NETWORK_TIMEOUT (300 s by
        # default); twice the landing's network bound also covers removing the
        # worktree's target/ and trimming the shared one.
        closed = run_process(
            ["sh", script, "close", project, unit],
            ctx.root,
            check=False,
            timeout=2 * network_timeout(),
        )
    except LandingError as error:
        say(f"warning: the session worktree stays: {error}")
        return
    if closed.returncode != 0:
        detail = closed.stderr.strip() or f"`{script} close` exited {closed.returncode}"
        say(f"warning: the session worktree stays: {detail}")
        return
    print(f"land-unit: closed the session worktree of {unit}")


def commit_and_push(ctx: LandContext) -> str | None:
    state = ctx.state
    if state.pushed:
        # Resumed after the push: the deploy step is what remains.
        return None
    sealed = seal_commit(ctx)
    current = revision(ctx, "refs/heads/main")
    if current != sealed:
        if not succeeds(ctx, "merge-base", "--is-ancestor", current, sealed):
            raise LandingStop("push", "local main is not an ancestor of the sealed commit")
        state.previous = current
        state.sealed = sealed
        save_state(ctx)
    # From here main may be the unpushed seal, so any failure or Ctrl-C puts
    # it back before it propagates.
    try:
        if current != sealed:
            # A compare-and-swap fast-forward from the sealed tree already on
            # disk, so attaching main to it rewrites no file.
            run(ctx, "checkout", "--quiet", "--detach", sealed)
            run(ctx, "update-ref", "refs/heads/main", sealed, current)
        run(ctx, "checkout", "--quiet", "main")
        pushed = run(ctx, "push", "--quiet", "--set-upstream", "origin", "main", check=False)
    except (LandingError, KeyboardInterrupt):
        restore_main(ctx)
        raise
    if pushed.returncode == 0:
        landed(ctx)
        return None
    restore_main(ctx)
    fetched = run(ctx, "fetch", "--quiet", "origin", "main", check=False)
    if fetched.returncode != 0:
        raise LandingStop(
            "push",
            f"the push failed and origin cannot be fetched; main is restored, and "
            f"--continue pushes the same sealed commit: {pushed.stderr.strip()} "
            f"{fetched.stderr.strip()}",
        )
    origin = revision(ctx, "origin/main")
    if origin == sealed:
        # The push reached origin although Git reported a failure.
        run(ctx, "merge", "--quiet", "--ff-only", "origin/main")
        landed(ctx)
        return None
    # A fast-forward only: a commit made on local main from elsewhere stays.
    forwarded = run(ctx, "merge", "--quiet", "--ff-only", "origin/main", check=False)
    if forwarded.returncode != 0:
        state.step = "unbump"
        state.attempts = 0
        save_state(ctx)
        # restore_main leaves main alone once it is not the seal itself, so a
        # commit made on main during the push sits on the unpushed seal.
        on_seal = succeeds(ctx, "merge-base", "--is-ancestor", sealed, "refs/heads/main")
        raise LandingStop(
            "push",
            "the push was rejected and local main cannot fast-forward to origin/main, "
            "because it has commits origin/main lacks"
            + (f" on top of this landing's unpushed sealed commit {sealed}" if on_seal else "")
            + ": keep them on another branch (`git branch <name> main`), run "
            "`git reset --hard origin/main` on main"
            + (", which also drops the seal" if on_seal else "")
            + f", then --continue lands again from unbump: {forwarded.stderr.strip()}",
        )
    moved = origin != state.base
    state.attempts += 1
    if not moved or state.attempts > MAX_RETRIES:
        state.step = "unbump"
        state.attempts = 0
        save_state(ctx)
        reason = (
            f"main moved during {MAX_RETRIES + 1} pushes"
            if moved
            else "origin/main did not move, so it is not a race"
        )
        raise LandingStop(
            "push", f"the push was rejected and {reason}: {pushed.stderr.strip()}"
        )
    say(f"main moved; landing again on origin/main (retry {state.attempts} of {MAX_RETRIES})")
    return "unbump"


STEP_FUNCTIONS = (
    preflight,
    unbump,
    rebase,
    bump_version,
    checkout_canonical,
    pre_guards,
    build_if_stale,
    seal,
    run_guards,
    commit_and_push,
    deploy,
    prune,
)
STEPS = tuple(function.__name__ for function in STEP_FUNCTIONS)


def drive(ctx: LandContext) -> None:
    index = STEPS.index(ctx.state.step)
    while index < len(STEPS):
        name = STEPS[index]
        ctx.state.step = name
        if name != "preflight":
            save_state(ctx)
        print(f"land-unit: {name}")
        restart = STEP_FUNCTIONS[index](ctx)
        index = STEPS.index(restart) if restart else index + 1


def resume(root: Path, landing_dir: Path) -> LandContext:
    path = landing_dir / STATE_FILE
    try:
        state = LandState.load(path.read_text(encoding="utf-8"))
    except OSError as error:
        raise LandingError(f"no landing to continue: cannot read {path}: {error}") from error
    if state.step not in STEPS:
        raise LandingError(f"{path} names an unknown step: {state.step}")
    ctx = LandContext(root, landing_dir, {}, state, None)
    ctx.registry = registry_at(ctx, state.base or "origin/main")
    ctx.unit = resolve_unit(ctx, changed_on_branch(ctx), state.base or "origin/main")
    return ctx


def abort(ctx: LandContext) -> None:
    if not ctx.landing_dir.exists():
        raise LandingError(f"no landing in progress in {ctx.landing_dir}")
    try:
        text = (ctx.landing_dir / STATE_FILE).read_text(encoding="utf-8")
        ctx.state = LandState.load(text)
    except (OSError, LandingError) as error:
        say(f"warning: no readable landing state ({error}); removing the landing anyway")
    inventory = ctx.state.inventory
    if ctx.state.pushed:
        # The unit is on origin/main: main stays, and only the deployment the
        # landing did not finish is left to the author.
        run(ctx, "worktree", "remove", "--force", str(ctx.landing_dir))
        remove_file(ctx.landing_dir / STATE_FILE)
        pending = ctx.state.deploy.split()
        if pending:
            entries = []
            for project in pending_deploys(ctx):
                entries.extend(registered_entries(project, ("deploy_script", "status_script")))
            say(
                f"the unit landed as {ctx.state.sealed}, but {' '.join(pending)} is not "
                f"deployed; run {', then '.join(entries)}"
            )
        print("land-unit: aborted after the push; main keeps the landed unit")
        return
    # restore_main moves main back only while it still is the unpushed seal.
    restore_main(ctx)
    head = run(ctx, "symbolic-ref", "--quiet", "--short", "HEAD", check=False).stdout.strip()
    if head != "main":
        run(ctx, "checkout", "--quiet", "--force", "main")
    # The seal may have written the inventory before staging it; main never
    # tracks a unit's new inventory, so an untracked copy is the landing's.
    if inventory and os.path.lexists(ctx.root / inventory):
        if not succeeds(ctx, "ls-files", "--error-unmatch", "--", inventory):
            remove_file(ctx.root / inventory)
    run(ctx, "worktree", "remove", "--force", str(ctx.landing_dir))
    remove_file(ctx.landing_dir / STATE_FILE)
    # Deployment waits for the push, so an abort before it installed nothing.
    print("land-unit: aborted; the canonical checkout is on main, and nothing was deployed")


def parse_arguments(argv: list[str] | None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("branch", nargs="?")
    parser.add_argument("--kind", choices=KINDS)
    parser.add_argument("--summary")
    parser.add_argument(
        "--accept-red-ci",
        action="store_true",
        help="land although a GitHub workflow failed on main (for the unit that fixes it)",
    )
    parser.add_argument(
        "--smoke",
        metavar="ID[,ID...]",
        help="wait for these smoke phases; without it a landing runs no smoke",
    )
    parser.add_argument(
        "--tier",
        choices=TIERS[1:],
        help="land in at least this tier; a tier below the computed one stops at preflight",
    )
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--continue", dest="resume", action="store_true")
    modes.add_argument("--abort", action="store_true")
    modes.add_argument(
        "--followup",
        action="store_true",
        help="print the state of the background full verification of main",
    )
    modes.add_argument(
        "--followup-start",
        action="store_true",
        help="start the full verification of main, the whole smoke included, in the background",
    )
    modes.add_argument(
        "--followup-ack",
        metavar="SHA",
        help="acknowledge a failed full verification once its corrective unit exists",
    )
    args = parser.parse_args(argv)
    if args.followup or args.followup_ack or args.followup_start:
        if (
            args.branch
            or args.kind
            or args.summary
            or args.accept_red_ci
            or args.smoke
            or args.tier
        ):
            parser.error(
                "--followup, --followup-start and --followup-ack take no branch, --kind, --summary, "
                "--accept-red-ci, --smoke or --tier"
            )
    elif args.resume or args.abort:
        if (
            args.branch
            or args.kind
            or args.summary
            or args.accept_red_ci
            or args.smoke
            or args.tier
        ):
            parser.error(
                "--continue and --abort take no branch, --kind, --summary, --accept-red-ci, "
                "--smoke or --tier"
            )
    elif not args.branch or not args.kind:
        parser.error("a landing needs BRANCH and --kind")
    if args.smoke == "":
        parser.error("--smoke needs at least one phase id; omit it for no smoke")
    return args


def main(argv: list[str] | None = None) -> int:
    args = parse_arguments(argv)
    root = Path(__file__).resolve().parent.parent
    landing_dir = root.parent / f"{root.name}.worktrees" / ".landing"
    placeholder = LandState(
        "preflight", args.branch or "", args.kind or "", args.summary or "", "", "", 0,
        smoke=args.smoke or "",
        tier=args.tier or "",
    )
    ctx = LandContext(root, landing_dir, {}, placeholder, None, args.accept_red_ci)
    try:
        # Only the state directory: from any checkout.
        if args.followup:
            show_followup(root)
            return 0
        if args.followup_ack:
            acknowledge_followup(args.followup_ack)
            return 0
        if session_worktree_marker(root) is not None:
            raise LandingError("this is a session worktree; land from the canonical checkout")
        if args.followup_start:
            start_followup(ctx)
            return 0
        if args.abort:
            abort(ctx)
            return 0
        if args.resume:
            ctx = resume(root, landing_dir)
        drive(ctx)
    except LandingStop as stop:
        say(f"stopped at {stop.step}: {stop}")
        if stop.remedy is not None:
            say(stop.remedy)
        elif landing_dir.exists():
            say("resolve it, then run land-unit.py --continue, or --abort to give up")
        return 1
    except LandingError as error:
        say(str(error))
        return 1
    except KeyboardInterrupt:
        say(f"interrupted during {ctx.state.step}; run land-unit.py --continue or --abort")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
