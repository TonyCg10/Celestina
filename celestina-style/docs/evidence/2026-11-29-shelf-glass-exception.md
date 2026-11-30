# Evidence: the shelf's glass exception (STYLE-SHELF-1)

- **Date:** 2026-11-30
- **Scope:** `STYLE-SHELF-1`: `celestina-style/DESIGN.md` (§5.3, the named
  exception's paragraph) and the STYLE-T1 plan (authorization, scope and the
  unit's row). Documents only.
- **Authorization:** on 2026-11-29 the author approved the shelf of minimized
  windows, which replaces the corner's radial, and with its plan a STYLE-T1
  row that rewrites the named exception in `DESIGN.md`, landed before
  `CEL-D-031`.
- **Preview:** visual organizer preview version 2, choices A1, P1 and F2,
  approved 2026-11-29: <https://claude.ai/artifact/EhVC1JkCinuveLXNmRd8Wj>.
  This unit has no preview of its own.
- **Environment:** worktree `celestina-style-STYLE-SHELF-1`, from
  `origin/main` `dfe78085`.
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
- **Review:** the session read the diff; no independent round (documents only).

## Limits

- No surface draws the exception yet: `CEL-D-031` does. Until that unit lands
  the shell still draws the corner's radial, which the contract no longer
  describes. Appearance is judged by `CEL-D-031`'s captures and the author's
  validation rows.
- The sentence of §2 that points at the exception is unchanged.
- The design file the contract names lands with `CEL-TRACKS-DOCS-18`; the path
  is written as code, not as a link, so this unit does not depend on it.
- The file's name carries the date of the approval, 2026-11-29, as the
  `CEL-D-031` plan fixed it; the unit ran on 2026-11-30.

## Landing

- **Base revision:** `a4d0961a3fc23bee5704bb40c6dd499fb8ab8153`
- **Check:** `production_artifact.py check celestina-style --require-verified` exit 0: artifact: celestina-style current
- **Build:** artifact current; no build
