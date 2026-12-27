# Evidence: CEL-D-048, notice pictures, no close button, storage header button

- **Date:** 2026-12-27
- **Scope:** `CEL-D-048`: three fixes from the author's list of 2026-12-27.
- **Preview:** none was shown to the author before the code. The storage button
  follows the header buttons of `CEL-D-047`; the notice picture takes the
  bell's 32 px slot.
- **Environment:** `celestina/rust-toolchain.toml`, cargo with 3 jobs.
- **Artifact:** debug test builds from the session worktree; no production
  artifact.
- **Models:** session Sonnet 5.6.

## Procedure

Per change `cargo check` and filtered `cargo test`; then
`session-checks.py celestina` and the architecture contract.

## Result

- The Island page has no close button. Escape and a click outside close it, as
  before; the existing Escape tests of the Island pass.
- The storage sheet's bottom row and its divider are gone. A round
  `folder-open` button in the header opens every drive; its accessible name is
  the old row's title. The row's detail line went with it.
- Bus notices draw, in order: the pixel hint (`image-data`, `image_data`),
  `image-path`, `app_icon`, `icon_data`, the icon of the `desktop-entry`
  hint's entry, then of the entry matching the application's name, else the
  bell. The shell's own notices are unchanged.
- Bounds: hint sides up to 2048 px, the array's length checked against the
  announced rows before it is copied; picture files PNG, JPEG, WebP, GIF or
  BMP up to 32 MiB and 16 MP, the header checked before decoding; kept at most
  96 px a side. A `file://` reference is percent-decoded and refused with a NUL
  or `..`; a plain path is literal. Files are read on the notification server's thread, never on the loop.
  SVG paths a producer names are not read. A texture is freed one snapshot
  after its notice leaves the history.

## Limits

- Follow-up: `stat` and `open` of a picture path on a dead network mount block
  the notification server's thread.
- An animated PNG or WebP is refused and the next candidate is drawn.
- Nothing was seen on screen. No smoke, nest or capture: the author did not ask
  for one.
- `Notify` answers after the picture file is read.

## Review

One round, by a reviewer other than the implementer. Found and fixed, each with
a test: `file://` paths not percent-decoded; large, EXIF-turned or oversized-file
PNGs refused with no fallback; uncached theme lookups on the event loop;
`app_icon` decoded although a picture existed, under a wallpaper's budget;
notices received before the painter or the desktop index keeping the bell; the
pixel array copied before its size check. Also: a fuller accessible name for the
storage button, `icon_data` ranked last, and a stale sentence in the README.
The painter-creation call itself has no test (it needs a GL context).

## Checks

- `cargo check -p celestina` and filtered `cargo test` per change.
- `python3 scripts/session-checks.py celestina`: run 2 passed (6121 tests, 4
  ignored). Run 1 failed in clippy: the new `Incoming` fields made
  `unresponsive::Outgoing` too large; `Raise` now boxes it.
- After the review fixes: run 3 passed (6126 tests, 4 ignored);
  `cargo test -p celestina-shell notification` and
  `cargo test -p celestina-image` passed.
- `bash scripts/check-architecture-contract.sh`: OK.

## Landing

- **Base revision:** `6a23e5672a897fb950e37443bb747385a57222f1`
- **Tier:** medium (bug, 1224 lines, 9 zones: celestina-rs/crates/celestina-shell, celestina/crates/celestina-image, celestina/src/app, celestina/src/copy, celestina/src/island, celestina/src/notifications, celestina/src/providers, celestina/src/storage, celestina/src/unresponsive)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check barita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check malaquita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check pirita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check turmalina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check berilo --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, no smoke, crates celestina: --workspace, 268 s, manifest source_fingerprint sha256:57bc03e4e580699dfcb5b33e6228533e49d2252d838bdfe61bb4872be1b7ceb2, verification_fingerprint sha256:d03e32c45559ce42911e6b98c2818a982d5ed195c99ea57cc62ee31baea756c8; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, crates celestina-rs: -p celestina-shell, 20 s, manifest source_fingerprint sha256:99a568aad550ebd61d24f0646790774647a2627792b49cddae2d196adc20fac2, verification_fingerprint sha256:35c5020a18075d4bafe925d21ceaf32cd9aacb2c49b9c1d8a0e1ffd313c77d79; siderita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 29 s, manifest source_fingerprint sha256:4cf8b164c333aa38000c1a9979d257f3edf07e553b8e17e3995792294494636b, verification_fingerprint sha256:891c7b0b679463658cf28c7d9e2da5c03bbdd4ec8c4ac4cc7ae33edd85e0ede6; magnetita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 46 s, manifest source_fingerprint sha256:0da920632e79bb5e211fdc9a5aa05265ee62d3567bbb379e6fe0d725904e862e, verification_fingerprint sha256:a845d8c66f4a9c6c8ecfdf3a6cff1c5f178216fcb98289b8b0117356f6bcba88; grafita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 6 s, manifest source_fingerprint sha256:5ef7c01d06e74b643173988fe5a261e8808ecd37037f66cc4536baea9eebd63a, verification_fingerprint sha256:11a0e7d5a2e8b5f7e3161de92366cefcea58c5e8cdee83173ab3f8a33ccd4097; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 39 s, manifest source_fingerprint sha256:c4d511911929e92b170c0bf7ed1fd3a4a7ce495db0b530624b7494c9c03f7d7f, verification_fingerprint sha256:10fd38439383164574892c6f20f57e8115c19b3caf23a75a0077eebbaf3389fd; hematita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 6 s, manifest source_fingerprint sha256:f6280c5066722c1ff14e011c865c91f985110d7179e120dda505fe4bd2fcba10, verification_fingerprint sha256:985b5bed0f3a7c101004b4c78d41159d2ea716986db0ef96701e1bfcb4e6a212; barita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 11 s, manifest source_fingerprint sha256:2c255c31424acbee7a439f28a5a04ae9286283575e53a617f36b657776abd3d0, verification_fingerprint sha256:88f2b3977d16446dbe1ffbf82941100f1575eea415fc57adf33500f3c9076c46; malaquita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 8 s, manifest source_fingerprint sha256:dbcc5d44e36d84c9ad9ff058db84186f3233d615942b3e974bad4604ef9382c1, verification_fingerprint sha256:f2eb12300bc59ffc61685e88fe6e074ef065e7a65940663e7bbd7ce7380dfc0c; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 19 s, manifest source_fingerprint sha256:29b289a2a929d981e72f8aea42d4adab49ff78b9d89015611254dad77e072e4f, verification_fingerprint sha256:faac146aa9b88cefdc2734d0aa5da0d04e04ba91126cab8c77f391b0a72ce9ec; calcita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 6 s, manifest source_fingerprint sha256:b5aad9e9213d0a10ffbf1b9ee4bb3a2e8e82563e32aaccba599144792a35c4a8, verification_fingerprint sha256:13aef3308238e00c84e048ed135d00030b47ecec991d79127382c0c3d91f313d; pirita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 21 s, manifest source_fingerprint sha256:fbe1aef33611dbca077cbaad6c45c23384f1278549a77e3463e68eeccd923bdb, verification_fingerprint sha256:d85f58fd657cd94a156ff95f5c54f92f66a8d17a5cb0a7838a261181966529ee; turmalina build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 5 s, manifest source_fingerprint sha256:dff2fc1c0a5a444fd48b93d66d58a95e849ddefc0f52b3c73f91178ba088ab66, verification_fingerprint sha256:58420bc59af3b085110385f786aa3f2e0916b2e8db73ecf86e99fe427384056d; berilo build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 44 s, manifest source_fingerprint sha256:42413b52139759b94db886b5967e40228a1ae3c278413617b9d6cbff2f6db1b1, verification_fingerprint sha256:a528bc32605504873bfe4941665f4bdabbe094d0a48100b890311f230d81d717; selenita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 14 s, manifest source_fingerprint sha256:6fa88ab42b5954a786625709c4578f8be7654e87d0a72074832d1d6b3105aa93, verification_fingerprint sha256:fd32a15f844ead23174ec646a715863ccc3d2dd72647272070854897afbf4fab
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; barita: deploy-production.sh, status-production.sh; malaquita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; pirita: deploy-production.sh, status-production.sh; turmalina: deploy-production.sh, status-production.sh; berilo: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
