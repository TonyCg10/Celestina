# App Base Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Rust application can open a normal window on the shell's toolkit, with the controls, menu and modal layer Cuprita needs.

**Architecture:** The three toolkit crates stay in `celestina/crates/` and are widened in place: `celestina-wayland` gains a window role beside layer and popup. A new sibling crate, `celestina-app`, holds the window host, scroll, the controls of the suite identity (the direction's §5.5), the context menu, the modal layer and the notice. Nothing in the shell depends on the new crate.

**Tech Stack:** Rust 1.97.1 (`celestina/rust-toolchain.toml`), smithay-client-toolkit 0.21.1, wayland-protocols 0.32.13, calloop 0.14.5, femtovg 0.27.0 behind `Painter`, cosmic-text 0.19.0, taffy 0.15.0. No new runtime, no async executor.

**Spec:** [the design](../specs/2026-12-06-app-base-design.md) (approved 2026-12-06, amendment 1 of 2026-12-10) and [ADR 0015](../../decisions/0015-app-windows-on-the-shell-toolkit.md). Executors read both.

**Revision 1, 2026-12-10:** units W1 and W2 are landed (`b7ebbab5`, `32260597`); the author approved Cuprita's preview, which changes units A1 to A3 and adds D2 and a wait on the identity program's unit T. "Revision 1" below says what changed.

**Repository:** this one. Read `AGENTS.md`, `celestina/AGENTS.md` and `docs/contracts/landing.md` before the first edit.

## Global Constraints

- Repository text is English; this base contains no product copy (labels come from the app).
- No new `unsafe`. No production `unwrap`, `expect` or `panic!`. Typed errors with `thiserror`, as `RuntimeError` does.
- One `xdg_wm_base` binding per process: the existing `WmBase` in `celestina-wayland/src/popup.rs`.
- No femtovg or glow type in a public API.
- One loop, worker threads, bounded channels (shell ADR 0009).
- The base does not edit `celestina-ui/src/highlight.rs` (the identity program edits it). In `celestina-paint/src/theme.rs` it adds the two roles A1 Task 2 names and nothing else. It adds no token and changes no token value: a missing token is a request to the author.
- No hard-coded colour, size, radius or duration: `Theme` or `celestina_tokens::generated`.
- The shell (`celestina`), `celestina-greeter` and the lock profile (`celestina-wayland` with `default-features = false`) build and behave as before every unit.
- `cargo` runs with 3 jobs; at most two sessions compile on the machine at once, the identity sessions included.
- Never run a shell or example binary against the live session: nested niri only, through `scripts/nest-run.sh` (it holds the host-wide nest lock).
- A session works in `scripts/worktree.sh open celestina <UNIT>`, never runs `land-unit.py`, and gives the author the landing command.
- Every dependency added to a manifest carries a comment that justifies it.

## Review Focus

1. A `configure` of 0×0, or smaller than the minimum size: the window takes its spec size, clamped to its limits. Test in W1 Task 1.
2. A compositor without `xdg_wm_base`, `xdg-decoration`, `xdg-activation` or `ext_background_effect_v1`: `create_window` fails with `NoWmBase` only for the first; the other three degrade without an error. Tests in W1 Task 2 and W2 Task 2.
3. The compositor asks the window to close while a menu popup or the modal layer is open: the app gets `CloseRequested` once and no pick; when the app destroys the window its popups close children first with no event, and nothing is painted on a dead surface. Tests in W2 Task 1 and A3 Task 1.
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
| P | none (no code) | Cuprita's preview: screens, a menu open, a dialog open; approved 2026-12-10 | — | IDN-2's token values |
| D2 | `suite` | This revision, amendment 1 of the design and the preview's screenshots in the repository | small | the author's approval of this revision |
| T | `suite` (the identity program's) | The tokens the new controls, the menu, the dialog and the notice need | — | the author passing the request to the identity program |
| A1 | `celestina` | `celestina-app`: host, scroll, backdrop with its hairline, gallery, smoke phase | large | D2 |
| A2 | `celestina` | The controls of the identity direction's §5.5 | large | A1, T |
| A3 | `celestina` | Context menu, modal layer and notice | large | A2 |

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
| `celestina/crates/celestina-paint/src/theme.rs` | A1 | the roles `compositor_glass_tint` and `hairline_window` |
| `docs/evidence/2026-12-10-cuprita-preview/` | D2 | the approved preview's screenshots and record |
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

## Revision 1 (2026-12-10): what changed and why

The author approved Cuprita's preview on 2026-12-10 (seven decisions) and a throwaway prototype in a nested niri checked the glass, the popup and the modal. The approved preview is the reference for A1 to A3 and for their reviews: screenshots under `docs/evidence/2026-12-10-cuprita-preview/` (unit D2 puts them there); the live page and the prototype's notes are the author's working copy outside the repository (`docs/planes/2026-12-10-cuprita-preview-artefactos/` beside this checkout).

- **A2 builds the new controls** of the identity direction's §5.5 (the look the preview shows), not a port of `celestina-style`'s QML controls. The identity program named those controls a non-goal and left them to this base.
- **The window has a hairline** (`hairlineWindow`) over the compositor tint (`compositorGlassTint`). `celestina-paint` has no role for either; A1 adds the two.
- **The menu is an `xdg_popup` that may leave the window**, under its anchor and right-aligned to it; the dialog is 360 wide over a scrim and a blur that cover the whole window, navigation included.
- **A notice** (floating material with an icon) joins A3.
- **New tokens are not this base's to add.** They are unit T, the identity program's; A2 and A3 wait for it. The request is `docs/planes/2026-12-10-app-base-token-request.md` beside this checkout.
- **Not in this base** (one consumer, so they stay in Cuprita until a second app proves the same semantics, as the root contract's reuse rule says): the side navigation with its icon mode, the top bar with a title and a status line, and the centred content column. Cuprita's own plan builds them from this base's `row`, `card` and scroll area.
- **Cuprita's Appearance section needs three things outside A1 to A3**, each for Cuprita's own design: images in an app window decoded on a worker (thumbnails; unit `IMAGES` opens early, with Cuprita as its first consumer), a folder chosen by a typed path until unit `DIALOG`, and one shared way to write `shell.json`, which only the shell writes today.

Facts the prototype measured, which executors rely on:

- The window is nearly solid: 90 % tint leaves faint blotches of the wallpaper. How much shows is the token's business, not the host's.
- niri blurs behind an `xdg_popup` of a window when the popup sends its blur region; no window rule is needed. W2's API is enough.
- niri applies its edge adjustment to the popup's whole surface. A surface larger than the menu (room for a shadow) slides before the menu touches the screen edge.
- `Painter::blurred` at sigma 12 is stronger than the preview's dialog; it costs 0.5 to 0.6 ms of CPU per frame. GPU cost is not measured.
- A 1 px hairline inset 0.5 px at radius 13.5 holds at output scales 1 and 1.5. niri clips the corner; the app paints a rectangle.

---

## Unit D2 — The revision in the repository

Docs only: a row of the suite's standing documents plan (`docs/plans/active/2026-11-25-cel-tracks-docs.md`, next free `CEL-TRACKS-DOCS-NN`), landed with `land-unit.py` like its neighbours.

- [ ] **Step 1:** `scripts/worktree.sh open suite <CEL-TRACKS-DOCS-NN>` and declare the row.
- [ ] **Step 2:** Replace `docs/superpowers/plans/2026-12-06-app-base-plan.md` with this revision (the author's working copy is byte for byte the file to land).
- [ ] **Step 3:** Add "Amendment 1 (2026-12-10)" at the end of `docs/superpowers/specs/2026-12-06-app-base-design.md`: the seven approved decisions, that §6.3's controls are the new ones of the identity direction's §5.5 and no longer a port, that §6.4's Qt-gallery comparison is replaced by a comparison with the preview, and the three pieces that stay in Cuprita. Do not rewrite the approved sections above it.
- [ ] **Step 4:** Copy into `docs/evidence/2026-12-10-cuprita-preview/` one screenshot per board of the preview page (window, navigation, backdrop, each screen, menu, dialog, controls and states, sizes) and the prototype's four detail captures, with a record from `docs/templates/evidence.md` that gives the approval date and the author's words. Interface text in a screenshot is an image; the record quotes Spanish copy only as a literal in a code span.
- [ ] **Step 5:** `bash scripts/check-architecture-contract.sh`; hand the author `python3 scripts/land-unit.py unit/suite/<CEL-TRACKS-DOCS-NN> --kind maintenance`.

---

## Unit T — Tokens (the identity program's, not this plan's)

This plan does not write it. A2 and A3 start when it has landed. It delivers, in `celestina-style/tokens.toml` and whatever the token generator feeds:

- the anatomy of the §5.5 controls: capsule button (32), icon button (32), icon toggle (34), check capsule (44 × 28), slider (28 at rest, 34 under the pointer, least fill 30), field (34, radius 10, focus line 2), and the segment's height (the preview shows 24; `segmentHeight` is 32 today);
- a menu row's radius, concentric with the menu (14); the dialog's width (360); the modal blur's sigma (to settle against the preview with a nest capture; 12 is too strong);
- how long a notice stays (the preview shows 4 s);
- a control hairline that reaches 3:1 against a card (the capsule at rest, the slider's channel and the field's edge give 1.5 to 2.1:1 today), and a danger label that reaches 4.5:1 on a control's fill.

Cuprita's own layout widths (side list 208 and 56, its 720 threshold, the 720 content column) are in the same request because Cuprita needs them, not this base.

---

## Unit A1 — `celestina-app`: host, scroll, backdrop, gallery

Starts when D2 has landed (IDN-2 and W2 are in `main` since 2026-12-10). Rebase on `origin/main` first.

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

`AppCx::activate` raises a window only when the window has held the keyboard before; a window that never had it is only marked urgent by niri (W2's evidence). An app that must come to the front when it is launched again needs an activation token from its launcher; that is Cuprita's design, not this unit.

- [ ] **Step 1:** Write the crate with the types above and `run` returning through a private host that does nothing yet; a test `window_options_carry_the_spec` that maps `WindowOptions` to `WindowSpec` (`options.window_spec()`), asserting `app_id`, `title`, `size`, `min_size`.
- [ ] **Step 2:** `cargo test -p celestina-app --locked` Expected: fails, then passes after the mapping exists.
- [ ] **Step 3:** Commit: `celestina-maintenance: Add the celestina-app crate with its App contract`.

### Task 2: The host

**Files:** Create `src/host.rs`, `src/appearance.rs`; test `tests/host.rs`. Modify `celestina/crates/celestina-paint/src/theme.rs` (two roles, see Backdrop).

The host implements `celestina_wayland::Shell`. It owns one `Tree`, one `Interaction` and one `Painter` (created on the first frame from `FrameCx::proc_address`, as the greeter does). Per frame: `App::view` → `Tree::apply` → `Tree::layout` → `Painter::begin` → backdrop → `Tree::paint` → `Painter::end`; it requests another frame while `Tree::is_animating()`. Input goes through `Interaction::pointer`/`key`; each `UiEvent` goes to `App::event`. It handles before `Interaction`: the shortcut table; Ctrl+C and Ctrl+X on a focused `Field` with a selection (copy the selected text with `set_clipboard_text`; for Ctrl+X then apply `EditOp::Backspace`, which deletes a selection) and never on a `SecretField`; `CloseRequested` → `App::close_requested`; `WindowState` → `ViewCx::activated`. `WindowState::tiled` is not read: niri keeps reporting it for a window toggled to floating. If `Field` has no accessor for the selected text, add `Field::selected_text(&self) -> Option<&str>` to `celestina-ui/src/field.rs` with one test in `celestina-ui/tests/field.rs`; that is the only change to `celestina-ui` this unit may make without recording a reason.

Appearance: `celestina_settings::follow` on a worker, as `celestina/src/app.rs` does for the shell; a change sends an internal message that updates `text_scale` and `reduced_motion` and redraws. Apply the text scale the way the shell applies it (read how `celestina/src` turns `TextScale` into the theme's type scale and do the same; do not invent a second mechanism). An unreadable file keeps the last good values.

Backdrop, as preview decision 3 and the prototype's notes: `set_blur_region(&[whole window])` when `FrameCx::blur_available`, the window filled with `compositorGlassTint`, then a 1 px `hairlineWindow` stroke inset 0.5 px at radius 13.5; the glass fallback tint with the same hairline when there is no blur. The app paints a rectangle; the compositor clips the corner. `Theme` has no role for either token: add `compositor_glass_tint` and `hairline_window` to `celestina-paint/src/theme.rs`, read from `celestina_tokens::generated` as their neighbours are, with the test the neighbours have. No other line of that file changes, and no token value changes; if the identity program has a unit open on that file, rebase on it rather than race it.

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
#[test] fn the_backdrop_is_the_fallback_tint_without_blur() {}
```

  The host takes its clipboard, quit and redraw effects through a small private trait so the tests record them without a compositor. The backdrop's choice of tint is a pure function of `blur_available`.
- [ ] **Step 2:** `cargo test -p celestina-app --locked` Expected: 9 fail.
- [ ] **Step 3:** Implement the host, the two theme roles and the appearance follower.
- [ ] **Step 4:** Same command. Expected: pass. `cargo test -p celestina-paint --locked` passes too.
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

The follower's constants and curve are the ones of `celestina-style/CelestinaWheelScroll.qml`; the bar's anatomy is `CelestinaScrollBar.qml`'s, in the material the preview's screens show. With `reduced_motion` the offset jumps. Focus moving to a child outside the viewport calls `scroll_to_show`. Compose from `Scroll`, a clipping `View` and a translated child; add a node kind to `celestina-ui` only if that cannot express it, and write the reason in the evidence.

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
- [ ] **Step 5:** In the nest, with the window rule `background-effect { xray false; blur true }` for `^org\.celestina\.`, capture the empty gallery at output scales 1 and 1.5 beside the preview's backdrop board (with hairline). They go in the evidence: the backdrop is a visible look and the preview is its reference.
- [ ] **Step 6:** Commit: `celestina-maintenance: Add the gallery of celestina-app and its smoke phase`. Then the unit's closing steps. `celestina/scripts/` is a sensitive path: tell the author this landing is critical-tier and runs the full smoke.

---

## Unit A2 — The controls

Starts when unit T has landed. The look is the identity direction's §5.5 as the preview's boards "Controles y estados" and "Movimiento" show it; those boards, not the QML controls of `celestina-style`, are the reference. One module per control under `celestina/crates/celestina-app/src/controls/`, one test file per control under `tests/controls/`. Each control is a function returning a `View`; events arrive at the app as `UiEvent::Click(key)` or `UiEvent::Activate(key)` unless said otherwise. Sizes come from `celestina_tokens::generated` (the tokens unit T added), colours and motion from `Theme`. A size the preview shows that has no token after T is a gap in T: stop and tell the author; never write the number.

**Produces** (`controls::` re-exported from `lib.rs`):

```rust
pub enum ButtonKind { Normal, Main, Cancel, Destructive }
/// A 32 px capsule.
pub fn button(key: Key, label: &str, kind: ButtonKind, enabled: bool, cx: &ViewCx<'_>) -> View;
/// A 32 px circle with a plate only under the pointer.
pub fn icon_button(key: Key, icon: &str, enabled: bool, cx: &ViewCx<'_>) -> View;
/// The glyphs the preview's screens use; a new one arrives with its consumer.
pub enum ToggleGlyph { Wifi, Bluetooth }
/// A bare 34 px icon whose glyph changes with motion; off is read from the glyph.
pub fn icon_toggle(key: Key, glyph: ToggleGlyph, on: bool, enabled: bool, cx: &ViewCx<'_>) -> View;
/// The toggle with no icon of its own: a 44 × 28 capsule that fills and draws a check.
pub fn check_capsule(key: Key, on: bool, enabled: bool, cx: &ViewCx<'_>) -> View;
pub struct SliderSpec<'a> {
    pub level: u8,
    pub max: u8,
    /// A thin mark inside the capsule (volume's 100 % of 150 %).
    pub mark: Option<u8>,
    /// The glyph inside the left end of the fill.
    pub glyph: Option<&'a str>,
    /// `Some` makes the glyph the mute toggle; `Some(true)` turns the fill grey.
    pub muted: Option<bool>,
}
/// Emits `UiEvent::SliderChanged(key, level)`, and `UiEvent::Click(slider_mute_key(&key))` for the glyph.
pub fn slider(key: Key, spec: &SliderSpec<'_>, enabled: bool, cx: &ViewCx<'_>) -> View;
pub fn slider_mute_key(key: &Key) -> Key;
/// A flat box; on focus a 2 px accent line fills its lower edge; an error keeps the line in danger and shows `error` below.
pub fn text_field(key: Key, field: FieldId, placeholder: &str, error: Option<&str>, cx: &ViewCx<'_>) -> View;
/// The trigger of a drop-down: the current value and an arrow. The app opens the menu (A3).
pub fn select(key: Key, value: &str, enabled: bool, cx: &ViewCx<'_>) -> View;
/// Emits `UiEvent::Click` with the key of option `i`, `segment_key(&key, i)`.
pub fn segmented(key: Key, options: &[&str], selected: usize, cx: &ViewCx<'_>) -> View;
pub fn segment_key(key: &Key, index: usize) -> Key;
pub fn section_label(text: &str, cx: &ViewCx<'_>) -> View;
/// A level 1 surface with its hairline.
pub fn card(children: Vec<View>, cx: &ViewCx<'_>) -> View;
/// A focusable, hoverable row with the style's highlight.
pub fn row(key: Key, children: Vec<View>, enabled: bool, cx: &ViewCx<'_>) -> View;
pub fn spinner(key: Key, cx: &ViewCx<'_>) -> View;
```

### Task 1: The glyph motion seam (decides how Tasks 3 and 4 are built)

`Painter::icon` draws a whole icon with one tint; nothing today moves the parts of a glyph. The icon toggles (Wi-Fi arcs rising from the inside out; Bluetooth struck through and dimmed), the slider's mute glyph and the check that draws itself need parts that move.

- [ ] **Step 1:** Read how the shell animates drawn shapes today (`celestina-paint/src/wave.rs`, the island's indicators under `celestina/src/island/`, `celestina-ui`'s zoom and rotation) and how the preview draws each glyph motion (its `src/style.css` and `src/app.js`).
- [ ] **Step 2:** Choose the smallest seam, in this order: (a) compose each glyph from the icon's parts as separate icon keys with their own opacity, offset and clip, animated by the `Tree`'s existing transitions; (b) a node kind in `celestina-app` that paints paths through the public `Painter` API. A change to `celestina-paint` or `celestina-ui` is the last resort and needs its reason in the evidence; neither may change how the shell looks.
- [ ] **Step 3:** If neither (a) nor (b) reproduces a motion of the preview, stop and show the author what the stack can do beside the preview; a simpler motion is a visible change and needs the author's word.
- [ ] **Step 4:** Record the choice in the evidence. No commit of its own.

| Task | Control | Notes |
|---|---|---|
| 2 | `button`, `icon_button` | four kinds; one `Main` per surface is the app's rule, not enforced here |
| 3 | `icon_toggle`, `check_capsule` | motion from Task 1 |
| 4 | `slider` | composed in `celestina-app`; `celestina_ui::Slider`'s own painting stays as the shell uses it |
| 5 | `text_field`, `select` | `text_field` wraps `celestina_ui::Field` |
| 6 | `segmented` | the preview's sizes board shows segments 24 px tall; `segmentHeight` is 32 today, so the height is unit T's to settle |
| 7 | `section_label`, `card`, `row` | |
| 8 | `spinner` | |

Tasks 2 to 8 follow the same five steps:

- [ ] **Step 1: Failing tests** on `Tree` without GL (`celestina_ui::testing`), named for the control, one per line that applies:
  - `<control>_has_the_token_size` — the laid-out rect equals the token's height (and width where the token fixes it), at text scales 1.0 and 1.3;
  - `<control>_reports_hover_and_press` — pointer over, press, release inside yields `Click`;
  - `<control>_is_reachable_and_activated_from_the_keyboard` — Tab focuses it, Enter or Space yields `Activate`; the focus ring is shown, outside the control;
  - `<control>_disabled_takes_no_input_and_no_focus`;
  - `<control>_does_not_animate_under_reduced_motion` — after a state change `Tree::is_animating()` is false;
  - control-specific: `the_slider_grows_under_the_pointer_and_shows_its_knob`; `the_slider_fill_never_gets_narrower_than_its_glyph`; `slider_arrow_keys_step_and_the_mark_sits_at_its_level`; `a_click_on_the_slider_glyph_asks_to_mute_and_moves_no_level`; `a_muted_slider_keeps_its_level`; `the_icon_toggle_shows_no_plate_at_rest`; `the_check_capsule_on_and_off_differ`; `text_field_shows_its_error_line_and_keeps_its_height_without_one`; `the_main_button_is_the_only_solid_accent_fill`; `segmented_arrow_keys_move_the_selection_and_wrap_is_off`; `a_long_button_label_is_cut_with_an_ellipsis`; `spinner_stands_still_under_reduced_motion`.
- [ ] **Step 2:** `cargo test -p celestina-app --locked <control>` Expected: fail.
- [ ] **Step 3:** Implement the control.
- [ ] **Step 4:** Same command; expected: pass. Add the control's section to the gallery with every state side by side (rest, hover, pressed, focus, disabled, and on and off or error where they apply).
- [ ] **Step 5:** Commit: `celestina-maintenance: Add the <control> of celestina-app`.

### Task 9: Compare with the preview

- [ ] **Step 1:** In one nest, at output scale 1 and then 1.5, capture the gallery section by section, and record each motion (toggles, check, slider under the pointer, field focus line) as frames. Save them under `celestina/docs/evidence/` with the unit's record, beside the matching boards of the preview.
- [ ] **Step 2:** List in the evidence every difference a person can see, with its cause. Fix what is a defect; show the author what the stack cannot match.
- [ ] **Step 3:** Check the contrast the preview's review failed: a control's edge against a card (3:1) and the destructive label on a control's fill (4.5:1), computed from the tokens T landed. A failure is T's to fix; record it and tell the author.
- [ ] **Step 4:** The unit's closing steps.

---

## Unit A3 — Context menu, modal layer and notice

Built to the preview's boards `"Menú contextual"` and `"Diálogo modal"`, which are the reference for the review. Starts when A2 has landed.

### Task 1: Context menu

**Files:** Create `src/menu.rs`; test `tests/menu.rs`; modify `src/app.rs`, `src/host.rs`.

**Produces:**

```rust
pub enum MenuItemKind { Action, Choice { current: bool }, Destructive }
pub struct MenuItem { pub label: String, pub kind: MenuItemKind, pub enabled: bool }

impl AppCx<'_> {
    /// Opens a menu under the node `anchor`, right-aligned to it; one menu at a time.
    pub fn open_menu(&mut self, anchor: Key, items: Vec<MenuItem>);
}
pub trait App {
    // …
    /// Item `index` of the menu opened on `anchor` was chosen.
    fn menu_picked(&mut self, anchor: Key, index: usize, cx: &mut AppCx<'_>) {}
}
```

The menu is a `PopupShell` opened with `SurfaceCtl::open_popup` on the window (`celestina/src/island/menu.rs` is the model for a `PopupShell` with its own `Tree`). Preview decision 4: under the anchor, right edges aligned; the compositor may flip or slide it, and it may leave the window. Material: `glassTint` over the compositor's blur, the `hairlineFloating` edge, rows with the menu-row radius of unit T; width and padding are the `menuWidth` and `menuPadding` tokens. The popup sends its blur region in slices that follow its radius (the shell's menus do) and its input region over the menu only.

The popup's surface is the size of the menu and carries no drop shadow. This is the designer's call for this revision, approved with it: the prototype showed the `floating` shadow almost invisible over a window, and a surface enlarged for it slides before the menu reaches the screen edge. If the captures of Step 5 make the author want the shadow back, it comes with `xdg_surface.set_window_geometry` in `celestina-wayland`, as a unit of its own.

Up and Down move over enabled items and stop at the ends; Enter and Space choose; Escape and a click outside close without a choice; focus returns to the anchor.

- [ ] **Step 1: Failing tests:** `arrow_keys_skip_disabled_items_and_stop_at_the_ends`, `enter_picks_and_closes`, `escape_closes_without_a_pick`, `the_current_choice_is_marked`, `the_menu_hangs_under_its_anchor_right_aligned`, `a_menu_closed_by_the_compositor_returns_focus_to_its_anchor`, `a_window_close_with_a_menu_open_delivers_no_pick`.
- [ ] **Step 2–4:** Run (fail), implement, run (pass): `cargo test -p celestina-app --locked menu`.
- [ ] **Step 5:** Add a menu to the gallery, opened by a `select` and by a shortcut; extend `appwindow.sh` to open it with the shortcut and close it with Escape. Capture it in the nest inside the window and leaving it, at scales 1 and 1.5, beside the preview. Commit: `celestina-maintenance: Add the context menu of celestina-app`.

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

Preview decision 5. While `modal` returns a view the host paints the window's backdrop as always, then the whole content (the app's navigation included) through `Painter::blurred` with the sigma token of unit T, then the `scrim` token over it, then the view centred in a floating card of the dialog's width token (360) with the `hairlineFloating` edge. The backdrop stays outside the blurred layer, so the window's rim does not lighten. Focus is trapped inside the modal; the node focused before it opened gets focus back when it closes; pointer input outside the card is swallowed. Under reduced motion the layer appears without a fade.

The content under a modal is repainted inside the blurred layer on every frame. That is accepted for a still dialog; the host requests no frame while nothing in the modal animates, and a test holds it to that.

- [ ] **Step 1: Failing tests:** `tab_cycles_inside_the_modal_only`, `focus_returns_to_the_opener_when_the_modal_closes`, `a_click_outside_the_card_reaches_nothing_below`, `escape_asks_the_app_to_dismiss`, `the_modal_appears_without_a_fade_under_reduced_motion`, `a_still_modal_asks_for_no_frame`, `the_dialog_has_the_token_width_and_never_exceeds_the_window`.
- [ ] **Step 2–4:** Run (fail), implement, run (pass): `cargo test -p celestina-app --locked modal`.
- [ ] **Step 5:** Add a dialog to the gallery (a text field, a `Cancel` and a `Main` button). Capture it in the nest over the three wallpapers of the prototype, at scales 1 and 1.5, beside the preview; with `--metrics`, record late frames with the dialog open, which is the GPU cost the prototype left unmeasured. Show the author the captures: the sigma is settled on them. Commit: `celestina-maintenance: Add the modal layer of celestina-app`.

### Task 3: Notice

**Files:** Create `src/notice.rs`; test `tests/notice.rs`; modify `src/app.rs`, `src/host.rs`.

**Produces:**

```rust
pub enum NoticeKind { Info, Error }
pub struct Notice { pub icon: &'static str, pub text: String, pub kind: NoticeKind }
impl AppCx<'_> {
    /// Shows a notice over the window's lower edge; a new one replaces the one showing.
    pub fn show_notice(&mut self, notice: Notice);
}
```

A floating-material capsule with an icon, as the preview's screens show it; an error is told by its icon and not by colour alone. It stays for the duration token of unit T and goes by itself; it takes no focus and no pointer input. An app that reports an error keeps it written where it happened too: the notice is not the only place.

- [ ] **Step 1: Failing tests:** `a_notice_goes_by_itself_after_its_time`, `a_new_notice_replaces_the_one_showing`, `a_notice_takes_no_focus_and_no_click`, `a_notice_appears_without_motion_under_reduced_motion`.
- [ ] **Step 2–4:** Run (fail), implement, run (pass): `cargo test -p celestina-app --locked notice`.
- [ ] **Step 5:** Add both kinds to the gallery; capture beside the preview. Commit: `celestina-maintenance: Add the notice of celestina-app`. Then the unit's closing steps.

---

## Later units (not planned here)

Each opens with its first consumer and its own short design, as the spec's §7 lists: `LIST` (Hematita), `DND` (Selenita, Siderita), `VIDEO` (Magnetita), `EDITOR` (Grafita), `IMAGES` (Cuprita's wallpaper thumbnails come before Fluorita, so Cuprita's design opens it), `FOREIGN` (Siderita), `DIALOG` (Calcita or Grafita), `A11Y`, and `MOVE`, the toolkit's move to its own registered project, which ADR 0015 makes the destination.

Before `VIDEO`, ADR 0015's point 7 is amended with the spike's finding: route A adds three `unsafe` blocks, all in `celestina-wayland/src/egl.rs`.

Cuprita itself has its own design and plan, written after A1: its side navigation, top bar and content column, its four sections, the activation token it needs from its launcher, and how it writes `shell.json`.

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
| D2 · revision documents | Sonnet 5.5 | medium | copies and one amendment; ledger and evidence rules |
| A1.1–A1.2 · contract and host | Opus 5.5 | high | the API every app will build on |
| A1.3 · scroll | Sonnet 5.5 | medium | given interface and tests |
| A1.4 · gallery and smoke phase | Sonnet 5.5 | medium | follows existing phases; sensitive path, so the session reads the diff closely |
| A1.R · final review | Fable 5.2 | high | different from the implementer; sets the API |
| A2.1 · glyph motion seam | Fable 5.2 | high | a design decision with no source to port; it fixes how three controls are built |
| A2.3–A2.4 · toggles and slider | Opus 5.5 | high | new anatomy and motion, built to a preview, not ported |
| A2.2, A2.5–A2.8 · the other controls | Sonnet 5.5 | medium | a signature, named tests and a board to match |
| A2.9 · comparison | Sonnet 5.5 | medium | captures and a list |
| A2.R · final review | Fable 5.2 | high | different from the implementers of the hard chunks |
| A3.1–A3.2 · menu and modal | Opus 5.5 | high | focus, popup lifetimes, regions and a blurred layer |
| A3.3 · notice | Sonnet 5.5 | medium | small, given interface and tests |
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
| `"Base apps · celestina-app (A1)"` | D2, then A1 | this revision is approved |
| `"Base apps · controles, menú y diálogo"` | A2, then A3 stacked on it | A1 and unit T landed |
