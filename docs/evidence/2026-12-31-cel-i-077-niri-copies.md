# CEL-I-077: Cuprita manages the niri fallback copies

- **Date:** 2026-12-31
- **Scope:** `maintenance` or `milestone` at landing; CEL-I-077; `cuprita`,
  `cuprita-core`, `celestina/contrib/session` (sensitive path)
- **Environment:** pinned toolchains; Sonnet 5.6 for both chunks
- **Artifact:** approved preview, variant A with the backup pinned (author,
  2026-12-31):
  `CODIGO/docs/planes/2026-12-31-cuprita-arranque-preview-artefactos/index.html`
- **Session checks runs:** run 7 (above 3: run 1 was clippy on a test of this
  unit; one run per project before the review and one per project after its
  fixes, the first of these stopped when round 2 changed the code)
- **Review:** `/code-review` by Opus 5.6, high effort, 2 rounds. Round 1: no
  blockers, 5 important and 7 minor, all fixed (the broken pinned copy as a
  warning row, the supervisor unchanged). Round 2: 6 minor, all fixed here
  without a further round

## Procedure

Built: `cuprita_core::boot`, a shared bounded process runner for it and `wpctl`,
the pin in `celestina-niri-session`, and Cuprita's Arranque section.

Checks run:

- `session_scripts`: the two pin tests; the replacing one seen failing before
  the supervisor changed.
- `cargo test -p cuprita-core`, `cargo test` in `cuprita/`,
  `session-checks.py` for `cuprita` and `celestina`; `cuprita-core` clippy by
  hand. The `boot` tests were written with their code, not seen failing first.
- A read-only `Store::snapshot` over the author's machine: the copies, versions
  and state matched the preview; `u10` and `u12` report the missing
  `libdisplay-info.so.3`.

## Result

Every check above passed. Differences from the preview: a warning row when the
installed supervisor does not read the pin; rows for a pinned copy that does
not start, for an unknown service state and for an unreadable journal; the
dialogs date the copy they act on; the page's cards are placed by the shared
`page::cards`.

## Limits

Not seen on screen: no smoke, no nest. No write ran against the author's
copies. The supervisor installed on the machine is the old one until the author
installs it again. `VAL-CEL-I-077`.

## Landing

- **Base revision:** `fa63b744d5aa890870a57473e84d6ee77c5f8588`
- **Tier:** critical (sensitive path celestina/contrib/session/celestina-niri-session)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita-android --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check turmalina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, smoke phases access,bar,clipboard,cutover,energy,keyring,notify,polkit only, crates celestina: --workspace, 391 s, manifest source_fingerprint sha256:849b8978fa3fdbed5f723576bdde6f3f54b791bbd91bad546bd77a94b2df0396, verification_fingerprint sha256:e7293d2eef4bcd90283736cbd776ffb8fbfaa5ab4b52bdb9b0c3f3f024215f5e; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, crates celestina-rs: --workspace, 209 s, manifest source_fingerprint sha256:b6537e6e67e605aaf5238999aa81a927a1da7f2750ccf1ab51cc2962c69e746b, verification_fingerprint sha256:5b8e61edf939d8f723bd5ae7910ebe75a7fd779e17d6c4114f2f742a92c90958; siderita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 14 s, manifest source_fingerprint sha256:bcf30ba793f0d2d5e04cc0c656e4597b41f7f0865cc5fcec1c66d468da97a0c0, verification_fingerprint sha256:1e110607e41fa46bf457913c1b4a047f8faa9ee0ebf36a0ce3c26d8bc50d01ff; magnetita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 31 s, manifest source_fingerprint sha256:05843e7d6737c05dbe4dff7372a0c3770d900e662ae290e5cf59b7e1fa3ab636, verification_fingerprint sha256:a845d8c66f4a9c6c8ecfdf3a6cff1c5f178216fcb98289b8b0117356f6bcba88; magnetita-android build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 37 s, manifest source_fingerprint sha256:fedd13c81322a73e9d3e6523ccefd47423a9a125bdc7f013ef3c4805c7bcf13f, verification_fingerprint sha256:77808ee5e611e8877b4a1125ef98b546bbaf9c262da1e2de5f03c5bbc517f9a2; grafita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 6 s, manifest source_fingerprint sha256:e34e4fdd931f7565384174f88b073d448ec416576a84214bdc75b2c12336d811, verification_fingerprint sha256:11a0e7d5a2e8b5f7e3161de92366cefcea58c5e8cdee83173ab3f8a33ccd4097; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 26 s, manifest source_fingerprint sha256:bba1633e8abb6359f90e91be6b44743037accf1bf4981e3f89b41c8d6c59d306, verification_fingerprint sha256:10fd38439383164574892c6f20f57e8115c19b3caf23a75a0077eebbaf3389fd; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, 48 s, manifest source_fingerprint sha256:b02b633d764128473a2840e80b9da791ddd8bfca0196f46ec4b29139382bb87c, verification_fingerprint sha256:02d03ff3b5fb6788b715d725d9a27ade7818f7bec9bc9faaf3e7d525a1c8549b; turmalina build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 5 s, manifest source_fingerprint sha256:7a0c4624a97abfaf4f24f45d6c8d3f1091002c209c809df0c430dae0c300ac15, verification_fingerprint sha256:58420bc59af3b085110385f786aa3f2e0916b2e8db73ecf86e99fe427384056d
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; turmalina: deploy-production.sh, status-production.sh
