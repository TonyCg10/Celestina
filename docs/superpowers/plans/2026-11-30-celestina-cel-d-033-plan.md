# CEL-D-033 Keymap Dot Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** While a niri binding mode is active, show a blue dot at the bottom right of every output that morphs, under the pointer, into a menu of that mode's shortcuts.

**Architecture:** The niri stream worker publishes the fork's `BindingModeChanged`; the existing probe reads the configuration's binds; a new `keymap` module owns one overlay surface per output with a pure state machine, a pure content model and a painter-drawn card. Descriptions get one owner, shared with the overview's Shortcuts tab.

**Tech Stack:** Rust, `celestina-wayland` layer surfaces, `celestina-paint`, `celestina-ui` tree, `kdl`, POSIX shell smoke.

**Spec:** [the design](../specs/2026-11-30-celestina-keymap-dot-design.md). It holds every value, string and behaviour rule; read it whole. Approved preview: <https://claude.ai/artifact/F8kEAcronB8hrvcjfspK9M> (variant A). Its source is not in the repository.

## Global Constraints

- Worktree: `/home/toni/CODIGO/CELESTINA.worktrees/celestina-CEL-D-033`, branch `unit/celestina/CEL-D-033`. Paths below are relative to it. Session `CEL-D-032` works in a sibling worktree: do not touch `src/island/` or `src/sheet/`.
- Read the preflight documents first: `python3 scripts/agent-context.py celestina`.
- English everywhere; Spanish product text only as literals in `celestina/src/copy.rs`.
- No `unsafe`, no production `unwrap`/`expect`/`panic!`, no `#[allow]`, TODO or FIXME. Every module starts with a head comment and `#![forbid(unsafe_code)]` where its siblings do.
- Colours, radii, type and motion come from the theme tokens. No tooltip. Dark scheme only.
- Never run `celestina`, `celestina-lock` or `niri msg` against the live session; never edit `~/.config/niri/config.kdl`. Nests only: `env -i`, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, fake `wpctl`/`pactl`, a guard that aborts when `WAYLAND_DISPLAY`, `NIRI_SOCKET` or the bus are the host's, `timeout -k 60 2700`, never `pkill -f "niri -c"`. Nest compositor: `~/.local/lib/celestina/niri`. Reference scripts: `/home/toni/CODIGO/spikes/nest-kit-cel-d-031/`.
- One measuring run at a time on the host (`scripts/nest-run.sh` holds the lock).
- A session does not build production, bump a version, write an inventory or set the ledger row `done`. Landing and pushing need the author's direct permission.
- Checks, from `celestina/`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; for `celestina-rs/` the same three from its root; from the repository root `bash scripts/check-architecture-contract.sh`.
- Commits in the worktree are temporary: `celestina-maintenance: <imperative English>` (the hook refuses `-milestone` without a version change), ending with the session's attribution line.

## Review Focus

- A mode change while the card is open (`tools` to `zoom`): the card stays open, shows the new rows, and a configuration read of the old generation is ignored (Task 2).
- The niri stream drops during a mode: the dot leaves; nothing stays on screen (Tasks 1 and 2).
- A mode with more binds than fit, or a title of hundreds of characters: the card stays inside the surface, rows end in `"+N más"`, labels are elided (Task 2).
- The pointer leaves and returns within 150 ms, or already rests in the corner when the mode starts: no flicker, and it opens (Task 2).
- An output added or removed during a mode: the new one gets a dot, the removed one's surface is dropped (Task 2).

---

### Task 1: Mode event, bind arguments and descriptions

**Files:**
- Create: `celestina/src/providers/niri_mode.rs`, `celestina/src/keymap/mod.rs`, `celestina/src/keymap/describe.rs`
- Modify: `celestina/src/providers/{mod,niri,keybinds}.rs`, `celestina-rs/crates/celestina-shell/src/keybinds.rs`, `celestina/src/{lib,message,copy,app}.rs`, `celestina/src/overview/{state,mod}.rs`
- Test: in-module `#[cfg(test)]` of each file; `celestina-rs/crates/celestina-shell/tests/fixtures/niri-binds.kdl` if a case needs it

**Interfaces (produces):**
- `Bind { chord, title, action, program, args: Vec<String> }`; `pub const MAX_ARGS: usize = 4`. `args` are the action node's positional string arguments, the program included for `spawn`, each bounded to `MAX_LABEL_UNITS`.
- `BindGroup::enter` for a mode entered only from another mode: `"<parent enter>, <chord>"`, bounded to `MAX_CHORD_UNITS`.
- Probe wire: `WIRE_VERSION = 2`, key `"args"`, `MAX_PROBE_OUTPUT = 4 * 1024 * 1024`.
- `providers::niri_mode::parse_mode_event(line: &str) -> Option<Option<String>>`: outer `Some` for a well-formed `BindingModeChanged` line; the name is non-empty and at most `MAX_LABEL_UNITS` UTF-16 units; a missing field or wrong type is `None`.
- `StreamNews::Mode(Option<String>)` → `Message::NiriMode(Option<String>)`. `InFlight.mode: bool`; a session that ends after publishing `Some` publishes `Mode(None)`.
- `keybinds::spawn_load_with(path: Option<PathBuf>, sender: Sender<Message>, wrap: impl FnOnce(Keybinds) -> Message + Send + 'static) -> io::Result<Worker>`; `spawn_load_from` delegates to it.
- `keymap::describe::AppNames` (`Clone, Debug, Default, PartialEq`): `from_entries(&[DesktopEntry]) -> AppNames`, `name_of(&self, program: &str) -> Option<&str>`, `flatpak(&self, id: &str) -> Option<&str>`.
- `keymap::describe::bind_label(bind: &Bind, apps: &AppNames) -> String`, `mode_name(mode: &str) -> String`, `chord_label(chord: &str) -> String`.
- `OverviewState::set_app_names(&mut self, AppNames) -> bool`; `overview::state::bind_label` is removed.

- [ ] **Step 1: Failing parser tests** in `celestina-shell/src/keybinds.rs`:

```rust
#[test]
fn a_bind_keeps_its_positional_arguments_up_to_the_cap() {
    let groups = parse(r#"binds { A { spawn "flatpak" "run" "com.x.Y" "--z" "extra"; } B { set-column-width "-10%"; } }"#).expect("kdl");
    assert_eq!(groups[0].binds[0].args, ["flatpak", "run", "com.x.Y", "--z"]);
    assert_eq!(groups[0].binds[1].args, ["-10%"]);
}

#[test]
fn a_mode_entered_from_a_mode_names_the_chain() {
    let groups = parse(r#"
        binding-mode "tools" { Z { enter-binding-mode "zoom"; } }
        binding-mode "zoom" { Minus { magnify-out; } }
        binds { Mod+H { enter-binding-mode "tools"; } }
    "#).expect("kdl");
    assert_eq!(groups[1].enter.as_deref(), Some("Mod+H, Z"));
}
```

Add a two-mode cycle with no entry from `binds` and assert both `enter` are `None`.

- [ ] **Step 2:** `cargo test -p celestina-shell keybinds` in `celestina-rs/` fails to compile on `args`.
- [ ] **Step 3:** Implement `args` and the chain (repeat the pass over mode groups until nothing changes, at most `groups.len()` times). Extend the probe's `encode`/`decode` (re-applying the caps) with a round-trip test that includes `args`, and one that refuses `"v":1`.
- [ ] **Step 4:** Tests pass in both workspaces.
- [ ] **Step 5: Failing event tests** in `niri_mode.rs`:

```rust
assert_eq!(parse_mode_event(r#"{"BindingModeChanged":{"mode":"tools"}}"#), Some(Some("tools".into())));
assert_eq!(parse_mode_event(r#"{"BindingModeChanged":{"mode":null}}"#), Some(None));
for bad in [r#"{"BindingModeChanged":{}}"#, r#"{"BindingModeChanged":{"mode":7}}"#,
            r#"{"BindingModeChanged":{"mode":""}}"#, r#"{"MinimizeShelfChanged":{}}"#, "{"] {
    assert_eq!(parse_mode_event(bad), None, "{bad}");
}
```

and in `niri.rs`, beside the shelf stream tests: a session that read `mode:"tools"` and then closed publishes `Mode(Some("tools"))` then `Mode(None)`.

- [ ] **Step 6:** Implement it on the model of `niri_shelf.rs`; wire `StreamNews`, `Message` and an `app.rs` arm that does nothing yet but store `self.binding_mode`. Tests pass.
- [ ] **Step 7: Failing description tests** in `describe.rs`: title wins over everything; each row of the spec's phrase table (table-driven, exact strings, including `set-column-width "+10%"` → `"Ancho +10 %"`, `"-10%"` → `"Ancho −10 %"` with U+2212, `"800"` → `"Cambiar el ancho"`); `enter-binding-mode "zoom"` → `"Pasar al mapa Lupa"`; `spawn` resolved by id, by `Exec` basename and by `flatpak run`; unresolved spawn → `"Abrir <basename>"`; `spawn-sh` → `copy::SHORTCUTS_RUN_COMMAND`; unknown action → raw token; `chord_label("Shift+Left") == "Mayús ←"`, `"Ctrl+KP_Subtract"` → `"Ctrl Num −"`, `"WheelScrollUp"` → `"Rueda ↑"`, `"Q"` → `"Q"`; `mode_name("bubbles") == "Minimizadas"`, `mode_name("games") == "games"`.
- [ ] **Step 8:** Implement `describe.rs` with every Spanish string in `copy.rs`; move the overview's label tests there and make the overview call it, passing `AppNames` from `self.index` when the panel opens and on `Message::DesktopIndex`. Update the overview test that expects a raw token to use an action outside the table.
- [ ] **Step 9:** All six cargo checks and the architecture guard pass.
- [ ] **Step 10:** Commit.

---

### Task 2: The keymap surface

**Files:**
- Create: `celestina/src/keymap/{model,state,view,surface}.rs`
- Modify: `celestina/src/keymap/mod.rs`, `celestina/src/{app,message,copy}.rs`

**Interfaces:**
- Consumes: Task 1's `describe`, `spawn_load_with`, `Message::NiriMode`.
- `keymap::NAMESPACE = "celestina-keymap"`; `surface::spec(output: OutputId, output_h: f32) -> LayerSpec` per the spec's "Surfaces".
- `model::Menu { title: String, enter: Option<String>, rows: Vec<Row>, more: usize, note: Option<&'static str>, esc: bool }`, `model::Row { keys: Vec<String>, label: String }`, `model::menu(mode: &str, keybinds: Option<&Keybinds>, apps: &AppNames, max_rows: usize) -> Menu`. Labels longer than 64 graphemes are cut with an ellipsis; chord chips use `chord_label`; `enter` is `BindGroup::enter` unchanged, as the configuration writes it ("Mod+H, Z").
- `state::Dot`: `new(now, reduced)`, `pointer(&mut self, inside: bool, now)`, `leave_mode(now)`, `enter_mode(now)`, `tick(now)`, `due(now) -> Option<Duration>`, `animating(now) -> bool`, `gone(now) -> bool`, `look(now) -> Look { presence: f32, open: f32, content: f32 }`. `CLOSE_DELAY = 150 ms`, content delay 110 ms.
- `view::morph(surface: (f32, f32), card: (f32, f32), open: f32) -> (Rect, f32 /* radius */)`; `view::regions(look, surface, card, live: bool) -> Regions { blur: Vec<Rect>, input: Vec<Rect> }`; `view::rows_that_fit(surface_h: f32, theme) -> usize`.
- `keymap::Keymaps`: `owns`, `has_output`, `add(output, surface)`, `remove_output`, `set_mode(Option<String>, now) -> Outcome`, `loaded(generation: u64, Keybinds, &AppNames) -> Outcome`, `input(surface, &InputEvent, now) -> Outcome`, `frame(&mut FrameCx, &mut Painter, reduced: bool) -> Outcome`, `gone(surface) -> Outcome`. `Outcome { create: bool, destroy: Vec<SurfaceId>, load: Option<u64>, redraw: Vec<SurfaceId> }`.
- `Message::KeymapLoaded { generation: u64, keybinds: Keybinds }`, `Message::KeymapGone(SurfaceId)` (a frame cannot destroy its own surface).

- [ ] **Step 1: Failing model tests:** the spec's `zoom` fixture gives three rows, the first with chips `["Rueda ↑","=","Num +"]` and label `"Ampliar"`; order follows the file; `esc` is false when the mode binds `Escape` and the bind is a row; unreadable keybinds give the Shortcuts note and no rows; an empty or unknown mode gives `"Este mapa no define atajos"`; `None` gives no rows and no note; 40 binds with `max_rows = 10` give 9 rows and `more == 31`; a 300-character title is cut to 64 graphemes.
- [ ] **Step 2:** Run, see them fail; implement `model.rs`; pass.
- [ ] **Step 3: Failing state tests** on explicit `Instant`s:

```rust
let mut dot = Dot::new(t0, false);
dot.pointer(true, t0 + ms(300));
assert_eq!(dot.look(t0 + ms(700)).open, 1.0);
dot.pointer(false, t0 + ms(700));
dot.tick(t0 + ms(800));
assert_eq!(dot.look(t0 + ms(800)).open, 1.0, "inside the delay");
dot.pointer(true, t0 + ms(820));
dot.tick(t0 + ms(900));
assert_eq!(dot.look(t0 + ms(1200)).open, 1.0, "the return cancels the close");
```

Plus: closes 150 ms after leaving and reaches 0 within 350 ms more; `content` stays 0 for 110 ms after opening and falls before `open` does; `leave_mode` makes `gone` true after 200 ms from open and from closed, and `enter_mode` before that revives it; reduced motion: `open` jumps to its target while `presence` and `content` still fade; at rest `animating` is false and `due` is `None`.

- [ ] **Step 4:** Implement `state.rs` on `celestina_ui::Animated`, `Motion` and `ONE_UI`; pass.
- [ ] **Step 5: Failing view tests:** at `open = 0` the rect is 14 by 14 with its centre 24 px from the right and bottom edges, radius 7; at 1 it is the card 12 px from both edges, radius `theme.radius_lg`; input at rest is exactly the 48 by 48 corner square; open adds the card's `silhouette_slices`; blur is empty at `open = 0` and the card's slices while open; `live = false` gives no input; laid out with a fake measure, the card is at least 280 and at most 480 wide, rows are 32 high, and a card with `rows_that_fit(720.0, &theme)` rows is at most 708 high.
- [ ] **Step 6:** Implement `view.rs`: content as a `celestina_ui` view anchored bottom right (key column width = widest row's chips, measured), laid out by a `Tree`; paint order: shadow (`Painter::blurred`), `haze` under the accent fill whose alpha is `1 - open`, halo while `open < 1`, then `push_clip(morph rect)`, `opacity(content)`, `Tree::paint`. Dot appear: `scale_about` its centre from 0.4, opacity `presence`. Pass.
- [ ] **Step 7: Failing holder tests** (`mod.rs`, no Wayland, fake `SurfaceId`s as the shelf's tests build them): `set_mode(Some)` from none asks `create` and `load: Some(1)`; a second mode asks `load: Some(2)`, no create, and `loaded(1, ..)` changes nothing; `set_mode(None)` redraws and, after `gone`, lists the surfaces in `destroy`; re-entering while leaving asks no create; `remove_output` forgets the surface.
- [ ] **Step 8:** Implement the holder and wire `app.rs` on the model of `sync_shelves`/`apply_shelf`: create one surface per output when asked and when an output appears during a mode; route frames and pointer events before the Island's path; spawn the load with `spawn_load_with` and keep its `Worker` until the next one; redraw on appearance changes. Log lines for the smoke, exactly: `keymap surface created`, `keymap menu loaded rows=N`, `keymap open`, `keymap closed`, `keymap surface destroyed`. A mode name may be logged; titles and commands may not.
- [ ] **Step 9:** All checks pass. Commit.

---

### Task 3: Smoke phase, nest check and documents

**Files:**
- Create: `celestina/scripts/smoke/keymap.sh`, `celestina/scripts/smoke/vptr.py`, `celestina/docs/evidence/2026-11-30-cel-d-033-keymap-dot/` (captures)
- Modify: `celestina/scripts/smoke.sh` (add `keymap` to `phases` and to the header), `celestina/README.md`, `celestina/VALIDATION.md`, `celestina/docs/evidence/2026-11-30-cel-d-033-keymap-dot.md`, `celestina/docs/plans/active/2026-11-25-cel-tracks.md` (this unit's row only)

**Interfaces:** consumes Task 2's log lines.

- [ ] **Step 1: Prove the entry path** in a nest before writing the phase: profile = `dev-session.kdl` plus `binding-mode-indicator { off }`, `binds { MouseForward { enter-binding-mode "tools"; } }` and `binding-mode "tools" { MouseBack { exit-binding-mode; } C hotkey-overlay-title="Smoke color" { spawn "true"; } }`. Check it with the nest binary's `validate`, then click `BTN_EXTRA`/`BTN_FORWARD` with a trimmed copy of the nest kit's `task8/kit/vptr.py` (its host guard stays) and read the nest's event stream. If a pointer bind does not enter the mode, stop and report: the fallback is a stand-in niri socket that forwards the stream and injects the event, and it changes this task.
- [ ] **Step 2:** Write `keymap.sh` after `osd.sh`'s shape, with a header saying what it checks: no `keymap surface created` before the click and a rest checkpoint with no frames; one surface per nested output after entering; `rows=1`; `keymap open` after moving to the bottom right corner; `keymap closed` after moving away; every surface destroyed after leaving; no frame at rest afterwards (`rest_fail` on a throttled nest). Skip with a notice when the nest niri refuses the profile. Add the phase's second-of-minute window.
- [ ] **Step 3:** `sh celestina/scripts/smoke.sh --list` shows `keymap`; any guard test pinning the phase list passes; run `timeout -k 60 2700 sh scripts/smoke.sh --binary PATH --only keymap` from `celestina/` on a debug binary. Expected: `smoke: OK (only: keymap)`.
- [ ] **Step 4: Nest captures** with `grim`: dot at rest, card of the longest map, card over a light window, card with a bar menu open, with the shelf shown, and with the OSD at `bottom-right`. Compare with the preview; record every difference. Save the PNGs in the evidence directory.
- [ ] **Step 5:** README: the user contract (what the dot does, descriptions and `hotkey-overlay-title`, no indicator without the shell) and the niri configuration block (`off`, the namespace in the glass rules, example titles). VALIDATION: `VAL-CEL-D-033`, real-session steps for three outputs, fullscreen, each of the seven maps, hover feel and glass.
- [ ] **Step 6:** Fill the evidence record (commands, exits, limits, preview link and approval date, captures). Run `/simplify` on the diff in this session, `stop-slop` on the documents, then all checks and the guard. Commit.

---

### CEL-D-033.R: Final review

`/code-review` by a model other than the implementer, high effort, on `git diff origin/main...`. The unit touches a sensitive path (`celestina/scripts/smoke*`), so at most three rounds. Then ask the author for the landing; `CEL-TRACKS-DOCS-20` (spec and this plan) lands first.
