# Evidence: the corner of minimized windows, design and plan (CEL-TRACKS-DOCS-13)

- **Date:** 2026-11-28
- **Scope:** `CEL-TRACKS-DOCS-13` covers:
  - the new design `docs/superpowers/specs/2026-11-28-celestina-corner-bubbles-design.md`;
  - the new plan `docs/superpowers/plans/2026-11-28-celestina-cel-d-019-plan.md`;
  - the TRK-1 row and its authorization line.
- **Why:** the author asked on 2026-11-27 for minimized windows to leave the
  bar for the bottom-left corner of the screen, approved the preview
  (version 9) on 2026-11-27 and 2026-11-28, and approved the design and the
  plan on 2026-11-28.
- **Source:** the design is the shell's part of the Melibea repository's
  `docs/superpowers/specs/2026-11-28-melibea-corner-bubbles-design.md`; the
  fork's parts were left out and the interface the shell relies on was kept.
  The plan was drafted outside the repository; its header and its spec link
  changed here, and one ledger link it quotes is now code.
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-13`, from `origin/main`
  `cba8ed8f`.
- **Artifact:** not applicable: documents only.

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- `bash scripts/check-architecture-contract.sh`: exit 0, `Architecture contract: OK`.
- `python3 scripts/check-language-contract.py`: exit 0, `Language contract: OK (128 legacy file(s) ratcheted)`.
- `bash scripts/check-documentation-contract.sh`: exit 0, `Documentation contract: OK`.

## Limits

- Nothing was built or run: no file of a project changes.
- The paths outside the repository that the design and the plan name (the
  preview, the captures, the prototype worktree) are not tracked here and no
  guard checks them.

## Landing

- **Base revision:** `cba8ed8fa7d3405f63e43a5e8438f49041aceb2d`
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
