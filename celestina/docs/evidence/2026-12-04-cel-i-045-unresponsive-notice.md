# Evidence: CEL-I-045 — the unresponsive-window notice

- **Date:** 2026-12-04
- **Scope:** ordinary unit (milestone); `CEL-I-045`: `celestina-rs/crates/celestina-shell/src/unresponsive.rs`, `celestina-rs/crates/celestina-shell/src/notifications.rs`, `celestina/src/unresponsive/`, `celestina/src/providers/niri.rs`, `celestina/src/providers/niri_unresponsive.rs`, `celestina/src/notifications/banners.rs`, `celestina/crates/celestina-paint/src/theme.rs`, `celestina/src/app.rs`, `celestina/src/main.rs`, `celestina/src/copy.rs`, `celestina/README.md`, `celestina/scripts/smoke/notify.sh`
- **Environment:** worktree `celestina-CEL-I-045`, rebuilt on `main` `5aec5993` (CEL-I-042, STYLE-ICONS-7, CEL-I-043, CEL-I-044 and CEL-I-047 landed); toolchain pinned by `celestina/rust-toolchain.toml`
- **Design:** third-wave preview, variant A, approved 2026-12-04 (`docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md`); plan `docs/superpowers/plans/2026-12-04-celestina-unresponsive-windows-plan.md`
- **Artifact:** not applicable in the session: the landing builds and verifies

The niri provider keeps each window's pid (above 1), its localized app name and Melibea's `is_unresponsive` flag. A stock niri never sends the flag, so nothing shows there.

A window whose client stops answering gets one persistent shell notice per process (per window when the pid is missing or shared by windows of different `app_id`s). It reads `"{name} no responde"` with `"Esperar"` and `"Forzar cierre"` (danger) and an hourglass tinted with the warning role. Waiting, dismissing or letting it expire keeps it away until the window answers and hangs again. Forcing turns it into a spinner; the force-close worker opens a pidfd, reads `/proc/<pid>/status` and the session, judges the pid (all four uids the shell's own; not PID 1, the shell, its parent, the compositor from `SO_PEERCRED` on `$NIRI_SOCKET`, nor the shell's own session leader; an unknown compositor refuses), aborts if the pidfd is already readable, then sends `SIGTERM`, waits 3 s, sends `SIGKILL` and reports 3 s after the exit. If the window is gone the notice goes; otherwise it turns into `"No se pudo cerrar {name}"`, tinted danger.

## Procedure

```sh
python3 scripts/session-checks.py celestina
RUST_TEST_THREADS=3 cargo test -p celestina-shell unresponsive   # in celestina-rs
RUST_TEST_THREADS=3 cargo test -p celestina unresponsive         # in celestina
bash scripts/check-architecture-contract.sh
```

## Result

- **Exit:** `session-checks.py celestina` 0 on `52966ce4` (fmt, clippy `-D warnings`, 4487 workspace tests; stamp written). After the round-one fix: fmt and clippy 0, 24 `celestina-shell` and 22 `celestina` unresponsive tests pass. `session-checks.py celestina` 0 again on `57d284b0` (4487 tests, `RUST_TEST_THREADS=3`). After the rebuild on `main` `5aec5993`: 0 on `071e783e` (4739 tests, `RUST_TEST_THREADS=3`).
- **Tests:** the worker signals only children the test started (an exited child is a reaped-later zombie of its own); the loop glue uses a closure in place of the worker.
- **Review:** two rounds (Fable, high; round one by hand after `/code-review` hit a usage limit). Round one: no critical, one important, seven minor. The important one (I1: a force that ran and failed showed the no-pid body, `"No se sabe qué proceso es esta ventana…"`) is fixed in `dc4db3cc`: `CouldNotClose` carries `process_known` and that case reads `"No se pudo cerrar el proceso de esta ventana. Ciérrala desde la propia aplicación."`. The author approved that body on 2026-12-04. Round two re-read the fix: clean, one test assertion added. The minor findings are limits below.

## Limits

- Any close of the notice other than the shell's own counts as `"Esperar"`, including a push-out by newer notices and clearing all: the hung window is not announced again until it answers and hangs anew.
- The key is recomputed on each model change: a new window of the same pid with another `app_id` turns a pid notice into per-window notices, even while forcing.
- A failed force offers only `"Descartar"`; a window still hung cannot be forced again until it answers and hangs anew.
- niri reports the pid that connected. If that process left and another of the same user took the number, the guards let it through; the kernel's own permissions still apply.
- The worker's connect to `$NIRI_SOCKET` has no timeout; a hung compositor can hold the worker until shutdown's join limit.
- A hung `xwayland-satellite` whose visible windows share one `app_id` can be forced, taking X11 clients with no window in the model with it.
- Minimized hung windows are not read: the provider skips `MinimizedWindowsChanged` (D6).
- The island's history rows draw the hourglass untinted; banners and the island card tint it.
- Nothing was run on screen: no shell, nest, real hung client or real pidfd kill outside the worker's tests. Melibea U11 is not installed. `VAL-CEL-I-045` covers it.

## Landing

- **Base revision:** `5aec599364cb790ac388ba48bf6fb041d76f7ad5`
- **Tier:** critical (sensitive path celestina/scripts/smoke/notify.sh)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:31adba3f2807e63ab5ecf744a24fcf4a8091bb9c7551792b3776e12b20171771, verification_fingerprint sha256:7deed5414b5120b8a09283803e933fe552d58a18d6f83e890884f64b2590522b; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:1ab8625c943a92166fc504b120d3598b0eca667e2d6c700a36635d42f02ad51c, verification_fingerprint sha256:eb3f2f747f64555072a5174e636de83c702ddabadcc60d88994a74bcf3227a80
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
