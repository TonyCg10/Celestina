# Evidence: the corner's glass exception (STYLE-CORNER-1)

- **Date:** 2026-11-28
- **Scope:** `STYLE-CORNER-1`: `celestina-style/DESIGN.md` (§2 and §5.3) and
  the STYLE-T1 plan (authorization, scope and the unit's row). Documents only.
- **Authorization:** on 2026-11-28 the author chose a named exception for the
  corner of minimized windows only, the rest of the shell keeping today's
  glass, with a STYLE-T1 row that changes only `DESIGN.md` as its vehicle,
  landed before `CEL-D-019`.
- **Preview:** drag-to-bubble preview version 9, look approved 2026-11-27 and
  2026-11-28: <https://claude.ai/artifact/Dz9jPoo1gqZSpGWMTQ8Siy>.
- **Environment:** worktree `celestina-style-STYLE-CORNER-1`, from
  `origin/main` `cba8ed8f`.
- **Artifact:** not applicable: documents only.

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- `bash scripts/check-architecture-contract.sh`: exit 0.
- `python3 scripts/check-language-contract.py`: exit 0.
- `bash scripts/check-documentation-contract.sh`: exit 0.
- **Review:** the session read the diff; no independent round (documents only).

## Limits

- No surface draws the exception yet: `CEL-D-019` does. Appearance is judged
  by that unit's captures and the author's validation rows.
- The design file the contract names lands with `CEL-TRACKS-DOCS-13`; the path
  is written as code, not as a link, so this unit does not depend on it.

## Landing

- **Base revision:** `d4946e62305e40d0c7dbcf2b59673b47ef714555`
- **Check:** `production_artifact.py check celestina-style --require-verified` exit 0: artifact: celestina-style current
- **Build:** artifact current; no build
