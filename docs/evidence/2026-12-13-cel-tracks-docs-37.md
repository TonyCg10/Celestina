# Evidence: CEL-TRACKS-DOCS-37: the design and plan of Hematita in Rust

- **Date:** 2026-12-13
- **Scope:** light unit (`maintenance`, documents only, no sensitive path); `CEL-TRACKS-DOCS-37`, suite: the approved design and plan of Hematita in Rust (unit `D` of the plan) under `docs/superpowers/`, [the preview's record](2026-12-13-hematita-preview.md) with its screenshots, one pointer line each in `hematita/ROADMAP.md` and `hematita/STATUS.md`, and this row
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-37` on `40edeaa8` (`origin/main` at open)
- **Artifact:** not applicable: documentation only

## Approval

The author approved the design and the plan on 2026-12-13, and the preview the same day (version 2, with his two changes, recorded in [the preview evidence](2026-12-13-hematita-preview.md)).

## Procedure

```sh
scripts/worktree.sh open suite CEL-TRACKS-DOCS-37
bash scripts/check-architecture-contract.sh
```

## Result

- The design and the plan are copies of the approved documents. Changed: their links (now relative to the repository), the design's status line (approved), the design's §5.6 line for USAGE, which now waits for `LIST, AREA` (it said `LIST`; its tones are AREA's roles, as the plan's overview already said), and the preview's location lines.
- **Exit:** `bash scripts/check-architecture-contract.sh`: 0 (`Architecture contract: OK`); `python3 scripts/check-language-contract.py`: 0
- **Review:** one round, as a light unit; `stop-slop` on the prose the unit adds.

## Limits

- Documents only. No code, no build, no test, no app run.
- The code paths the design and the plan name were not checked for existence: most are future files.
- The preview's page and sources are outside the repository and are not linked.
- Not done: the push and the landing. The author runs the landing.

## Follow-up

None.

## Landing

- **Base revision:** `40edeaa82690f56d23600f9742bc604a59ba9ac2`
- **Tier:** documents (documents only; no production or verification input changed)
- **Check:** documents tier: no production input changed
- **Build:** none
