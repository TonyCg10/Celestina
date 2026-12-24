# Icon labels: design

Status: approved by the author on 2026-12-14. Size: a project of one delivery (base, Cuprita and Hematita together).
Inputs: `celestina-style/DESIGN.md` §6.2 (the `Tooltip` row this design replaces), the app base design
(`docs/superpowers/specs/2026-12-06-app-base-design.md` and its amendment 1), the Cuprita and Hematita Rust designs
(`2026-12-11-cuprita-rust-design.md`, `2026-12-13-hematita-rust-design.md`), and `celestina/crates/celestina-app` as it
stands at `f251af31`.

Approved look: variant A of the preview the author approved on 2026-12-14
(https://claude.ai/artifact/S4uo3qhdP58jHrtJbqRFTM; its page and sources are outside the repository, not linked). Its
screenshots are in [`docs/evidence/2026-12-14-icon-labels-preview/`](../../evidence/2026-12-14-icon-labels-preview/),
recorded in [the preview evidence](../../evidence/2026-12-14-icon-labels-preview.md).

## 1. Intent

A control that is only an icon does not say what it does. Cuprita and Hematita in Rust have more than twenty such controls
(terminate and kill a process; start, stop and restart a service; connect, pair, forget; the storage actions) and
Selenita in Rust will add more: its approved window is icon-first. The author wants every icon-only control to show
its name when the pointer rests on it or the keyboard reaches it, before the number of apps grows further. The work
goes into the toolkit once and into the two apps that exist, in one delivery, so Selenita starts with it.

## 2. Goals, non-goals, anti-goals

Goals:

- Every icon-only control of an app window has a name, and shows it as a label under the control.
- A switched-off control says why it is off ("Matar el proceso · elige uno en la lista").
- A control with a key shows the key, muted.
- One string is both the visible label and the control's accessible name, so the future AT-SPI tree (unit A11Y) reads
  the same words.
- The toolkit makes the name a required argument: no new icon-only control can be written without one.

Non-goals:

- Labels on controls that show text (capsule buttons, rows, segmented labels with text, the expanded side list).
- Labels in the shell. Shell callers of the shared controls pass the name for the accessible tree only; the shell draws
  no label. The one exception, Selenita's recording capsule, is planned by the Selenita design, not here.
- Rich labels (two lines, pictures, links).

Anti-goals (a failure even if it works):

- A label that covers the control it names, or takes the pointer (it would stand between the pointer and the next
  control).
- A label that pops up while the pointer crosses a toolbar on its way elsewhere.
- A second string table: the label and the accessible name drifting apart.

## 3. Constraints

- `DESIGN.md` §6.2 says today that a tooltip is not part of the language. The delivery rewrites that row to the
  accepted specification below; the older specs that say "no tooltips" are history and stay as they are.
- No token change unless named here: every value below is an existing token or a named constant marked "token
  candidate".
- The shell uses the controls through `ControlSurface` (ADR 0016); the change of signatures reaches its three callers
  (`celestina/src/island/pages/rows.rs`, `celestina/src/island/view.rs`, `celestina/src/storage/view.rs`).
- Product copy is Spanish and lives in each app's `copy.rs`; the toolkit holds no product words.
- Disabled controls take no input today (`icon_button` adds `interactive()` only when enabled). A switched-off control
  must still answer the pointer's hover, and only that.

## 4. Approaches considered

The preview showed three ways to show the name, over real captures of Hematita and Cuprita:

- **A, a label under the control (chosen).** A small glass capsule 6 px under the control, flipped above when it does
  not fit, never over the control, never taking the pointer. The eye finds it next to the pointer and nothing moves.
- **B, the plate grows into a capsule.** The hover plate widens into a capsule holding the name. Nothing floats, but the
  capsule covers the neighbouring controls while it is open (in Cuprita it covers the battery percentage).
- **C, a fixed hint line.** The name is written in the header, where the count sits. Nothing is covered, but the eye
  has to leave the pointer, and the count disappears while a label is shown.

The author chose A with the recommendations of the preview's decision table: 500 ms of rest, switched-off controls
explain themselves, only icon-only controls, and in the shell only Selenita's recording capsule.

Where A is drawn was a second choice, made here (the author may change it):

- **An `xdg_popup` of the window, without a grab (chosen).** The same machinery and material as the menu (level 3 glass
  over the compositor's blur, `menu.rs`), so the label is real glass over the window, and the positioner flips and slides
  it at the output's edges.
- An overlay layer inside the window. No new surface, but the compositor cannot blur a window's own pixels, so the label
  would be an opaque plate; kept only as the fallback when the compositor cannot blur, as the menu does.

## 5. The design

### 5.1 What a label says

- The name of the action in the infinitive, short: `"Terminar el proceso"`, `"Reiniciar"`, `"Emparejar"`.
- A power switch says what pressing it will do: `"Apagar Bluetooth"`, `"Encender Wi-Fi"`. A filter switch names what it
  shows: `"Servicios del sistema"`, `"Carpetas vacías"`.
- The key, when the control has one, after a middle dot, in the muted floating text role: `"Capturar · Intro"`.
- When the control is switched off, the reason after a middle dot, muted: `"Matar el proceso · elige uno en la lista"`.
  A control that is off without a reason the person can act on shows its name alone.

### 5.2 Toolkit API (`celestina-app`)

- `controls::Label`: a name (`&'static str`), an optional key (`Option<&'static str>`) and an optional reason
  (`Option<&'static str>`), built by `Label::new(name)`, `.key(k)`, `.off_because(why)`. The reason shows only while
  the control is disabled. A dynamic name (a section title, a device) is allowed through `Label::owned(String)`.
- `icon_button(key, icon, label: Label, enabled, cx)`, `icon_toggle(key, glyph, label: Label, on, enabled, cx)`: the
  label is required. The shell passes `Label::new(...)` for its three calls; it serves as the accessible name only.
- `icon_switch(key, icon, label: Label, on, enabled, cx)`: new, a 32 px round control whose icon is the accent link role
  and whose plate is the selected surface while on. This is Hematita's local `toggle` (`hematita/src/services/mod.rs`,
  also used as `filter` in `storage/view.rs`) lifted into the toolkit, the second consumer being Selenita's copy and
  save switches. Hematita's helper is deleted in the same delivery.
- The side list's rail (both apps fold it under 720 px): each icon-only item carries its section title as its label.
- `celestina-ui`: a node gains `.label(text)` (the accessible name and the label text) and a hover-only mode for a
  disabled control: the hit test reports hover on it; press, focus and activation stay off, and a press or a scroll on
  it reaches the interactive node under it, as before. Exhaustive matches on the
  interaction state are updated, no wildcard.

### 5.3 When a label shows and goes (the host)

The window host (`host.rs`) watches the hovered and the focused key and owns the one label of the window:

- Pointer: the hovered node has a label and the pointer has rested `LABEL_DELAY` = 500 ms (token candidate) on it.
- Sweep: if a label was hidden less than `LABEL_GRACE` = 300 ms ago (token candidate), the next one shows at once.
- Keyboard: when focus moves by key (Tab, arrows) to a labelled node, its label shows at once.
- It goes at once, without motion, when the pointer leaves the node, a button is pressed anywhere, a key other than the
  focus keys is pressed, the window scrolls, the window loses focus, or a menu or modal opens.
- Appearing: opacity 0 to 1 over `motion.fast` (100 ms) with a 2 px settle downwards; under reduced motion it appears
  whole.
- At most one label per window. The label never receives the pointer (empty input region).

A control in a vertical column (a rail) marks its label `beside`: the popup sits to the right of the control, centred on
it vertically, with the same gap and delay.

### 5.4 Look and placement

- Height 26, padding 0 10, radius `radius.sm` (8). Material of level 3: `glassTint` over the compositor's blur inside the
  `hairlineFloating` hairline, as the menu; `glassTintStrong` without blur when the compositor cannot blur.
- Text `type.rowSecondary` (12) in the text role; key and reason in `textMutedFloating`, `type.caption` (11). Both scale
  with the text scale. One line; a name longer than 320 px (token candidate) is elided at the end.
- Placed `LABEL_GAP` = 6 px (token candidate) under the control, centred on it; flipped above when the output edge is
  closer; slid horizontally to stay on the output. The gap grows the anchor above and below, since a flip keeps the
  positioner's offset. The positioner is the menu's (flip and slide on both axes); flipping on x does nothing for a
  label centred under the control.

### 5.5 The two apps

Every icon-only control of `cuprita/` and `hematita/` gets its label, with the words in its `copy.rs`. The list the
plan carries (§ "Labels of Cuprita and Hematita") is the starting copy; the delivery's review reads it on screen.

## 6. Risks

- **Popup churn.** A popup per label could flicker when sweeping a toolbar. The sweep rule reuses the open popup and
  moves it (a new positioner and `reposition`) instead of destroying and creating one; a test counts the surfaces.
- **Hover on disabled nodes** changes the hit test the shell also uses. The shell sets the hover-only mode only through
  a switched-off `icon_button` (the network scan, the storage eject), and a press or a scroll there still reaches the
  node under it; the shell's input tests run in the delivery.
- **Copy length.** A long Spanish name in a narrow window; the 320 px cap and the slide keep it on screen.

## 7. Calls made in this design (the author may change them)

- The label is an `xdg_popup` of the window, not an overlay layer (§4).
- Near a window edge the label may extend past the window, within the output; the preview kept it inside the window.
- The rail of the side list counts as icon-only and gets labels.
- The shell's callers pass names but draw no label.

## 8. Left to the builder

- The exact names of the new `celestina-ui` items and where the label popup's code lives (beside `menu.rs`, sharing its
  material function rather than copying it).
- Whether the compositor blurs a popup without a grab as it blurs the menu; if not, the label uses the fallback plate,
  and the evidence says so.

Builder notes settled before the plan (calls made here): `celestina-wayland`'s `open_popup` grabs whenever it has a seat
and a serial (`popup.rs`), so the label needs a popup spec without a grab and with an empty input region
(`set_input_region(&[])` exists); `reposition` exists already. The glyph drawers `icon_toggle_glyph` and
`icon_toggle_glyph_in`, which the shell's bar pieces use, draw a glyph and no control: they take no label.
