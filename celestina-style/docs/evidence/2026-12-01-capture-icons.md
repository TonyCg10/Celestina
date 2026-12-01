# Evidence: capture menu glyphs (STYLE-ICONS-4)

- **Date:** 2026-12-01
- **Scope:** light unit; `STYLE-ICONS-4`: `icons/{camera,crop,pipette,ruler,video}.svg`,
  their registrations, the sync script and five names in `tests/tst_iconcatalog.qml`
- **Environment:** worktree `celestina-style-STYLE-ICONS-4`; Qt from the host
- **Artifact:** not applicable in the session (the landing builds and verifies)
- **Preview:** the author chose, on 2026-12-01, variant A of the capture menu preview
  that uses these glyphs (<https://claude.ai/artifact/ApVG1iFNcKVxMM1uqmhM2n>, version 1;
  private)

## Procedure

Each glyph carries the Lucide geometry with the catalogue's recipe (`stroke="#fff"`,
`stroke-width="2.5"`), written by hand; no download.

```sh
bash celestina-style/scripts/check-style-contract.sh
cmake -S celestina-style -B <scratch>/style-test -G Ninja -DCMAKE_BUILD_TYPE=Debug
cmake --build <scratch>/style-test
QT_QPA_PLATFORM=offscreen ctest --test-dir <scratch>/style-test --output-on-failure
bash scripts/check-architecture-contract.sh
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

## Result

- **Exit:** every command exits 0 (CTest 1/1, which runs the `IconCatalog` cases naming
  the five glyphs); the five glyphs rendered with `rsvg-convert` on the dark card read as
  a camera, a crop mark, a pipette, a ruler and a video camera.
- **Review:** none in the session beyond reading the diff

## Limits

- The geometry was written from the Lucide paths the preview draws, not fetched from the
  pinned tag: `sync-lucide-icons.sh` downloads, so its new row was read, not run. A run
  of the script by the author replaces the five files with the tag's own.
- No consumer draws the glyphs yet (`CEL-I-032` will).

## Follow-up

None.

## Landing

- **Base revision:** `6165f266592cc314491bd878b4e25c8cb63b87be`
- **Check:** `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina-style build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:b417e1e085695b6687965d384912f2e53fa41292bbd3114f05aae4c0af748f57, verification_fingerprint sha256:e66aa58579014f6b4f63286b69bbabda2010e74b4e7d387a2a829d58c12a8e07; celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:e3701fc01815d1b3f95863cb6a7d9ae221cd008e338a1a044158c26d579a1620, verification_fingerprint sha256:fba77c1c89373ff4b4458c37a5292519c89766b08e401071819b064340ab0a49
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
