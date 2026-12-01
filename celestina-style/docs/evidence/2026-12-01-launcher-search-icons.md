# Evidence: loader and smile glyphs for the launcher (STYLE-ICONS-6)

- **Date:** 2026-12-01
- **Scope:** light unit; `STYLE-ICONS-6`: `icons/loader-circle.svg` and `icons/smile.svg`,
  their registrations in `CMakeLists.txt`, `icons.qrc` and `CelestinaIcons.qml`, their
  rows in `scripts/sync-lucide-icons.sh`, and two names in `tests/tst_iconcatalog.qml`
- **Environment:** worktree `celestina-style-STYLE-ICONS-6`; no build run in the session
- **Artifact:** not applicable in the session (the landing builds and verifies)
- **Preview:** both glyphs are drawn in the launcher search preview the author approved on
  2026-12-01 (version 2, variant B): <https://claude.ai/artifact/P7DBYgpw6d1D1Kwb7TVv6n>

## Procedure

Each glyph is hand-written with the catalogue's recipe (`#fff`, stroke 2.5, round caps
and joins), with the body from the Lucide 1.27.0 geometry for `loader-circle` and `smile`.
No download: `sync-lucide-icons.sh` was not run; its two new rows were read, not run.

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
bash celestina-style/scripts/check-style-contract.sh
python3 -c "import xml.dom.minidom as m; m.parse('celestina-style/icons/loader-circle.svg'); m.parse('celestina-style/icons/smile.svg'); m.parse('celestina-style/icons.qrc')"
bash -n celestina-style/scripts/sync-lucide-icons.sh
```

## Result

- **Exit:** `check-architecture-contract.sh` 0; `check-language-contract.py` 0;
  `check-documentation-contract.sh` 0 (only the existing erratum lines about other units'
  inventories); `check-style-contract.sh` 0; XML parse of both SVGs and `icons.qrc` 0;
  `bash -n sync-lucide-icons.sh` 0
- **Review:** 1 round (the session, a model other than the implementer, read the whole diff): no findings.
- **Not run:** CMake configure, build and CTest (the `IconCatalog` cases that name the two
  glyphs were not executed); no render of the glyphs was made.

## Limits

- No consumer draws the glyphs yet; the launcher's file search and emoji mode will.
- The Lucide bodies were not compared byte for byte with upstream 1.27.0.

## Follow-up

None.

## Landing

- **Base revision:** `91cd13d4004b4efe3c6ff14b82868f8d630d78eb`
- **Check:** `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina-style build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:572706fd3e45e124f632e0f03708bf43a2a924148cde7e349e07bc1b5af51089, verification_fingerprint sha256:e7e0e089a23d8c6b170eb116eb0273a176b06412774dd4a9445ee55931ecb529; celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:29792d254a5315bdf41447d61f109393244a6abafb57d298e2edc1c56ce41cf8, verification_fingerprint sha256:fba77c1c89373ff4b4458c37a5292519c89766b08e401071819b064340ab0a49
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
