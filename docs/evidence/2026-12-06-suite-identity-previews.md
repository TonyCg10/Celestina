# Evidence: suite identity previews and decision record (CEL-TRACKS-DOCS-33)

- **Date:** 2026-12-06
- **Scope:** `CEL-TRACKS-DOCS-33`, suite, documents only: ADR 0014, the identity design, the direction design and the plan of the identity work (the plan's `IDN-1`)
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-33` on `c050d83d` (`main`, 1.78.0); documents and one image only, no code, no `tokens.toml`
- **Artifact:** not applicable: documentation only

## Approved previews

The author approved the identity design on 2026-12-06 after seeing a preview page, nested-niri captures and a contrast run. The preview folder, its page, its captures, its contrast script and the prototype's token patch live in the author's workspace, outside the repository, and are not copied here:

- `/home/toni/CODIGO/previews/2026-12-06-identidad-decisiones/` (the decisions preview of 2026-12-06)
- `/home/toni/CODIGO/previews/2026-11-26-suite-identity/` (the frozen boards of the direction approved on 2026-11-26)

One capture is kept in the repository: [niri-comparison.png](2026-12-06-suite-identity-niri-comparison.png), copied from `niri-comparacion.png` of the decisions preview. It stacks four crops of the shell's clock page from nested niri runs, with controls at rest that carry the hover and press alphas, because a nested capture has no pointer. Bar pieces and rows under a real pointer were not seen tinted in the real stack. The design says so in its §5.1, and the plan makes that a check of `IDN-6`.

The text inside the capture is product copy.

## Procedure

```sh
python3 scripts/agent-context.py docs/decisions
scripts/worktree.sh open suite CEL-TRACKS-DOCS-33
cp <design, direction design, plan> docs/superpowers/{specs,plans}/
cp <niri-comparacion.png> docs/evidence/2026-12-06-suite-identity-niri-comparison.png
python3 scripts/check-language-contract.py
bash scripts/check-architecture-contract.sh
```

The copies were edited by hand: the Spanish phrases of the originals became English paraphrases or code-span literals, paths into the author's workspace are marked as such in a note at the head of each copy, and references to the original plan folder point at the repository copies.

## Result

- **Exit:** 0 for `check-language-contract.py`, `check-documentation-contract.sh` and `check-architecture-contract.sh`; the landing writes the commit hooks' result below.
- **Observed:** `Language contract: OK (128 legacy file(s) ratcheted)`, `Documentation contract: OK`, `Architecture contract: OK`. The architecture run also printed the existing literal warnings of `siderita/qml`, unrelated to this unit.

## Limits

- Nothing was built or run beyond the guards. The ADR records decisions; no code, token or `DESIGN.md` line changed.
- The copies are paraphrased where the originals quoted the author, so they are not byte-identical to the workspace files.
- The preview page, the contrast run and the prototype patch were not copied; the plan cites them by workspace path.
- Whether `TRK-1` admits an ADR is a judgement: its rows `CEL-TRACKS-DOCS-31` and `-32` already changed suite documents outside `docs/superpowers/`, and the author approved this hosting on 2026-12-06.
- Geist, token and wallpaper-tone claims in the plan are unverified until their units run.

## Follow-up

The plan's units `IDN-2` to `IDN-7`, each in the ledger its files belong to, as ADR 0014 lists. Author validation: None for this unit.

## Landing

- **Base revision:** `c050d83dfacd22f8c8bf6f445052ec6617172b72`
- **Tier:** documents (documents only; no production or verification input changed)
- **Check:** documents tier: no production input changed
- **Build:** none
