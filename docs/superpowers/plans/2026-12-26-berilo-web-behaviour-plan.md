# Berilo: what a page expects — plan (BER-15)

Design: [`2026-12-26-berilo-web-behaviour-design.md`](../specs/2026-12-26-berilo-web-behaviour-design.md)
(rules and approved preview live there; read it, then this).

**Unit:** BER-15, one delivery, one landing. Worktree
`/home/toni/CODIGO/CELESTINA.worktrees/suite-BER-15` (branch `unit/suite/BER-15`, from `f49ade05`).
Commit prefix `suite:` (touches `celestina/crates/`). Ledger row in
`docs/plans/active/2026-11-25-cel-tracks-docs.md` (as BER-14's); evidence
`docs/evidence/2026-12-26-ber-15.md`; rows `VAL-BER-15-*` in `berilo/VALIDATION.md`.
Both docs of this plan are uncommitted and go in with chunk 0.

**Constraints:** `berilo/engine/**` is sensitive (read the threat model first). `unsafe` only in
`engine`. No smoke or nests. `berilo` is at 19998/20000 lines. Battery:
`python3 scripts/session-checks.py berilo` (runs the CEF harness); plus
`cargo test -p celestina-app-contract -p celestina-app` for the toolkit change and whatever
`session-checks.py` asks for it. Per chunk: `cargo check -p` and filtered tests only.

## Code map

| What | Where |
|---|---|
| Engine seam (`EngineEvent`, `trait Engine`) | `berilo/engine/src/seam.rs` |
| CEF handlers (`Display`, `Render`, `Requests`, `cursor_of`) | `berilo/engine/src/cef/client.rs` |
| Views, `send` | `berilo/engine/src/cef/{mod,state}.rs` |
| Harness | `berilo/engine/tests/cef_harness.rs`, `cef_harness_cases/` |
| Seat input to engine events | `berilo/page-input/src/lib.rs` |
| Window: page area (`page_key()`, `raw_area`, popup picture ~L2100-2165), engine events (~L1000-1060), `area_input_here` (~L2742) | `berilo/src/window.rs` |
| Page plate, `popup_picture`, sidebar slot, `frame` | `berilo/src/ui/window.rs` |
| Copy | `berilo/src/copy.rs` |
| App contract: `set_fullscreen`, `grab_key`, `window_expanded`, `accepts_drop`, `drop_moves`, `drop_point` | `celestina/crates/celestina-app/contract/src/lib.rs` |
| Drop routing (`DropMotion`, `Dropped`, `drop_hovers` ~L1735-1870), `WindowOptions::drop_mime` | `celestina/crates/celestina-app/src/host.rs` |
| `display(url, known)` | `celestina-rs/crates/berilo-core/src/url_display.rs` |
| `LABEL_DELAY` | `celestina/crates/celestina-app-kit/src/label_clock.rs` |
| `wrap_lines(n)` | `celestina/crates/celestina-ui/src/view.rs` |

CEF (`cef` 158.1.1): `DisplayHandler::{on_fullscreen_mode_change,on_status_message,on_tooltip}`
(tooltip returns 1); `RenderHandler::{start_dragging,update_drag_cursor}`;
`BrowserHost::{exit_fullscreen,drag_target_drag_enter,drag_target_drag_over,
drag_target_drag_leave,drag_target_drop,drag_source_ended_at,drag_source_system_drag_ended}`;
`drag_data_create`, `DragData::{add_file,clear_filenames,reset_file_contents,image,image_hotspot}`.

## Chunks

### 0 · Room under the cap

`berilo/src/copy.rs` → package `berilo-copy` (`berilo/copy/src/lib.rs`, header keeps
`language-contract: product-copy`), `pub use berilo_copy as copy;` in `src/lib.rs`. Add to
`berilo/Cargo.toml` members and deps, `Cargo.lock`, and `docs/projects.toml` `source_roots` and
`production_inputs`. New package `berilo/web` (`berilo-web`: state machines and views of chunks
1–4, `forbid(unsafe_code)`), registered the same way. Done: `python3 scripts/check-crate-size.py`
passes and `cargo check --manifest-path berilo/Cargo.toml --workspace` is clean.

### 1 · Full screen

- Seam: `EngineEvent::Fullscreen { view, on }`; `Engine::exit_fullscreen(view)` (default no-op).
- `berilo-web::fullscreen`: pure state (owner view, window, notice deadline 3 s) deciding
  enter/refuse/leave; inputs: the event, last real input of the view (`guard`, 5 s), tab change,
  navigation host, sheet open, crash, `window_expanded(false)`, Esc.
- Window: `cx.set_fullscreen`; while on, the window's view is the page picture alone (no sidebar,
  plate margin or radius) and the engine view takes the window size; `grab_key` takes Escape;
  notice view top centre.
- Tests: state table (each leave cause; refused without input); harness
  `fullscreen_is_reported_and_left` (gesture by `send`).

### 1b · Frame of the icon column

Design: "The icon column's frame and the loading line". Built after chunk 2.

- `berilo/src/ui/rail.rs`: the column keeps profile, pinned, tabs, new tab; the new top bar holds the
  rest. `ui/window.rs` lays them out as a frame with the inner curve.
- The address is edited in the bar (the floating address card goes); suggestions and the shield,
  vault, permission and download panels hang under the bar.
- The space selector is a pointer area with `k_header()` and `spaces::header_spec()`.
- Tests: view tests for what each part holds, where the panels hang, and the other modes unchanged.

### 1c · Loading line

- Seam: `EngineEvent::Progress { view, value: f32 }` from `on_loading_progress_change`.
- `berilo-web`: the line's state per view and its view; not drawn in full screen.
- Tests: state table and a view test.

### 2 · Link target and tooltip

- Seam: `EngineEvent::{Status { view, url: Option<String> }, Tooltip { view, text: Option<String> }}`;
  cut to 2048 and 1024 characters in the engine.
- `berilo-web::hover`: what the capsule shows for a URL (from `url_display`), tooltip
  sanitising, 500 ms clock, placement (below pointer, flip, clamp; capsule side).
- Views as absolute children of the page area; redraw when the tooltip clock is due.
- Tests: confusable, long path, `javascript:`, `mailto:`, bidi override removed, clamp at each
  edge; harness `hovering_a_link_reports_its_address`, `tooltip_reports_title`.

### 3 · Drag inside a page

- Seam: `EngineEvent::DragStarted { view, image: Option<(Vec<u8>, (u32, u32), (i32, i32))> }`,
  `DragCursor { view, op }`, `DragEnded { view }`; `Engine::drag(view, DragStep)` with
  `DragStep::{Move {x,y,mods}, Drop {x,y,mods}, Cancel}`.
- Engine: `start_dragging` keeps a clone with `clear_filenames` + `reset_file_contents`, calls
  `drag_target_drag_enter`, returns 1; while a drag is on, pointer moves and the release go to
  the drag calls, then `drag_source_ended_at` and `drag_source_system_drag_ended`. Esc, leave of
  the view, tab change or close cancel. Image bounded to 512 px a side.
- Window: ghost picture at 70 % at pointer minus hotspot, clipped to the plate; cursor grabbing
  or not-allowed from `DragCursor`.
- Tests: state table; harness `dragging_inside_a_page_drops` and
  `page_drag_data_carries_no_files`.

### 4 · Files into a page

- Toolkit: `App::drop_follows(&self, key) -> bool` (default false): `DropHover` then comes on
  every motion over that node, copy only. In `host.rs` beside `drop_moves`; test in
  `host/tests.rs`. Check that `keys_at` lists a `raw_area` key; fix there if not.
- Berilo: `WindowOptions::drop_mime = Some(DROP_URI_LIST)`; `accepts_drop(page_key())` only over
  an engine view with no blocking sheet; `drop_point` → `Engine::drag` with
  `DragStep::Files { paths, x, y }` on enter (`drag_data_create` + `add_file`), then move/drop.
  Paths by `celestina_core::file_uri::to_path`, max 256, on a worker if any check touches disk.
  A drop calls `guard.input`.
- Engine: `on_before_browse` cancels a top-level `file:` navigation.
- Check the portal file chooser's existing drop users of `DROP_URI_LIST` are unaffected.
- Tests: URI list parsing (other schemes, relative, over the cap); harness
  `dropped_file_reaches_the_page`, `untaken_drop_does_not_open_the_file`.

### 5 · Dimmed dark mode

- `berilo/dark/src/lib.rs`: `SiteDark::{Dark, Dimmed, Original}` per site (`off_sites` =
  `Original`, new `dim_sites`), global mode gains dimmed; `Dark::dimmed(view) -> bool`; tests for
  each cell of the design's table, old file read, `dim_sites` round trip.
- `berilo/settings/src/{choices,registry}.rs`: `DarkMode::Dimmed = "dimmed"` between `Always` and
  `Off`; `berilo/guard/src/lib.rs` ~L417 maps it.
- `berilo/src/ui/safety.rs`: three rows with a check in place of the dark switch; copy in
  `berilo-copy` (`Oscuro`, `Atenuado`, `Original`, setting choice `Atenuado`).
- `berilo/src/window.rs`: veil (black, 35 %) over page and popup pictures when `dimmed(view)` and
  not in full screen; below the link capsule, tooltip and drag ghost; it takes no input.
- Done: `cargo test -p berilo-dark -p berilo-settings -p berilo-guard` and the view tests of
  `berilo`.

### 6 · Glance

Today (read in code): `Effect::OpenGlance` (`berilo/src/window.rs` ~L642) creates the view
(`berilo/tabs/src/glance.rs`: `open_glance`, `close_glance`, `promote_glance`, all with a
lifecycle test), nothing paints it, close and promote have no caller from the window, there is no
Alt+click, `copy::GLANCE_OPEN_AS_TAB` has no button. Address suggestions are suppressed while a
glance is open (~L624).

- Card view over the page area (scrim 50 %, margins and header as the preview); engine view sized
  to the card; its picture painted, adopted like a tab's (`images` ~L2710 already filters live
  views: include it); input inside the card goes to the glance view, a press on the scrim closes.
- Esc (before the page) and the close button call `close_glance`; the other button
  `promote_glance` into the shown space. Tab switch, space or profile change close it.
- Its prompts, downloads and popups follow the same guard rules as a tab's; check each
  `Request` path handles a view with no `TabId`, and deny what cannot be shown.
- Alt+press on a link: hovered status URL (chunk 2) → `open_glance`, not sent to the page.
- Selection: page menu row beside `PageAction::Search` (`berilo/src/ui/page_menu.rs`); Alt+Enter on
  the page with a selection (`RenderHandler::on_text_selection_changed` → new event
  `EngineEvent::Selection { view, text }`, at most 1024 characters, never logged).
- Order: after chunk 2 (status URL) and 5 (the veil covers the glance's picture too when its
  site is dimmed).
- Tests: state and view tests in `berilo`; harness `selection_is_reported`.

### 7 · Documents

Threat model 5.3 (fullscreen leave causes), new rows for link target, tooltip and drag;
`berilo/{README,STATUS}.md`; `VALIDATION.md`: YouTube full screen and Esc, hover a link,
a `title` tooltip, drag a card in Linear or GitHub, drag a file from Siderita into GitHub,
Alt+click a link and Alt+Enter a selection (Esc, open as tab),
a site set to `Atenuado` from the shield, and `Modo oscuro: Atenuado` on a light page.

## Closing

Battery → `/simplify` → evidence → review (`/code-review`, high, another model; sensitive unit: up
to 3 rounds) → fixes → `python3 scripts/land-unit.py unit/suite/BER-15 --kind maintenance` from
the canonical checkout.

## Models (heuristic estimate)

| Chunk | Model | Effort | Why |
|---|---|---|---|
| Session | Sonnet 5.6 | medium | plan is closed |
| 0 split | Sonnet 5.6 (session) | medium | mechanical move |
| 1 full screen | Sonnet 5.6 (session) | medium | small, clear rules |
| 2 link and tooltip | Sonnet 5.6 (subagent) | medium | pure code and views |
| 3 drag | Sonnet 5.6 (subagent) | high | sensitive engine, event lifetimes |
| 4 files | Sonnet 5.6 (subagent) | high | sensitive, toolkit change |
| 5 dimmed | Sonnet 5.6 (subagent) | medium | pure state, menu, one layer |
| 6 glance | Sonnet 5.6 (subagent) | medium | window wiring over existing lifecycle |
| Review | Opus 5.6 | high | sensitive engine |
