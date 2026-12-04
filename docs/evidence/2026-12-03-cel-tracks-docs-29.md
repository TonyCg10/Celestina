# Evidence: the session transitions design and plan, and the CEL-I-040 amendments (CEL-TRACKS-DOCS-29)

- **Date:** 2026-12-03
- **Scope:** documents only; `CEL-TRACKS-DOCS-29` covers:
  - the design `docs/superpowers/specs/2026-12-03-celestina-session-transitions-design.md`;
  - its plan `docs/superpowers/plans/2026-12-03-celestina-session-transitions-plan.md`;
  - the amendment of the polkit design's rule S-4 and of the greeter design's dots (§11 and its
    states line) for CEL-I-040 (landed `27addbee`, 1.66.0);
  - the row of this unit and the plan header's authorization line.
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-29`, from `origin/main`.
- **Artifact:** not applicable: documents only.

On 2026-12-03 the author approved the animated preview
`/home/toni/CODIGO/previews/2026-12-03-transiciones-sesion/index.html` (outside the repository):
variant A (fade to black) for suspend, power off, reboot, log out and the greeter hand-over,
variant C (blur) for lock and unlock, and the synchronized wake; then answered that the wake from
an idle power-off waits too, and approved the design. A builder check (a fresh reader of the design)
raised six questions: one went to the author, five were settled in the design as the writer's calls
(the lock leaves the veil alone, an 8 s cap on black, no inhibitor in Melibea, no motion on unlock,
an explicit `VeilIn` from the shell at start).

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- **Exit:** the three commands exit 0; 0 lines change outside documents.
- **Review:** the design had a builder check (fresh reader); the plan was self-reviewed against the spec (coverage, names, Review Focus).

## Limits

- `celestina/docs/decisions/0029-connectivity-secrets-travel-beside-the-action.md` still says the
  Island's secret field draws twelve fixed dots; it is under `celestina/`, outside this unit's
  roots, and is left for the next `celestina:` unit that touches the connectivity docs.
- The plan's line anchors are for Melibea `be860333` and Celestina `27addbee`.

## Landing

- **Base revision:** `95905e69723cf45f2cca09a0f4a45687e7f4e80c`
- **Tier:** documents (documents only; no production or verification input changed)
- **Check:** documents tier: no production input changed
- **Build:** none
