# Evidence: CEL-I-070, applications start in their own systemd scope

- **Date:** 2026-12-24
- **Scope:** small unit, delivery E3 of the F3 plan (`docs/planes/2026-12-24-barita-f3-plan.md`, spec §8); `celestina/src/launcher/spawn.rs`, `STATUS.md`, `VALIDATION.md`
- **Environment:** worktree `celestina-CEL-I-070`; Sonnet 5.5, medium; no subagents
- **Artifact:** not applicable; nothing built for production
- **Session checks runs:** see Result
- **Reason:** Calisto names an application by its scope `app-<id>-<n>.scope`; the shell started applications with `setsid -f`, so they had none.

## What changed

| Piece | Behaviour |
|---|---|
| `scope_unit(desktop_id, n)` | `app-<escaped id>-<n>.scope`; `.desktop` suffix dropped; escaping as `systemd-escape` (checked against it for `-`, space, `@`, leading `.`, `/`, non-ASCII) |
| `scoped_argv(unit, argv)` | `setsid -f systemd-run --user --scope --collect --quiet --slice=app.slice --unit=<unit> -- argv` |
| `spawn(entry)` | scoped; `n` from a counter seeded with the shell's pid; without `systemd-run` on `PATH` (looked up once, one log line) it is today's `spawn_argv` |
| Unchanged | `spawn_command`, `spawn_program`, `open`: tools of the shell, not applications |

Callers of `spawn`: `app.rs` launcher activation and session restore. Terminal applications are scoped with their terminal (the scope holds `kitty`).

## Findings

- `unresponsive` and its kill path read the shell's session (`getsid`) and signal by pid/pidfd. `setsid -f` still runs outside the scope, and `systemd-run --scope` execs the program in place, so pid and session are unchanged. Nothing to fix.
- Session restore goes through `spawn`; each restored application gets its own scope.
- A scope that fails after the fork (for example the user manager refuses the unit name) is invisible through `setsid -f`: the application then does not start and nothing is logged. The fallback covers only a missing `systemd-run`.
- Review (Opus 5.5, medium, round 1) found no defect of the goal. Kept as the plan decides: a `systemd-run` that exists but fails after the fork is invisible and the application does not start (the plan's accepted limit). Fixed: the test's copy of Calisto's rule now unescapes before splitting, as `identify` does.
- Calisto follow-up (not this unit): `identify` unescapes before it compares prefixes, so a desktop id that starts with `calisto-` or `flatpak-` (scope `app-calisto\x2dfoo-5.scope`) is read as a Profile or Flatpak app. Any user process can already pick its own scope name, so the risk is low.
- Scope numbers start at the pid, so a restarted shell can reuse a number that a still-running scope of the old shell holds if the pids are close; `--collect` frees names of ended scopes. Accepted by the plan.

## Procedure

```sh
CARGO_BUILD_JOBS=3 cargo test -p celestina --lib launcher::spawn
cargo fmt
python3 scripts/session-checks.py celestina
```

Tests (13 in `launcher::spawn`): exact argv for `firefox %u`; terminal application; fallback equals `spawn_argv`; empty `Exec` never scoped; review-focus-5 names (`org.example.App-Name`, `foo bar`, `a@b`, leading dot, `/`, non-ASCII, bare id) each fed to a copy of Calisto's `id_before_digits` + `unescape` and returning the id; counter rises from the pid.

## Result

- `launcher::spawn` 13 passed; `session-checks` run 1 passed (fmt, clippy, workspace tests, 202 s); run 2 after the review fix passed (120 s).
- Review: one round, Opus 5.5 medium, read-only; defects: 0 important; 1 test fixed, 1 limit documented, 1 Calisto follow-up.

## Limits

- No smoke, no nest, no screenshot, shell not restarted: no application was started through the new path. `VAL-CEL-I-070` is the author's check (`systemd-cgls --user`, `calisto listeners`).
- Calisto's rule is copied into the test, not shared; if Calisto's rule changes the test does not notice.
- A real `systemd-run --scope` was not run by the unit tests.

## Landing

- **Base revision:** `d9439abb7f5b820c75ab01c6d23c528d83634f30`
- **Tier:** medium (maintenance, 220 lines, zone celestina/src/launcher)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, no smoke, crates celestina: -p celestina -p celestina-lock-verify -p celestina-wayland, 165 s, manifest source_fingerprint sha256:f0937cefcde8357ffcb667d5194bcb075bf8f07af4e9cbda2159c20f63909882, verification_fingerprint sha256:4fb1231033ac86974b9df41a65a34bf3de38014240c19200a437dea592e0f8d4
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
