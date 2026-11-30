# Evidence: the window shelf design and plans (CEL-TRACKS-DOCS-18)

- **Date:** 2026-11-30
- **Scope:** `CEL-TRACKS-DOCS-18` covers:
  - the new design `docs/superpowers/specs/2026-11-29-celestina-window-shelf-design.md`;
  - the new plans `docs/superpowers/plans/2026-11-29-celestina-cel-d-030-plan.md` and
    `docs/superpowers/plans/2026-11-29-celestina-cel-d-031-plan.md`;
  - `docs/superpowers/plans/2026-11-29-melibea-u06-plan.md`, a copy of the plan of the
    compositor fork's unit `U06`;
  - [the prototype's contact sheet](2026-11-30-cel-tracks-docs-18/spike-shelf-captures.jpg);
  - the row of this unit and the authorization line of this plan.
- **Why:** on 2026-11-29 the author asked to replace the radial corner of minimized windows
  (`CEL-D-019`) with a shelf of window pictures on the left edge. He approved version 2 of its
  preview (choices A1, P1 and F2) and the design that day, and the three plans with their model
  table on 2026-11-29 and 2026-11-30.
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-18`, from `origin/main` `dfe78085`.
- **Artifact:** not applicable: documents only.

## Source and changes to it

The four documents were written in the sessions' notes, outside the repository, and are copied
byte for byte except for these lines:

- the design gains the link to the contact sheet, after the sentence that says this unit copies it;
- the copy of the `U06` plan gains a note at its head: the fork's own copy,
  `docs/plans/U06-minimized-shelf.md` in `NIRI-MELIBEA`, is the working one;
- in that copy, the Spanish name of the final review in `U06.R` becomes "the final review": the
  language guard refused the line;
- in the `CEL-D-031` plan, the head line it quotes for decision record 0027 goes in a code span:
  quoted bare, its link to the record 0028 that unit will write was a broken local link for the
  documentation guard.

No unit id changed: `CEL-D-030`, `CEL-D-031` and `CEL-TRACKS-DOCS-18` were free in the ledgers
and among the branches on 2026-11-30.

The contact sheet is a reduced copy. The original,
`/home/toni/CODIGO/previews/2026-11-29-organizador-visual/nest/spike-shelf-captures.png`, is a
4376×4408 PNG of 5 784 895 bytes (SHA-256
`3912795c666d09193b9cad97cd2da81f7d3f0959ebc62871deb57e6c257e11ca`). The repository has no written
size rule for evidence images; the largest one tracked is 841 673 bytes. The copy is the original
at half size, 2188×2204, as a JPEG of quality 84 with its metadata removed, 535 754 bytes:

```sh
magick spike-shelf-captures.png -resize 50% -strip -quality 84 spike-shelf-captures.jpg
```

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- `bash scripts/check-architecture-contract.sh`: exit 0, `Architecture contract: OK`.
- `python3 scripts/check-language-contract.py`: first run exit 1,
  `docs/superpowers/plans/2026-11-29-melibea-u06-plan.md: new non-English repository text (1 suspicious line(s))`
  (line 560); after the change above, exit 0, `Language contract: OK (128 legacy file(s) ratcheted)`.
- `bash scripts/check-documentation-contract.sh`: first run exit 1,
  `docs/superpowers/plans/2026-11-29-celestina-cel-d-031-plan.md: line 938: broken local link: 0028-shelf-pictures.md`;
  after the change above, exit 0, `Documentation contract: OK`.

## Limits

- Nothing was built or run: no file of a project changes.
- The design's head still reads "draft, waiting for the author's approval" and the two shell
  plans' heads "Not approved itself yet": they are the text as written before the approvals. The
  approvals are in this plan's authorization line and in "Why" above.
- The preview, the full-size contact sheet, the prototype worktrees and the sessions' notes that
  the documents name are not tracked here and no guard checks them.
- The labels inside the contact sheet are Spanish, as the prototype's session wrote them; no guard
  reads an image.
- The plans were written without building anything; their line anchors are of `198baad4`
  (`CEL-D-030`) and `dfe78085` (`CEL-D-031`).
- The ledger row stays `active` with no inventory: the landing closes it.

## Landing

- **Base revision:** `dfe78085e8d49479a0752bd88cdb38f95289b1e0`
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
