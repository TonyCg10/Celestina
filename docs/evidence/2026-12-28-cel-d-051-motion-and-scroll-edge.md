# CEL-D-051 — Short motion, travelling marks, soft scroll edges

- **Date:** 2026-12-28
- **Scope:** `suite:`; base `3bd801458` (after CEL-I-074)
- **Models:** session Sonnet 5.6; one Sonnet subagent updated test pins
- **Environment:** session worktree, CachyOS, debug test builds; no display
- **Artifact:** none built for production
- **Approval:** author, from a text description (option B: unify, shorter;
  scroll edge A: fade). No preview artifact of the result; the scroll edge mock
  `CODIGO/docs/planes/2026-12-28-borde-de-scroll.html` was used for ideas only.

## Changed

- Motion ladder 100/200/350/150, ceiling 500 → 70/120/220/90, ceiling 320.
- Content swap: 80 ms in, 40 ms out, no blur. Popups keep blur and motion.
- Hand-written durations in apps and shell read from the ladder or from named
  tokens of `tokens.toml`.
- Siderita side panel and tabs: one travelling mark (`slides`).
- Scroll edge (`none`/`fade`/`shade`/`fade_blur`, 28 px) in the toolkit,
  applied to every vertical scrolled body. Not covered: web pages, horizontal
  strips, sheets while closing, greeter and lock (nothing scrolls).
- Cuprita: speed, content change, edge, edge height, shade.

## Procedure

- `cargo test` per touched crate while working; `cargo fmt` per workspace.
- `python3 scripts/session-checks.py` for celestina, cuprita, hematita,
  selenita, magnetita, grafita, calcita, pirita, turmalina, barita, malaquita,
  fluorita, berilo, siderita.
- The first runs failed and were fixed: greeter and lock pins of the old
  ladder; clippy `needless_borrow` in Cuprita. The lock keeps 350 ms through
  the new token `lockReveal`, because it follows the compositor's crossfade.
  More than 2 runs: one per project, plus those repairs.

## Review fixes

- Revealed rows and the caret stay the band's height clear of the window's
  ends, except at the real start and end.
- The spinner (`spinnerPeriod` 500) and the keymap card's close
  (`pointerGrace` 150) are no longer scaled by the speed; Pirita's console
  entrance and Selenita's close button follow it.
- A closing sheet keeps its bands.
- The edge's layer is kept while a window morphs; blurred strips are drawn
  small, reach zero at the edge and take any output scale. A throwaway probe
  rendered `fade` and `fade_blur` headless (surfaceless EGL, scale 1) and read
  the pixels: alpha rises from the edge without steps, the blur sits where its
  content is.

## Siderita defects reported by the author

- **Supr after a drag selection did nothing.** Cause: the band starts on a
  pointer area that takes no focus, and Supr is a key of the focused list, so
  it stayed on the side row or path bar. A left press on the list's background
  now gives the list the focus, unless a name is being edited. The pickers had
  the same gap on a click on an entry.
- **Middle click on a phone did nothing.** Cause: the side panel's
  location lookup had no phone case. A mounted phone now opens its tab behind.
  An unmounted one still opens nothing with either button: Siderita cannot
  mount a phone, Magnetita owns that.

Failing tests first: `a_press_that_starts_a_band_gives_the_keys_to_the_list`,
`phone_rows_follow_devices1` and `open_multiple_returns_every_choice`.

## Result

All fourteen projects pass. No smoke, no nest. Never seen on screen: the fade
and blur GPU path over glass, the travelling marks, the shorter shell menus.
Validation: VAL-CEL-D-051.

## Limits

- Greeter and lock follow the tokens, not the person's settings.
- The compositor's glass plates still end in a hard cut at a scroll edge: the
  edge fades what the client draws, and a client cannot fade the compositor's
  plate.
- Left as written (waits or unrelated to the ladder): lingers, debounces,
  spinner and pulse periods, notice lifetimes, the greeter shake, the veil
  fade, the night light ramp, the kept-window thumbnails of CEL-I-074.

- **Class:** focus left behind by a pointer gesture on a node that takes none;
  held by the tests above. The phone lookup is `one-off`.

## Landing

- **Base revision:** `dd651118dbdad36d9af85beeb360d0aea3892d2f`
- **Tier:** critical (sensitive path celestina/crates/celestina-greeter/src/app/login/tests.rs)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; artifact digest or set does not match the recorded build; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check barita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check malaquita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check pirita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check turmalina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check berilo --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, smoke phases access,bar,clipboard,cutover,energy,keyring,notify,polkit only, crates celestina: --workspace, 394 s, manifest source_fingerprint sha256:32fbbeaa5798182cf0a8283b9a463704b19ed94758423b3a39e85d065eea7067, verification_fingerprint sha256:90c595372a3a24b7020c4f2fd746d2d9996f7992dadb19197c4e9d85dfd67a0e; celestina-style build: build-production.sh exit 0, verify-production.sh exit 0, 0 s, manifest source_fingerprint sha256:4ed0093396b2dd75fd7e329488bd0077294358cdeaa26f9f7cab759ced31eb6c, verification_fingerprint sha256:181c5ffdda3cadd6e855747e5e917c98e29d2ebdaa93c8e3780197433e35ffdb; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, crates celestina-rs: --workspace, 191 s, manifest source_fingerprint sha256:a751b8f43c4e06a07dd404f415a79e0f5f48417ad6cf8cecfeb00134bbde12f6, verification_fingerprint sha256:db349d26c81790f0627c529df8a0c44795a8882696c4a6810f4767dd01b7f905; siderita build: build-production.sh exit 0, verify-production.sh exit 0, 78 s, manifest source_fingerprint sha256:f0e85ab1e2198ef74c9637b5f141a9920b934a68aded5f8872875e171bc4314b, verification_fingerprint sha256:891c7b0b679463658cf28c7d9e2da5c03bbdd4ec8c4ac4cc7ae33edd85e0ede6; magnetita build: build-production.sh exit 0, verify-production.sh exit 0, 102 s, manifest source_fingerprint sha256:e4971b260e82241868c496a6406a60620dc33baa93f3641b99244cab5a219e55, verification_fingerprint sha256:a845d8c66f4a9c6c8ecfdf3a6cff1c5f178216fcb98289b8b0117356f6bcba88; grafita build: build-production.sh exit 0, verify-production.sh exit 0, 43 s, manifest source_fingerprint sha256:e328237e99a8191261b9c2ef65ea92ca76745ea131762206169ba70c4d75250d, verification_fingerprint sha256:11a0e7d5a2e8b5f7e3161de92366cefcea58c5e8cdee83173ab3f8a33ccd4097; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, 60 s, manifest source_fingerprint sha256:6219b62a880d1e93989b8d0fa9108a54c4b0cb336c446e2c35b29bc0f4f45598, verification_fingerprint sha256:10fd38439383164574892c6f20f57e8115c19b3caf23a75a0077eebbaf3389fd; hematita build: build-production.sh exit 0, verify-production.sh exit 0, 38 s, manifest source_fingerprint sha256:6fce613a5835c162142a6a76e077f1c3cd705b1440376c305e1ad1251b31392d, verification_fingerprint sha256:985b5bed0f3a7c101004b4c78d41159d2ea716986db0ef96701e1bfcb4e6a212; barita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 29 s, manifest source_fingerprint sha256:7462344a3cd6d4dcd3f43a61c048d421817f3e3300a573659c50f5abf3367c48, verification_fingerprint sha256:88f2b3977d16446dbe1ffbf82941100f1575eea415fc57adf33500f3c9076c46; malaquita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 26 s, manifest source_fingerprint sha256:5aac7e3b7a0283330afa173bd9e522f282600deef8a1edb1229761a0edeafd8a, verification_fingerprint sha256:f2eb12300bc59ffc61685e88fe6e074ef065e7a65940663e7bbd7ce7380dfc0c; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, 41 s, manifest source_fingerprint sha256:2b95504a1300426743d687f3c747607018b9420671499a9ccb28aba74fa7a4b0, verification_fingerprint sha256:faac146aa9b88cefdc2734d0aa5da0d04e04ba91126cab8c77f391b0a72ce9ec; calcita build: build-production.sh exit 0, verify-production.sh exit 0, 49 s, manifest source_fingerprint sha256:8ec0b0416e1d64eb7e0539c504ad22c25e97251dfb14fec3d723e329a58b1c63, verification_fingerprint sha256:13aef3308238e00c84e048ed135d00030b47ecec991d79127382c0c3d91f313d; pirita build: build-production.sh exit 0, verify-production.sh exit 0, 58 s, manifest source_fingerprint sha256:f9f496e0efc1d08555ad07d8535cb111d04315a9c49116828777e153f8ea6748, verification_fingerprint sha256:d85f58fd657cd94a156ff95f5c54f92f66a8d17a5cb0a7838a261181966529ee; turmalina build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 15 s, manifest source_fingerprint sha256:57e68747b9faec6837e3725401f2da2f3b6835c8e18423e4c6dc1938dd04c5b0, verification_fingerprint sha256:58420bc59af3b085110385f786aa3f2e0916b2e8db73ecf86e99fe427384056d; berilo build: build-production.sh exit 0, verify-production.sh exit 0, 393 s, manifest source_fingerprint sha256:10fe81f8f7b432d6eb69be70afa09aec0909ca2bc9ba0475c3241aa81195ac29, verification_fingerprint sha256:a528bc32605504873bfe4941665f4bdabbe094d0a48100b890311f230d81d717; selenita build: build-production.sh exit 0, verify-production.sh exit 0, 30 s, manifest source_fingerprint sha256:b6893c1a61150aaff458f5757cf6a54ba245b85d370d224dcd5ff6ea52ff1af1, verification_fingerprint sha256:fd32a15f844ead23174ec646a715863ccc3d2dd72647272070854897afbf4fab
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; barita: deploy-production.sh, status-production.sh; malaquita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; pirita: deploy-production.sh, status-production.sh; turmalina: deploy-production.sh, status-production.sh; berilo: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
