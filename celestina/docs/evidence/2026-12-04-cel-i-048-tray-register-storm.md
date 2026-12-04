# Evidence: CEL-I-048 — a repeated tray registration is not announced again

- **Date:** 2026-12-04
- **Scope:** light unit; `CEL-I-048`, bug: `celestina/src/tray/watcher.rs`, a test in `celestina/src/providers/tray.rs`
- **Environment:** worktree `celestina-CEL-I-048` on `0009d1c7`; toolchain pinned by `celestina/rust-toolchain.toml`; the session's dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies

On 2026-12-04 the processor reached 95 °C. Most of the load was five sessions building at once, which is not this unit's matter. The rest was a loop on the session bus: `timeout 3 busctl --user monitor --json=short` counted about 46,000 messages a second between Solaar and the shell's `org.kde.StatusNotifierWatcher`, with `solaar` at 148 % of a core, `celestina` at 81 % and `dbus-broker` at 40 %. Solaar calls `RegisterStatusNotifierItem` again each time it hears `StatusNotifierItemRegistered`, and the watcher answered every call, repeats included, with that signal.

`WatcherState::register_item` already treats a repeat as no change: the list and the generation stay. The method on the bus now reads the generation before and after, and when it did not move it returns without the poke, the signal and the property change. A first registration behaves as before.

## Procedure

```sh
cargo test -p celestina --lib tray
python3 scripts/session-checks.py celestina
```

## Result

- **Exit:** `cargo test -p celestina --lib tray` 0, 287 passed; `session-checks.py celestina` 0 (fmt, clippy `-D warnings`, workspace tests; stamp written)
- **Red first:** with the early return taken out, `providers::tray::tests::a_repeated_registration_is_announced_once` fails with five announcements where two are expected (an item registered four times and a second item, on a private bus); with it, two
- **Review:** one round (Sonnet, the diff read for correctness): no defect; fixed: none; deferred: the new test's read has no time bound (see Limits)

## Limits

- The new test reads the signals without a time bound: were the second item's announcement never to arrive it would hang, not fail.
- An item that registers a well-known name again from a new connection before the shell has handled the old owner's `NameOwnerChanged` is taken for a repeat and then removed with the old owner; that was so before this unit, and it is no longer announced.
- Not run against Solaar or the author's session: the test's item repeats its registration a fixed number of times and does not answer the signal. The live check is `VAL-CEL-I-048`.
- The shell running today keeps the loop until it is restarted on the landed build.

## Landing

- **Base revision:** `0009d1c7fecac713a677a89b91edc5a2a8c34a76`
- **Tier:** medium (bug, 67 lines, 2 zones: celestina/src/providers, celestina/src/tray)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:17e7a10d3a33ce54ae0cfee09e2333f48bb2ccb09659323ff50cc253c6ee30b8, verification_fingerprint sha256:2a8bdf0661d4b2b0452bb90ebb7f4d2a7bf39c5349e88d1deff559bca8cb4fda
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
