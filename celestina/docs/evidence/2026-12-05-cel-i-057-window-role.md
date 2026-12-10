# Evidence: CEL-I-057, the window role of the Wayland runtime

- **Date:** 2026-12-09
- **Scope:** `celestina/crates/celestina-wayland` (`src/{window,surface,runtime,handlers,input,popup,ids,lib}.rs`, `examples/window.rs`, `tests/lock_profile.rs`, `Cargo.toml`) and `celestina/Cargo.lock`; unit `CEL-I-057`, which is unit W1 of [the app-base plan](../../../docs/superpowers/plans/2026-12-06-app-base-plan.md) under [ADR 0015](../../../docs/decisions/0015-app-windows-on-the-shell-toolkit.md). Ordinary unit, not light.
- **Environment:** work of 2026-12-05 to 2026-12-09; Rust 1.97.1 (`celestina/rust-toolchain.toml`), smithay-client-toolkit 0.21.1; nested niri only (the installed fork, winit backend, one output at scale 1.5), under the host-wide nest lock. Nothing ran against the live session.
- **Artifact:** not applicable (a session build; the landing builds the artifact)

## What the unit delivers

- `RuntimeCtl::create_window(WindowSpec)` opens an `xdg_toplevel`; `SurfaceCtl::set_title` and `set_size_limits`; `InputEvent::CloseRequested` and `InputEvent::WindowState(WindowState)`.
- `zwlr_layer_shell_v1` is bound as optional: without it `create_layer_surface` returns `MissingGlobal`.
- `RuntimeError::NoWmBase` reads `the compositor has no xdg_wm_base: popups and windows are unavailable`.
- `examples/window.rs`, a client of the role for the nest.

Canonical owner: `celestina-wayland` (ADR 0015, point 1). Choices the plan left to the builder:

- The toplevel is sctk's `XdgShell` window, held inside the existing `WmBase`, so the process still binds one `xdg_wm_base` (popups and windows share it; the bind range stays 1 to 6). sctk acks each configure before the runtime sees it.
- A window lives in the runtime's list of layer surfaces and is drawn and routed as `Target::Layer`; `RuntimeCtl::surfaces()` lists it.
- `WindowState` is a plain value in `ids.rs`, so `InputEvent` compiles in the lock profile with no window code.
- A window follows `wl_surface.enter` and `leave`; on no output its name is `""`. Removing an output removes its layer surfaces and leaves the window.
- A popup asked of a window is refused with `NoParent` before anything is created (unit W2 adds the parent).
- `destroy_surface` now runs `Targets::remove_surface` for layer surfaces and windows; for a layer surface the popups close in the same order and with the same reason as before.

## Procedure

```sh
# from celestina/ in the session worktree
cargo test -p celestina-wayland --locked
cargo build -p celestina-lock --locked
cargo build -p celestina-wayland --example window --locked
# the nest check (kit outside the repository, ~/.cache/nest-kit-cel-i-057)
timeout -k 60 240 sh run.sh tiled
timeout -k 60 200 sh run.sh floating
# the shell did not move
sh scripts/smoke.sh --binary ../target/nest/release/celestina --only bar,launcher,osd
# from the worktree root
bash scripts/check-architecture-contract.sh
python3 scripts/session-checks.py celestina
```

## Result

- **Exit:** every command above exited 0.
- **Tests:** `cargo test -p celestina-wayland --locked`: 140 unit tests, 9 in `lock_profile`, and `lock_signals` pass. New pure tests cover the configure size (a 0 side, the limits, a minimum above the maximum, a 0 side of a limit, the protocol's `int`), the first and later configures, the state told only on a change, the mapping of the toplevel's states, the size-limit requests, the outputs a window enters and leaves, a new scale, the destroy order of a window with a popup chain, a window outliving its output, and the two typed refusals (no `xdg_wm_base`, no layer shell).
- **Smoke:** `smoke: OK (only: bar,launcher,osd)`; bar `rest_frames=0`.
- **Session checks:** fmt, clippy `--workspace --all-targets -D warnings` and `cargo test --workspace --locked` pass; the stamp was written.

Observed in the nest (facts, measured with the example):

| Fact | Observed |
|---|---|
| Window listed | `niri msg --json windows` lists one window, `app_id` `org.celestina.WindowExample`, `title` `Window example` |
| `--exit-after 3` | exit 0 after 3.1 s |
| First configure, tiled | `(607, 1336)`, states `tiled`; the spec's 880 × 640 is not used |
| First configure, floating (rule `open-floating`) | no size: the window takes 880 × 640; a second configure repeats it with `activated` |
| Resize | `set-column-width 700` reaches the example as a frame of 700 × 1336 |
| A configure with no new size | focus and `toggle-window-floating` send one; no frame is drawn, the runtime answers with a bare commit, and the window keeps working (close and exit follow) |
| `xdg-decoration` | answers `Server` on every configure; niri draws the focus ring |
| States | `tiled` then `tiled` + `activated`; after `toggle-window-floating` niri still reports `tiled` |
| Close | `close-window` arrives as `CloseRequested`; the example exits 0 |
| Keyboard | Escape typed in the nest reaches the window; exit 0 |
| Blur | `ext_background_effect_v1` is bound for the window. With the window rule `background-effect { xray false }` niri blurs the window under the region (a terminal's text behind the floating example is blurred). Without that rule the run was not made; the spike of 2026-12-05 saw only the wallpaper blurred then |
| First frame and output | the first frame is drawn before `wl_surface.enter`; the output name is `""` for it |

## Review

One round by Claude Opus 5.5 (the implementers were Sonnet 5.5 and Fable 5.2): no protocol break, eleven findings; three fixed (a bare commit after a configure that changes no size; a side left to the client keeps the current size once the window is mapped; the size is capped at the protocol's `int`), eight deferred below. `/simplify` removed one piece of derived state (the window's output is read from its model).

One of the fixes departs from the plan's letter. Review Focus 1 says a 0 × 0 configure takes the spec size; that holds for the first configure. On a mapped window a side left to the client now keeps the size the window has, so a window the user resized does not jump back to its spec.

## Limits

- Tests are pure; no test starts a compositor. The protocol order was seen only in the nest, on niri, on one output at scale 1.5.
- Not run: a move to a second output, a real scale change, an output removed under a window, pointer input, `set_title` and `set_size_limits` after creation, a compositor without `xdg-decoration` or without `ext_background_effect_v1` (both are sctk's and `Blur`'s optional paths, with no pure seam to test).
- The shell's process now also binds `zxdg_decoration_manager_v1` and `xdg_wm_dialog_v1` when the compositor has them (sctk's `XdgShell` does); it uses neither, and they are not destroyed at exit.
- Without `zwlr_layer_shell_v1` the shell no longer fails at start: each layer surface is refused and logged. niri has the global; the greeter stops on that refusal.
- `the_layer_only_calls_do_nothing_on_a_window` checks the pure seam of `set_layer_size` only; the other two calls are no-ops by the role match, untested.
- The dev-dependency on `celestina-paint` (for the example) turns `gl` on in `cargo test -p celestina-wayland --no-default-features`. No script runs that; `cargo build -p celestina-lock` and `tests/lock_profile.rs` (`cargo tree -e normal`) are unaffected.
- The smoke ran three phases, not the full smoke; the landing runs what its tier needs.
- The first run of the session checks failed in `celestina/tests/updates_runner.rs` (`the_runner_never_runs_anything_but_the_two_programs`: the runner's status was `None`), a test of code this unit does not touch; alone it passed three times in a row, and the second full run passed. It is recorded as a flaky test, not investigated.

## Follow-up

Deferred review findings, for unit W2 or Cuprita's program:

- A maximized or fullscreen configure smaller than the minimum is raised to the minimum; the protocol wants a maximized size obeyed.
- `set_size_limits` does not clamp the current size until the next configure.
- A window's metrics entry never gets a refresh period, so `--metrics` counts no late frame for it.
- `NoParent` for a popup asked of a window reads "is not a live surface"; unit W2 removes that path.
- Whether the shell should stop when its first layer surface is refused.
- The app-base design's table still says `WmBase` is bound without `XdgShell`.
- niri keeps reporting `tiled` for a window toggled to floating; whether a product may rely on `WindowState::tiled`.

## Landing

- **Base revision:** `a9ffd001d9971e0b48a9e46147173fdba9c2fea5`
- **Tier:** medium (maintenance, 1511 lines, 2 zones: celestina/Cargo.lock, celestina/crates/celestina-wayland)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:9a562e7f5364bd827d8241719bc469a7fcbd86fd41f6ef35f5c34ad97c3dccc7, verification_fingerprint sha256:7deed5414b5120b8a09283803e933fe552d58a18d6f83e890884f64b2590522b
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
