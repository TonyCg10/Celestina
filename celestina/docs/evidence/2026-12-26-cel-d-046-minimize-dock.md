# Evidence: CEL-D-046, the minimize dock

- **Date:** 2026-12-26
- **Scope:** `CEL-D-046`,
  [design](../../../docs/superpowers/specs/2026-12-26-celestina-minimize-dock-design.md),
  [plan](../../../docs/superpowers/plans/2026-12-26-celestina-cel-d-046-plan.md);
  preview approved by the author on 2026-12-26 (variant A, no blur), kept
  outside the repository. A change in the niri fork (branch `cel-d-046`) and
  in the shell.
- **Environment:** `celestina/rust-toolchain.toml` and the fork's own toolchain,
  cargo with 3 jobs.
- **Artifact:** debug test builds from the session worktrees; no production
  artifact.
- **Models:** session Sonnet 5.6 medium (F1, S1, S2, S3); F2 an Opus 5.6
  subagent, medium.

## What changed

- **Fork.** `SetMinimizeShelfArea` and `ClearMinimizeShelfArea` judge
  `covered` against the told area, else the strip. A window moved into the
  drop zone docks into the told drop anchor with `window-movement`, fading
  from 60 % of the way; leaving reverses it; a release when docked starts no
  travel.
- **Shell.** No blur band. The column's thumbnails area is told per output.
  A menu hides the column only when its rectangle overlaps it; under any menu
  no thumbnail takes the pointer. The moved window's picture is asked for and
  shown in the gap while in the drop zone.
- **Deviations.** The menu overlap is judged against the column with its gap,
  so a lone gap is not drawn over a menu; the told area is the thumbnails
  alone, as planned. A niri without the area action keeps receiving the drop
  anchors: the area is its own family of absent actions.

## Procedure

Chunks: `cargo check`/`cargo test` filtered. Full checks once per repository
(below). No smoke, nest or capture: the author did not ask for one.

## Result

- **Fork** (`cel-d-046`, `4fa9f76c`): `cargo +nightly fmt --all --check` exit 0,
  `cargo clippy --all-targets -- -D warnings` exit 0, `cargo test` 646 passed;
  `cargo test -p niri-ipc -p niri-config` passed (run before the review fixes,
  which changed one doc comment there).
- **Shell:** `python3 scripts/session-checks.py celestina` exit 0, run 2 (the
  second after the review fixes).
- **Review:** one round, `/code-review` by an Opus 5.6 subagent at high effort.
  Fixed, with tests: the column's area was not told again after a landing; the
  bind's gap showed the picture while the window still travelled; a dragged
  window kept the picture taken as the drag began; a hidden scrolled column
  told its scrolled area; a window docked under a fullscreen view; stale
  comments and fork wiki pages. The fixes were read by the session, with no
  second round.

## Limits

- Nothing was seen on a screen: the dock's path, the fade against the shell's
  picture, the absence of the band and the menu rule on the live layout are
  for `VAL-CEL-D-046`.
- A shell that dies while a window is docked leaves the anchor told: the
  window stays invisible while the pointer rests in the zone, and leaving the
  zone or releasing works as usual.
- A release while the dock is half way travels with the travel's usual bow.
- A window smaller than the thumbnail grows to fit it.
- With an Island menu over the column during a drag, the window still docks
  into the hidden gap.
- This shell on the previous niri shows the picture in the gap while the old
  pull keeps the window under the pointer: install the fork before the new
  shell starts.

## Follow-up

None in this unit.

## Landing

- **Base revision:** `cd23f47435cc6430cc7dedc6b1f1e51d8d3e6642`
- **Tier:** large (milestone, 5 zones: celestina/src/app, celestina/src/island, celestina/src/providers, celestina/src/sheet, celestina/src/shelf)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check barita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check malaquita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check pirita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check turmalina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check berilo --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier large, no smoke, crates celestina: --workspace, 240 s, manifest source_fingerprint sha256:f8d6be1dcb96f66e173aa8c87daf6eaea059e175de63d18924233c7650a5b4b6, verification_fingerprint sha256:af51d77a4ce1cb97fa3059b0f5f80d0ce98b8bf7ac0ba6341051b72689fffa4f; siderita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 13 s, manifest source_fingerprint sha256:0bf636f3caf9dbc1d503f128bb4dd518aabf240e4fce494e81dba809a6debd88, verification_fingerprint sha256:5c12cf629394d3064e8f43704ddf70b2b7eed54ceb70d3616742de2ae0a6ae89; magnetita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 30 s, manifest source_fingerprint sha256:d447e1879b22dd18449bce5c9629141063c42bbd433674cf4619c9a337ce049f, verification_fingerprint sha256:441f2abb7139e9d7b061ec4c1e58f05ca95b2fa42f94a104be7909a8afd05aa3; grafita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 7 s, manifest source_fingerprint sha256:8e8f33a15eaafae3ff0acfa72e78a30eff53282d993052b9c3dc598015ca5a3f, verification_fingerprint sha256:d0d25aa1574722b3de1aa1c8670fe24eafa55f515355602c6fb1a350be9d07e4; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 27 s, manifest source_fingerprint sha256:60840af39f18a11d5f1d28326122b1338dbd7dbde84227dd521741953e3eff9e, verification_fingerprint sha256:a831b74d0ef2f120b94d9aa3c1b07569fb1755536fa87bb86c32de14ecd6004a; hematita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 7 s, manifest source_fingerprint sha256:5e55ad8189273dbfb9c61b9e0418882a0ca0932537bb92142de13ad93c7e5c90, verification_fingerprint sha256:d1905a7164c436ea2679e14669774fc67fd45692a21c9a2ef8c6d512d04c59f7; barita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 8 s, manifest source_fingerprint sha256:0d1bc8211db35d60644c8b9e8c957f16fcc1e41e9ddd755b3f1e8da704bc8555, verification_fingerprint sha256:8fb088490b12f341cac07c1543f513b7712de8e081c38c85c1dd5f7c0efcce7a; malaquita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 6 s, manifest source_fingerprint sha256:6390d840fa700d979d3121c45431e83729c71b4d56e7cfa569abac8c386e324e, verification_fingerprint sha256:0d4d7275bae598ba0de1d0f7e9a5f97381427dd20d3f8e4b68d48563aedfed80; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 8 s, manifest source_fingerprint sha256:918be6f8a3c6073cba71109ca60c3e205a49fb2a2ec82f89af629342df317c61, verification_fingerprint sha256:d5d81a2243537e4ec08d2bf1ecce097b9ddb9c4938c39326dd6791f6bebeb745; calcita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 6 s, manifest source_fingerprint sha256:f9dffeece5f7688933583898aae33b1979198ed63cc7bde864cdab18cfd7f1b9, verification_fingerprint sha256:acb2d2eed5c89f3b9773e5c59b048fb87d2430c9e61c40a76fcd4986949b99e4; pirita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 1 s, manifest source_fingerprint sha256:0012afdcd882a1f3d50151c5aa3ecc706d785770b411801583d93145e2502500, verification_fingerprint sha256:edd469d6b4efc3edb77901d5f733bfd008250581cb7a88ecdd2a7048ce543686; turmalina build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 3 s, manifest source_fingerprint sha256:08ce45c123d62b70f12795e73c9fbb7b598eb60ff8946a46f2e2f812ad0dcff4, verification_fingerprint sha256:bd92ffd097688c01c36d3f6d5208a019a8044c9d91dc0b5a91c76099adf2fcd7; berilo build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 32 s, manifest source_fingerprint sha256:62519e740ec6a3deea64e1ae7bb0ea10392b5f2a39be5fa867eba29f93aafa89, verification_fingerprint sha256:3789a4a547e0894d45dae33a8a0dd4ca9f3f83594c102c7fa3bf15a9b04033ec; selenita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 2 s, manifest source_fingerprint sha256:0bfdf3756c5da1ba69230f2d65201fdfe7b72591d11fc87c511da73f795e2791, verification_fingerprint sha256:9b65e796953a5cb0a11587ab9b5ccd4b3d65e29492e697c32b98f95945cc9f45
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; barita: deploy-production.sh, status-production.sh; malaquita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; pirita: deploy-production.sh, status-production.sh; turmalina: deploy-production.sh, status-production.sh; berilo: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
