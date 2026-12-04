# Evidence: CEL-D-041 — the lock's prompt rises and fades in

- **Date:** 2026-12-03
- **Scope:** critical layer (`crates/celestina-lock`): `src/reveal.rs` (new: `Level`, `ease`, `DURATION`, `RISE_PX`, `FRAME`), `src/machine.rs` (`Arrival`, `Scene.reveal`, `Config::with_reduced_motion`), `src/view.rs`, `examples/paint_probe.rs`. Session transitions preview, variant C, approved 2026-12-03; design `docs/superpowers/specs/2026-12-03-celestina-session-transitions-design.md` ("Celestina CEL-D-041")
- **Environment:** worktree `celestina-CEL-D-041`, branch `unit/celestina/CEL-D-041` on `b0daff94`; the dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies

## Procedure

```sh
python3 scripts/session-checks.py celestina
CARGO_TARGET_DIR=$PWD/target/rehearsal cargo build --locked -p celestina -p celestina-lock -p celestina-lock-verify   # and unlock_probe, fake_logind
timeout -k 60 2700 sh celestina/scripts/lock-rehearsal.sh --bin-dir ... --fake-logind ... --unlock-probe ... --out ... R-1 ... R-9
```

## Result

- **Session checks:** fmt, clippy and tests exit 0; 4384 passed, 0 failed, 3 ignored; stamp written.
- **New tests:** `prompt_rises_6px_and_fades_in_over_350ms` (view: ink `drop` lower and dimmer at 40, 100, 200 ms, none at 0, settled bytes at 350), `only_the_prompt_rectangle_is_repainted_while_it_arrives`, `the_arrival_is_not_drawn_on_a_faded_screen`, `the_lowered_prompt_still_fits_its_rectangle`; machine: `prompt_rises_6px_and_fades_in_over_350ms` (frames and deadlines), `prompt_takes_keys_from_the_first_frame`, `reduced_motion_shows_the_prompt_at_once`, `no_animation_on_unlock`, `the_arrival_waits_for_a_surface_and_never_comes_back_after_the_fade`; `reveal.rs`: three tests (token duration, ends, curve).
- **Frames:** the machine asks for each one with its own deadline, no outside event. `machine.rs:706` arms `now + 16 ms` (the next frame) or the end of the arrival, whichever is first; `machine.rs:726` joins it with the idle fade; `machine.rs:745` emits the `Arm`; the timer wakes `app.rs:181`, `Input::Tick` (`machine.rs:400`) and `settle` renders. The last frame is the one armed for exactly `start + 350 ms` by the same line 706; it renders with `reveal: None`, and `advance_arrival` (`machine.rs:692`) ends the arrival there.
- **Rehearsal (first run, before round 1):** exit 0 (nested niri, fake logind, no PAM service). R-1, R-2, R-3, R-4 (second attempt after a lost race), R-5, R-6, R-7, R-8, R-9a, R-9c PASS; R-9b is a NOTE, not run: no `--pointer-tool` was given.

## Round 1 (fixes)

- **I-1, ruling of the controller:** the spec and the approved preview order the arrival "after the compositor's crossfade", so it starts `HOLD` (`motion.slow`, 350 ms) after the first frame that shows the prompt. During the wait the prompt is drawn at alpha 0, input is live from t = 0, and the machine arms one deadline for the start (`machine.rs` `arrival_wake`), no outside event. Frames then follow as before; the arrival ends at 700 ms from the first frame.
- **I-2:** reduced motion reaches the lock as the environment variable `CELESTINA_REDUCED_MOTION=1`, set per spawn by `src/lock/supervisor.rs` (`spawn_environment`) from the shell's effective setting (`celestina_settings::load().reduced_motion`: file plus environment override, read on the worker like the UTC offset); the lock reads it in `launch.rs` as the greeter does. Missing means motion (cosmetic). The sealed bundle is unchanged. Guards updated: `tests/guards.rs` (four reads), supervisor tests.
- **M-2:** when the deadline timer cannot be registered (`app.rs`) or armed (`Host::arm` now says so), the machine gets `Input::NoTimer` and shows the prompt at once.
- **M-1:** ledger row, `lib.rs` and the `view.rs` header now say this. **M-3** (shared Bezier owner in `celestina-tokens`) is left pending, outside this unit.
- **Checks after the round:** session-checks exit 0, 4388 passed, 0 failed, 3 ignored. Rehearsal: R-1 to R-8 PASS in one run (exit 130, interrupted in R-9a by something outside the script, three times); R-9c and R-9a PASS in a separate run (exit 0); R-9b NOTE, not run (no `--pointer-tool`).
- **Round line:** round 1 of 3 (the reviewer's findings I-1, I-2, M-1, M-2 fixed; M-3 pending).

## Limits

- The curve is evaluated in `reveal.rs` from `motion.curveStandard` of `celestina-tokens`: `celestina-ui` is outside the lock's closure allowlist.
- The 350 ms wait assumes U08's crossfade starts at about the lock's first frame; unmeasured here (U08 not installed). Unseen on screen; `VAL-CEL-D-041`.

## Landing

- **Base revision:** `7b4327b51c1f43ef040d4fb9d07b4355456f88f9`
- **Tier:** critical (sensitive path celestina/crates/celestina-lock/examples/paint_probe.rs)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:dff2ea16e7ab379ad1c283b3226cd54a450c503003279a52bc59d70db1562494, verification_fingerprint sha256:b9e722b2fcce417687751ff03db96f3616cdac4b7226accf0c776b76ef4e8f27
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
