# Evidence: airplane mode glyph (STYLE-ICONS-5)

- **Date:** 2026-12-01
- **Scope:** light unit; `STYLE-ICONS-5`: `icons/plane.svg` and its registrations
- **Environment:** worktree `celestina-style-STYLE-ICONS-5`; Qt from the host
- **Artifact:** not applicable in the session (the landing builds and verifies)
- **Preview:** variant B of the network and Bluetooth preview, chosen by the author on
  2026-12-01 (<https://claude.ai/artifact/1oJ6pMZmT7WV5ZiG3vNdHv>; private)

## Procedure

The glyph carries the Lucide geometry the preview draws, with the catalogue's recipe
(`stroke="#fff"`, `stroke-width="2.5"`), written by hand; no download.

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

- **Exit:** every command exits 0 (CTest 1/1, which runs the `IconCatalog` case naming
  the glyph); rendered with `rsvg-convert` on a dark card it reads as an airplane.
  21 lines outside documents.
- **Review:** 1 round (Opus, read only): 2 low findings fixed (record length, one word), none deferred

## Limits

- The geometry was not fetched from the pinned Lucide tag: `sync-lucide-icons.sh`
  downloads, so its new entry was read, not run. No consumer draws the glyph yet.

## Follow-up

None.

## Landing

- **Base revision:** `9b90e2cd31e6ac203dc9c35ab623b19a8227d0fc`
- **Check:** `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina-style build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:49c723092166782d323d625a726f65374abeaace7a1ad580b66743a44c110262, verification_fingerprint sha256:e340c9a6e6b9e2395e77a2d2016d9a959cce36a7b18a1bcf734f7c6b5b5ad9c1; celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:286c72270dd18393261c7df91832b7c577bcd026252a157a8989169ee081b544, verification_fingerprint sha256:fba77c1c89373ff4b4458c37a5292519c89766b08e401071819b064340ab0a49
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
