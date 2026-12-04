# Evidence: CEL-D-040 — the veil before sleep, power off, reboot and log out

- **Date:** 2026-12-03
- **Scope:** `CEL-D-040`, critical layer (the lock policy): `celestina-rs/crates/celestina-shell/src/{veil,lock}.rs`, `celestina/src/lock/{mod,tick}.rs`, `celestina/src/energy/mod.rs`, `celestina/src/providers/niri.rs`, `celestina/src/app.rs`, `celestina/src/main.rs`, `celestina/src/message.rs`, `celestina/tests/lock_sleep.rs`
- **Environment:** worktree `celestina-CEL-D-040` on `d61f1047`; toolchain pinned by `celestina/rust-toolchain.toml`
- **Artifact:** not applicable in the session: the landing builds and verifies; the rehearsal ran a private release build of this tree
- **Design:** `docs/superpowers/specs/2026-12-03-celestina-session-transitions-design.md` (session transitions preview, variant A, approved 2026-12-03); plan `docs/superpowers/plans/2026-12-03-celestina-session-transitions-plan.md`

Before a sleep the lock policy asks Melibea's `VeilOut` in the same answer that starts the lock, never after it. A covered session keeps the delay inhibitor, and a suspend asked for waits, only while the veil may still be fading: 350 ms from Melibea's answer, at most 600 ms from the request (`VeilWait`, `celestina-shell/src/veil.rs`). The lock thread's timer posts `VeilDue` at that instant, so the end needs no other event. Power off, reboot and log out wait the same way on a timer of the energy handle. A refusal (a niri without the veil), a request that cannot be queued, or no answer within 600 ms leaves today's behaviour; the request worker reads a veil answer for at most 600 ms. The veil family is found absent on its own, so an installed Melibea older than U07 keeps the drop-anchor actions. `VeilIn` goes once per shell start, when the bar has drawn its first frame on every known output (a committed buffer, not a frame callback); a refused request is tried again on a later bar frame, three times at most. A suspend given up after the shell asked for the veil (input on an idle suspend, an expired request, a lock that never came, the duty off), and a power off or reboot that logind refuses after the veil, lift it with `VeilIn`. A new sleep or a wake drops a held-back suspend; the sleep worker's report of no sleep while awake does not. A log out sent after a veil Melibea handled asks niri to quit without its own prompt (`skip_confirmation`): the black veil would hide that prompt, and the session menu's danger card has already asked (the controller's ruling of 2026-12-04, a defect of the unit's objective found in round 2). A veil refused, never answered or not asked keeps niri's prompt, as before.

## Procedure

```sh
python3 scripts/session-checks.py celestina
bash scripts/check-architecture-contract.sh
sh celestina/scripts/lock-rehearsal.sh --bin-dir <private copy> --fake-logind <fake_logind> \
   --unlock-probe <unlock_probe> --out <scratch> R-1 R-2 R-3 R-4 R-5 R-6 R-7 R-8 R-9
```

## Result

- **Exit:** `session-checks.py celestina` 0 on the unit's last commit (fmt, clippy `-D warnings`, workspace tests 4389 passed, 0 failed, 3 ignored; stamp written); `check-architecture-contract.sh` 0
- **Tests added:** 42, among them `release_waits_for_lock_and_veil`, `a_veil_that_never_answers_holds_the_release_until_the_cap_only`, `veil_never_delays_the_lock_spawn`, `a_veil_out_that_never_answers_ends_at_the_cap_on_its_timer`, `power_off_waits_350ms_after_veil`, `stock_niri_does_not_wait`, `a_niri_without_the_veil_still_gets_the_drop_anchors`, `veil_in_once_after_bar_presented`, `input_cancels_an_idle_suspend_waiting_for_the_veil_and_lifts_it`, `a_report_of_no_sleep_while_awake_keeps_the_suspend_waiting_for_the_veil`, `t_p3_a_suspend_waiting_for_the_veil_goes_when_the_wait_ends`; the random properties `t_p2` and `t_p3` run with a niri without the veil, with Melibea and with a silent compositor, with the veil's events and the sleep worker's reports mixed in
- **Review:** three rounds (Sonnet). Round 1: four Important fixed (input did not cancel an idle suspend held back for the veil; a held-back suspend replayed after another sleep; a veil asked at a sleep with nothing held; random properties blind to the veil) and M1, M2 and M4 (a, b). Round 2: one Important fixed (the sleep worker's report while awake dropped the held-back suspend), M1 for power, and the log out prompt hidden under the veil. Round 3: spec met, nothing Important; four minor findings left (below)
- **Flake:** the first `session-checks.py` of round 1 failed once in `cargo test` (test not captured); it did not come back: 15 workspace runs here, and 8 to 10 runs per suite in review round 2, under load too
- **Rehearsal:** R-1 to R-8, R-9a and R-9c pass on the release build of this tree (installed niri, fake logind, no PAM); R-9a: `Suspend` 1 ms after `locked`; R-9c: inhibitor released 0 ms after `locked` (the installed niri refuses the veil, so nothing waited); R-9b not run (no pointer tool, unchanged path)

## Limits

- Melibea U07 is not installed: every nest ran the installed niri, which refuses the veil, so the rehearsal proves today's behaviour on a niri without it; the fade itself is `VAL-CEL-D-040`.
- Under an opaque veil, niri may delay the lock's `locked` event (smithay skips what is below; U07 review I2). The release still needs `locked`, bounded as today by the 10 s watchdog; not checked in a nest.
- The rehearsal ran after round 1; round 2 changed only the veil's state, which is always empty on a niri without the veil, so it was not run again.
- Open, minor: a session verb reports "requested" before the request after the veil is sent, and a later failure reaches the log only (M3); a `VeilAnswered` is not tied to its request (M5, bounded by 600 ms); the `Handled` path is seen in unit tests only (M6); the power timer polls every 20 ms (M7); the `VeilIn` gate counts the outputs known at that frame, and its hook in the frame has no test (M4 c, d).

## Follow-up

- Minor, left after round 3: a test step (an immediate send lifts nothing) has no assertion, and the `app.rs` hook has no test; a request that replaces another within 600 ms inherits its handled veil, so a log out from the command line right after a confirmed reboot card skips niri's prompt; a logind `Failed` while the power off is already under way sends `VeilIn` and shows the desktop for a moment.

## Landing

- **Base revision:** `2f4f60813681dc63a584e725c8535f890e39ee0d`
- **Tier:** critical (sensitive path celestina-rs/crates/celestina-shell/src/lock.rs)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:723210984416bc5bf785f1a0926c0b25084937b01095f5d87675982b92e07a51, verification_fingerprint sha256:d8f78e8811db4490956725ee09be0199417e7003803931dc898b4fbf53ef4aab; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:3a4744f9cb852e92e91d94ebc479db2c81919e7846bb60dcfa1c8398fd42be2b, verification_fingerprint sha256:3b00034216706e0eee0f7c38648b4e38186933d8b7ccd54750cb421f2c08b305
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
