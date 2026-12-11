# App base: windows for the suite's apps on the shell's toolkit — design

- **Date:** 2026-12-06
- **Status:** approved by the author on 2026-12-06
- **Decision record:** [ADR 0015](../../decisions/0015-app-windows-on-the-shell-toolkit.md)
- **Inputs (settled, not reopened here):**
  the apps study of 2026-10-16 with its addendum,
  the PDF spike report of 2026-10-16,
  the editor spike report of 2026-10-16,
  the kick-off note of 2026-12-06 (kept outside the repository, like the study and the reports).
- **Repository:** this repository, `main` at 1.78.0.

Everything below about today's code was read on 2026-12-06 by two read-only
inventories (searches and excerpts, nothing compiled). A builder checks each
cited fact against the checkout before relying on it.

## 1. Intent

The suite drops Qt by rewriting its eight apps in Rust on the stack the shell
already uses (smithay-client-toolkit, femtovg, cosmic-text, taffy). The reason
is direction, not a defect: one visual stack in one language, no Qt, ICU or
glib on the machine, and no C++ seams. The toolkit choice is settled by the
study and is not discussed again.

This design covers the **base**: what the toolkit must gain so that a normal
app window can exist, and the order in which it gains the rest. The first app
on it is Cuprita, the settings and personalization app.

## 2. Goals, non-goals, anti-goals

**Goals**

- A Rust app can open an `xdg_toplevel` window, paint it with the shell's
  painter, take keyboard, pointer and IME input, open menus, show a modal
  layer, scroll, and copy and cut text.
- The controls Cuprita uses exist as Rust views that read the same tokens the
  shell reads.
- Every later capability (virtual lists, drag and drop, video, multi-line
  editor, async images) has a named unit and a named first consumer, and is
  built when that consumer starts.
- The shell, the greeter and the session lock keep working unchanged.

**Non-goals**

- Rewriting any app. Cuprita in Rust is the next program, with its own
  previews and plan.
- Tokens, colours, typography or any style value: the identity session owns
  them. This base reads tokens and asks that session for any new one.
- Unifying the shell's own buttons, switches and menus with the app controls.
- Client-side window decorations, compositors other than niri, touch input.
- Accessibility through AT-SPI. It is a later phase of its own (accesskit),
  as the shell decided for itself. See the consequence in §9.

**Anti-goals** (failures even if the code works)

- A toolkit that grows capabilities no app uses yet.
- A second copy of the three toolkit crates.
- A change that makes the shell slower, changes its look, or weakens the
  session lock's build profile.
- A Qt app removed before its Rust version passed its validation rows.

## 3. Constraints

- Root `AGENTS.md` and the shell's local contract apply in full: English
  repository text, Spanish product copy, no `unwrap`/`expect`/`panic!` in
  production, typed errors, every dependency justified in its manifest.
- `unsafe` lives only in `celestina-wayland/src/egl.rs` (and the lock
  verifier's PAM module). This base adds no `unsafe`. The video unit may need
  one more site; the spike decides where and the ADR is amended then.
- One process, one `calloop` loop, blocking work on named worker threads, no
  async executor (shell ADR 0009).
- femtovg stays behind `Painter`; no femtovg or glow type appears in a public
  API (shell ADR 0004).
- Session builds: `cargo` with 3 jobs, at most two sessions compiling at once
  across the whole machine, the identity session included.
- Never run a shell binary against the live session. Window tests run in a
  nested niri.
- Landings and pushes need the author's direct word; a session never runs
  `land-unit.py` itself.

## 4. What exists today

| Piece | State today | Gap for apps |
|---|---|---|
| `celestina-wayland` surfaces | `Role { Layer, Popup }`; `RuntimeCtl::create_layer_surface` is the only constructor | no `xdg_toplevel` at all |
| Globals | `zwlr_layer_shell_v1`, `wp_viewporter`, `wp_fractional_scale_manager_v1` are mandatory at start | an app must start without layer-shell being used |
| `xdg_wm_base` | bound by hand in `popup.rs` (`WmBase`), on purpose without sctk's `XdgShell`; optional today (without it popups are off, `NoWmBase`) | the window role must share that one binding, and `create_window` requires it |
| Popups | parent is a layer surface or a live popup (`Parent { Layer, Popup }`) | parent must also be a window |
| EGL | one shared GLES 3 context per process, one `EglWindow` per surface, the runtime makes it current before each frame | none |
| Loop | `run<S: Shell>`; `Shell::{output, frame, input, message}`, one `frame` for every layer surface; a popup is a separate `PopupShell` object | reusable; `Surface` assumes an output today (`surface.rs`, `SurfaceCtl::output_name`), which a window does not have until it enters one |
| Clipboard | paste of `text/plain;charset=utf-8` only, bounded (64 KiB, 2 s) | no copy, no cut |
| Drag and drop | offers are refused on purpose | later unit |
| Blur | `ext_background_effect_v1` per `wl_surface`, with a region cache | to be confirmed on a toplevel under niri |
| `celestina-paint` | `Painter` with fills, gradients, paths, glyphs, icons, pictures, clips, `blurred`, `layer` | no external texture; later unit (video) |
| `celestina-ui` | `Tree`, keyed reconciliation, `Animated`, `Interaction`, one-line `Field`, `SecretField`, `Slider`, `Scroll` state (vertical, not a node) | no copy/cut in `Field`; no controls |
| Controls | button, switch, menus live inside the shell binary, tied to capsules and glass | apps need their own, ported from `celestina-style` |
| Consumers | `celestina` (all three), `celestina-greeter` (all three), `celestina-lock` (`celestina-wayland` without `gl`) | must not regress |

Cuprita today (Qt, 1.1.0): one window 880×640 (minimum 560×420), a strip of
four sections, pages that scroll, short lists, switches, sliders, buttons,
icon buttons, one password field, one PIN field, glass context menus, two
modal dialogs painted inside the window, a notice pill. It uses no drag and
drop, no clipboard, no multi-line editor, no long lists, and no images beyond
icons. Its domain crate `cuprita-core` has no Qt, is blocking with worker
threads and change callbacks, and the shell already consumes it.

## 5. Approaches

### How much to build before the first app

- **A. Everything first.** All seven capabilities before Cuprita: 18 000 to
  27 000 lines by the study's heuristic with no app using them; the editor
  and list APIs would be fixed blind.
- **B. By consumer (chosen by the author, 2026-12-06).** Before Cuprita only
  what Cuprita needs. Every other capability is planned now and built with
  its first app. Chosen because the repository asks for a real consumer
  before a piece is shared, and because Cuprita proves windows and controls
  early.

### Where the code lives

- **1. Widen in place (chosen by the author, 2026-12-06).** The three crates
  stay in `celestina/crates/` under the shell project; a new sibling crate
  holds what belongs to apps. Chosen because the identity session works on
  `celestina-paint` in parallel and a move would collide with it.
- **2. Own project for the toolkit.** The crates move to a neutral registered
  project that the shell and the apps consume. Cleaner ownership. **The
  author's ruling: option 2 is the destination.** Option 1 is the route that
  lets two sessions work in parallel now; the move is a planned unit (§8,
  `MOVE`), not a maybe.
- **Rejected: a copy of the crates for apps.** Two diverging stacks, against
  the one-owner rule and against the reason for the whole program.

## 6. Design of the first phase (what Cuprita needs)

### 6.1 `celestina-wayland`: the window role

- `Role` gains `Window`. `RuntimeCtl::create_window(WindowSpec)` returns a
  `SurfaceId`. `WindowSpec` carries `app_id`, `title`, initial size, minimum
  size and optional maximum size.
- The window is an `xdg_toplevel` on the **existing** `WmBase` binding. There
  is exactly one `xdg_wm_base` binding in the process. Whether to drive the
  toplevel by hand, as the popup does, or to adopt sctk's `XdgShell` for both
  is the builder's choice after reading `popup.rs`; the constraint is the
  single binding and no behaviour change for popups on layer surfaces.
- `create_window` fails with the existing `NoWmBase` error when the
  compositor has no `xdg_wm_base`.
- A window has no output until the compositor says which it entered; the
  internal `Surface` stops assuming one, and the scale comes from
  fractional-scale as it does today.
- The runtime handles `configure` (size, and the states activated, maximized,
  fullscreen and tiled) and acks it before the first frame. A zero size in
  the configure means the app's initial size. Frame pacing, fractional scale
  and the viewport are the ones layer surfaces already use.
- `InputEvent` gains `CloseRequested` (the compositor asked to close) and
  `WindowState` (the states changed). The app decides what a close does.
- `SurfaceCtl` gains the window calls: `set_title`, `set_size_limits`,
  `request_activation`. The layer-only calls (`set_exclusive_zone`,
  `set_layer_size`, `set_keyboard_interactivity`) do nothing on a window and
  say so in their documentation; they do not panic.
- Decorations: the runtime asks for server-side decorations through
  `xdg-decoration` when the global exists. niri draws no title bar, so the
  window paints none. No client-side decoration.
- `zwlr_layer_shell_v1` stops being mandatory at start. It becomes mandatory
  at the first `create_layer_surface`, which then fails with the same
  `MissingGlobal` error. The shell's behaviour does not change.
- Popups accept a window as parent: `Parent { Layer, Popup, Window }`.
- Blur: `set_blur_region` works on a window through the same
  `ext_background_effect_v1` path. To confirm in the nest; if niri does not
  blur behind a toplevel region, the unit records it and the window paints
  its opaque fallback.
- Activation: `request_activation` uses `xdg-activation` with the serial of
  the last input when there is one. An activation that comes from D-Bus
  (`Activate()` from a second launch) has no serial; what niri does then is
  measured in the nest and recorded, not assumed. The base builds no D-Bus
  service: the example triggers the call from a timer to stand for it, and
  the single-instance hand-off stays `celestina_core::activation`, wired by
  Cuprita.
- Clipboard write: `SurfaceCtl::set_clipboard_text(String)` offers
  `text/plain;charset=utf-8` and `text/plain` through a data source, bounded
  to the same 64 KiB as paste, with the serial of the key or button that
  caused it. Nothing else is offered in this phase.
- The lock profile (`default-features = false`) compiles none of this.
- Proof: unit tests of the configure and close state machine without a
  compositor, an `examples/window.rs` that opens a window and exits after N
  frames, and a nested-niri run of that example that checks through niri's
  IPC that the window exists with its `app_id` and title.

### 6.2 `celestina-ui`: only what composition cannot do

- Qt's text field copies and cuts, so a field that cannot would be a step
  back for every app even though no Cuprita screen depends on it; that is
  why this is in the first phase.
- The window host of `celestina-app` handles Ctrl+C and Ctrl+X itself, before
  the tree sees the key: it reads the focused field's selected text, offers
  it to the clipboard and, for a cut, deletes the selection with the edit the
  field already has. `celestina-ui` gains at most an accessor for the
  selected text. The shell's own fields do not change: giving them copy and
  cut would be a change of the shell's behaviour, which this base does not
  make. `SecretField` never copies or cuts.
- Anything else an app control needs is first tried as composition in the new
  crate. A change to `celestina-ui` is allowed only when composition cannot
  express it, and the unit's evidence says why.
- The shell-flavoured parts (`Plate`, `Held`, `Waves`, `Marquee`, glassless)
  stay where they are. They move or split at the `MOVE` unit, not now.

### 6.3 New crate `celestina-app`

Lives in `celestina/crates/celestina-app`, a member of the shell's workspace.
It depends on the three toolkit crates and on `celestina-settings`; nothing in
the shell depends on it. It holds no product copy: every label comes from the
app.

**Host**

- `AppWindow`: owns one window's `Tree` and `Interaction`, lays out and paints
  on `frame`, routes input, keeps focus, and runs the modal layer and the open
  menu. It follows `appearance.toml` through `celestina_settings::follow`
  (text scale and reduced motion) and repaints when it changes.
- The app supplies a state type, a `view(&State) -> View` function and a
  handler for its own messages. Workers send messages through the runtime's
  `Sender`, as shell providers do.
- One `Painter` per process, shared by the app's windows.
- Window background: the suite's backdrop over the compositor's blur, with
  the opaque fallback when blur is not available. Uses existing tokens only.
- Keyboard: Tab order and the focus ring from `celestina-ui`; app shortcuts as
  a small table (keysym plus modifiers to message).

**Scroll**

- A scroll area built from `Scroll`, a clip and a ported scroll bar, with the
  wheel follower the style's `CelestinaWheelScroll` has today. It scrolls the
  page, not a virtual list.

**Controls** (ported from `celestina-style`'s QML; these already have several
consumers, so the port moves a shared owner and does not invent one)

| Control | Source in `celestina-style` |
|---|---|
| Button (filled, ghost) | `CelestinaButton.qml` |
| Icon button | `CelestinaIconButton.qml` |
| Switch | `CelestinaSwitch.qml` |
| Slider (wraps `celestina_ui::Slider`) | `CelestinaSlider.qml` |
| Text field (wraps `Field`) | `CelestinaTextField.qml` |
| Segmented control | `CelestinaSegmentedControl.qml` |
| Section label, surface, card | `CelestinaSectionLabel.qml`, `CelestinaSurface.qml`, `GlassCard.qml` |
| Row highlight, focus ring | `CelestinaRowHighlight.qml`, `CelestinaFocusRing.qml` |
| Scroll bar | `CelestinaScrollBar.qml` |
| Spinner | Cuprita's `Spinner.qml` (promoted: Hematita and Siderita have the same) |

Each control is a function that returns a `View` plus, where needed, a small
state struct. Colours, type and motion come from `Theme`. Control anatomy
that `tokens.toml` already has but `Theme` does not expose (control heights,
switch track and thumb, button padding, menu width and padding) is read
straight from `celestina-tokens`' generated constants, so the base does not
edit `celestina-paint/src/theme.rs`, which the identity session is changing.
A value `tokens.toml` lacks is requested from the identity session; it is
never hard-coded. Each has tests on `Tree` without GL: layout, hover, press, focus,
keyboard activation, disabled, and reduced motion.

Cuprita's own pieces (network row, device row, signal bars, notice pill,
scale choice) stay in Cuprita.

**Menu**

- A context menu is a real `xdg_popup` (a `PopupShell`), placed beside its
  anchor, with normal, choice and current items, arrow keys, Enter, Escape
  and type-ahead off. The Qt menu is drawn inside the scene with a blurred
  snapshot; the Rust menu uses the compositor's blur like the shell's menus.
  That is a visible difference and goes through the preview rule in Cuprita's
  program.

**Modal layer**

- An overlay inside the window: it dims and blurs what is under it with
  `Painter::blurred`, traps focus, restores it on close, and closes on
  Escape. The card on top is the glass card.

**Gallery**

- `examples/gallery.rs`: one window that shows every control in every state
  over fake data, with `--exit-after`. It is the automated consumer until
  Cuprita exists, and the place where a control is compared by eye with the
  Qt gallery of `celestina-style`.

### 6.4 Visible work, the preview rule and the identity session

- The identity program (`2026-12-06-suite-identity-design.md`) changes the
  token base and the Qt style components in its unit IDN-2 (window and
  floating surfaces, secondary text, hover fills). The app crate's visible
  units (backdrop, controls, menu, modal) start after IDN-2 has landed, so
  nothing is ported twice. The Wayland units do not depend on it.
- IDN-4 and IDN-6 edit `celestina-ui/src/highlight.rs`. The base does not
  edit that file.
- Ported controls reproduce the look `celestina-style` has after IDN-2. Their
  proof is evidence: gallery screenshots from a nested niri beside the Qt
  gallery (`celestina-style/gallery/Gallery.qml`), at scale 1 and 1.5, the
  one dark scheme.
- The window backdrop, the context menu and the modal layer are new looks in
  this stack (the menu uses the compositor's blur, not a blurred snapshot).
  The root contract's preview rule applies to them: their code does not start
  until the author approved a faithful preview. That preview is Cuprita's
  (its screens with a menu open and a dialog open), produced while the
  Wayland units are built. It needs no compiling.

## 7. Later capabilities, each with its consumer

None of these is built in the first phase. Each opens when its app starts,
with its own short design.

| Unit | Capability | First consumer | Known inputs |
|---|---|---|---|
| `LIST` | virtual list and grid: visible window over the keyed tree | Hematita | study §3.2 |
| `DND` | drag source and drop target for `text/uri-list`, drag icon surface; clipboard with `text/uri-list` and `x-special/gnome-copied-files` | Selenita (source), Siderita | spike report; the drop rule of suite ADR 0012 (`docs/decisions/0012-suite-conventions.md`) |
| `VIDEO` | libmpv picture inside a window | Magnetita | spike report; may add one `unsafe` site |
| `EDITOR` | multi-line editor on `cosmic_text::Editor` with the suite's own highlighter over syntect | Grafita | editor spike: design A, host rules, giant-line policy |
| `IMAGES` | async decode on a worker, texture cache, EXIF orientation | Fluorita | study §3.2 |
| `FOREIGN` | `xdg_foreign_unstable_v2` | Siderita's portal | study §3.1 |
| `DIALOG` | file dialog through the portal (`ashpd`) | Calcita or Grafita | study §3.1 |
| `A11Y` | accesskit over the tree | every app | after the tree API is stable |
| `MOVE` | the toolkit crates leave the shell project for their own registered project (approach 2) | all | when two or three apps run on the base and the identity session is not editing `celestina-paint` |

## 8. Order of work

At most two sessions compile at once on the machine, the identity sessions
included, so the order is a queue and not a fan.

1. **Spike** (throwaway): libmpv and drag and drop in a window it builds for
   itself on a branch that never lands. It goes first because it also shows
   how an `xdg_toplevel` behaves under niri (configure, blur, activation),
   which the window unit then builds on. Its report feeds `VIDEO`, `DND` and
   the ADR's `unsafe` clause.
2. **Documents**: the ADR, the architecture table's new rows (in
   `docs/standards/architecture.md` and the copy in the root `AGENTS.md`),
   this design and the plan, as one suite unit opened and closed in its
   commit, the way `GRT-1` and `DEV-4` did. The study and the spike reports
   stay outside the repository and are cited by name and date.
3. Window role in `celestina-wayland`.
4. Popups on windows, activation, clipboard write.
5. (Copy and cut are part of step 7's window host; see §6.2.)
6. **Cuprita's preview** (no code): its screens, a menu open, a dialog open,
   on the tokens IDN-2 leaves. It may run beside 3 to 5.
7. `celestina-app`: host, scroll, backdrop and gallery skeleton, **with** its
   smoke phase under `celestina/scripts/smoke/` in the same unit, because the
   architecture guard (`scripts/check-smoke-paths.py`) refuses a zone under
   `celestina/crates` that no phase claims. That makes this unit's landing a
   critical-tier one.
8. Controls.
9. Menu and modal layer.
10. Final review.

Steps 7 to 9 wait for IDN-2 and for the approval of step 6.

After the base: Cuprita in Rust, as its own program. The Qt Cuprita stays
installed until the Rust one passes `VAL-C` to `VAL-F`.

## 9. Consequences the author should see

- **Accessibility drops until `A11Y`.** Qt Cuprita exposes roles to screen
  readers; the Rust one will not until accesskit is wired. Keyboard reach is
  kept from the start. The shell made the same trade.
- **Every toolkit change is a shell commit** while approach 1 lasts, and the
  landing verifies the shell again. Units are of kind `maintenance` because
  the shell's behaviour does not change, so its version does not move.
- **Two sets of controls** (the shell's and the apps') until `MOVE` or a unit
  after it unifies them.
- **The menu looks slightly different** from the Qt one (compositor blur
  instead of a blurred snapshot).

## 10. Calls made by the designer (the author may overrule any)

- The new crate is named `celestina-app`.
- The base's units are rows of the shell's standing plan `CEL-TRACKS`
  (`CEL-I-057` onwards), because that is the shell's one active plan and the
  crates are under the shell's commit roots. They are larger than the track's
  usual entry; the plan says so.
- The decision is a suite ADR (`docs/decisions/0015`), because it binds every
  app; it supersedes the scope clause of the shell's ADR 0001 and of the
  shell design's §9.
- Recommended kind for the base's units: `maintenance`, because nothing the
  shell does changes; the versioning contract leaves the kind to the author
  at each landing, and `milestone` would move the shell's version once per
  unit.
- The spike goes first and builds its own window.
- Cuprita's preview is pulled forward, before the app crate's visible units.
- Control anatomy is read from `celestina-tokens`, not through new `Theme`
  fields.
- Spinner is promoted to the shared crate now; everything else Cuprita-local
  stays local.
- No preview for the ported controls (gallery screenshots as evidence); a
  preview for backdrop, menu and modal.

## 11. Left to the builder

- Hand-driven `xdg_toplevel` or sctk's `XdgShell`, under the one-binding rule.
- The exact shape of `AppWindow`'s trait and of each control's state.
- Whether scroll needs a node kind in `celestina-ui` or composes.
- Test layout inside the new crate.

## Amendment 1 (2026-12-10)

The author approved Cuprita's preview on 2026-12-10, with its seven
decisions. A throwaway prototype in a nested niri then checked the glass, the
popup and the modal blur. The sections above stay as approved on 2026-12-06;
where this amendment disagrees with them, it rules. The screenshots and their
record are in
[the preview's evidence](../../evidence/2026-12-10-cuprita-preview.md), and
[the plan](../plans/2026-12-06-app-base-plan.md), revision 1, carries the
units.

### The seven decisions

1. Cuprita navigates from a side list 208 px wide, which becomes a 56 px
   column of icons when the window is narrower than 720 px. A fixed top bar
   carries the section's name and its status line.
2. The controls are the new ones of the identity direction's §5.5, as the
   preview draws them. The Qt look is dropped.
3. The window paints the `hairlineWindow` edge over its backdrop.
4. A menu opens under its anchor with the right edges aligned.
5. A dialog is 360 px wide over a scrim and a blur that cover the whole
   window, the navigation included.
6. Content sits in a centred column at most 720 px wide.
7. A throwaway prototype in a nested niri comes before A1. The author's
   workspace keeps its captures and notes; four detail captures are in the
   evidence.

### What changes in this design

- **§6.3, controls.** The table of ports from `celestina-style` no longer
  applies. Unit A2 builds the controls of the identity direction's §5.5:
  capsule button, icon button, icon toggle, check capsule, filled slider with
  its mute glyph, field with a focus line, select trigger, segmented control,
  section label, card, row and spinner. The preview's controls board is their
  reference. The identity program named these controls a non-goal and left
  them to this base.
- **§6.3, tokens.** The new controls, the menu, the dialog and the notice need
  tokens that `tokens.toml` lacks. The identity program adds them in a unit of
  its own, which the plan calls T; A2 and A3 wait for it.
- **§6.3, `Theme`.** `celestina-paint` has no role for `compositorGlassTint`
  or `hairlineWindow`. Unit A1 adds those two roles to
  `celestina-paint/src/theme.rs` and changes nothing else in that file. This
  replaces the sentence that kept the base out of `theme.rs`, and the matching
  call in §10.
- **§6.3, backdrop.** The window fills itself with `compositorGlassTint` over
  the compositor's blur and strokes a 1 px `hairlineWindow` edge, inset
  0.5 px at radius 13.5. The app paints a rectangle and niri clips the corner.
- **§6.3, menu.** The menu hangs under its anchor, right-aligned, and may
  leave the window. Its popup is the size of the menu and has no drop shadow.
- **§6.3, modal layer.** The scrim and the blur cover the whole window. The
  backdrop stays outside the blurred layer, so the window's rim keeps its
  tone.
- **§6.3, notice.** Unit A3 adds a notice: a floating capsule with an icon
  over the window's lower edge.
- **§6.4, proof.** The comparison with the Qt gallery of `celestina-style` is
  replaced by a comparison with the preview: gallery captures from a nested
  niri beside the matching boards, at output scales 1 and 1.5. The last call
  of §10, which gave the ported controls no preview, lapses with the port.

### What stays in Cuprita

Three pieces have one consumer, so Cuprita's own plan builds them from this
base's row, card and scroll area: the side navigation with its icon mode, the
top bar with a title and a status line, and the centred content column. They
move here when a second app proves the same semantics.

### What the prototype measured

- The window is nearly solid: a 90 % tint leaves faint blotches of the
  wallpaper.
- niri blurs behind an `xdg_popup` of a window when the popup sends its blur
  region. No window rule is needed.
- niri applies its edge adjustment to the popup's whole surface.
- `Painter::blurred` at sigma 12 blurs more than the preview's dialog and
  costs 0.5 to 0.6 ms of CPU per frame. Nobody measured the GPU cost.
- The 1 px hairline holds at output scales 1 and 1.5.
