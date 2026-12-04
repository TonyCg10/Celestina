# Evidence: CEL-I-041 — the greeter takes the keyboard at once, NumLock on

- **Date:** 2026-12-04
- **Scope:** small unit; `CEL-I-041`, bug: `celestina/contrib/greetd/` (profile, wrapper, `install.sh`), `celestina/tests/greeter_scripts.rs`, key tests of `celestina-greeter` and `celestina-lock`, `celestina/README.md`
- **Environment:** worktree `celestina-CEL-I-041` on `8ec2c940`; toolchain pinned by `celestina/rust-toolchain.toml`; the session's dev profile; `/usr/bin/niri` 26.04 (8ed0da4)
- **Artifact:** not applicable in the session: the landing builds and verifies

After the first cold boot the cursor sat on `HDMI-A-1` and the card on `DP-1` took no key until a click. niri gives an `Exclusive` layer surface the keyboard only on the focused output, and at start it focuses the first output in sorted order and moves the pointer there (`focus_default_monitor`), unless an `output` block says `focus-at-startup`: then that output gets both. The `awk` line `install.sh` prints now reads the niri config twice and adds `focus-at-startup;` after the opening brace of the block with the most `mode` pixels, ties to the name that sorts first: the greeter's own rule (logical size times the square of the scale is the mode's pixels). It adds nothing when a block already says it or no block has a `mode`. On the author's config it marks `DP-1`, and the profile with those blocks appended passes `niri validate`.

The profile turns on `numlock`. The greeter's field and the lock's already type any key's text, keysym aside; two tests now pin that `KP_0`..`KP_9` with their digit as text reach greetd and the lock's attempt, and that `KP_End` (NumLock off) types nothing. The lock runs in the author's session niri, which already has `numlock`.

The wrapper starts niri through `systemd-cat -t celestina-greeter` when it is executable, else with its output sent to `/dev/null`; never to VT 1. `install.sh` gained step 8, the greetd drop-in `After=plymouth-quit.service` with a `daemon-reload`; steps 1 to 7 keep their numbers, which `VALIDATION.md` and the README cite.

## Procedure

```sh
python3 scripts/session-checks.py celestina
bash scripts/check-architecture-contract.sh
/usr/bin/niri validate -c celestina/contrib/greetd/celestina-greeter.kdl
```

## Result

- **Exit:** `session-checks.py celestina` 0 (fmt, clippy `-D warnings`, workspace tests; stamp written); `check-architecture-contract.sh` 0; `niri validate` 0 on the profile alone and with the author's `output` blocks run through the new `awk` line
- **Review:** one round (Sonnet, `/code-review` high); fixed: a `mode custom=true` block counted as no pixels; the limits of the guess and of `systemd-cat` now written below; deferred: none

## Limits

- No nest and no reboot here: `focus-at-startup` and the pointer's start were read in niri's source (`focus_default_monitor`) and not watched. The author's cold boot is `VAL-CEL-I-041`.
- `systemd-cat` with no journal to reach was not tested.
- The `awk` line guesses from the config: an output with no `mode` written counts as no pixels, and a block for an output not connected that day can win; then niri's focus and the greeter's card can differ again. On the author's config every output has its `mode`.

## Follow-up

- The greeter design (`docs/superpowers/specs/2026-12-01-celestina-greeter-design.md`, §5.5) lists the profile's contents without `numlock` and `focus-at-startup`; a suite docs unit can amend it.

## Landing

- **Base revision:** `8ec2c940d461aa2e61b78eeb2d2551d51a5323b0`
- **Tier:** critical (sensitive path celestina/contrib/greetd/celestina-greeter-session)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:c0820f396385768e7824baf7965f7a91c6db6931e7452ec87cc3ad41d975b1c3, verification_fingerprint sha256:2a8bdf0661d4b2b0452bb90ebb7f4d2a7bf39c5349e88d1deff559bca8cb4fda
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
