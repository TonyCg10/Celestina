# Evidence: CEL-I-037 — the tray connects again after the bus drops it; long menu labels read whole

- **Date:** 2026-12-03
- **Scope:** `CEL-I-037`, bug: the reconnection in `celestina/src/providers/tray.rs` (with the test bus's connector in `celestina/src/tray/test_bus.rs` and one test caller in `celestina/src/tray/dbusmenu.rs`); the menu width and the running label in `celestina/src/tray/{menu,pane,card}.rs`, `celestina/src/sheet/{tray_overflow,body,mod}.rs`, `celestina/src/island/{mod,tray_card}.rs`; `celestina/VALIDATION.md`
- **Environment:** worktree `celestina-CEL-I-037`, branch `unit/celestina/CEL-I-037` on `341e4a77`; toolchain 1.97.1; the session's dev profile; a private `dbus-daemon` per test
- **Artifact:** not applicable in the session: the landing builds and verifies

## Cause

On 2026-12-03 at 20:05:19, two seconds after a login through the greeter, the session bus logged `UID 1000 exceeded its 'bytes' quota on UID 1000` and disconnected eleven peers. From then on every right click on a tray item logged `tray: ContextMenu(..) was not sent err=I/O error: Broken pipe`, and the page showed only the shell's own hide entry. The tray host opened its connection once and had no way back: its loop never looked at whether the connection was still open. Which peer was the tray's among the eleven was not confirmed by its unique name; the times and the error match.

The host now ends its session when the connection is closed, empties the list, waits one second (doubling to at most 30 s, reset after a connection that lived a minute), connects again and claims the watcher. Items register again when they see the watcher return, as the protocol has them do. A bus failure while a session starts (the proxy, the watcher's claim) counts as a drop too: zbus fails the pending call before it marks the connection closed. While it waits, the page's `OpenMenu` ends at once with `NoMenu` (nothing opens until the tray connects again) and other commands are dropped.

Found while writing the test: joining the signal worker raised the flag it was spawned with, which was the shell's own shutdown flag. Harmless while the worker only ended with the shell, it would have stopped the whole shell at the first reconnection. The signal worker now has a stop flag of its own and still watches the shell's.

## Long labels in an app's menu

Asked by the author on 2026-12-03 inside this unit, without a preview at his word: a menu label its width cuts was unreadable. Now a pane widens first, up to `MENU_GROW` (96 px) past `MENU_W` for the bar's menu window and `CARD_GROW` (96 px) past `CARD_W` for a card in the hidden-apps window, the window widening with it; a card on the Island's Tray page has no room to widen into and keeps its width. A label still cut (by the width, or past the 36 graphemes of `short`) runs whole, up to `MAX_RUNNING_GRAPHEMES` (160), as the toolkit's marquee, the one the Now Bar's title uses: it holds 2 s, then scrolls at 30 px/s, and stands still under reduced motion. The Island and the sheets now ask for the marquee's frames from a card's menu too. The back row of a submenu keeps its cut label.

## Procedure

From `celestina/`:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p celestina --lib providers::tray
cargo test --workspace --locked
python3 ../scripts/session-checks.py celestina
```

From the repository root:

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- **The failure, reproduced:** before the fix, `the_host_connects_again_when_the_bus_drops_it` failed with `no matching item list within 5s; last None` after the tray's connection was closed: the list never emptied and nothing connected again
- **Exit:** `fmt` 0; `clippy --workspace --all-targets -D warnings` 0; `cargo test --workspace` 0 with 4368 passed and none failed; the three guards 0. The new reconnection test passed 3 runs in a row
- **Review:** 1 round (Sonnet; the session ran on Opus and Fable), reading only: no critical finding, 3 important and 8 minor. Fixed: a session whose start failed because of the drop no longer disables the tray; the docs, ledger row and test no longer claim the item's own menu opens while the tray waits; a grown card keeps its width while it folds (new test `a_grown_card_keeps_its_width_while_it_folds`); the test bus's doc comments; and the wide-label test now checks that a running label's box ends before the chevron. The fixes were not read again by a reviewer

## Limits

- No real session bus dropped the tray in a test: the private `dbus-daemon` has no byte quota to exhaust, so the test closes the tray's connection itself. A closed socket is what the broker's drop leaves, but the path through dbus-broker was not run.
- Real applications registering again when the watcher returns is the protocol's rule and what the fake item does in the test; Steam, ZapZap and the other items of the author's tray were not tried.
- The pane's width only grows: a menu that drops its long label stays wide while it is open.
- The other ten peers the bus dropped were not identified. The shell's other bus connections (notifications, media, polkit and the rest) have no reconnection either and were not looked at.

## Follow-up

- A failure of the first connection at start still disables the tray for the session, as before this unit; `connect()` has no bound of its own (the worker's join is bounded).
- `DbusMenu` keeps the menus it followed across a reconnection; bounded by `MAX_FOLLOWED`, not cleared.
- A pane that widens during a level's slide rebuilds the levels on screen, not the one leaving.
- `fit_titles` in the hidden-apps window still cuts the rows' titles to `LIST_W` when the window has grown.
- The marquee's motion was not seen: it needs shaped text, and the tests measure with a fake. That the Island and the sheets ask for its frames follows the toolkit's `ambient_wait`, which the Now Bar's tests cover.

## Landing

- **Base revision:** `341e4a772590d77ba2951e4d6a263cbfc7b4cef8`
- **Tier:** medium (bug, 747 lines, 4 zones: celestina/src/island, celestina/src/providers, celestina/src/sheet, celestina/src/tray)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:c47a76d2086def3b03926b173e973d264916d064027394a8eff28ab2fc760351, verification_fingerprint sha256:fc7d0ae30f31d1275c987aca9c020374734b44feff8515e880f2bc72a72441bc
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
