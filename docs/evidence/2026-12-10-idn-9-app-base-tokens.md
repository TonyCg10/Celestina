# Evidence: IDN-9, the app base's tokens

- **Date:** 2026-12-11
- **Scope:** `IDN-9` (`suite:`): `celestina-style/tokens.toml` and its two generated outputs, the four
  new roles in `CelestinaTheme.qml`, `tst_tokendata.qml`, the contrast contract and its tests,
  `celestina-style/DESIGN.md`
- **Environment:** worktree `suite-IDN-9`, branch `unit/suite/IDN-9`; `cargo -j 3`; nest captures with
  `~/.local/lib/celestina/niri`
- **Artifact:** not applicable (tokens only; no production binary built)

The author decided four things on 2026-12-10 on a board kept outside the repository under
`previews/2026-12-10-unidad-t-tokens/`, with the words `"Apruebo las cuatro"`:

1. A strong control hairline, white 32 % (44 % under the pointer), for the check capsule when off, the
   slider's channel and the field. Buttons keep `hairlineControl`.
2. The destructive button is a `danger` fill with `dangerInk`.
3. `segmentHeight` stays 32; a segment's option is `segmentHeight` minus twice `spacing.xs`.
4. The modal blur's sigma is chosen from nest captures.

On 2026-12-11 the author chose **sigma 6** from the strips below.

- [Output scale 1](2026-12-10-idn-9-app-base-tokens/sigma-x1.png)
- [Output scale 1.5](2026-12-10-idn-9-app-base-tokens/sigma-x1.5.png)

Each strip shows sigma 4, 6, 8 and 12 from the throwaway Cuprita prototype (branch
`proto/cuprita-glass`, never landed), beside the approved HTML board's dialog.

## Procedure

Tests first: the contrast tests and `tst_tokendata.qml` were written and run red, then the tokens
followed.

```sh
python3 celestina-style/scripts/gen-tokens.py --check
python3 celestina-style/scripts/test-gen-tokens.py
python3 celestina-style/scripts/test-contrast-contract.py
python3 celestina-style/scripts/check-contrast-contract.py
bash celestina-style/scripts/check-style-contract.sh
cargo test -j 3 -p celestina-tokens
cargo clippy -j 3 -p celestina-tokens --all-targets -- -D warnings
cargo fmt --all -- --check
cmake -S celestina-style -B <scratch> -DBUILD_TESTING=ON && cmake --build <scratch> --parallel 3
QT_QPA_PLATFORM=offscreen QML2_IMPORT_PATH=<scratch> <scratch>/celestina-style-modal-test
bash scripts/check-architecture-contract.sh
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

The cargo commands ran from `celestina-rs/`, the rest from the worktree root.

## Result

- **Red:** 4 new contrast tests failed (`no scheme role hairlineControlStrong`, and the danger roles);
  the Qt run gave 217 passed, 1 failed (`test_resolved_roles_keep_their_bytes`).
- **Green:** every command above exit 0; 11 contrast tests, 10 generator tests, 13 `celestina-tokens`
  tests, 218 Qt tests.
- **Measured contrast**, over black / white behind the window:

  | Pair | Black | White |
  |---|---|---|
  | `hairlineControlStrong` on a control plate, against the card | 3.87 | 3.40 |
  | `hairlineControlStrong` on `inputFill`, against the card | 3.65 | 3.24 |

  `dangerInk` on `danger` 7.69, on `dangerHover` 8.72, on `dangerPressed` 5.86.
- **The floor bites:** with the strong hairline at 12 % (`#1fffffff`) all four hairline checks fail.
- No existing token changed value: the diff of `tokens.toml` only adds lines.

## Limits

- No control is painted by this unit. The strong hairline and the danger button were seen only on the
  HTML board.
- The sigma was judged on the prototype's dialog, not on a finished control; one wallpaper.
- At scale 1.5 the prototype's window did not open at the same place in every run, so the strips are
  cropped around the dialog.
- The floors cover the strong hairline at rest only. Over `controlPressed` it measures 2.99:1 on a
  white backdrop; what the hairline does on press is open (`DESIGN.md` §5.2).
- No consumer was rebuilt or restarted.
- The first `celestina-tokens` test run compiled with the load above the cap of 8 (a faulty wait loop).

## Review

One round on 2026-12-11 by a model other than the implementer's: no blocker. The press-state gap
above is now written down. Left as pending: no test ties `dangerHover` / `dangerPressed` to their mix
recipe as `test-gen-tokens.py` does for the accent's; `destructive button/pressed` and
`danger button/normal` check the same pair.

## Follow-up

A2 adds the shell-side `Theme` roles for the four colours, after `CEL-I-060`.

## Landing

- **Base revision:** `0d6328b5e97028254d4ac86e58e9519d33917904`
- **Tier:** medium (maintenance, 277 lines, 6 zones: celestina-rs/crates/celestina-tokens, celestina-style/CelestinaDesignTokens.qml, celestina-style/CelestinaTheme.qml, celestina-style/scripts, celestina-style/tests, celestina-style/tokens.toml)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check magnetita-android --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:e29e355ad4a0f5a70ace6290479418c68dbec3fa2b03e23280574481bb0ae099, verification_fingerprint sha256:aea0e2d91ed693372235b02a4a1dd96fa382ed38bd39c96858864a65eb52a2c0; celestina-style build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:c651bca527620f1cc5f3900ca1c8732a7ced65aa903c049de33ee3d138159cc9, verification_fingerprint sha256:fbb3919aa07d011289ccf5369003e1dff30cf18e1447e5d44f999c1e80932d2a; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:3d42673a6a33f75665974786cd94050ac5849690f05eb06407ddba35d192801e, verification_fingerprint sha256:fcaee33bd610e3e3d704be3463d9e82e7a86424ff563098007f310e880794583; siderita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:f91c9ff55082ff713cf0c865edb244fa21c12eb4292e70a872d7a80c220a26df, verification_fingerprint sha256:02626abdc4c8470dea10d32aff64cee0a140c252d69508392de12ced6c8762bc; magnetita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:3c3cc2202dceec338ba189002937ff615234685bfe7c3ceba02657bd4734fbd6, verification_fingerprint sha256:311b3e3034f091c425bb3671c512c80eedd411273eaa6c6be5e50b2d34c7fa49; magnetita-android verify: verify-production.sh exit 0, manifest source_fingerprint sha256:22a1dcbcf9cd87d12734728f643057a0c2ff1c09861a3fd92580bd2674aba77b, verification_fingerprint sha256:a30864eb107e842b0f9a5bf03617a7935bd68e0c2177afb8b35a3c6427bbb038; grafita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:fb88ad82aadf0cef95ed14775c3a1af8d0356c29b24cec48ffb3a77f4ab48288, verification_fingerprint sha256:ab4b31eb4e9ae3b91df31f3eff0ee8077a409a8f65e0c50b2d38aed2eb9da2d4; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:99585b66088a6d1313ae2957905f61fa259058bba6065d2f74ffa9a4689b0063, verification_fingerprint sha256:59b55ff472ff1d7b9563fb821454bbe7d23205026e3df7692da1a8e6089d19a8; hematita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:ff1a1b483babc9d509fba0fd59d19cc8284aa6df820ab7ede9832f4031edd738, verification_fingerprint sha256:dac037ce554eae16eaa910f672b85d8196e8e52915053cf4b8daf199d8e66a0a; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:cf48102b04d0807e99f0ea0d424dac41cb849fe647f750b65f73e8a943fbf627, verification_fingerprint sha256:ad753dd5b98801cd775336a39e831a9e73d32e7cf3652e77ffad33a6d651ba86; calcita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:4079c7dcb191cf03f79bb1da586dc7e331f166bde39cca7dee02dd4b0fa0ef29, verification_fingerprint sha256:d37a445fbeb671050bd1dcd0045b63eb153be94d6a9dc68433bc3a8cfcc68901; selenita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:89dba773cc6cbdde65dcd94f8770a8dfbae088efd52c277ca813d6f969763642, verification_fingerprint sha256:b6f548d709d88e0881f6c113f5e70233ef98cbe651829a00fc5caa301325201e
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
