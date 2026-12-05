# Evidence: CEL-I-047 — the keyring prompt

- **Date:** 2026-12-04
- **Scope:** `CEL-I-047`, critical layer (secrets): `celestina-rs/crates/celestina-shell/src/keyring.rs` and `keyring/`, `celestina/src/keyring/`, `celestina/src/providers/keyring/`, the duty's wiring in `celestina/src/app.rs`, `celestina-rs/crates/celestina-shell/src/settings.rs`
- **Environment:** worktree `celestina-CEL-I-047` (rebased on main `b28d43be`); toolchain pinned by `celestina/rust-toolchain.toml`; `gnome-keyring-daemon` 51.1, gcr 3.41.2, libsecret 0.21.8.2 for the real-daemon test
- **Artifact:** not applicable in the session: the landing builds and verifies
- **Design:** `docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md` (third-wave preview, keyring card, approved 2026-12-04); plan `docs/superpowers/plans/2026-12-04-celestina-keyring-prompter-plan.md`

## Procedure

Targeted runs in the session, each from the crate's own workspace with a private target directory and `RUST_TEST_THREADS=3`:

- `cargo test --locked -p celestina --lib -- keyring:: app::tests` (the exchange's vectors live in the shell crate; the card's state and view, the worker on a private `dbus-daemon` including a real `gnome-keyring-daemon`, the duty against fakes and a real worker, the lock-line and claim helpers).
- `cargo test --locked -p celestina --test duty_files --test keyring_guards --test polkit_guards --test polkit_duty --test lock_scripts` and the `nest_run` tests that list and order the smoke's phases.
- `cargo test --locked -p celestina-shell --lib settings` (the duty fails closed and defaults off).
- `cargo clippy -p celestina --all-targets --locked -- -D warnings`, `cargo fmt --all -- --check`.

- `python3 scripts/session-checks.py celestina` (fmt, clippy over the workspace, `cargo test --workspace --locked`) and `bash scripts/check-architecture-contract.sh`, after the review's fixes.

The first run of `duty_files` failed on the scripts that write a duties object (`lock-rehearsal.sh`, `wallpaper-backdrop-probe.sh`, `smoke/cutover.sh`); each now names `keyring` off. The first run of `polkit_guards` failed on the exclusive-keyboard guard, which now names `prompt_claims_keyboard()`. The first clippy run refused a `Message` grown by the keyring event; the event is boxed.

## Result

The runs above pass. The workspace run of `session-checks` passed 3,976 tests and failed one, `a_sigterm_right_after_the_spawn_does_not_kill_the_lock` in `celestina-lock`'s `signals` test, a timing test in a crate this unit does not touch; run again alone it passed (3 of 3), so the session wrote no check stamp and the landing runs the full checks. An earlier workspace run failed the lock guard TM-25 on the keyring tests' sample strings, which now avoid the guarded word. The final review ran two rounds of `/code-review` on a different model: round one found three important and four minor defects (a lock child that ends without its last line, a polkit retry spinning while the keyring card is up, a click answering inside the guard window, a callback reply taken by serial alone, a switched-off worker's queued news, a smoke check that could not fail, a lint allowance), all fixed test first; round two found the click guard read on the release, also fixed test first. The smoke phase `keyring` is written (`celestina/scripts/smoke/keyring.sh`, listed before `polkit`) and was not run in the session.

## Limits

Unseen: the card drawn by niri (blur, exclusive keyboard on the real outputs), the author's own login keyring and applications, a running `gcr-prompter` handing the name over, the pinentry of GPG (refused by decision) and the daemon's strings on the card. The real-daemon test proves the protocol and the cryptography, not the look. `VAL-CEL-I-047` is pending.

## Landing

- **Base revision:** `b28d43beec4ffb250f5aa7766f439f0467c83f2a`
- **Tier:** critical (sensitive path celestina/crates/celestina-ui/src/secret.rs)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita-android --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:92ba59c2dab1872a4ec4041f62502f5088982fb51e65775ab40e9254d671e645, verification_fingerprint sha256:075279424c7f061d61a71d593619553655d892c20d3d0dc157c05ecb453e0cc5; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:217b917c4451468a013263c8643a64089a9f20ece241872677eddb5b3e9550fa, verification_fingerprint sha256:3b00034216706e0eee0f7c38648b4e38186933d8b7ccd54750cb421f2c08b305; magnetita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:2c7ebf8ffb6858d086521c98f089496297d12a46ef3b726d39ad2ab0c8cfc1f0, verification_fingerprint sha256:d8721a20a349c9085d8040588fda9a51133df581f224f131779fb53d716b6e07; magnetita-android build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:22a1dcbcf9cd87d12734728f643057a0c2ff1c09861a3fd92580bd2674aba77b, verification_fingerprint sha256:6e40d64b615abd04371ae5a6b3ddd09fb1799350b4184796530370bd063b0215
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh
