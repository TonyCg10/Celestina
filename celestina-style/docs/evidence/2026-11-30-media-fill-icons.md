# Evidence: filled media glyphs (STYLE-ICONS-3)

- **Date:** 2026-11-30
- **Scope:** light unit; `STYLE-ICONS-3`: `icons/media-{play,pause,skip-back,skip-forward}-fill.svg`,
  their registrations, the sync script and four names in `tests/tst_iconcatalog.qml`
- **Environment:** worktree `celestina-style-STYLE-ICONS-3`; Qt from the host
- **Artifact:** not applicable in the session (the landing builds and verifies)
- **Preview:** the author approved, on 2026-11-30, the Now Bar preview that uses these
  glyphs (<https://claude.ai/artifact/14MT8bUQ9QhaB4DYkd5uNg>, version 5; private)

## Procedure

Each glyph is the vendored outline with `fill="#fff"` for `fill="none"`; no download.

```sh
bash celestina-style/scripts/check-style-contract.sh
cmake -S celestina-style -B target/style-test -G Ninja -DCMAKE_BUILD_TYPE=Debug
cmake --build target/style-test
QT_QPA_PLATFORM=offscreen ctest --test-dir target/style-test --output-on-failure
bash scripts/check-architecture-contract.sh
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

## Result

- **Exit:** every command exits 0 (CTest 1/1, which runs the `IconCatalog` cases naming
  the four glyphs); the four filled glyphs rendered with ImageMagick beside their
  outlines read as solid shapes on the dark card. 78 lines outside documents.
- **Review:** 1 round (Opus, read only): 2 low findings fixed (record length, the plan's
  authorization wording), none deferred

## Limits

- No consumer draws the glyphs yet (`CEL-D-035` and `CEL-D-036` will);
  `sync-lucide-icons.sh` downloads, so its new rows were read, not run.

## Follow-up

None.

## Landing

- **Base revision:** `bebb7b8b2f86ef562d45399cfccc724e3ebebb5f`
- **Check:** `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina-style build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:8fa86b8904ec294c57a7dd03070ea1036ba63b03fbe0f97df0966b4ec02d0ca9, verification_fingerprint sha256:4cc072dcac564a2dda8fa4f7870e315f498c2f72c9ee3d02f454f446b5d104ed; celestina build: build-production.sh exit 0, verify-production.sh exit 0, smoke phases bar,media only; the last landing of the series runs the full smoke, manifest source_fingerprint sha256:3cfdb0bd4ea3869d0c3c7cad0dd7bfed859514ed4f6d0869ee2e76eb0f04257a, verification_fingerprint sha256:7203bf127fccde6bb84656b5fa9f91c2db6b02de195f49c366bca4c9665b7792
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
