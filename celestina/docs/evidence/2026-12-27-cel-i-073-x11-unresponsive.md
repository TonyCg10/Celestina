# Evidence: CEL-I-073, the unresponsive notice for X11 windows

- **Date:** 2026-12-27
- **Scope:** `CEL-I-073`: `celestina-shell/src/unresponsive.rs`, `celestina/src/unresponsive/`,
  `providers/niri.rs`, `app.rs`. Design and plan: `CODIGO/docs/planes/2026-12-27-aviso-x11-*.md`,
  approved by the author on 2026-12-27. The notice looks and reads as before.
- **Environment:** `celestina/rust-toolchain.toml`, cargo with 3 jobs.
- **Artifact:** debug test builds from the session worktree; no production artifact.
- **Session checks runs:** 3 (after the simplify pass and after the review fixes)
- **Models:** session Sonnet 5.6; final review Opus, high.

## Procedure

```sh
cargo test --manifest-path celestina-rs/Cargo.toml -p celestina-shell unresponsive
cargo test --manifest-path celestina/Cargo.toml -p celestina unresponsive
python3 scripts/session-checks.py celestina
```

## Result

- A hung window whose pid is `xwayland-satellite` has its own notice. Force asks niri to close
  that window and waits 3 s; no signal is sent. The force worker also refuses the satellite pid.
- The other half is outside this repository: `XWAYLAND-SATELLITE`, branch `melibea` from v0.8.3,
  forwards the ping per window and cuts a silent client 2 s after a close. Its 93 unit tests pass.
  Its integration tests are flaky without the change too (16 of 100 runs on v0.8.3).
- That half was checked end to end in a headless nested niri: only the stopped window was
  flagged; thawed just before a close it closed by itself; stopped and closed it was cut off,
  and the other X11 window and satellite stayed.
  A client in a frozen systemd scope was not cut off on close, and closed itself once thawed.
  After the review fixes: 93 unit tests, integration 31/31 in 9 of 10 runs (one known flaky).
- **Exit:** filtered tests and session checks exit 0.
- **Review:** 1 round; the fixes were proven by tests and not re-reviewed. Fixed: satellite panic on killing two windows of one client (reproduced),
  the shell signalling the satellite if `comm` could not be read, no new ping before the kill,
  X events left queued, a frozen (suspended) game being killed by a native `close-window`.

## Limits

- The shell's half was not run against a live notice; no smoke.
- niri never sends the xdg `suspended` state, so satellite reads the cgroup freezer instead; a
  client stopped with `SIGSTOP` is not treated as frozen.
- A focused client already silent for 5 s is cut off by a single close, 2 s later.
- A game that stops but still answers `_NET_WM_PING` is not detected (HOI4, 2026-12-27).

## Follow-up

None.

## Landing

- **Base revision:** `e2bee67fe0ce822c57ec7fabb22956a2bbd133d6`
- **Tier:** medium (bug, 216 lines, 4 zones: celestina-rs/crates/celestina-shell, celestina/src/app, celestina/src/providers, celestina/src/unresponsive)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check barita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check malaquita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check pirita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check turmalina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check berilo --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, no smoke, crates celestina: --workspace, 261 s, manifest source_fingerprint sha256:72fa8e5e7425234927a31c4ea62a88b758cbc1eb8504742f00825d9833e19d91, verification_fingerprint sha256:d03e32c45559ce42911e6b98c2818a982d5ed195c99ea57cc62ee31baea756c8; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, crates celestina-rs: -p celestina-shell, 19 s, manifest source_fingerprint sha256:e956dd53f34a916701df57b86058ff3e996f1c127c6905183ba2a818f913b6f9, verification_fingerprint sha256:35c5020a18075d4bafe925d21ceaf32cd9aacb2c49b9c1d8a0e1ffd313c77d79; siderita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 11 s, manifest source_fingerprint sha256:5c6096d260d4043c5039998d04253f63ce43b746d35fd15ddc7c88acb0b52aaf, verification_fingerprint sha256:891c7b0b679463658cf28c7d9e2da5c03bbdd4ec8c4ac4cc7ae33edd85e0ede6; magnetita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 30 s, manifest source_fingerprint sha256:de17b8a4d81ea524af024fe98304a303c3c6ef105271fbef0b12052253a09d01, verification_fingerprint sha256:a845d8c66f4a9c6c8ecfdf3a6cff1c5f178216fcb98289b8b0117356f6bcba88; grafita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 6 s, manifest source_fingerprint sha256:9a236d70ec5b90c03a8091b6e4c48a60ccbaf890e76fee841c139f49a87d164a, verification_fingerprint sha256:11a0e7d5a2e8b5f7e3161de92366cefcea58c5e8cdee83173ab3f8a33ccd4097; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 25 s, manifest source_fingerprint sha256:a116384bd430cf958644bbfb3219e47f0a1cb30d6c0c3bac3c05e446bad9b6e2, verification_fingerprint sha256:10fd38439383164574892c6f20f57e8115c19b3caf23a75a0077eebbaf3389fd; hematita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 6 s, manifest source_fingerprint sha256:86518c3779dcb4cdd5b534dab82ff3901ff4eb8fabc9ccd73974dbeab988cf7b, verification_fingerprint sha256:985b5bed0f3a7c101004b4c78d41159d2ea716986db0ef96701e1bfcb4e6a212; barita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 11 s, manifest source_fingerprint sha256:f195ccefe30166e86eea93bcd86312edb2663881f9d56c1ffddf804ac3bb510b, verification_fingerprint sha256:88f2b3977d16446dbe1ffbf82941100f1575eea415fc57adf33500f3c9076c46; malaquita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 8 s, manifest source_fingerprint sha256:33956348382d2c69fcd7bb0fe150a896efb02e7e0792101f7665d063fb0106cf, verification_fingerprint sha256:f2eb12300bc59ffc61685e88fe6e074ef065e7a65940663e7bbd7ce7380dfc0c; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 9 s, manifest source_fingerprint sha256:ba91dd24ba9686a4f1dcf892f737bcb460400085d0f224cf11e8cd0e64d8a69d, verification_fingerprint sha256:faac146aa9b88cefdc2734d0aa5da0d04e04ba91126cab8c77f391b0a72ce9ec; calcita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 6 s, manifest source_fingerprint sha256:b9bc9951f4fcb4ed228d3fa0b9766d8f80fc0d928cb37876de6901c67675d29a, verification_fingerprint sha256:13aef3308238e00c84e048ed135d00030b47ecec991d79127382c0c3d91f313d; pirita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 9 s, manifest source_fingerprint sha256:5a8a23550dc4fd1be502b506d323781848baa3be12c49c756c946b1f3ee88e18, verification_fingerprint sha256:d85f58fd657cd94a156ff95f5c54f92f66a8d17a5cb0a7838a261181966529ee; turmalina build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 5 s, manifest source_fingerprint sha256:c281c9dcb8fdced9c8acf49769695aa32df8e5fae684b9f0b7c7f72ef27c4250, verification_fingerprint sha256:58420bc59af3b085110385f786aa3f2e0916b2e8db73ecf86e99fe427384056d; berilo build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 44 s, manifest source_fingerprint sha256:cfe6123e420e66fe4715789f976d0f11cbaea9682b9b65c1ccecc21ac31256ca, verification_fingerprint sha256:a528bc32605504873bfe4941665f4bdabbe094d0a48100b890311f230d81d717; selenita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 3 s, manifest source_fingerprint sha256:3767d37565a04a70d94015016a856df6c5c8fa088e9110be4fa74bc7fd32c4d0, verification_fingerprint sha256:fd32a15f844ead23174ec646a715863ccc3d2dd72647272070854897afbf4fab
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; barita: deploy-production.sh, status-production.sh; malaquita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; pirita: deploy-production.sh, status-production.sh; turmalina: deploy-production.sh, status-production.sh; berilo: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
