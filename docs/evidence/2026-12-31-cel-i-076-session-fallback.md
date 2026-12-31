# CEL-I-076: a fallback when the forked niri does not start

- **Date:** 2026-12-31
- **Scope:** `maintenance`; CEL-I-076; `celestina/contrib/session`, sensitive paths
- **Environment:** pinned toolchains; Sonnet 5.6 for every chunk (the plan
  named Opus for the supervisor; the session ran on one model)
- **Artifact:** not applicable
- **Session checks runs:** 4 (above 3: the author widened the unit after the
  first run, and two review rounds each ended in a fix)

## Procedure

Built: the supervisor, the rescue profile and notice, the greeter entry, the drop-in,
the `pacman` hook and an installer that only prints. Then, asked by the author
the same day: the previous-copy step and the rescue menu (preview variant B
approved 2026-12-31).

Checks run:

- `cargo test -p celestina --test session_scripts --test session_menu`: 31 and
  19 passed, each seen failing before its code.
- `pacman -U` of dummy packages on a throwaway root under `fakeroot`: the hook
  stops 0.5 and passes 0.4.x; without `Operation = Install` it stopped nothing.
- First review (Opus, high): 1 Critical (that hook), 1 Important (flag over a
  running session), 6 Minor; fixed but the last, a test that compares literals.
- `/usr/bin/niri validate -c rescate.kdl` (one of those tests).
- Transient user units with stub programs: `READY=1` from the child is accepted
  with `NotifyAccess=all`; exit 101 starts the stub rescue in the same unit;
  `systemctl --user stop` does not.
- `python3 scripts/test-land-unit.py`: 202 passed.

- Second review (Opus, high): 5 Important, 9 Minor, all fixed but seconds
  truncation in the window; the author chose 10 minutes for the kept copy and a
  list of five upgrades.

- Third review (Opus, only the second round's fixes): 1 high, a quit that
  works ends in an error and the menu dropped the flag; fixed.

## Result

Every check above passed. Rulings against the plan:

- The unit is `suite:`, not `celestina:`: it changes the sensitive-path lists.
- The supervisor logs to stderr (the unit's journal), with no `systemd-cat`.
- The notice's Spanish lives in `contrib/session/locale/`: the `product-copy`
  marker counts only in Rust.
- `rescate.desktop` names `/usr/local/bin/celestina-rescate` by path.

## Limits

No smoke and no nest. Nothing was installed. The rescue has not run on a TTY,
and the hook has not met a real upgrade: `VAL-CEL-I-076` covers the first.

## Landing

- **Base revision:** `fa96a7befbf632e5bfc1bb50c530a21af9ac35f7`
- **Tier:** critical (sensitive path docs/standards/verification.md)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again
- **Build:** celestina verify: verify-production.sh exit 0, tier critical, smoke phases access,bar,clipboard,cutover,energy,keyring,notify,polkit only, crates celestina: -p celestina -p celestina-lock-verify -p celestina-wayland, 286 s, manifest source_fingerprint sha256:7738dac21489825ddaa6e77e644708227048e261c5588b8688cfe8aec3106380, verification_fingerprint sha256:6a183e15f15becda6aa9895b883977302cba6bb09e3a310725ba29e743df1860
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
