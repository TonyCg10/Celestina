# Selenita in Rust: design

Status: approved by the author on 2026-12-14. Size: a project (three deliveries, three sessions).
Inputs: [ADR 0015](../../decisions/0015-app-windows-on-the-shell-toolkit.md),
[ADR 0016](../../decisions/0016-the-shell-uses-the-suite-controls.md), the "Rust applications" template of
`docs/standards/architecture.md`, the Cuprita and Hematita precedents (`2026-12-11-cuprita-rust-design.md`,
`2026-12-13-hematita-rust-design.md`, `cuprita/` and `hematita/` as they stand), the icon labels design
(`2026-12-14-icon-labels-design.md`, which lands before this work starts), the Qt Selenita (`selenita/`, its design
`2026-10-09-reading-and-capture-design.md`, `selenita/AGENTS.md`), `celestina-rs/crates/selenita-core`, and the video
and drag-and-drop spike of 2026-12-05 (report and patch outside the repository:
`/home/toni/CODIGO/docs/informes-spikes/informe-spike-video-dnd-2026-12-05.md`,
`/home/toni/CODIGO/docs/parches-prototipos/celestina-spike-video-dnd.patch`; not linked).

Approved look: the preview the author approved on 2026-12-14, version 2
(https://claude.ai/artifact/K9JFRMcZwyyvpdGphF52jH; its page and sources are outside the repository, not linked). Its
screenshots are in [`docs/evidence/2026-12-14-selenita-preview/`](../../evidence/2026-12-14-selenita-preview/),
recorded in [the preview evidence](../../evidence/2026-12-14-selenita-preview.md).

## 1. Intent

Selenita is the suite's screen capture and recording tool. It is the third app to move from Qt to the shell's Rust
toolkit, after Cuprita and Hematita. The author wants it rewritten without growing the pile of copies the first two
left (both ports copied the same top bar, side list, worker, fake switch and argument parser), and he wants it in few
landings: Hematita took eleven.

Two things change beyond the port, both the author's:

- The recording bar is no longer a small window. While Selenita records, a capsule appears in the shell's bar,
  left of the Island, with icons only: the pulsing dot and the time, pause or resume, stop and save, discard.
- The window is icon-first: what to capture, the delay, the destinations, capture and record are icons, each named by
  its label (the icon labels design).

## 2. Goals, non-goals, anti-goals

Goals:

- The Rust Selenita does what the Qt one does: capture a screen, a window or a region, with a delay, to the clipboard
  and to the Capturas folder; record a screen with or without system sound, pause, resume, stop, discard; keep a
  history of 100 entries with open in Fluorita, copy, show in Siderita and trash; show a corner preview after each
  capture or recording that can be dragged as a file and edits in Fluorita on a click; answer `org.celestina.Selenita1`
  (Capture, ToggleRecording, RecordFocused, StopRecording, Adopt) and the command line (`--screenshot`, `--record`,
  `--record-focused`, `--stop`, `--pick-output`).
- The recording capsule in the shell, fed by state that Selenita publishes on its bus interface.
- The toolkit gains what Selenita needs and the other apps will need: a window that starts hidden, extra surfaces
  (the corner preview), a drag source, an icon segmented control, a bounded picture loader; and the pieces Cuprita and
  Hematita copied move into it.

Non-goals:

- New capture features (annotation, scrolling capture, GIF). Editing stays in Fluorita.
- The recording pipeline: `selenita-core` and the Qt-free runtime of `selenita/src` are reused, not rewritten.
- The shell's other pieces. The Capture piece keeps its camera and its menu.

Anti-goals:

- A recording that can be lost by one stray click (discard needs two presses).
- A window that steals focus when a key binding takes a screenshot (key launches show only the preview).
- A second copy of a recipe that already exists in the base or in another app.

## 3. Constraints

- `selenita-core` stays the only owner of the domain (targets, names, history, niri client, tool argv, recording
  state machine). Its API does not change except where §5.4 adds the published state.
- The Qt-free runtime in `selenita/src` (`backend.rs`, `capture.rs`, `picker.rs`, `portal.rs`, `preview.rs`,
  `recorder.rs`, `record.rs`, `flags.rs`: no Qt type in any of them) moves to a crate both builds use, as Hematita's
  `hematita-engine` did; the Qt build keeps working on it until delivery 3.
- No agent runs a real capture or recording. `SELENITA_FAKE=1` routes everything to the fakes (`backend::Fake`,
  `recorder::Fake`); smoke and nests use it.
- The Qt Selenita stays the installed `selenita`, the shell's Capture target and Fluorita's Adopt peer until the author
  validates the Rust build (delivery 2) and says to switch (delivery 3).
- Product copy is Spanish, taken from the Qt build's `qsTr()` strings unless the preview changed them.

## 4. Approaches considered

**Delivery shape.** (a) Base gaps, the app, the switch: three landings (chosen; the author's default). (b) One landing
per piece as Hematita did: eleven landings; rejected by the author's rule. (c) Everything in one: the base changes would
wait on a large app review and the switch needs the author's validation in between; rejected.

**The recording indicator.** (a) The window `"Grabando"` placed by a niri rule (today). (b) A shell capsule fed by the
bus (chosen by the author). (c) A notification with actions: transient, no clock.

**The corner preview's surface.** (a) A toplevel window placed by a niri rule on its title (today). (b) A layer surface
of the app, anchored bottom right with a 24 px margin, no keyboard (chosen here): it needs no compositor rule in the
author's configuration and cannot take focus by mistake. (c) A popup of the main window: impossible while the window is
hidden.

**The Qt-free runtime.** (a) Move it to `celestina-rs/crates/selenita-engine` (chosen; the Hematita precedent). (b) Copy
it into the Rust package: two copies until delivery 3. (c) Rewrite it: needless risk in the 3,300-line recording thread.

## 5. The design

### 5.1 Delivery 1, `SEL-RUST-1`: what the base lacks, together

- **Lifted from Cuprita and Hematita** into `celestina-app` (their copies deleted in the same delivery): the top bar
  (`topbar.rs`, the same but for its key prefix, which becomes an argument), the side list and its rail (`nav.rs`, apart
  in its key prefix and the section's icon method, made a trait), `spawn_worker` and `run_worker` only (thread name as an
  argument; Cuprita's `Gate` and Hematita's `Workers` stay in the apps), the fake switch (`Mode::from_env(var)`),
  the common arguments (`--exit-after`, `--metrics`, `--log-sections`; an app adds its own), and the activation adapter's
  common part (`org.celestina.Application1` Activate raises the window; Open forwards to the app or is ignored).
- **A window that starts hidden.** `WindowOptions` gains `start_hidden`; the app shows the toplevel with
  `AppCx::show_window()` and hides it with `hide_window()`. The app quits only by `AppCx::quit`.
- **Extra surfaces.** `AppCx::open_layer(spec) -> LayerId` and `close_layer(id)`; `App::layer_view(id, cx) -> View`.
  A spec names the output by name (Selenita asks niri for the focused one through `selenita_core::niri::focused_output`)
  or leaves it to the compositor, the anchors and margins, the size, keyboard interactivity none, and the
  glass blur region as the menu sends it. Events on a layer's nodes reach `App::event` like the window's.
- **A drag source.** `AppCx::start_drag(key, mime, bytes)` from a pointer press on a node; `UiEvent::DragEnded { key,
  dropped }`, where a drop the target cancelled counts as a normal end (the spike's finding). From the spike's `dnd.rs`,
  without new dependencies.
- **An icon segmented control.** `segmented_icons(key, items: &[(icon, Label)], selected, cx)`: the segmented card with
  icons, each segment labelled.
- **A bounded picture loader.** A new keyed loader, `celestina_app::pictures`, built from the decode pool in
  `cuprita/src/appearance/wallpaper.rs` (four decoders over `celestina_image::decode_cover_file`): a request is a key,
  a path and a target size; at most four decode at once; a newer request for a key drops the older result; nothing is
  cached beyond the textures the app holds. Cuprita's wallpaper scan (its folder limits stay its own) requests through
  it, and Selenita's history will. This is a design plus Cuprita's migration, not a move.

### 5.2 Delivery 2, `SEL-RUST-2`: the app, ready for the author to validate

- **Engine.** `celestina-rs/crates/selenita-engine` holds the moved runtime; the Qt build depends on it. The Qt glue
  (`controller.rs`, `activation.rs`, `main.rs`) does not move: the Rust app rewrites what it does, the bus on `zbus` over
  the toolkit's lifted activation adapter.
- **Package.** `selenita/rust/` (own workspace and lockfile, package and binary `selenita-rust`, app id and bus name
  `org.celestina.SelenitaRust` until delivery 3), on `celestina-app`, `selenita-core`, `selenita-engine`,
  `celestina-core` (activation), `celestina-settings`.
- **Window** (variant I of the preview): 560×620, minimum 420×420 (token candidates). Top bar `"Selenita"` with the state:
  the pulsing dot and the time while recording, the time and `"en pausa"` while paused, the hourglass and the seconds left
  of a delay. One tool card of three lines:
  1. What to capture as an icon segmented control (`monitor`, `app-window`, `crop`; keys 1, 2, 3), the delay (hourglass
     and 0, 3, 5, 10), the copy and save switches (`icon_switch`; copy is on and fixed for a window, because niri copies
     a window itself), and the round accent button with the camera (Enter; it shows the countdown).
  2. While `"Pantalla"` is chosen, the output: `"Todas"` and each output, as a text segmented control.
  3. The round record button (R): a red dot at rest, a red square while recording; the clock; or the note (the portal
     wait, the file being finished, the missing `mp4mux` line, worded as in the preview); the sound switch
     (`media-volume` / `media-volume-muted`), fixed while recording.
  A fourth line names the last recording with open in Fluorita. Below, the history card: rows of 56×34 thumbnail, name,
  size and date (a length pill for recordings), and four icon buttons always visible: open in Fluorita (Enter), copy
  (captures only), show in Siderita, move to the trash (Supr). Empty, loading and unreadable thumbnails, keyboard focus,
  and the error notice as in the preview. Under 560 the first line wraps.
- **Corner preview**: a layer surface (§4) 240 wide, height 140–240 by the picture's aspect, level 3 glass with the
  hairline, the picture or the film glyph with the length, a × on hover, a 5 s line that holds while the pointer is over
  it; in and out motion as the preview; a click edits in Fluorita; a drag carries `text/uri-list` of the file.
- **Bus.** `org.celestina.Selenita1` keeps its five methods and gains `Pause()`, `Resume()`, `Discard()`, and two
  properties with change signals: `State` (`s`: `idle`, `preparing`, `recording`, `paused`, `stopping`, `failed`; the
  capsule treats `failed` as `idle` and the app shows its error notice) and `Elapsed`
  (`u`, whole seconds recorded, paused time excluded, changed once a second while recording). `Discard` stops and
  deletes the segments without joining them. The Qt build does not gain them.
- **Shell capsule** (`celestina/`): a watcher of `org.celestina.Selenita1` on `org.celestina.Selenita` and
  `org.celestina.SelenitaRust` (one list constant; the second goes in delivery 3) holds the state. While it is
  `recording`, `paused` or `stopping`, a capsule sits left of the Island, `spacing.md` (12) from it, 40 high like the
  zone capsules, not a configurable piece; it takes the place nearest the Island in the centre-left slot, follows the
  Island's left edge as the Island widens, and the layout's existing clamp narrows the centre-left pieces before it: the dot and the time (a click raises Selenita through `Application1`), pause
  or resume, stop and save, discard (the first press arms it: the bin turns to the danger fill for 3 s; a second press
  within them calls `Discard`), and a spinner alone while stopping. Each icon has its label, drawn in the Island's wide
  surface under the capsule with its silhouette added to the blur region, with the timing of the icon labels design
  (500 ms, 300 ms sweep) driven by the shell's own hover state. The Capture piece no longer turns into the
  red square while recording; its menu keeps `"Detener grabación"`. While the Qt build records, the shell still knows it by
  the window title (unchanged) and shows no capsule.

### 5.3 Delivery 3, `SEL-RUST-3`: the switch and the removal (the author's word)

The Rust build becomes the installed `selenita` under `org.celestina.Selenita`; the package moves from
`selenita/rust/` to `selenita/`; the Qt sources, QML, `build.rs`, the C++ toolchain entries and the `"Grabando"` window
detection in the shell go; `docs/projects.toml`, the smoke phase, the activation contract and `HOST-HYGIENE.md` (the two
niri rules for `"Vista previa"` and `"Grabando"` are no longer needed; the author removes them from his configuration) follow.

### 5.4 What `selenita-core` gains

`record::State` already names the states; the published `State` string is its `as_str` (added, with a test that every
state has one). `Elapsed` comes from the recording thread's own clock in the engine.

## 6. Risks

- **Moving the recording thread** (3,347 lines) under the Qt build. The move is mechanical (no Qt type in it); the Qt
  tests run before and after with the same counts.
- **Layer surface for the preview** on several outputs and at scale 1.5; the nest proves both.
- **Two names during validation.** The capsule watches both; the Rust build is validated in a nest and by the author
  launching `selenita-rust` himself.
- **Drag source** is new on Wayland for the suite; the spike proved it against Siderita in a nest only.

## 7. Calls made in this design (the author may change them)

- The corner preview is a layer surface, not a window with a niri rule.
- The recording capsule is a fixed element left of the Island, not a piece of the layout the author would have to add
  to `shell.json`.
- `Elapsed` is whole seconds published once a second, not a start time the shell would have to adjust for pauses.
- The Qt build does not publish the state; no capsule for it.

## 8. Left to the builder

- The exact names inside the toolkit's new surface and drag API, matching the runtime's (`create_layer_surface`,
  `SurfaceCtl::start_drag` from the spike).
- How the engine's callbacks reach the app's messages (channels or a `Post` closure, as Hematita's adapter does).
