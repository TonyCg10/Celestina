# CEL-D-053 — Press and bounce choices, three Berilo fixes

- **Date:** 2026-12-28
- **Scope:** `suite:`; base `28f51e949`
- **Models:** session Sonnet 5.6, no implementation subagent
- **Environment:** session worktree, CachyOS, debug test builds; no display
- **Artifact:** none built for production
- **Approval:** author's request from screenshots; no preview artifact

## Changed

- `appearance.toml` keys `press_recoil` and `bounce` (`none`, `soft`,
  `normal`, `strong`; factors `feel*` of `tokens.toml`), two rows in Cuprita,
  Apariencia; `Theme::with_feel` applies them to the shell and applications.
- Berilo's top address bar is centred on the bar, moved only as far as its
  neighbours need; it was centred between them.
- The vault password window (`berilo-pinentry`) sizes its root to the window.
- The Bitwarden note wraps; the row's label is `Correo`.
- The vault password window takes Ctrl+V (`SecretField::pasting`, author's
  request): the password then passes through the clipboard, readable by
  clipboard history. Copy and cut stay refused; every other password field is
  unchanged.

## Review

One round (Opus 5.6). Fixed: the threat model still refused paste; Ctrl+V did
nothing after the window lost and regained the keyboard; a paste no field takes
is wiped; the tray card's bounce follows the choice, capped at its old value.
Left: a refused paste (inner line break, over 510 bytes) says nothing; the
clipboard reader's buffers are not wiped.

## Procedure

- `cargo check --all-targets` of cuprita, berilo and celestina; filtered tests.
- `cargo fmt`, then `python3 scripts/session-checks.py` per touched project.

## Result

Recorded by the unit's session checks; the landing runs its own guards.

## Limits

- Nothing seen on screen. No smoke, no nest.

## Landing

- **Base revision:** `a28d84783ebd3471cc1f19e5977c1bd7eeef1a8b`
- **Tier:** critical (sensitive path celestina/crates/celestina-ui/src/secret.rs)
- **Check:** `production_artifact.py check celestina --require-verified` exit 0: artifact: celestina current; `production_artifact.py check celestina-style --require-verified` exit 0: artifact: celestina-style current; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: artifact is not verified yet; run verify-production.sh; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check barita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check malaquita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check pirita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check turmalina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check berilo --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina-rs verify: verify-production.sh exit 0, crates celestina-rs: --workspace, 74 s, manifest source_fingerprint sha256:2dbbbe090fe07517756c215f474aa3bf46efbc8f3ae25287a50dbf33e9fb3b96, verification_fingerprint sha256:f34c28d651a2fed4174a3466e7b50b7371fd681253b9cbeedd448bbcc9a2900a; siderita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 31 s, manifest source_fingerprint sha256:9bed4f2d52674dc37e4ad6d67dee87cdb414b97b347c70ca81cd2265f64bc44e, verification_fingerprint sha256:891c7b0b679463658cf28c7d9e2da5c03bbdd4ec8c4ac4cc7ae33edd85e0ede6; magnetita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 50 s, manifest source_fingerprint sha256:fe06d529ef29a0f6541f7df3feaa9efd66f0e2364d2053211454c9588fb3dc99, verification_fingerprint sha256:a845d8c66f4a9c6c8ecfdf3a6cff1c5f178216fcb98289b8b0117356f6bcba88; grafita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 18 s, manifest source_fingerprint sha256:dc99c4b04c1bf8debf5c3be49c947aaee1e49cc0b5b65050f1c11d2f60870e76, verification_fingerprint sha256:11a0e7d5a2e8b5f7e3161de92366cefcea58c5e8cdee83173ab3f8a33ccd4097; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 43 s, manifest source_fingerprint sha256:105fc38765fa1cada1addfa0bbdde1c57d4ea201703177f606eb87da5feaa982, verification_fingerprint sha256:10fd38439383164574892c6f20f57e8115c19b3caf23a75a0077eebbaf3389fd; hematita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 20 s, manifest source_fingerprint sha256:57656ee060748978b049f3fed58e0411448e3843e109820fee2c44c6debcd206, verification_fingerprint sha256:985b5bed0f3a7c101004b4c78d41159d2ea716986db0ef96701e1bfcb4e6a212; barita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 28 s, manifest source_fingerprint sha256:4a596f2b5b55ea8db16d75fdcff31453034274c907b38415fcee846fc29923dd, verification_fingerprint sha256:88f2b3977d16446dbe1ffbf82941100f1575eea415fc57adf33500f3c9076c46; malaquita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 24 s, manifest source_fingerprint sha256:90dd1293fa667bffd9bbffc0f717501d30d1187fa8c05100f78d9dbca1e631a4, verification_fingerprint sha256:f2eb12300bc59ffc61685e88fe6e074ef065e7a65940663e7bbd7ce7380dfc0c; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, 43 s, manifest source_fingerprint sha256:e6d5222dacb6a4919e7b283592cff37765df783778b2663915e0a296570dfbe1, verification_fingerprint sha256:faac146aa9b88cefdc2734d0aa5da0d04e04ba91126cab8c77f391b0a72ce9ec; calcita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 20 s, manifest source_fingerprint sha256:fc2ce59a9b7824322095de58e8b7959bb2236876731abafd5ac87986e9973b3f, verification_fingerprint sha256:13aef3308238e00c84e048ed135d00030b47ecec991d79127382c0c3d91f313d; pirita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 34 s, manifest source_fingerprint sha256:f7196a97812007920fb753d8be859a689031073eb4c54761c04a56ab10924c08, verification_fingerprint sha256:1b41fd31ad99cc90fbc45424579a1273ba490e5ab5528f242a2733d0c29a1b1d; turmalina build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 14 s, manifest source_fingerprint sha256:437d0c827bbcc57e484c33893325afe77a0462a9559dbadbe559d77b35abb5b1, verification_fingerprint sha256:58420bc59af3b085110385f786aa3f2e0916b2e8db73ecf86e99fe427384056d; berilo build: build-production.sh exit 0, verify-production.sh exit 0, 387 s, manifest source_fingerprint sha256:3cda2eeba5813be20ff057bacbcd6f15679566ce6f54486ac756f210ed9d8726, verification_fingerprint sha256:a528bc32605504873bfe4941665f4bdabbe094d0a48100b890311f230d81d717; selenita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 14 s, manifest source_fingerprint sha256:a0ac82d783c23a6796d5e58e7fb4cd41f1ae8626c696b7342962dccb04684838, verification_fingerprint sha256:fd32a15f844ead23174ec646a715863ccc3d2dd72647272070854897afbf4fab
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; barita: deploy-production.sh, status-production.sh; malaquita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; pirita: deploy-production.sh, status-production.sh; turmalina: deploy-production.sh, status-production.sh; berilo: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
