# Evidence: CEL-I-058, popups on windows, activation and clipboard write

- **Date:** 2026-12-09
- **Scope:** `celestina/crates/celestina-wayland` (`src/{activation,data_device,input,popup,runtime,surface,window,lib}.rs`, `examples/window.rs`, `tests/lock_profile.rs`, comments in `Cargo.toml`); unit `CEL-I-058`, which is unit W2 of [the app-base plan](../../../docs/superpowers/plans/2026-12-06-app-base-plan.md), stacked on `CEL-I-057`. Ordinary unit, not light.
- **Environment:** Rust 1.97.1 (`celestina/rust-toolchain.toml`), smithay-client-toolkit 0.21.1; nested niri only (the installed fork, winit backend, one output at scale 1.5), under the host-wide nest lock. Nothing ran against the live session.
- **Artifact:** not applicable (a session build; the landing builds the artifact)

## What the unit delivers

- `Parent::Window`: `SurfaceCtl::open_popup` on a window opens an `xdg_popup` whose parent is the window's `xdg_surface`.
- `SurfaceCtl::request_activation()`: windows only; a token through `xdg_activation_v1`, then `activate` on the window's own surface. No public token type, no new event. Without the global, or on another role, nothing is sent.
- `SurfaceCtl::set_clipboard_text(String) -> bool`: offers the text as `text/plain;charset=utf-8` and `text/plain`; `false` over the existing 64 KiB bound or without `wl_data_device_manager`.
- `examples/window.rs`: `--activate-after SECONDS`, Ctrl+C copies `celestina window example`, `m` opens a popup on the window.

Canonical owner: `celestina-wayland` (ADR 0015, point 1). Choices the plan left to the builder:

- A window's popup takes the window's output when it opens (`""` on none) and does not follow it, as a layer surface's popup does.
- The activation and the selection carry the newest key or button press serial only while one of the client's surfaces holds the keyboard; otherwise the activation goes without a serial and the copy is not offered (the previous offer stays). The plan said "the serial of the last press when there is one"; the review showed niri drops a token whose serial is older than the focus it lost, and a compositor refuses a selection from a client without the keyboard.
- Each `send` is written by its own `celestina-copy` thread (non-blocking pipe, `poll`, the paste's 2 s deadline). At most four write at once; a fifth `send` has its pipe closed unwritten. Shutdown stops every writer, then joins them.
- `SeatRequests` became a struct so a refused offer is known at call time and records nothing.

## Procedure

```sh
# from celestina/ in the session worktree
cargo test -p celestina-wayland --locked
cargo build -p celestina-lock --locked
cargo build -p celestina-wayland --example window --locked
# the nest check (kit outside the repository, ~/.cache/nest-kit-cel-i-058)
timeout -k 60 180 sh run.sh clip
timeout -k 60 180 sh run.sh activate
# from the worktree root
bash scripts/check-architecture-contract.sh
python3 scripts/session-checks.py celestina
```

## Result

- **Exit:** every command above exited 0.
- **Tests:** `cargo test -p celestina-wayland --locked`: 145 unit tests and 9 in `lock_profile` pass. New: `a_popup_parents_on_a_layer_surface_a_window_or_a_live_popup_only`, `closing_a_window_reports_each_popup_closed_once`, `an_activation_request_is_recorded_for_a_window_only`, `text_over_the_bound_is_refused`, `the_offer_names_the_two_text_types`, `a_reader_that_never_reads_is_abandoned_after_the_deadline`, `a_reader_gets_the_whole_text`.
- **Session checks:** fmt, clippy `--workspace --all-targets -D warnings` and `cargo test --workspace --locked` pass; the stamp was written.

Observed in the nest, with the review's fixes in (each run printed `GUARD ok: host display=wayland-1 nest display=wayland-2`):

| Fact | Observed |
|---|---|
| Copy | Ctrl+C on the focused example: `copy: text offered bytes=24`, `copy: text sent bytes=24`; `wl-paste --no-newline` in the nest prints `celestina window example`; `wl-paste -l` lists `text/plain;charset=utf-8` and `text/plain` |
| Popup on a window | `m` opens a 240 × 160 popup at (21, 21) with a grab; Escape closes it and the window gets `PopupClosed` with reason `Shell` |
| Close with a popup open | `close-window`: one `CloseRequested`; the example exits, the popup closes with reason `Exit`, `clean exit`, status 0 |
| Activation, window never touched | kitty focused; after the request (no serial): example `is_urgent: true`, not focused |
| Activation, window that had the keyboard | a key typed on the example, focus moved to kitty, then the request (no serial, since the client no longer holds the keyboard): niri focuses the example (`is_focused: true`) |
| Activation with an old serial (before the fix) | the same steps with the stale serial: neither focused nor urgent. This is why the serial is now sent only with the keyboard |

## Review

One round by Claude Fable 5.2 (the implementer was Claude Opus 5.5): no contract break; four findings fixed (copy writers unbounded under a burst of `receive`; activation with a stale serial ignored by niri; a copy without the keyboard destroyed the previous selection; the transfer errors named only the read), the rest deferred below. `/simplify` found nothing to change.

One plan text does not match the code: Task 1 says a window closed by the compositor yields one `PopupClosed` per popup. A compositor's `close` only delivers `CloseRequested` (unit W1's rule); when the app destroys the window its popups close with `ParentGone` and no event. `closing_a_window_reports_each_popup_closed_once` pins the order and that each popup is listed once.

## Limits

- Tests are pure; protocol behaviour was seen only in the nest, on niri.
- Not run in the nest: pasting our own selection, several `send`s for one offer, a reader that never reads, more than four `send`s at once, `cancelled` when another client copies, a compositor without `xdg_activation_v1` or `wl_data_device_manager`, a token arriving after the window is gone, an activation requested while the window still holds the keyboard, a popup leaving the window's edge, nested popups on a window, pointer input.
- The `xdg_activation_token_v1` object is never destroyed (sctk 0.21.1 keeps no handle to it): one small object per request until the client exits.
- The first session-checks run of the stacked unit `CEL-I-057` hit a flaky test in `celestina/tests/updates_runner.rs`; this unit's run did not.

## Follow-up

Deferred review findings:

- A window with an open popup that loses the keyboard gets no `FocusLost` (`handlers.rs` reads the leave as focus moving into the popup); the window still gets `WindowState` without `activated`.
- Two roots each opening a grabbing popup (a layer menu, then a hover popup on another layer) may hit `not_the_topmost_popup`; not seen under niri.
- `an_activation_request_is_recorded_for_a_window_only` sits in the lock-profile test module behind `gl`; the example still has literal popup sizes.

## Landing

- **Base revision:** `b7ebbab50eeba628d0a7d2c691aba49f4caf7f86`
- **Tier:** medium (maintenance, 997 lines, zone celestina/crates/celestina-wayland)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:85bc0a8498ea053eec55e892a5331b2ab6f32bebdbe39f5c8c95b128f7ff8e7e, verification_fingerprint sha256:7deed5414b5120b8a09283803e933fe552d58a18d6f83e890884f64b2590522b
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
