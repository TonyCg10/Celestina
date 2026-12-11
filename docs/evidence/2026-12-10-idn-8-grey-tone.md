# Evidence: IDN-8, a nearly grey wallpaper gives a neutral tone

- **Date:** 2026-12-10
- **Scope:** `IDN-8` (`suite:`): `celestina-style/tokens.toml` `[tint]` (new `chromaFull`, `rowHover`
  comment fixed to 6.7 %), its generated outputs, `celestina-tokens` `tint::wallpaper_tone`, design
  `2026-12-06-suite-identity-design.md` §5.1, ADR 0014 (amended)
- **Environment:** worktree `suite-IDN-8`, branch `unit/suite/IDN-8`; build cap `-j 3`, one cargo at a time
- **Artifact:** not applicable (library crate and token outputs; nothing was run in a nest)

The tone's saturation is scaled by `min(chroma / CHROMA_FULL, 1)`, where chroma is `max - min` of the
mean's sRGB channels (0..1) and `CHROMA_FULL = 0.06`. Above chroma 0.06 nothing changes. The author
chose this variant on 2026-12-10 from a board of three, kept outside the repository under
`previews/2026-12-10-idn-6-tinte/`.

## Procedure

Tests first: the three old tone tests were updated and two added, then run red; the formula and token
followed.

```sh
cargo test -j 3 -p celestina-tokens        # red, before the formula: 3 failed
python3 celestina-style/scripts/gen-tokens.py
python3 celestina-style/scripts/gen-tokens.py --check
cargo test -j 3 -p celestina-tokens        # green
cargo clippy -j 3 -p celestina-tokens --all-targets -- -D warnings
cargo fmt --all -- --check
bash scripts/check-architecture-contract.sh
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

The cargo commands ran from `celestina-rs/`, the rest from the worktree root.

## Result

- **Red:** 3 failed, 10 passed (grey, black and white, nearly grey).
- **Green:** `cargo test -p celestina-tokens` 13 passed, 0 failed.
- **Vectors pinned:** `[128,128,128]`, `[0,0,0]`, `[255,255,255]` give `[184,184,184]`;
  `[0,0,255]` gives `[134,134,234]`; `[110,97,79]` (the author's wallpaper) gives `[201,186,166]`;
  `[102,100,101]` gives `[186,181,184]`.
- **Tokens:** `gen-tokens.py --check` exit 0; the generated diff is `CHROMA_FULL` / `tintChromaFull`
  and the 6.7 % comment.
- **Lint and format:** clippy clean, `fmt --check` clean.
- **Architecture contract:** exit 0.
- **Documentation and language contracts:** exit 0.

## Limits

- Nothing was seen on screen: no nest, no shell build, no consumer rebuilt. The shell and the Qt
  `CelestinaTheme.qml` / `CelestinaAppearance.qml` were not touched; the new QML token is generated
  only.
- The counts (27 of 87 wallpapers below chroma 0.06, 17 below 0.03) come from the script that built the
  author's board, run over the 87 files; this unit did not rerun it.

## Follow-up

None.

## Landing

- **Base revision:** `d48ed3205eda43aaf8ebc467acdf988c78064c31`
- **Tier:** medium (maintenance, 49 lines, 3 zones: celestina-rs/crates/celestina-tokens, celestina-style/CelestinaDesignTokens.qml, celestina-style/tokens.toml)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:92a8a0255e11b1950712ef5f64dbc4ea2226895d21a780f7288271843f845d69, verification_fingerprint sha256:490c5fe46c659cabcc32469df676c2773682838b581c1c3c49a53e39aaa9d014; celestina-style build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:14793979ebc997ef14444ffaccee4506209692e494936402f17c304d5d10adce, verification_fingerprint sha256:90400b5f264533c68b2df297ebb5db2c8d2bbd0f7f170e1e9f9d0ba6ccdd1cb2; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:73d4e95fdd57cddaa9563a57eeba5b8e64f373062d11786e785581f6452c68b8, verification_fingerprint sha256:cd31bdf827a4e193a10764b5e5305ffffcef72ad4500280e081a804f9e2e6cd5
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
