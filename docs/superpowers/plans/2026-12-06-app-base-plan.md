# App Base Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Rust application can open a normal window on the shell's toolkit, with the controls, menu and modal layer Cuprita needs.

**Architecture:** The three toolkit crates stay in `celestina/crates/` and are widened in place: `celestina-wayland` gains a window role beside layer and popup. A new sibling crate, `celestina-app`, holds the window host, scroll, the controls ported from `celestina-style`, the context menu and the modal layer. Nothing in the shell depends on the new crate.

**Tech Stack:** Rust 1.97.1 (`celestina/rust-toolchain.toml`), smithay-client-toolkit 0.21.1, wayland-protocols 0.32.13, calloop 0.14.5, femtovg 0.27.0 behind `Painter`, cosmic-text 0.19.0, taffy 0.15.0. No new runtime, no async executor.

**Spec:** [the design](../specs/2026-12-06-app-base-design.md) (approved 2026-12-06) and [ADR 0015](../../decisions/0015-app-windows-on-the-shell-toolkit.md). Executors read both.

**Repository:** this one. Read `AGENTS.md`, `celestina/AGENTS.md` and `docs/contracts/landing.md` before the first edit.

## Global Constraints

- Repository text is English; this base contains no product copy (labels come from the app).
- No new `unsafe`. No production `unwrap`, `expect` or `panic!`. Typed errors with `thiserror`, as `RuntimeError` does.
- One `xdg_wm_base` binding per process: the existing `WmBase` in `celestina-wayland/src/popup.rs`.
- No femtovg or glow type in a public API.
- One loop, worker threads, bounded channels (shell ADR 0009).
- The base does not edit `celestina-paint/src/theme.rs` nor `celestina-ui/src/highlight.rs` (the identity program edits both).
- No hard-coded colour, size, radius or duration: `Theme` or `celestina_tokens::generated`.
- The shell (`celestina`), `celestina-greeter` and the lock profile (`celestina-wayland` with `default-features = false`) build and behave as before every unit.
- `cargo` runs with 3 jobs; at most two sessions compile on the machine at once, the identity sessions included.
- Never run a shell or example binary against the live session: nested niri only, through `scripts/nest-run.sh` (it holds the host-wide nest lock).
- A session works in `scripts/worktree.sh open celestina <UNIT>`, never runs `land-unit.py`, and gives the author the landing command.
- Every dependency added to a manifest carries a comment that justifies it.

## Review Focus

1. A `configure` of 0×0, or smaller than the minimum size: the window takes its spec size, clamped to its limits. Test in W1 Task 1.
2. A compositor without `xdg_wm_base`, `xdg-decoration`, `xdg-activation` or `ext_background_effect_v1`: `create_window` fails with `NoWmBase` only for the first; the other three degrade without an error. Tests in W1 Task 2 and W2 Task 2.
3. The compositor closes the window while a menu popup or the modal layer is open: popups close children first, the app gets `CloseRequested` once, nothing is painted on a dead surface. Tests in W2 Task 1 and A3 Task 1.
4. Clipboard text over 64 KiB, or a reader that never reads: the offer is refused or the worker gives up after 2 s; the loop never blocks. Test in W2 Task 3.
5. The window moves to an output with another scale, or its output is removed: the next frame uses the new scale; a window with no output keeps living. Test in W1 Task 2.
6. `appearance.toml` changes or becomes unreadable while the window is open: the window repaints with the new text scale, or keeps the last good one. Test in A1 Task 2.

## Units, order and ids

A unit lands as one commit. Shell-prefixed units become rows of the shell's standing plan `celestina/docs/plans/active/2026-11-25-cel-tracks.md`; each takes **the next free `CEL-I-NNN` id at the moment its row is declared** (the identity program adds rows to the same ledger; `CEL-I-057` was free on 2026-12-06). This plan names them by label.

| Label | Prefix | Delivers | Size | Waits for |
|---|---|---|---|---|
| S | none (never lands) | The video and drag-and-drop spike; its brief of 2026-12-06 stays outside the repository | large | nothing |
| D | `suite` | ADR 0015, architecture rows, design and plan in the repository | small | the author's approval of this plan |
| W1 | `celestina` | The window role | large | D; S's notes on `xdg_toplevel` under niri if S has finished |
| W2 | `celestina` | Popups on windows, activation, clipboard write | small | W1 |
| P | none (no code) | Cuprita's preview: screens, a menu open, a dialog open | — | IDN-2's token values |
| A1 | `celestina` | `celestina-app`: host, scroll, backdrop, gallery, smoke phase | large | W2, IDN-2 landed, P approved |
| A2 | `celestina` | The controls | large | A1 |
| A3 | `celestina` | Context menu and modal layer | small | A2 |

Recommended kind for W1 to A3: `maintenance` (nothing the shell does changes); the author decides at each landing.

Each unit ends with: `bash scripts/check-architecture-contract.sh`, then `python3 scripts/session-checks.py celestina` from the worktree root (fmt, clippy `-D warnings`, tests, and the check stamp), an evidence record from `docs/templates/evidence.md` under `celestina/docs/evidence/`, `/simplify` on the code, one final review with `/code-review` by a model other than the implementer's (two rounds at most; the second only rereads the first's fixes), and the landing command handed to the author:

```sh
python3 scripts/land-unit.py unit/celestina/<UNIT> --kind maintenance
```

Sessions read these memory notes before their first landing request: `celestina-landing-gotchas`, `celestina-landing-gotchas-2`, `celestina-sdd-sessions`, `celestina-landing-tiers`, `celestina-smoke-gotchas`, `build-load-cap`.

## File map

| Path | Unit | Responsibility |
|---|---|---|
| `docs/decisions/0015-app-windows-on-the-shell-toolkit.md`, `docs/decisions/README.md` | D | the decision and its index row |
| `docs/standards/architecture.md`, `AGENTS.md` ("Architecture direction") | D | destinations of a Rust application |
| `docs/superpowers/specs/2026-12-06-app-base-design.md`, `docs/superpowers/plans/2026-12-06-app-base-plan.md` | D | this design and plan |
| `docs/plans/archive/2026-12-06-app-base-docs.md`, `ROADMAP.md`, `docs/plans/active/README.md` | D | the suite plan `APP-1`, opened and closed in its commit |
| `celestina/crates/celestina-wayland/src/window.rs` (new) | W1 | `WindowSpec`, `WindowState`, the toplevel's configure and close state |
| `celestina/crates/celestina-wayland/src/{surface,runtime,handlers,input,lib}.rs` | W1 | `Role::Window`, `create_window`, optional layer-shell, events |
| `celestina/crates/celestina-wayland/examples/window.rs` (new) | W1, W2 | a window that paints, copies and exits |
| `celestina/crates/celestina-wayland/src/{popup,runtime}.rs` | W2 | `Parent::Window` |
| `celestina/crates/celestina-wayland/src/activation.rs` (new) | W2 | `xdg-activation` |
| `celestina/crates/celestina-wayland/src/data_device.rs` | W2 | the data source for copied text |
| `celestina/crates/celestina-app/` (new crate) | A1–A3 | see each unit |
| `celestina/scripts/smoke/appwindow.sh` (new), `celestina/scripts/smoke.sh` | A1 | the phase that claims the new crate |

---

## Unit D — Documents (suite)

Small unit, one session, no subagents. `docs/standards/` and `AGENTS.md` are sensitive paths, so the landing is critical-tier.

### Task 1: The decision, the standard and the working documents

**Files:** the D rows of the file map.

- [x] **Step 1:** Open the worktree: `scripts/worktree.sh open suite APP-1-A`.
- [x] **Step 2:** Create `docs/plans/archive/2026-12-06-app-base-docs.md` from `docs/templates/plan.md`: Plan ID `app-base-docs`, checkpoint `APP-1`, one ledger unit `APP-1-A`, opened and closed in the same commit; model it on `docs/plans/archive/2026-12-02-greeter-registration.md` (`GRT-1`). Add the `APP-1` section to `ROADMAP.md` (closed, one `[x]` line) and its name to the closed list in `docs/plans/active/README.md`.
- [x] **Step 3:** Copy the ADR draft to `docs/decisions/0015-app-windows-on-the-shell-toolkit.md`, remove the paragraph that says it is a draft, set `Status: accepted`, and fix its relative links for the new location. Add the index row to `docs/decisions/README.md`: `| [0015](0015-app-windows-on-the-shell-toolkit.md) | accepted | The shell's toolkit also carries the suite's app windows, by consumer; its destination is a project of its own |`.
- [x] **Step 4:** In `docs/standards/architecture.md`, "Responsibility boundaries", add three rows, and the same three to the table in the root `AGENTS.md`:

  | Responsibility | Canonical destination | Boundary |
  |---|---|---|
  | Wayland, painting and UI tree for the shell and Rust applications | `celestina/crates/celestina-wayland`, `celestina-paint`, `celestina-ui` | no product, no application state; scope closed by ADR 0015 |
  | Window host and shared controls of Rust applications | `celestina/crates/celestina-app` | no product copy, no application workflow; the shell does not depend on it |
  | A Rust application's state and views | application `src/` | no extractable domain rules |

- [x] **Step 5:** Copy the design and this plan to `docs/superpowers/specs/2026-12-06-app-base-design.md` and `docs/superpowers/plans/2026-12-06-app-base-plan.md`. Replace links to documents outside the repository (the study, the spike reports, the kick-off note, the identity design) with their names and dates in plain text: they stay outside the repository.
- [x] **Step 6:** Run `bash scripts/check-architecture-contract.sh`. Expected: exit 0. The language and documentation guards run inside it; fix what they name.
- [x] **Step 7:** Write the evidence record `docs/evidence/2026-12-06-app-base-docs.md`, commit, and hand the author: `python3 scripts/land-unit.py unit/suite/APP-1-A --kind maintenance`.

---

## Unit W1 — The window role

### Task 1: Window geometry and state, pure

**Files:**
- Create: `celestina/crates/celestina-wayland/src/window.rs`
- Modify: `celestina/crates/celestina-wayland/src/lib.rs` (module under the `gl` feature; re-export `WindowSpec`, `WindowState`)

**Interfaces — Produces:**

```rust
/// How a window is created.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowSpec {
    pub app_id: &'static str,
    pub title: String,
    /// Logical size used until the compositor configures another.
    pub size: (u32, u32),
    pub min_size: Option<(u32, u32)>,
    pub max_size: Option<(u32, u32)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowState {
    pub activated: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub tiled: bool,
}

/// The logical size a window takes for a configure: a 0 side means "the
/// client chooses" and takes `spec`; the result is clamped to the limits.
pub(crate) fn configured_size(
    configure: (u32, u32),
    spec: (u32, u32),
    min: Option<(u32, u32)>,
    max: Option<(u32, u32)>,
) -> (u32, u32);
```

- [ ] **Step 1: Write the failing tests** in `window.rs`:

```rust
#[test]
fn a_zero_configure_takes_the_spec_size() {
    assert_eq!(configured_size((0, 0), (880, 640), None, None), (880, 640));
    assert_eq!(configured_size((1200, 0), (880, 640), None, None), (1200, 640));
}
#[test]
fn a_configure_is_clamped_to_the_limits() {
    assert_eq!(configured_size((300, 200), (880, 640), Some((560, 420)), None), (560, 420));
    assert_eq!(configured_size((4000, 3000), (880, 640), None, Some((1600, 1200))), (1600, 1200));
}
#[test]
fn a_spec_below_the_minimum_is_raised_to_it() {
    assert_eq!(configured_size((0, 0), (100, 100), Some((560, 420)), None), (560, 420));
}
```

- [ ] **Step 2:** `cargo test -p celestina-wayland --locked window::` from `celestina/`. Expected: fails to compile (`configured_size` missing).
- [ ] **Step 3:** Implement the two structs and `configured_size`.
- [ ] **Step 4:** Same command. Expected: 3 passed.
- [ ] **Step 5:** Commit: `celestina-maintenance: Add the window spec and its configured size`.

### Task 2: `Role::Window`, `create_window`, optional layer-shell

**Files:**
- Modify: `celestina-wayland/src/surface.rs` (`Role`, the output a surface is on), `runtime.rs` (`RuntimeCtl`, `RuntimeOps`, `Core::new`, `Targets`, `RuntimeError`), `handlers.rs`, `input.rs`, `popup.rs` (only to share `WmBase`)

**Interfaces — Consumes:** Task 1. **Produces:**

```rust
impl RuntimeCtl<'_> {
    /// Creates an `xdg_toplevel`. Fails with `RuntimeError::NoWmBase` when
    /// the compositor has no `xdg_wm_base`.
    pub fn create_window(&mut self, spec: WindowSpec) -> Result<SurfaceId, RuntimeError>;
}
impl SurfaceCtl<'_> {
    /// Windows only; a no-op on a layer surface or a popup.
    pub fn set_title(&mut self, title: &str);
    /// Windows only; a no-op elsewhere. `None` removes a limit.
    pub fn set_size_limits(&mut self, min: Option<(u32, u32)>, max: Option<(u32, u32)>);
}
pub enum InputEvent {
    // …existing variants…
    /// The compositor asked the window to close. Nothing closes by itself.
    CloseRequested,
    /// The window's states changed.
    WindowState(WindowState),
}
```

Decisions the builder does not make:

- `RuntimeError::NoWmBase`'s message becomes `"the compositor has no xdg_wm_base: popups and windows are unavailable"`.
- `zwlr_layer_shell_v1` is bound as optional in `Core::new`; `create_layer_surface` returns the existing `MissingGlobal { interface: "zwlr_layer_shell_v1", .. }` when it is absent. `wp_viewporter` and `wp_fractional_scale_manager_v1` stay mandatory.
- The first frame of a window is drawn only after its first `configure` is acked. A later `configure` with a new size marks a redraw; the frame's `size` is `configured_size(...)`.
- `xdg-decoration`: when `zxdg_decoration_manager_v1` exists, request `ServerSide`; ignore the answer. No client-side decoration is drawn in any case.
- `FrameCx::output` and `SurfaceCtl::output_name` return `""` for a window that has entered no output; the scale comes from fractional-scale, as today. `Role::name` returns `"window"`.
- The layer-only calls (`set_exclusive_zone`, `set_layer_size`, `set_keyboard_interactivity`) are no-ops on a window; say so in their doc comments.
- `destroy_surface` on a window closes its popups first, in the order `Targets::close_popup` already gives.
- An app creates its window from `Shell::message`: in `run`'s `setup` it sends itself a start message, because `setup` has no `RuntimeCtl`. No new entry point is added.
- Hand-driven `xdg_toplevel` on `WmBase` or sctk's `XdgShell` for both roles: the builder's choice, under the one-binding constraint. If S has finished, read its report's notes on niri first.

- [ ] **Step 1: Write the failing tests** in `runtime.rs`'s test module, beside `a_popup_parents_on_a_layer_surface_or_a_live_popup_only`:

```rust
#[test]
fn a_window_is_a_target_and_outlives_its_output() {
    // Targets with one window and one layer on output 1; removing output 1
    // lists the layer and not the window.
}
#[test]
fn destroying_a_window_closes_its_popups_deepest_first() {
    // window -> popup A -> popup B: the close order is B, A, then the window.
}
#[test]
fn the_layer_only_calls_do_nothing_on_a_window() {
    // resize_request-style pure check: a window records no layer request.
}
```

  Write them against `Targets` and the pure helpers, the way the existing tests of this module do; do not start a compositor.
- [ ] **Step 2:** `cargo test -p celestina-wayland --locked` Expected: the three new tests fail to compile or fail.
- [ ] **Step 3:** Implement `Role::Window`, `create_window`, the configure/close handling, the optional layer-shell binding and the two events.
- [ ] **Step 4:** `cargo test -p celestina-wayland --locked` Expected: all pass. Then `cargo build -p celestina-lock --locked` (the lock profile, built on its own as shell ADR 0022 requires). Expected: builds.
- [ ] **Step 5:** Commit: `celestina-maintenance: Add the window role to the Wayland runtime`.

### Task 3: The example and the nest check

**Files:**
- Create: `celestina/crates/celestina-wayland/examples/window.rs`
- Modify: `celestina/crates/celestina-wayland/Cargo.toml` (`[[example]] name = "window"`, `required-features = ["gl"]`)

The example opens one window (`app_id` `org.celestina.WindowExample`, title `Window example`, 880×640, minimum 560×420), paints the theme's window fill and one line of text with `Painter`, stops on `CloseRequested` and on Escape, and honours `--exit-after SECONDS` through `Config`'s existing exit timer. Model the painter set-up on `celestina/crates/celestina-greeter/src/app.rs` (`impl Shell for App`), the smallest host in the tree.

- [ ] **Step 1:** Write the example.
- [ ] **Step 2:** Build: `cargo build -p celestina-wayland --example window --locked`. Expected: builds.
- [ ] **Step 3:** Run it in a nested niri through `scripts/nest-run.sh` (read `celestina/scripts/smoke/common.sh` for how a phase starts a nest and queries it; the memory note `niri-melibea-nested-testing` has the recipe). With the example running, `niri msg --json windows` inside the nest must list one window whose `app_id` is `org.celestina.WindowExample` and whose `title` is `Window example`. Then, with `--exit-after 3`, the process exits 0.
- [ ] **Step 4:** In the same nest, record for the evidence, as observed facts: whether niri blurs behind `set_blur_region` on a window; whether a resize of the nest's column reaches the example as a new frame size; what `xdg-decoration` answered. A negative result is recorded, not fixed here.
- [ ] **Step 5:** Run the shell's smoke phases that exercise surfaces, to show the shell did not move: `sh celestina/scripts/smoke.sh --binary <session build of celestina> --only bar,launcher,osd`. Expected: each phase passes.
- [ ] **Step 6:** Commit: `celestina-maintenance: Add a window example for the Wayland runtime`. Then the unit's closing steps.

---

## Unit W2 — Popups on windows, activation, clipboard write

### Task 1: A popup parented on a window

**Files:** `celestina-wayland/src/runtime.rs` (`Parent`, `Targets::parent_of`), `popup.rs` (the `xdg_popup` parent for a window is the window's `xdg_surface`).

**Produces:** `pub(crate) enum Parent { Layer, Popup(PopupId), Window }`.

- [ ] **Step 1:** Rename the existing test to `a_popup_parents_on_a_layer_surface_a_window_or_a_live_popup_only` and add the window case: `parent_of(window_surface) == Ok(Parent::Window)`. Add `closing_a_window_reports_each_popup_closed_once`: a window with a popup chain, closed by the compositor, yields one `PopupClosed` per popup with `CloseReason::Parent`, deepest first.
- [ ] **Step 2:** `cargo test -p celestina-wayland --locked` Expected: both fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Same command. Expected: pass.
- [ ] **Step 5:** Commit: `celestina-maintenance: Let a popup be parented on a window`.

### Task 2: Activation

**Files:** Create `celestina-wayland/src/activation.rs`; modify `runtime.rs`, `handlers.rs`, `lib.rs`.

**Produces:**

```rust
impl SurfaceCtl<'_> {
    /// Windows only: asks the compositor to focus this window, through
    /// `xdg-activation` with the serial of the last key or button press when
    /// there is one. A no-op without the global, and on other roles.
    pub fn request_activation(&mut self);
}
```

`xdg_activation_v1` is optional. Use sctk's `activation` module. The request is queued like the other `SurfaceCtl` requests and applied after the shell call returns.

- [ ] **Step 1:** Test `an_activation_request_is_recorded_for_a_window_only` on the queue type, in the style of the seat-request tests.
- [ ] **Step 2:** Run; expected: fails.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run; expected: passes.
- [ ] **Step 5:** In the example, add `--activate-after SECONDS`: a timer sends a message that calls `request_activation` (it stands for a D-Bus `Activate()`, which has no input serial). In the nest, focus another window, wait, and record in the evidence whether niri focused the example. A "no" is a finding for Cuprita's program, not a failure of this unit.
- [ ] **Step 6:** Commit: `celestina-maintenance: Add window activation to the Wayland runtime`.

### Task 3: Clipboard write

**Files:** `celestina-wayland/src/data_device.rs`, `runtime.rs`.

**Produces:**

```rust
impl SurfaceCtl<'_> {
    /// Offers `text` as the clipboard's content (`text/plain;charset=utf-8`
    /// and `text/plain`), with the serial of the last key or button press.
    /// Returns `false`, and offers nothing, when `text` is over the paste
    /// bound or the compositor has no `wl_data_device_manager`.
    pub fn set_clipboard_text(&mut self, text: String) -> bool;
}
```

- The bound is the constant paste already uses (`data_device.rs`, 64 KiB); do not add a second one.
- A `send` request is served on a worker thread with the paste read's 2 s deadline; the loop never writes to the pipe.
- `cancelled` drops the source. Drag-and-drop offers stay refused.
- The module's head comment changes from "paste only" to what it now does.

- [ ] **Step 1:** Tests: `text_over_the_bound_is_refused`, `the_offer_names_the_two_text_types`, `a_reader_that_never_reads_is_abandoned_after_the_deadline` (a pipe whose read end is never read, a shortened deadline injected the way the paste tests inject theirs).
- [ ] **Step 2:** Run; expected: fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run; expected: pass.
- [ ] **Step 5:** In the example, Ctrl+C calls `set_clipboard_text("celestina window example")`. In the nest, send the key with the tool the `keymap` smoke phase uses and read it back with `wl-paste` inside the nest only (follow `celestina/scripts/smoke/clipboard.sh`: it refuses to start a client whose display is the host's). Expected: the fixed string.
- [ ] **Step 6:** Commit: `celestina-maintenance: Add clipboard write to the Wayland runtime`. Then the unit's closing steps.

---

## Unit A1 — `celestina-app`: host, scroll, backdrop, gallery

Starts only when IDN-2 has landed and the author approved Cuprita's preview (P). Rebase on `origin/main` first.

### Task 1: The crate and the `App` contract

**Files:**
- Create: `celestina/crates/celestina-app/Cargo.toml`, `src/lib.rs`, `src/app.rs`, `src/error.rs`
- The workspace picks the crate up through `members = ["crates/*", "."]`.

Dependencies, each with its comment: `celestina-wayland`, `celestina-paint`, `celestina-ui`, `celestina-settings` and `celestina-tokens` (paths as the shell's manifest writes them), `thiserror`. `[lints] workspace = true`; `#![forbid(unsafe_code)]`.

**Produces:**

```rust
pub trait App: 'static {
    type Message: Send + 'static;
    /// The whole window, rebuilt on every change.
    fn view(&self, cx: &ViewCx<'_>) -> View;
    /// A click, an activation, a field or slider change, a scroll.
    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>);
    /// A message a worker sent.
    fn message(&mut self, msg: Self::Message, cx: &mut AppCx<'_>);
    /// A shortcut of `WindowOptions::shortcuts` fired.
    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>);
    /// The compositor asked to close. The default quits.
    fn close_requested(&mut self, cx: &mut AppCx<'_>) { cx.quit(); }
}

pub struct ViewCx<'a> {
    pub theme: &'a Theme,
    /// Logical size of the window.
    pub size: (f32, f32),
    pub text_scale: f32,
    pub reduced_motion: bool,
    pub activated: bool,
}

pub struct AppCx<'a> { /* private */ }
impl AppCx<'_> {
    pub fn redraw(&mut self);
    pub fn quit(&mut self);
    pub fn set_title(&mut self, title: &str);
    pub fn activate(&mut self);
    pub fn copy(&mut self, text: String) -> bool;
    pub fn focus(&mut self, key: Key);
}

pub struct Shortcut { pub id: u16, pub keysym: u32, pub ctrl: bool, pub shift: bool, pub alt: bool }

pub struct WindowOptions {
    pub app_id: &'static str,
    pub title: String,
    pub size: (u32, u32),
    pub min_size: Option<(u32, u32)>,
    pub shortcuts: Vec<Shortcut>,
    /// Stops the loop after this long; for examples and smoke runs.
    pub exit_after: Option<Duration>,
}

/// Runs one window until the app quits. `setup` starts the app's workers.
pub fn run<A: App>(
    app: A,
    options: WindowOptions,
    setup: impl FnOnce(Sender<A::Message>),
) -> Result<(), AppError>;

#[derive(Debug, thiserror::Error)]
pub enum AppError { /* Runtime(#[from] RuntimeError), Paint(#[from] PaintError), Text(#[from] TextError) */ }
```

One window per process in this phase; a second window arrives with its first consumer (Selenita's preview).

- [ ] **Step 1:** Write the crate with the types above and `run` returning through a private host that does nothing yet; a test `window_options_carry_the_spec` that maps `WindowOptions` to `WindowSpec` (`options.window_spec()`), asserting `app_id`, `title`, `size`, `min_size`.
- [ ] **Step 2:** `cargo test -p celestina-app --locked` Expected: fails, then passes after the mapping exists.
- [ ] **Step 3:** Commit: `celestina-maintenance: Add the celestina-app crate with its App contract`.

### Task 2: The host

**Files:** Create `src/host.rs`, `src/appearance.rs`; test `tests/host.rs`.

The host implements `celestina_wayland::Shell`. It owns one `Tree`, one `Interaction` and one `Painter` (created on the first frame from `FrameCx::proc_address`, as the greeter does). Per frame: `App::view` → `Tree::apply` → `Tree::layout` → `Painter::begin` → backdrop → `Tree::paint` → `Painter::end`; it requests another frame while `Tree::is_animating()`. Input goes through `Interaction::pointer`/`key`; each `UiEvent` goes to `App::event`. It handles before `Interaction`: the shortcut table; Ctrl+C and Ctrl+X on a focused `Field` with a selection (copy the selected text with `set_clipboard_text`; for Ctrl+X then apply `EditOp::Backspace`, which deletes a selection) and never on a `SecretField`; `CloseRequested` → `App::close_requested`; `WindowState` → `ViewCx::activated`. If `Field` has no accessor for the selected text, add `Field::selected_text(&self) -> Option<&str>` to `celestina-ui/src/field.rs` with one test in `celestina-ui/tests/field.rs`; that is the only change to `celestina-ui` this unit may make without recording a reason.

Appearance: `celestina_settings::follow` on a worker, as `celestina/src/app.rs` does for the shell; a change sends an internal message that updates `text_scale` and `reduced_motion` and redraws. Apply the text scale the way the shell applies it (read how `celestina/src` turns `TextScale` into the theme's type scale and do the same; do not invent a second mechanism). An unreadable file keeps the last good values.

Backdrop: the window fill of the theme (the role IDN-2 gives the window surface) over `set_blur_region(&[whole window])` when `FrameCx::blur_available`, and the opaque fallback otherwise, exactly as the approved preview P shows. If `Theme` has no role for the window surface after IDN-2, stop and ask the identity program for it; do not add one here.

- [ ] **Step 1: Failing tests** in `tests/host.rs`, driving the host with synthetic `InputEvent`s and `celestina_ui::testing` (no GL):

```rust
#[test] fn a_click_reaches_the_app_as_an_event() {}
#[test] fn a_shortcut_fires_before_the_tree_sees_the_key() {}
#[test] fn ctrl_c_copies_the_selection_of_the_focused_field() {}
#[test] fn ctrl_x_copies_then_deletes_the_selection() {}
#[test] fn ctrl_c_on_a_secret_field_copies_nothing() {}
#[test] fn a_close_request_quits_by_default() {}
#[test] fn an_appearance_change_updates_the_view_context_and_redraws() {}
#[test] fn an_unreadable_appearance_file_keeps_the_last_values() {}
```

  The host takes its clipboard, quit and redraw effects through a small private trait so the tests record them without a compositor.
- [ ] **Step 2:** `cargo test -p celestina-app --locked` Expected: 8 fail.
- [ ] **Step 3:** Implement the host and the appearance follower.
- [ ] **Step 4:** Same command. Expected: pass.
- [ ] **Step 5:** Commit: `celestina-maintenance: Add the window host of celestina-app`.

### Task 3: Scroll area

**Files:** Create `src/scroll.rs`; test `tests/scroll.rs`.

**Produces:**

```rust
pub struct ScrollState { /* celestina_ui::Scroll + the wheel follower */ }
impl ScrollState {
    pub fn new() -> Self;
    /// Feeds a `UiEvent::Scroll` for `key`; true when the offset will move.
    pub fn wheel(&mut self, dy: f32) -> bool;
    /// Advances the follower; true while it is still moving.
    pub fn tick(&mut self, now: Instant, reduced_motion: bool) -> bool;
    pub fn offset(&self) -> f32;
    pub fn scroll_to_show(&mut self, top: f32, bottom: f32);
}
/// A clipped column that shows `content` at the state's offset, with the
/// scroll bar when the content is taller than the viewport.
pub fn scroll_area(key: Key, state: &ScrollState, viewport_height: f32, content: View) -> View;
```

The follower's constants and curve are the ones of `celestina-style/CelestinaWheelScroll.qml`; the bar's anatomy is `CelestinaScrollBar.qml`'s. With `reduced_motion` the offset jumps. Focus moving to a child outside the viewport calls `scroll_to_show`. Compose from `Scroll`, a clipping `View` and a translated child; add a node kind to `celestina-ui` only if that cannot express it, and write the reason in the evidence.

- [ ] **Step 1: Failing tests:** `the_wheel_moves_the_offset_within_the_extent`, `content_shorter_than_the_viewport_shows_no_bar_and_does_not_scroll`, `reduced_motion_jumps_to_the_target`, `focusing_a_child_below_the_viewport_scrolls_it_into_view`.
- [ ] **Step 2–4:** Run (fail), implement, run (pass): `cargo test -p celestina-app --locked scroll`.
- [ ] **Step 5:** Commit: `celestina-maintenance: Add the scroll area of celestina-app`.

### Task 4: The gallery and its smoke phase

**Files:**
- Create: `celestina/crates/celestina-app/examples/gallery.rs`, `celestina/scripts/smoke/appwindow.sh`
- Modify: `celestina/scripts/smoke.sh` (the driver's phase list)

The gallery is an `App` with `app_id` `org.celestina.Gallery`: a scroll area with one labelled section per control (empty until A2 fills it), `--exit-after SECONDS`, and `--page NAME` to open scrolled to a section. Its strings are English: it is a development tool, not a product.

The phase's head carries `# smoke-paths: celestina/crates/celestina-app/`. It builds the gallery the way `connectivity.sh` gets `fake_system_bus`, starts it in the nest, checks through `niri msg --json windows` that a window with `app_id` `org.celestina.Gallery` exists, and that the process exits 0 after `--exit-after 3`. It never starts a client whose display is the host's (the guard `clipboard.sh` uses).

- [ ] **Step 1:** Write the gallery; `cargo build -p celestina-app --example gallery --locked`. Expected: builds.
- [ ] **Step 2:** Write the phase and add `appwindow` to the driver's list.
- [ ] **Step 3:** `python3 scripts/check-smoke-paths.py`. Expected: exit 0 (before this step it fails, naming `celestina/crates/celestina-app` as an unclaimed zone).
- [ ] **Step 4:** `sh celestina/scripts/smoke.sh --binary <session build> --only appwindow`. Expected: the phase passes.
- [ ] **Step 5:** Commit: `celestina-maintenance: Add the gallery of celestina-app and its smoke phase`. Then the unit's closing steps. `celestina/scripts/` is a sensitive path: tell the author this landing is critical-tier and runs the full smoke.

---

## Unit A2 — The controls

One module per control under `celestina/crates/celestina-app/src/controls/`, one test file per control under `tests/controls/`. Each control is a function returning a `View`; events arrive at the app as `UiEvent::Click(key)` or `UiEvent::Activate(key)` unless said otherwise. Read each QML source for anatomy and states, and `celestina-style/DESIGN.md` for the rules; sizes come from `celestina_tokens::generated` (`[size]` and `[control]` of `tokens.toml`), colours and motion from `Theme`.

**Produces** (`controls::` re-exported from `lib.rs`):

```rust
pub enum ButtonStyle { Filled, Ghost }
pub fn button(key: Key, label: &str, style: ButtonStyle, enabled: bool, cx: &ViewCx<'_>) -> View;
pub fn icon_button(key: Key, icon: &str, enabled: bool, cx: &ViewCx<'_>) -> View;
pub fn switch(key: Key, on: bool, enabled: bool, cx: &ViewCx<'_>) -> View;
/// Level 0..=max; emits `UiEvent::SliderChanged(key, level)`.
pub fn slider(key: Key, level: u8, max: u8, mark: Option<u8>, enabled: bool, cx: &ViewCx<'_>) -> View;
pub fn text_field(key: Key, field: FieldId, placeholder: &str, error: Option<&str>, cx: &ViewCx<'_>) -> View;
/// Emits `UiEvent::Click` with the key of option `i`, `segment_key(&key, i)`.
pub fn segmented(key: Key, options: &[&str], selected: usize, cx: &ViewCx<'_>) -> View;
pub fn segment_key(key: &Key, index: usize) -> Key;
pub fn section_label(text: &str, cx: &ViewCx<'_>) -> View;
pub fn surface(children: Vec<View>, cx: &ViewCx<'_>) -> View;
pub fn card(children: Vec<View>, cx: &ViewCx<'_>) -> View;
/// A focusable, hoverable row with the style's highlight.
pub fn row(key: Key, children: Vec<View>, enabled: bool, cx: &ViewCx<'_>) -> View;
pub fn spinner(key: Key, cx: &ViewCx<'_>) -> View;
```

| Task | Control | QML source |
|---|---|---|
| 1 | `button`, `icon_button` | `CelestinaButton.qml`, `CelestinaIconButton.qml` |
| 2 | `switch` | `CelestinaSwitch.qml` |
| 3 | `slider` | `CelestinaSlider.qml`; wraps `celestina_ui::Slider` |
| 4 | `text_field` | `CelestinaTextField.qml`; wraps `celestina_ui::Field` |
| 5 | `segmented` | `CelestinaSegmentedControl.qml` |
| 6 | `section_label`, `surface`, `card`, `row` | `CelestinaSectionLabel.qml`, `CelestinaSurface.qml`, `GlassCard.qml`, `CelestinaRowHighlight.qml` |
| 7 | `spinner` | `cuprita/qml/components/Spinner.qml` |

Each task follows the same five steps:

- [ ] **Step 1: Failing tests** on `Tree` without GL (`celestina_ui::testing`), named for the control, one per line that applies:
  - `<control>_has_the_token_size` — the laid-out rect equals the token's height (and width where the token fixes it), at text scales 1.0 and 1.3;
  - `<control>_reports_hover_and_press` — pointer over, press, release inside yields `Click`;
  - `<control>_is_reachable_and_activated_from_the_keyboard` — Tab focuses it, Enter or Space yields `Activate`; the focus ring is shown;
  - `<control>_disabled_takes_no_input_and_no_focus`;
  - `<control>_does_not_animate_under_reduced_motion` — after a state change `Tree::is_animating()` is false;
  - control-specific: `switch_on_and_off_differ_in_thumb_position`; `slider_arrow_keys_step_and_the_mark_sits_at_its_level`; `text_field_shows_its_error_line_and_keeps_its_height_without_one`; `segmented_arrow_keys_move_the_selection_and_wrap_is_off`; `a_long_button_label_is_cut_with_an_ellipsis`; `spinner_stands_still_under_reduced_motion`.
- [ ] **Step 2:** `cargo test -p celestina-app --locked <control>` Expected: fail.
- [ ] **Step 3:** Implement the control.
- [ ] **Step 4:** Same command; expected: pass. Add the control's section to the gallery with every state side by side.
- [ ] **Step 5:** Commit: `celestina-maintenance: Add the <control> of celestina-app`.

### Task 8: Compare with the Qt gallery

- [ ] **Step 1:** In one nest, at output scale 1 and then 1.5, capture the Rust gallery and the Qt gallery (`celestina-style/gallery/Gallery.qml`, run as that project's scripts run it) section by section. Save the pairs under `celestina/docs/evidence/` with the unit's record.
- [ ] **Step 2:** List in the evidence every difference a person can see, with its cause. Fix what is a defect of the port; record what the stack cannot match.
- [ ] **Step 3:** The unit's closing steps.

---

## Unit A3 — Context menu and modal layer

Built to the approved preview P, which is the reference for the review.

### Task 1: Context menu

**Files:** Create `src/menu.rs`; test `tests/menu.rs`; modify `src/app.rs`, `src/host.rs`.

**Produces:**

```rust
pub enum MenuItemKind { Action, Choice { current: bool } }
pub struct MenuItem { pub label: String, pub kind: MenuItemKind, pub enabled: bool }

impl AppCx<'_> {
    /// Opens a menu beside the node `anchor`; one menu at a time.
    pub fn open_menu(&mut self, anchor: Key, items: Vec<MenuItem>);
}
pub trait App {
    // …
    /// Item `index` of the menu opened on `anchor` was chosen.
    fn menu_picked(&mut self, anchor: Key, index: usize, cx: &mut AppCx<'_>) {}
}
```

The menu is a `PopupShell` opened with `SurfaceCtl::open_popup` on the window, placed beside the anchor's rect with the placement the shell's overflow menu uses (`celestina/src/island/menu.rs` is the model for a `PopupShell` with its own `Tree`). Width and padding are the `menuWidth` and `menuPadding` tokens. Up and Down move over enabled items and stop at the ends; Enter and Space choose; Escape and a click outside close without a choice; focus returns to the anchor.

- [ ] **Step 1: Failing tests:** `arrow_keys_skip_disabled_items_and_stop_at_the_ends`, `enter_picks_and_closes`, `escape_closes_without_a_pick`, `the_current_choice_is_marked`, `a_menu_closed_by_the_compositor_returns_focus_to_its_anchor`, `a_window_close_with_a_menu_open_delivers_no_pick`.
- [ ] **Step 2–4:** Run (fail), implement, run (pass): `cargo test -p celestina-app --locked menu`.
- [ ] **Step 5:** Add a menu to the gallery; extend `appwindow.sh` only if the phase can open it without a pointer (a shortcut in the gallery). Commit: `celestina-maintenance: Add the context menu of celestina-app`.

### Task 2: Modal layer

**Files:** Create `src/modal.rs`; test `tests/modal.rs`; modify `src/app.rs`, `src/host.rs`.

**Produces:**

```rust
pub trait App {
    // …
    /// The dialog to show over the window, if any.
    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> { None }
    /// Escape was pressed with a modal open.
    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {}
}
```

While `modal` returns a view the host paints the window's content through `Painter::blurred` with the dim the preview shows, then the view centred inside a `card`. Focus is trapped inside the modal; the node focused before it opened gets focus back when it closes; pointer input outside the card is swallowed. Under reduced motion the layer appears without a fade.

- [ ] **Step 1: Failing tests:** `tab_cycles_inside_the_modal_only`, `focus_returns_to_the_opener_when_the_modal_closes`, `a_click_outside_the_card_reaches_nothing_below`, `escape_asks_the_app_to_dismiss`, `the_modal_appears_without_a_fade_under_reduced_motion`.
- [ ] **Step 2–4:** Run (fail), implement, run (pass): `cargo test -p celestina-app --locked modal`.
- [ ] **Step 5:** Add a dialog to the gallery (a text field, two buttons). Capture the menu and the dialog in the nest beside preview P for the evidence. Commit: `celestina-maintenance: Add the modal layer of celestina-app`. Then the unit's closing steps.

---

## Later units (not planned here)

Each opens with its first consumer and its own short design, as the spec's §7 lists: `LIST` (Hematita), `DND` (Selenita, Siderita), `VIDEO` (Magnetita), `EDITOR` (Grafita), `IMAGES` (Fluorita), `FOREIGN` (Siderita), `DIALOG` (Calcita or Grafita), `A11Y`, and `MOVE`, the toolkit's move to its own registered project, which ADR 0015 makes the destination.

## Models (a heuristic estimate, for the author to approve)

| Unit · chunk | Model | Reasoning | Why |
|---|---|---|---|
| S · spike | Fable 5.2 | high | unknowns in GL interop with libmpv, where `unsafe` may go, and compositor behaviour |
| D · documents | Sonnet 5.5 | medium | mechanical, but touches sensitive documents and the ledger rules |
| W1.1 · geometry | Sonnet 5.5 | medium | pure functions with given tests |
| W1.2 · window role | Fable 5.2 | high | protocol state machine inside the runtime the shell and greeter share |
| W1.3 · example and nest | Sonnet 5.5 | medium | follows the greeter's host and the nest recipe |
| W1.R · final review | Opus 5.5 | high | different from the implementer |
| W2.1–W2.3 | Opus 5.5 | high | protocol work on the pattern W1 set; a blocking pipe is the trap |
| W2.R · final review | Fable 5.2 | high | different from the implementer |
| A1.1–A1.2 · contract and host | Opus 5.5 | high | the API every app will build on |
| A1.3 · scroll | Sonnet 5.5 | medium | given interface and tests |
| A1.4 · gallery and smoke phase | Sonnet 5.5 | medium | follows existing phases; sensitive path, so the session reads the diff closely |
| A1.R · final review | Fable 5.2 | high | different from the implementer; sets the API |
| A2.1–A2.7 · controls | Sonnet 5.5 | medium | ports with a source, a signature and named tests |
| A2.8 · comparison | Sonnet 5.5 | medium | captures and a list |
| A2.R · final review | Opus 5.5 | high | different from the implementer |
| A3.1–A3.2 · menu and modal | Opus 5.5 | medium | focus and popup lifetimes |
| A3.R · final review | Fable 5.2 | high | different from the implementer |

Haiku 5.5 has no chunk: nothing here is purely mechanical once the ledger and evidence rules are counted.

## Execution sessions

Each is a fresh session opened from a card the author confirms, named as below, with a brief that points here. Chunks run as subagents; the session reads every diff and runs no reviewer per chunk.

| Session | Units | Starts when |
|---|---|---|
| `"Base apps · spike de vídeo y arrastrar"` | S | now |
| `"Base apps · documentos y ADR 0015"` | D | this plan is approved |
| `"Base apps · ventanas en celestina-wayland"` | W1, then W2 stacked on it | D landed; a compile slot is free |
| `"Cuprita · preview de pantallas"` | P | IDN-2's values are settled |
| `"Base apps · celestina-app"` | A1, A2, A3, each stacked on the last | W2 landed, IDN-2 landed, P approved |
