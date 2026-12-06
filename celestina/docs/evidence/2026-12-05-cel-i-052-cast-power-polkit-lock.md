# Evidence: CEL-I-052 — casts, power calls and polkit under the lock

- **Date:** 2026-12-05
- **Scope:** light unit; `CEL-I-052`, bug: `celestina/src/providers/niri.rs`, `celestina/src/connectivity/power.rs`, `celestina/src/app.rs`, `celestina/VALIDATION.md`
- **Environment:** worktree `celestina-CEL-I-052` on `293939a0`; toolchain pinned by `celestina/rust-toolchain.toml`; the session's dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies

Three gaps the author asked to close after the third wave.

**A recording made the niri link reconnect.** The author's niri announces a portal recording as a cast of kind `ExtImageCopyCapture`, which niri-ipc 26.4.0 does not know. The journal of 2026-12-05 shows the start skipped ("unknown variant `ExtImageCopyCapture`") and then "the CastStopped event refers to an id the event stream never announced; reconnecting every 1 s". The shell reads nothing of casts, so a `CastStopped` for a stream the state never held is now skipped (logged once) instead of ending the session; `check_applicable` still refuses every other unknown id.

**The power worker's calls were unbounded.** `GetAll` and `Set` went through `call_with_flags`, to which zbus 5 does not apply the connection's `method_timeout` (found during CEL-I-044). Both now race the bound as the storage worker does (`bounded_call`), and a call that outlives `CALL_TIMEOUT` is `PowerError::Lost`, as the module's own documentation already said.

**Polkit never learned of the lock.** `PolkitState::set_locked` (design N-26: nothing admitted or shown while the session is locked, a prompt up at the lock ends) had no caller in production. The loop now calls it where the keyring learns of the lock and unlock, and when the polkit duty starts under a running lock.

`VAL-CEL-I-047` named the login collection as `login`; `secret-tool lock` needs its object path.

## Procedure

```sh
RUST_TEST_THREADS=3 cargo test -p celestina --lib providers::niri
RUST_TEST_THREADS=3 cargo test -p celestina --lib connectivity::power
RUST_TEST_THREADS=3 cargo test -p celestina --lib -- polkit keyring lock
cargo clippy -p celestina --all-targets
python3 scripts/session-checks.py celestina
```

## Result

- **Exit:** all 0; `a_cast_of_a_kind_niri_ipc_cannot_read_does_not_end_the_session` feeds the fork's cast line, its stop and a later event, and the session goes on and applies the event
- **Review:** one round, the diff read in session (light unit)

## Limits

- The power bound is not exercised by a power test: no fake service here stalls a reply. The race is the storage worker's, which its tests stall.
- The polkit wiring in the loop has no loop-level test; `PolkitState::set_locked` keeps its own tests. The author's check is `VAL-CEL-I-052`.

## Landing

- **Base revision:** `293939a0275a99fe991b9d2b96a6a7a5b8b1302c`
- **Tier:** medium (bug, 115 lines, 3 zones: celestina/src/app, celestina/src/connectivity, celestina/src/providers)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:3e2069e4db5a0f8dd5f78331ef538e3f1189fc5dc2c1ffb9a958d1e02e549ea3, verification_fingerprint sha256:7deed5414b5120b8a09283803e933fe552d58a18d6f83e890884f64b2590522b
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
