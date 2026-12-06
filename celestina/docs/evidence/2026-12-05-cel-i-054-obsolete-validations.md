# Evidence: CEL-I-054 — thirteen obsolete validation rows closed

- **Date:** 2026-12-05
- **Scope:** `CEL-I-054`, celestina, documents only
- **Environment:** worktree `celestina-CEL-I-054` on `041f8f8c`
- **Artifact:** not applicable: documentation only

The shell's inventory of 2026-12-05 listed validation rows whose behaviour a later unit changed or removed. The author closed them all. Each row in `celestina/VALIDATION.md` now has the status `obsolete`, a result that says why, and a link to this record:

- `VAL-CEL-D-019`, `VAL-CEL-D-002`, `VAL-CEL-D-008`, `VAL-CEL-D-010`, `VAL-CEL-I-014`, `VAL-CEL-D-033`
- `VAL-CEL2-BUBBLES`, `VAL-CEL2-BUBBLES-KEYS`
- `VAL-CEL-BANNERS`, `VAL-CEL-POPUP`
- `VAL-CEL2-OSD-PIECES`, `VAL-CEL2-GLANCE-TABS`, `VAL-CEL-NOCTALIA`

## Procedure

Each row's status changed from `pending` to `obsolete`, and its result and evidence now say why and link here. The commit hooks ran the documentation and contract guards.

## Result

- **Exit:** the commit hooks passed (documentation and contract guards)

## Limits

- No row was run. Where an obsolete row covered behaviour that still exists, that behaviour has no live check left.

## Landing

- **Base revision:** `041f8f8c9e6ef16a80717cec0e0082ebcde1817b`
- **Tier:** documents (documents only; no production or verification input changed)
- **Check:** documents tier: no production input changed
- **Build:** none
