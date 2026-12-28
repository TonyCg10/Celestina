# Evidence: the zsh hook test hangs on a terminal

- **Date:** 2026-12-28
- **Scope:** light unit; CEL-I-075, `celestina/tests/zsh_hook.rs`
- **Environment:** the pty is util-linux `script`; the shell starts under util-linux `setsid`
- **Artifact:** not applicable (test only)
- **Session checks runs:** 1

## Procedure

```sh
sleep 30 | timeout 20 script -qec "<zsh_hook test binary> an_interactive_shell" /dev/null
setsid --wait <zsh_hook test binary>
cd celestina && cargo fmt && cd .. && python3 scripts/session-checks.py celestina
```

## Result

- **Before:** under an open pty, `zsh -f -i` slept in `wait_woken` with
  `/dev/tty` open and owned the terminal's foreground group until the timeout
- **Exit:** after, the two tests pass under a pty (3 of 3, no `zsh` left) and
  without a terminal; with plain `zsh` restored, the new session-leader
  assertion fails; session checks exit 0; 18 lines added, 3 deleted
- **Review:** 1 round (independent, Opus, read-only): no findings
- **Class:** `one-off`: no other test starts an interactive shell

## Limits

- No smoke ran. The landing itself was not run from an interactive terminal.

## Follow-up

None.

## Landing

- **Base revision:** `b7ed5c85c34cc54c11df92be8608e913979685cc`
- **Tier:** small (maintenance, 21 lines, no zone)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again
- **Build:** celestina verify: verify-production.sh exit 0, tier small, no smoke, crates celestina: -p celestina -p celestina-lock-verify -p celestina-wayland, 146 s, manifest source_fingerprint sha256:f60d41e7b9f7da9f16ce0f125120674a963afc794fc9ac885bead2461c71a0a1, verification_fingerprint sha256:add6086b71a4858588cdc4712efe6d0ef7d04b7ce9c7855600d3f4d0d7a78b40
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
