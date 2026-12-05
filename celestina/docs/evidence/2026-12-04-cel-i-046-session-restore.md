# Evidence: CEL-I-046 — the last session's applications come back

- **Date:** 2026-12-04
- **Scope:** small unit; `CEL-I-046`, improvement: `celestina-rs/crates/celestina-shell/src/session_restore.rs` (snapshot, write rules, restore plan, mover), `session.restore` in `settings.rs`, `celestina/src/providers/session_restore.rs` (worker), `MoveWindowToWorkspace` in `providers/niri.rs`, the wiring in `app.rs` and `main.rs`, `celestina/README.md`, `celestina/STATUS.md`
- **Environment:** worktree `celestina-CEL-I-046` on `4c8f11ce`; toolchain pinned by `celestina/rust-toolchain.toml` (1.97.1); the session's dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies

The pure module decides; the worker does the IO. `Core` takes the time from its caller and its IO through a trait, so every rule is tested with a fake IO and fixed instants: launches 200 ms apart in snapshot order, the marker written before the first launch, no restore without `$NIRI_SOCKET` or after a failed marker write, the first start taken with the setting off too, nothing again after a restart in the same compositor run, no launch of an application already open, of a `Terminal=true`, `Hidden=true`, non-application or other-desktop entry (a `NoDisplay=true` one is still started) or of what autostart starts (by id, by program name, or for a launcher such as `flatpak run X` by the whole command), no move once the restore ends (30 s after the last launch, so the last application gets the whole 30 s), a refused move dropped, and a protected start turned on by a later clean read keeping the session without restoring. The mailbox keeps the model posted before a freeze and drops one posted after it until the worker reads the freeze. The niri stream publishes no model on a connection until its `WindowsChanged` has arrived, so the first model the restore sees already lists the open windows. `CELESTINA_SESSION_RESTORE` follows the shared switch rule; `dev-session.sh` pins it to `0` in every nest. The write rules are tested the same way: 2 s debounce, no write while a restore runs, 15 s for a snapshot with nothing to restore, a log out writing at once and holding writes 60 s, a lost model holding them, a failed write tried again after the debounce. `FsIo` is tested in temp dirs: the file is `0600` with no leftover sibling, garbage and an oversize file read as nothing, `Firefox` resolves to `firefox.desktop`, `../x.desktop` finds nothing.

The session menu's confirmed log out reaches the `Verb::Session` arm through `IslandAction::Session` and `Message::Command`; the freeze is sent there before the power request. `command` needs a live `RuntimeCtl`, so the order is read in the source, and the test pins only which verbs freeze.

## Procedure

```sh
python3 scripts/session-checks.py celestina
cd celestina-rs && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked
bash scripts/check-architecture-contract.sh
```

## Result

- **Exit:** after the round 1 fixes (HEAD 4d3d5964): `session-checks.py celestina` 0 (fmt, clippy `-D warnings`, workspace tests, 4463 passed; stamp written); in `celestina-rs` fmt 0, clippy 0, tests 0 (2564 passed); `check-architecture-contract.sh` 0. Three earlier runs failed on timing tests in files this unit does not touch (`providers::melibea` minimize confirmation, `connectivity` failed retries, `celestina-lock` signals) while the machine ran at load 14; each passed alone or on the next run
- **Review:** `CEL-I-046.R` round 1 found the early first model, the nest sharing the real state, the worker staying off after a protected start, the program-name autostart rule blocking every Flatpak, a model landing after the freeze, hidden and other-desktop entries started, and late launches getting a shorter move window; all fixed after it. Round 2 re-read the fixes: all eight fixed, no new critical or important finding; its minor notes (a shell started by hand in a nest without the variable, an autostart launcher entry with other arguments than the application's) are kept as limits.

## Limits

- No real login, no live niri and no nest: nothing here started an application or moved a window.
- Columns and widths are approximate; `is_floating` only orders windows.
- `StartupWMClass` is not read; an application that changes its `app_id` after mapping is not matched.
- A shell restarted in the middle of a restore loses the rest of it; a log out during a restore writes nothing.
- A window that an application moves by itself after the 30 s stays there.
- The age of an old snapshot is not checked.
- A log out that is asked for and then cancelled still holds writes for 60 s: changes in that minute are written only after it.
- A log out by a niri keybind does not pass through the shell: only the lost model holds writes then.
- The log-out write runs on the worker thread: without Melibea's veil wait, a reboot or power off may end the shell first, and the changes of the last 2 s are lost (the older file stays).
- Melibea reports minimized windows on a list of their own (`MinimizedWindowsChanged`), which the snapshot does not read. If a minimized window is also missing from the window list (not checked), an application whose only window is minimized at log out does not come back.
- A shell started by hand inside a nest, without `dev-session.sh`, does not get `CELESTINA_SESSION_RESTORE=0`: it restores the real session there and writes the nest's windows over `session.json`. Start it with `niri msg action spawn` from the nest, which keeps the variable.
- An autostart entry that runs the application through a launcher (`flatpak run`, `sh -c`) with other arguments and another desktop id than the application's own entry does not match it: that application starts twice.

## Landing

- **Base revision:** `cdc9a99a638af97049de5a5c12cdabcceb3d4816`
- **Tier:** critical (sensitive path celestina/scripts/dev-session.sh)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:e837cda2d84dcf0e70ad0571ac6081aefaf27684ddff8809ac2d895a4fc2e6aa, verification_fingerprint sha256:013a08dc13396509fd196fb390fc39430e6019eebc4e63b53d077e93505bbf8e; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:d8e7d1c4da816587fcdfa8c0db7f2c0e96369d10053ce3f6ee21e15f807e2903, verification_fingerprint sha256:3b00034216706e0eee0f7c38648b4e38186933d8b7ccd54750cb421f2c08b305
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
