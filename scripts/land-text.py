#!/usr/bin/env python3
"""Land a branch that changes only text, without a ledger unit.

    scripts/land-text.py BRANCH --summary "Imperative sentence" [--check]

Run from the canonical checkout. A text change is one whose every path is on
the `text` list of scripts/landing-tiers.toml and none on `text_never`, and
that changes no production or verification input of a registered project
(docs/standards/verification.md, "Text changes"). Such a change needs no
ledger row, evidence file, inventory or version: its record is the commit.

The branch's change against its fork from origin/main is squashed onto
origin/main in a temporary worktree, the documentation and language
contracts run there, one commit `suite-maintenance: <summary>` is made (the
commit hooks run; the branch's Co-Authored-By trailers are kept), pushed to
origin/main, and the canonical `main` is fast-forwarded. The branch and its
clean session worktree are then removed. `--check` stops before the commit.

It refuses, changing nothing: outside the canonical checkout; while a
land-unit.py landing is open; when `main` is not checked out clean here, is
ahead of origin/main, or holds an untracked file the change would write; when
a path is not text, or is a link, a submodule or executable (each is named);
when the squash conflicts (rebase the branch); when a contract fails. The
branch is read once: a commit made on it after the start is not landed, and
then the branch and its worktree are kept.

Exit 0 landed or checked, 1 refused, 2 usage, 3 pushed to origin/main but the
local follow-up (the fast-forward of `main`, the removal of the branch) did
not finish: the message says what is left to do by hand.
"""

from __future__ import annotations

import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib

sys.path.insert(0, str(Path(__file__).resolve().parent))

import landing  # noqa: E402  (the scripts directory is not a package)

TIER_RULES_FILE = "scripts/landing-tiers.toml"
PREFIX = "suite"
TIMEOUT = int(os.environ.get("CELESTINA_NETWORK_TIMEOUT", "300"))


# The modes a text file may have after the change: a regular file, or gone.
TEXT_MODES = {"100644", "000000"}


class Refusal(Exception):
    pass


class Unfinished(Exception):
    """The change is on origin/main and a local step after the push failed."""


def text_lists(root: Path) -> tuple[tuple[str, ...], tuple[str, ...]]:
    """The `text` and `text_never` lists of the tree at `root`."""
    path = root / TIER_RULES_FILE
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
        raise Refusal(f"cannot read {path}: {error}") from error
    lists = []
    for name in ("text", "text_never"):
        value = data.get(name)
        if not isinstance(value, list) or not all(isinstance(item, str) and item for item in value):
            raise Refusal(f"{path}: `{name}` must be a list of path patterns")
        lists.append(tuple(value))
    return lists[0], lists[1]


def not_text(changed: set[str], text: tuple[str, ...], never: tuple[str, ...]) -> list[str]:
    """The changed paths that are not text, sorted: off `text`, or on `text_never`."""
    return sorted(
        path
        for path in changed
        if landing.matches_any(path, never) or not landing.matches_any(path, text)
    )


def git(cwd: Path, *args: str, check: bool = True, timeout: int | None = None) -> str:
    result = subprocess.run(
        ["git", *args], cwd=cwd, capture_output=True, text=True, timeout=timeout, check=False
    )
    if check and result.returncode != 0:
        raise Refusal(f"git {' '.join(args)}: {result.stderr.strip() or result.stdout.strip()}")
    return result.stdout.strip()


def succeeds(cwd: Path, *args: str) -> bool:
    return subprocess.run(["git", *args], cwd=cwd, capture_output=True, check=False).returncode == 0


def canonical_ready(root: Path) -> None:
    if (root / ".celestina-worktree").exists():
        raise Refusal("run this from the canonical checkout, not a session worktree")
    # land-unit.py makes the directory before it writes its state file.
    open_landing = root.parent / f"{root.name}.worktrees" / ".landing"
    if open_landing.exists():
        raise Refusal(f"a landing is open ({open_landing}); wait for it or finish it")
    if git(root, "symbolic-ref", "--quiet", "--short", "HEAD", check=False) != "main":
        raise Refusal("the canonical checkout is not on `main`")
    if git(root, "status", "--porcelain", "--untracked-files=no"):
        raise Refusal("the canonical checkout has uncommitted changes")


def odd_modes(root: Path, fork: str, tip: str) -> list[str]:
    """The changed paths that end as a link, a submodule or an executable file."""
    odd = []
    for line in git(root, "diff", "--raw", "--no-renames", "--no-abbrev", fork, tip).splitlines():
        meta, _, path = line.partition("\t")
        if meta.split()[1] not in TEXT_MODES:
            odd.append(path)
    return sorted(odd)


def trailers(root: Path, fork: str, branch: str) -> list[str]:
    lines: list[str] = []
    log = git(root, "log", "--format=%(trailers:key=Co-Authored-By)", f"{fork}..{branch}")
    for line in log.splitlines():
        if line.strip() and line.strip() not in lines:
            lines.append(line.strip())
    return lines


def contracts(tree: Path) -> None:
    for argv in (
        ["bash", "scripts/check-documentation-contract.sh"],
        [sys.executable, "scripts/check-language-contract.py"],
    ):
        result = subprocess.run(argv, cwd=tree, capture_output=True, text=True, check=False)
        if result.returncode != 0:
            lines = (result.stdout + result.stderr).strip().splitlines()
            # The excused errata are printed on every run; they are not the failure.
            tail = "\n".join([line for line in lines if not line.startswith("erratum")][-12:])
            raise Refusal(f"{argv[-1]} failed:\n{tail}")


def worktree_of(root: Path, branch: str) -> Path | None:
    current: Path | None = None
    for line in git(root, "worktree", "list", "--porcelain").splitlines():
        if line.startswith("worktree "):
            current = Path(line[len("worktree "):])
        elif line == f"branch refs/heads/{branch}":
            return current
    return None


def land(root: Path, branch: str, summary: str, check_only: bool) -> str:
    canonical_ready(root)
    if not succeeds(root, "rev-parse", "--verify", "--quiet", f"refs/heads/{branch}"):
        raise Refusal(f"no local branch {branch}")
    git(root, "fetch", "--quiet", "origin", "main", timeout=TIMEOUT)
    if not succeeds(root, "merge-base", "--is-ancestor", "refs/heads/main", "origin/main"):
        raise Refusal("the local `main` has commits that are not on origin/main")
    # The branch is read once, here: everything below works on this commit.
    tip = git(root, "rev-parse", f"refs/heads/{branch}^{{commit}}")
    fork = git(root, "merge-base", "origin/main", tip)
    changed = set(git(root, "diff", "--name-only", "--no-renames", fork, tip).splitlines())
    if not changed:
        raise Refusal(f"{branch} changes nothing against origin/main")
    in_the_way = git(root, "ls-files", "--others", "--", *sorted(changed))
    if in_the_way:
        raise Refusal(
            "the canonical checkout holds untracked files the change writes:\n  "
            + "\n  ".join(in_the_way.splitlines())
        )
    stage = Path(tempfile.mkdtemp(prefix="land-text-", dir=root.parent))
    stage.rmdir()
    base = git(root, "rev-parse", "origin/main")
    git(root, "worktree", "add", "--quiet", "--detach", str(stage), base)
    try:
        text, never = text_lists(stage)
        refused = sorted(set(not_text(changed, text, never)) | set(odd_modes(root, fork, tip)))
        if refused:
            raise Refusal(
                "not a text change; land it with scripts/land-unit.py. Not text:\n  "
                + "\n  ".join(refused)
            )
        if subprocess.run(
            ["git", "merge", "--squash", "--quiet", tip], cwd=stage, capture_output=True, check=False
        ).returncode != 0:
            raise Refusal(f"{branch} conflicts with origin/main; rebase it and run this again")
        registry = tomllib.loads((stage / "docs/projects.toml").read_text(encoding="utf-8"))
        def read_base(path: str) -> bytes | None:
            result = subprocess.run(
                ["git", "cat-file", "blob", f"{base}:{path}"], cwd=root, capture_output=True, check=False
            )
            return result.stdout if result.returncode == 0 else None

        try:
            affected = landing.affected_projects(stage, registry, changed, "suite", read_base)
        except landing.LandingStop as stop:
            raise Refusal(str(stop)) from stop
        if affected:
            names = ", ".join(str(project.get("id")) for project in affected)
            raise Refusal(f"the change touches an input of {names}; land it with scripts/land-unit.py")
        contracts(stage)
        if check_only:
            return f"checked: {len(changed)} text file(s), contracts pass; nothing committed"
        message = landing.subject(PREFIX, "maintenance", summary)
        body = f"Text change of {branch}: {len(changed)} file(s), no ledger unit (land-text.py)."
        paragraphs = [message, body]
        kept = trailers(root, fork, tip)
        if kept:
            paragraphs.append("\n".join(kept))
        git(stage, "commit", "--quiet", *(part for text in paragraphs for part in ("-m", text)))
        landed = git(stage, "rev-parse", "HEAD")
        git(stage, "push", "--quiet", "origin", "HEAD:refs/heads/main", timeout=TIMEOUT)
    finally:
        git(root, "worktree", "remove", "--force", str(stage), check=False)
    done = f"landed {landed} {message}"
    try:
        git(root, "merge", "--quiet", "--ff-only", landed)
        session = worktree_of(root, branch)
        if git(root, "rev-parse", f"refs/heads/{branch}") != tip:
            return f"{done}; {branch} has newer commits and stays"
        if session is not None:
            if not session.is_dir() or git(session, "status", "--porcelain"):
                return f"{done}; the worktree {session} is not clean and stays with {branch}"
            git(root, "worktree", "remove", str(session))
        git(root, "branch", "-D", branch)
    except (Refusal, OSError, subprocess.TimeoutExpired) as error:
        raise Unfinished(
            f"{done}\nIt is on origin/main, but a local step failed: {error}\n"
            f"By hand: `git merge --ff-only origin/main` on `main` here, then remove {branch}."
        ) from error
    return done


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("branch")
    parser.add_argument("--summary", required=True)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args(argv)
    root = Path(__file__).resolve().parent.parent
    try:
        print(f"land-text: {land(root, args.branch, args.summary, args.check)}")
    except Unfinished as unfinished:
        print(f"land-text: {unfinished}", file=sys.stderr)
        return 3
    except Refusal as refusal:
        print(f"land-text: refused: {refusal}", file=sys.stderr)
        return 1
    except subprocess.TimeoutExpired as error:
        print(f"land-text: refused: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
