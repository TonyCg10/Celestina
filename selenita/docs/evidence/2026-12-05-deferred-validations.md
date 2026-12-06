# Evidence: SEL-6-B — every pending validation row deferred

- **Date:** 2026-12-05
- **Scope:** `SEL-6-B`, selenita, documents only
- **Environment:** worktree `selenita-SEL-6-B` on `c584b308`
- **Artifact:** not applicable: documentation only

The author asked on 2026-12-05 to close every pending validation row and chose `deferred` over `passed`: the rows were not run one by one. In `selenita/VALIDATION.md`, the six rows that were `pending` (`VAL-SEL-SHOT`, `VAL-SEL-REC`, `VAL-SEL-PREVIEW`, `VAL-SEL-FIXES`, `VAL-SEL-BAR` and `VAL-SEL-SCREENCOPY`) are now `deferred`, say `deferred, not run` and link here as their evidence.

## Procedure

A script changed each pending row's status, result and evidence fields and nothing else; the commit hooks ran the documentation and contract guards.

## Result

- **Exit:** the commit hooks passed (documentation and contract guards)

## Limits

- No row was run. `VAL-SEL-SCREENCOPY`, the live test of `SEL-6-A`'s portal fix, is among them.

## Landing

- **Base revision:** `a6af8663f482aec0120923260e53f000bfca33ae`
- **Tier:** documents (documents only; no production or verification input changed)
- **Check:** documents tier: no production input changed
- **Build:** none
