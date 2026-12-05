# Evidence: storage and updates glyphs (STYLE-ICONS-7)

- **Date:** 2026-12-04
- **Scope:** light unit; `STYLE-ICONS-7`: `icons/usb.svg`, `eject.svg`, `package.svg`, `hourglass.svg` and their registrations
- **Environment:** worktree `celestina-style-STYLE-ICONS-7`; Qt and `rsvg-convert` from the host
- **Artifact:** not applicable (the landing builds and verifies)
- **Preview:** the notices and updates preview, `ICONS` table at `template.html:342-345` (<https://claude.ai/artifact/EJvocnJtAKDQt8CwA4urBc>; private; approved by the author on 2026-12-04)

## Procedure

The glyphs carry the preview's geometry with the catalogue's recipe (`stroke="#fff"`, `stroke-width="2.5"`), written by hand; no download. `eject` is the preview's own drawing and stays out of `sync-lucide-icons.sh`; `usb`, `package` and `hourglass` have sync entries.

```sh
bash celestina-style/scripts/check-style-contract.sh
cmake -S celestina-style -B target/style-test -G Ninja -DCMAKE_BUILD_TYPE=Debug
cmake --build target/style-test
QT_QPA_PLATFORM=offscreen ctest --test-dir target/style-test --output-on-failure
bash scripts/check-architecture-contract.sh
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
rsvg-convert -w 96 -b '#1b1f24' celestina-style/icons/<name>.svg -o <scratch>/<name>.png
```

## Result

- **Red first:** the four names in `tst_iconcatalog.qml` with no SVG failed `IconCatalog` on `usb`.
- **Exit:** `check-style-contract.sh` 0; configure 0; build 0; CTest 1/1 passed; `check-architecture-contract.sh` 0; `check-documentation-contract.sh` 0; `check-language-contract.py` 0.
- **Render (dark card, 96 px):** `usb` reads as a USB symbol; `eject` as a triangle over a bar; `package` as a box; `hourglass` as an hourglass. Files in the scratchpad `icons7/` folder.
- **Review:** `STYLE-ICONS-7.R`, one round (a different model): no blocking finding; the sync script's header now names `eject` as its one unsynced glyph.

## Limits

- The geometry is the preview's, transcribed by hand; the pinned Lucide tag (`1.27.0`) was not fetched and the sync script was not run.
- Render is `rsvg-convert` only, and CTest checks names, not pixels; nothing was seen in the shell.
- Not run: `build-production.sh`, `verify-production.sh` (the landing runs them). The sync script overwrites a synced glyph with Lucide's stroke width; it was not run.

## Follow-up

None.

## Landing

- **Base revision:** `64b10c0456348963d5f259ca36b6e9ba4df6a79c`
- **Tier:** medium (maintenance, 89 lines, 6 zones: celestina-style/CMakeLists.txt, celestina-style/CelestinaIcons.qml, celestina-style/icons, celestina-style/icons.qrc, celestina-style/scripts, celestina-style/tests)
- **Check:** `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina-style build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:574fd3067c334b44eb825e71bbd69cf1d5c0f44b9967f5b34930019e01facc22, verification_fingerprint sha256:ef4cf2dfc80242bebaa933cad767682c584baebae7fbe327983c37c3057cd912; celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:b9db2238f7f3a41f10b6996c4376740aa5026892b805cded4d4ae1a5f99654bb, verification_fingerprint sha256:075279424c7f061d61a71d593619553655d892c20d3d0dc157c05ecb453e0cc5
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
