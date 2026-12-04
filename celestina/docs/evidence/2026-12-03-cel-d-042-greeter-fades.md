# Evidence: CEL-D-042 — the greeter fades in together and out to black

- **Date:** 2026-12-03
- **Scope:** ordinary unit (sensitive path: `crates/celestina-greeter`), 824 counted lines; `src/app/reveal.rs` (new: `Reveal`, `exit_levels`, `return_level`, `handover`), `src/app.rs`, `src/app/login.rs`, `src/view.rs`, `src/main.rs`; in `crates/celestina-wayland`, `SurfaceCtl::redraw_after_forced` (`src/runtime.rs`, `src/surface.rs`): a deadline drawn even with a frame callback outstanding; and their tests. Session transitions preview, variant A, approved 2026-12-03; design `docs/superpowers/specs/2026-12-03-celestina-session-transitions-design.md` ("Celestina CEL-D-042")
- **Environment:** worktree `celestina-CEL-D-042`, branch `unit/celestina/CEL-D-042` on `40c24b08`; the session's dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/session-checks.py celestina
CARGO_TARGET_DIR=$PWD/target/rehearsal cargo build -p celestina-greeter --locked   # and --examples
timeout -k 60 2700 sh celestina/scripts/greeter-rehearsal.sh --bin-dir $PWD/target/rehearsal/debug
```

## Result

- **Architecture guard:** exit 0.
- **Session checks:** fmt, clippy and tests exit 0; 4379 passed, 0 failed, 3 ignored; stamp written.
- **New tests:** `black_until_every_output_has_a_frame`, `fade_in_after_cap_without_every_output`, `reduced_motion_cuts_but_still_waits`, `an_unplugged_output_is_not_waited_for`, `an_output_that_appears_is_waited_for_until_the_fade_is_decided`, `exit_fades_the_card_then_the_screen`, `the_durations_are_the_motion_tokens` (`app/reveal.rs`); `entering_fades_card_then_screen_before_handover`, `a_failed_start_shows_the_screen_again`, `reduced_motion_hands_over_at_once` (`app/login/tests.rs`). Removed: the 600 ms hold's two tests and the view's card-opacity check.
- **Rehearsal (first commit, before round 1):** exit 0, G-1 to G-7 ok (fake greetd and logind, no PAM; it waited on the nest lock behind another session's smoke). G-6 proves `start_session` reached the fake with the right command and the greeter ended 0; the fake records no times, so the 700 ms wait is proven by the unit test `entering_fades_card_then_screen_before_handover` only.
- **Round 1:** a failed start fades back from black over 350 ms (`a_failed_start_fades_the_screen_back_from_black`); the fade's start and end are forced frames, so the cap shows the screen with no frame callback at all (`without_any_frame_callback_the_cap_still_shows_the_screen`; in `celestina-wayland`, `a_forced_draw_does_not_wait_for_a_callback_that_never_comes`, `a_forced_frame_without_a_request_leaves_no_callback_waited_for`, `a_forced_deadline_survives_an_earlier_plain_one`). Greeter and `celestina-wayland` tests, fmt and clippy exit 0; the rehearsal was not run again.
- **Ready signal:** the greeter logs `the first frame callback of an output`; in both nests it came 37 ms and 34 ms after the start (one `winit` output). The nest's niri is `~/.local/lib/celestina/niri`, not the stock `/usr/bin/niri` the installed greeter runs on.
- **Review:** round 1: one critical (the cap needed a frame callback) and four findings fixed; one finding (a dead timer thread holds the start) left as a ruling, not a defect. Round 2 (another model): spec met; the frames note fixed; three minor findings left (below). After the fixes, session checks (4384 passed, 0 failed) and the rehearsal (G-1 to G-7 ok) ran again.

## Limits

- The callback says the compositor presented a frame on its CRTC, not that the panel shows it; a panel retraining its link is covered only by the 300 ms margin. Whether that is enough on the author's three monitors is `VAL-CEL-D-042`.
- greetd that accepts the login and never answers `start_session`: the screen stays black until the machine's 30 s reply deadline, then the failure fades back.
- Without frame callbacks the fade in is not animated: the start and the end of the fade are drawn, the frames between are not.
- One nested output only: the synchronisation of several outputs is proven by the unit tests, not on screen. No capture was checked by eye.
- The fades are painted by the greeter; their look is unseen until the author reinstalls with `celestina/contrib/greetd/install.sh`.

## Follow-up

- Measure the margin on the author's monitors (reserved unit `CEL-D-043`).
- Minor, left: a forced frame drawn while a callback is outstanding runs two callback chains for the 500 ms fade (GPU only; a stale-callback count in `FramePacing` would end it); a forced frame of an output that never answered is logged as its first callback; `RedrawTimer::fired` is used only by tests.

## Landing

- **Base revision:** `b0daff94628bcf9a31ae818fad6b7ddc30aa065b`
- **Tier:** critical (sensitive path celestina/crates/celestina-greeter/src/app.rs)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: artifact is not verified yet; run verify-production.sh
- **Build:** celestina verify: verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:7cab89c6a680b388d1980b6da1c1911eb0e786f4d9fd21ed874b119abeaf48e2, verification_fingerprint sha256:cf48ca89038909c8f98a18e9d5920851d1fdf61fc00579fe5da1238348bf1c38
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
