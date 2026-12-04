# Evidence: the third wave design and plans (CEL-TRACKS-DOCS-30)

- **Date:** 2026-12-04
- **Scope:** documents only; `CEL-TRACKS-DOCS-30` covers:
  - the design `docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md`;
  - its plans `docs/superpowers/plans/2026-12-04-celestina-notices-updates-plan.md`,
    `2026-12-04-celestina-removable-storage-plan.md`,
    `2026-12-04-celestina-unresponsive-windows-plan.md`,
    `2026-12-04-celestina-session-restore-plan.md` and
    `2026-12-04-celestina-keyring-prompter-plan.md`;
  - the row of this unit and the plan header's authorization line.
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-30`, from `main` `40f046df`.
- **Artifact:** not applicable: documents only.

On 2026-12-04 the author chose the third wave and approved the preview
`/home/toni/CODIGO/previews/2026-12-04-tercera-ola/index.html` (outside the repository):
removable storage variant A, updates variant B, the unresponsive notice variant A, and the keyring
card. He then approved the design, the five plans and their model table, the exclusion of devices
listed in fstab or crypttab, the new copy the plans add, and the keyring's confirm card without a
preview of its own. The build order is recorded in the design's "Order and dependencies"; the
cel-tracks ledger, under `celestina/`, gets it from the first `celestina:` unit of the wave.

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- **Exit:** the three commands exit 0; 0 lines change outside documents.
- **Review:** each plan was self-reviewed by its writer against the design (coverage, names,
  Review Focus); no builder check of the design.

## Limits

- The plans' line anchors are for Celestina `40f046df` and Melibea `913b9222`; nothing was compiled.

## Landing

- **Base revision:** `40f046df40cd2c36bcfec942692ff1db8d88e200`
- **Tier:** documents (documents only; no production or verification input changed)
- **Check:** documents tier: no production input changed
- **Build:** none
