# Evidence: CEL-I-069, the greeter's way back without Noctalia

- **Date:** 2026-12-20
- **Scope:** small unit on a sensitive path (`celestina/contrib/greetd/`); printed instructions, their README copy, the example, the rollback row and the test that pins them
- **Environment:** worktree `celestina-CEL-I-069` on `d1577dfa`; `greetd-agreety` installed, `/usr/bin/agreety` present; Fable 5.2
- **Artifact:** not applicable; no built program changes
- **Session checks runs:** not applicable
- **Reason:** the author removed `noctalia-git` and `noctalia-greeter-git` on 2026-12-20 and asked for the way back to be corrected. Step 7 named a command that no longer exists.

## What changed

| Where | Before | Now |
|---|---|---|
| `install.sh` steps 6 and 7, `config.toml.example` | `command = "noctalia-greeter-session"` | `command = "/usr/bin/agreety --cmd niri-session"`, the command the wrapper itself falls back to |
| `README.md`, the printed copy and "If the greeter does not let you in" | restore the Noctalia line | switch to greetd's own text login |
| `VALIDATION.md`, `VAL-CEL-I-020-ROLLBACK` | the Noctalia greeter shows | the text login shows; still deferred |

`install.sh` still only prints. The wrapper, the profile and the greeter are untouched.

## Procedure

```sh
cargo test -p celestina --test greeter_scripts
sh celestina/contrib/greetd/install.sh
sh scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
sh scripts/check-architecture-contract.sh
```

## Result

- **Exit:** every command exit 0; `greeter_scripts` 28 passed. The printed steps 6 and 7 match the README copy line for line.
- **Review:** one round, Opus 5.5 subagent, read-only. No important finding. Fixed: the README said "uncomment" a line the live file may not hold. Deferred: the greeter design spec still names the Noctalia line (see Follow-up).

## Limits

- The way back was not run: nobody restarted greetd with the `agreety` line. `VAL-CEL-I-020-ROLLBACK` stays deferred.
- No smoke and no nest by the session.
- The live `/etc/greetd/config.toml` was not edited; it holds no commented way back.

## Follow-up

- `docs/superpowers/specs/2026-12-01-celestina-greeter-design.md` still gives the Noctalia line as the way back. It is a suite path, outside this unit; a dated note goes in by the text lane.
- No test compares the README copy with what `install.sh` prints.

## Landing

- **Base revision:** `d1577dfab8d8e47ef9e13f93e821d34b51683339`
- **Tier:** critical (sensitive path celestina/contrib/greetd/config.toml.example)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again
- **Build:** celestina verify: verify-production.sh exit 0, tier critical, smoke phases bar,clipboard,cutover,energy,keyring,notify,polkit only, crates celestina: -p celestina -p celestina-lock-verify -p celestina-wayland, 231 s, manifest source_fingerprint sha256:f6d30d33dcf28031f0fba8132885bee29ab9d28c1ec8cf621187e4fa1ab35f4a, verification_fingerprint sha256:1d0da8816a94c89bb511c31afc3214d9d4f133d7650c81d5e341b3e71f217b2e
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
