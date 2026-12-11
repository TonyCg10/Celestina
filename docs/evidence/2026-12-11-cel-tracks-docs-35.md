# Evidence: CEL-TRACKS-DOCS-35: the design and plan of Cuprita in Rust

- **Date:** 2026-12-11
- **Scope:** light unit (`maintenance`, documents only, no sensitive path); `CEL-TRACKS-DOCS-35`, suite: the approved design and plan of Cuprita in Rust (unit `D` of the plan) under `docs/superpowers/`, one pointer line each in `cuprita/ROADMAP.md` and `cuprita/STATUS.md`, and this row
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-35` on `76eabe36` (`origin/main` at open)
- **Artifact:** not applicable: documentation only

## Approval

The author approved the design and the plan on 2026-12-11. The design chooses approach A: validate the Rust build beside the Qt build, and switch only after the author's validation rows pass. The look reference is the preview the author approved on 2026-12-10, recorded in [the preview evidence](2026-12-10-cuprita-preview.md).

## Procedure

```sh
python3 scripts/agent-context.py docs
scripts/worktree.sh open suite CEL-TRACKS-DOCS-35
bash scripts/check-architecture-contract.sh
```

Links in both documents were checked against the repository. The preview's page and sources are outside the repository and are not linked.

## Result

- **Exit:** `bash scripts/check-architecture-contract.sh`: 0 (`Architecture contract: OK`); `python3 scripts/check-language-contract.py`: 0
- **Review:** one round, as a light unit. Read-through of the prose the unit adds; no em dash; the language guard refused one Spanish phrase in the plan's review paragraph, which is now English.

## Limits

- Documents only. No code, no build, no test, no `cargo` run, no app run.
- The code paths the design and plan name were checked for existence only. Future files named by the plan do not exist yet, as expected.
- The design and plan were copied as approved; only their links, the design's status line and that one phrase changed.
- Not done: the push and the landing. The author runs the landing.

## Follow-up

None.

## Landing

- **Base revision:** `76eabe36864147574cf47cf2b9267c5fd2940d99`
- **Tier:** documents (documents only; no production or verification input changed)
- **Check:** documents tier: no production input changed
- **Build:** none
