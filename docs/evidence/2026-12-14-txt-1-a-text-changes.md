# TXT-1-A: text changes land without a unit

- **Date:** 2026-12-14
- **Scope:** small unit on sensitive paths (`maintenance`; a landing script, the tier lists and the rules); critical tier
- **Environment:** worktree `suite-TXT-1-A` on `860a93bc`; the end-to-end run used a scratch clone with a bare `origin` of its own, never the real `origin`
- **Artifact:** not applicable (no production or verification input of any project changes)
- **Reason:** the author asked for it on 2026-12-14 after `DLV-1-A`, two paragraphs of rules, needed a worktree, a ledger row, an evidence file, an inventory and three rebases over another program's rows, and waited a day for a gap between landings.
- **Model and effort:** Fable 5.2; one review round (see Result).

## Procedure

```sh
python3 scripts/test-land-text.py
python3 scripts/test-land-unit.py
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-architecture-contract.sh
# end to end, in a scratch clone whose origin is a scratch bare repository:
python3 scripts/land-text.py text-ok --summary "Add a probe line to two documents" --check
python3 scripts/land-text.py text-ok --summary "Add a probe line to two documents"
python3 scripts/land-text.py with-script --summary "Add a script"
python3 scripts/land-text.py over-budget --summary "Add a long paragraph to the root rules"
```

## Result

- **Exit:** `test-land-text.py` 6 tests OK; `test-land-unit.py` OK; the three contracts exit 0.
- **End to end (scratch clone, after the review's fixes):**
  - refused with exit 1, the path named, nothing committed: a branch that also changes `scripts/code_map.py`; one that changes a Markdown fixture under `scripts/fixtures/documentation/`; one that adds a symlink `docs/link.md`; one that adds `docs/notes-probe.md` while the canonical checkout holds an untracked file of that name.
  - before the fixes, a branch that took the root `AGENTS.md` over its preflight budget was refused by the documentation contract, exit 1.
  - `--check` on a branch that changes `docs/standards/verification.md` and `cuprita/AGENTS.md`: `checked: 2 text file(s), contracts pass; nothing committed`, exit 0.
  - the same branch without `--check`, then the note's branch with the untracked file gone: two commits on the scratch `origin`'s `main`, subject `suite-maintenance: <summary>`, the body naming the branch, the branch's `Co-Authored-By` trailer kept; the clone's `main` equal to `origin/main`; both branches removed; no temporary worktree left.
- **Session checks:** not run; no Rust change.
- **Review:** one round, Opus 5.5 (read by hand; a subagent cannot run `/code-review`). Defects found: 2 important, 4 minor, all fixed here:
  - a failure after the push (an untracked file in the way, a local `main` ahead, a timeout) was reported as `refused`: the tool now refuses those before it starts, and a local failure after the push is exit 3 with what is left to do;
  - a Markdown test fixture was text and could turn the suite's own tests red on `main`: `scripts/`, `fixtures/`, `tests/`, `.githooks/` and `.github/` are never text;
  - anything under `docs/` was text (`.gitattributes`, a lockfile, a symlink): text under `docs/` is now a list of document and picture types, and a link, a submodule or an executable file is refused;
  - the branch was read three times: it is now read once, and a branch with a newer commit, or a worktree that is not clean, stays;
  - a `.landing` directory without a state file did not stop the tool: the directory does now;
  - three sentences of the rules disagreed with the tool or with each other.

## Limits

- The scratch clone has no `core.hooksPath`, so the commit hooks did not run there; a probe commit of the same kind passed them in the session worktree (`suite-maintenance:` subject, a rule file and a project's `AGENTS.md`).
- The first real text landing on `origin` has not happened; the push, the fast-forward of the canonical `main` and the removal of a session worktree ran only in the scratch clone.
- A rule change now leaves no row, evidence or inventory: the commit is its only record. The author chose this on 2026-12-14.
- Not text by this unit's lists, though no build reads them: `.json` anywhere, and `.html` or pictures outside a `docs/` directory.
- The tool leaves no mark while it runs: a `land-unit.py` started in those seconds is not told, and one of the two may stop on a Git lock.
- The failure after a push (exit 3) was read, not provoked.

## Landing

- **Base revision:** `860a93bcbcb6fdd783aba52dbe169cddb9857dcb`
- **Tier:** critical (sensitive path .github/workflows/contracts.yml)
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
