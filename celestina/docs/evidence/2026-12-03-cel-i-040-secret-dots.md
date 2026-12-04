# Evidence: CEL-I-040 — one dot per typed character in the secret fields

- **Date:** 2026-12-03
- **Scope:** `CEL-I-040`, milestone: `crates/celestina-ui/src/secret.rs` (the field's state carries its dot count), the polkit card (`src/polkit/view.rs`), the Island's secret field (a secured network's password and a hidden network's; a Bluetooth PIN is a plain field, shown as typed, and does not change) (`src/island/pages/steps.rs`) and the greeter (`crates/celestina-greeter/src/view.rs`, `src/app/login.rs`), with their tests. The session lock (`crates/celestina-lock`) does not change: it already drew one dot per character
- **Environment:** worktree `celestina-CEL-I-040`, branch `unit/celestina/CEL-I-040` on `961f10e6`; the session's dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies

## Request and decision

The author, 2026-12-03: the polkit prompt and the greeter showed twelve fixed dots whatever was typed, which confused him; he asked to remove that. Offered three options (one dot per character; the last character visible for an instant; a button to show the text), he chose one dot per character, for polkit, the greeter, the session lock and the Island's Wi-Fi and Bluetooth fields; of the Island's fields only the Wi-Fi passwords are secret, the Bluetooth PIN is already shown as typed. The lock's field, unchanged, is the approved look; no separate preview was made.

The fixed row came from the polkit design's rule S-4 (no exact-length echo, so a capture of the screen does not reveal the length) and the greeter design's §11. The author's choice drops that rule for the screen. What stays: no glyph of the answer is drawn; the accessible state of the polkit field still says only empty or has content; the field state's `Debug` prints `Empty` or `HasContent` without the count, so a log never carries the length; the count stops at twenty (`MAX_SECRET_DOTS`, the lock's cap), so a longer answer shows twenty.

## Design

`SecretFieldState::HasContent { dots }` replaces the unit variant; `SecretFieldState::of(&Secret)` is the one place that counts characters (bytes that start a UTF-8 character) and applies the cap. `SecretField::handle` stores it after every event; the greeter, which clears its secret without the field on some paths, reads `SecretFieldState::of` directly, and its `Shown` compares the state, so each new dot repaints the frame.

## Procedure

From the worktree root: `python3 scripts/session-checks.py celestina` (fmt, clippy `--workspace --all-targets`, `cargo test --workspace`).

## Result

- **Session checks:** `python3 scripts/session-checks.py celestina` exit 0: fmt 0, clippy 0, `cargo test --workspace` 4371 passed, none failed (after the round 2 fixes); stamp written. Earlier runs failed on a missing import, a polkit state test that still asserted one character and forty look the same, and the source guard N-1 (`tests/polkit_guards.rs`), whose filter ` for Secret` also caught `SecretField` and `SecretFieldState`. It now reads every `impl` header whole, from `impl` to its `{` or `;` across lines, and matches the implemented type's last path segment exactly: it still sees a header rustfmt breaks over lines and now also sees a path form (`crate::secret::Secret`), which the old one-line filter missed; `the_impl_matcher_sees_every_form_of_an_impl_for_secret` checks six forms and the two near names
- **Review:** round 1 (Sonnet; the session ran on Opus), reading only: no critical finding. Important, fixed: twenty greeter dots with a 6 px gap reached the enter button (last dot's right edge 2 px past the button's left edge); the gap is now 4 px and `twenty_dots_stay_clear_of_the_enter_button` fails at 6 px and passes at 4. Minor, fixed: `dots()` clamps a hand-built count to 1..=20; the shared dot constant is `SECRET_DOT`; stale comments. Round 2 (Sonnet), re-reading the fixes only: important, fixed: the first rewrite of N-1 matched three one-line forms and missed a header split over lines; minor, fixed: the evidence and VALIDATION called the Bluetooth PIN a secret field

## Limits

- Nothing ran in a nest or against a real polkitd, greetd or NetworkManager; the views are checked through their view trees.
- The greeter installed under `/etc/greetd` changes only when the author reinstalls it.
- The polkit and greeter design documents and `docs/decisions/0029-connectivity-secrets-travel-beside-the-action.md` still describe the fixed row; their amendment is `CEL-TRACKS-DOCS-29`.
- The dots are 8 px everywhere; the gap is 4 px in the polkit card, the Island and the greeter (whose gap went from 6 to 4 so twenty dots clear its enter button) and 6 px in the lock, which does not change.

## Follow-up

None.

## Landing

- **Base revision:** `961f10e6c3ea3a048a8b14ef276c521c2ab74c27`
- **Tier:** critical (sensitive path celestina/crates/celestina-greeter/src/app/login.rs)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:66770d0044585f5911beec04d49e51fb193c7bd50eb5e89e1d40cdec318c65da, verification_fingerprint sha256:cf48ca89038909c8f98a18e9d5920851d1fdf61fc00579fe5da1238348bf1c38
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
