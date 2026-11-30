# Evidence: the menu drop design amendment (CEL-TRACKS-DOCS-17)

- **Date:** 2026-11-29
- **Scope:** `CEL-TRACKS-DOCS-17` covers:
  - §5.6 and the header of `docs/superpowers/specs/2026-11-27-celestina-menu-drop-design.md`;
  - the row of this unit.
- **Why:** on 2026-11-29 the author corrected two points of §5.6: the rows
  around an open card blurred too much from the first one, and the card
  scrolled inside so that the hidden-apps window did not grow. The author approved
  curve D and wheel 1 on version 2 of the preview; `CEL-D-028` implements them.
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-17`, from `origin/main`
  `198baad4`.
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
- The preview and its source in the sessions' notes are not tracked here and no
  guard checks them.
- The text describes the code of `CEL-D-028`; land that unit first or together.

## Landing

- **Base revision:** `64d45c3afba3f3443027f55d2e9f977dabe19cde`
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
