# Evidence: CEL-I-036 — the greeter wrapper's test on a machine with the greeter installed

- **Date:** 2026-12-03
- **Scope:** `CEL-I-036`, bug: `celestina/tests/greeter_scripts.rs` only. Test code; the wrapper `contrib/greetd/celestina-greeter-session` does not change
- **Environment:** worktree `celestina-CEL-I-036`, branch `unit/celestina/CEL-I-036` on `d6cf847b`; toolchain 1.97.1; the session's dev profile; the author's greeter installed under `/etc/greetd` since 2026-12-03 18:30
- **Artifact:** not applicable in the session: the landing builds and verifies

## Cause

`the_wrapper_never_starts_niri_without_a_successful_validation` ran the real `/usr/bin/niri` through the wrapper with four profiles and expected the text login each time. One of them was an empty argument, which the wrapper reads as no profile: `${1:-/etc/greetd/celestina-greeter.kdl}`. That held only while the file was absent. Once the author installed the greeter, the file existed and validated, so the wrapper started a real niri, which failed to open a TTY session (os error 38), and the test failed at `greeter_scripts.rs:273`. The module's own head says nothing in it reads anything under `/etc`; this case did.

The real-niri cases keep the profiles that are files of the test (missing, broken, unreadable). The empty argument moves to a stub case, `an_empty_argument_takes_the_installed_profile`: it checks that the wrapper validates the installed path, starts niri when that succeeds and falls back to the text login when it does not.

## Procedure

From `celestina/`:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked --test greeter_scripts
cargo test --workspace --locked
```

From the repository root:

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- **The failure, reproduced:** on `d6cf847b` in this worktree, `cargo test --locked --test greeter_scripts`: 24 passed, 1 failed, `the_wrapper_never_starts_niri_without_a_successful_validation` at `greeter_scripts.rs:273`; the wrapper's stderr shows niri loading `/etc/greetd/celestina-greeter.kdl` and failing with `Failed to open session: Function not implemented (os error 38)`
- **Exit after the fix:** `fmt` 0; `clippy` 0; `--test greeter_scripts` 0 with 26 passed; `cargo test --workspace` 0 with 4362 passed and none failed; the three guards 0
- **Review:** 1 round (Sonnet; the session ran on Opus), reading only: no critical or important finding on the code. Fixed: a comment that named the stub case vaguely, the evidence's missing working directories and its Limits wording

## Limits

- The tests ran only on this machine, where `/etc/greetd/celestina-greeter.kdl` exists and is valid. No case runs the real niri against the installed path any more, so neither its absence nor an invalid installed profile is tried against the real niri; the stub case covers what the wrapper does with that path.
- The installed copy of the wrapper is not re-checked: the unit does not change it.

## Follow-up

None.

## Landing

- **Base revision:** `d6cf847bf4b1541f4989b4aff23099420cd16797`
- **Tier:** small (maintenance, 37 lines, no zone)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: artifact digest or set does not match the recorded build; artifact is not verified yet; run verify-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier small, no smoke, manifest source_fingerprint sha256:9690c4d23dd170c5af9779752584d589392dadbe2cd56ca660066ddf664d5821, verification_fingerprint sha256:fc7d0ae30f31d1275c987aca9c020374734b44feff8515e880f2bc72a72441bc
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
