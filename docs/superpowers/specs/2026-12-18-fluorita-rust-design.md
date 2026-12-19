# Fluorita in Rust: design

- **Status:** approved 2026-12-18 (look: gallery G1, viewer V1, transport T1, edit window E2; spec and plan approved; decisions 1 a, 2 a, 3 femtovg).
- **Look reference:** preview page `"Fluorita en Rust · vista previa"`, <https://claude.ai/artifact/6Kde72zwDvYV5RXYmfL9jz>; generator, sources and the Qt inventory (`inventario-qt.md`, every size, token, copy string and key of today's QML) in `/home/toni/CODIGO/docs/planes/2026-12-18-fluorita-preview-artefactos/` (outside the repository). Boards: section 1 (live), 2 (G1, G1 picking, G1 hover glance), 3 (V1 four boards), 4 (T1 three boards), 5 (music proposal two boards), 6 (E2 boards), 7 (trim proposal three boards), 8 (states), 9. Rejected: G2 (justified rows), G3 (month headers), V2, T2, T3, E1.
- **Inputs:** app base design [`2026-12-06-app-base-design.md`](2026-12-06-app-base-design.md); precedents [`2026-12-18-grafita-rust-design.md`](2026-12-18-grafita-rust-design.md), [`2026-12-16-magnetita-rust-design.md`](2026-12-16-magnetita-rust-design.md) (video picture, drop target, second window); [ADR 0009](../../decisions/0009-editing-without-an-encoder.md), [ADR 0012](../../decisions/0012-suite-conventions.md), [ADR 0015](../../decisions/0015-app-windows-on-the-shell-toolkit.md); `fluorita/AGENTS.md`, `README.md`, `STATUS.md`, `VALIDATION.md`; video spike `/home/toni/CODIGO/docs/informes-spikes/informe-spike-video-dnd-2026-12-05.md`.

## Intent

Fluorita is the suite's media library and player: configured folders, a gallery of pictures and films, music, a viewer, a player, a floating image editor and a video trim. It is the sixth app of the Rust program (Cuprita, Hematita, Selenita, Magnetita, Grafita done). The Qt window (`fluorita/src` CXX-Qt adapters, `fluorita/qml`, `fluorita/cpp`) goes. `fluorita-core` and `fluorita-engine` stay the owners of media rules and file work. Siderita (Qt, migrating in parallel) keeps `fluorita-qt` until its own switch and then consumes the shared pieces this delivery adds.

## Goals

- Every flow of the Qt window, in the approved look, on `celestina-app`.
- The toolkit gains, for Fluorita and for Siderita (quick look, media preview, grid views): a virtual grid, a media viewer (zoom, pan, ambient light), a video transport and its auto-hide clock, media chrome capsules, a player built on a client of an existing libmpv core, wider still-image formats, and an offscreen raster for edits.
- Image thumbnails written to the freedesktop cache by Rust (today Qt's image reader in `fluorita-qt` does it).

## Non-goals

- Siderita's adoption of the shared pieces (its own program); `fluorita-qt` is not removed by this delivery.
- No new media capability beyond the preview's marked items: no playlists, no queue, no new edit operations, no encoder linked (ADR 0009).
- No change to the catalogue, sources, edit-recipe or thumbnail file formats.
- No light scheme, no AT-SPI (base `A11Y`).

## Anti-goals

- Decode, scan, probe, thumbnail, rasterise, encode or `ffmpeg` on the loop thread.
- A state shown as confirmed before the engine confirms it (playing, seek, volume, saved).
- A file deleted by the library (remove = catalogue only; replace = Trash first, as today).
- Navigation that starts playback (a hover glance is a silent bounded session, as today).
- `unsafe`, a C library linked for a format, or running any app against the author's live session.

## Constraints

- One code landing, `FLU-RUST-1` (toolkit and app together); `FLU-RUST-2` (switch, Qt removal) only on the author's word after validation.
- No smoke phase, no nest, no screenshots (author, 2026-12-17). New toolkit code lives in zones the smoke map already claims (`celestina/crates/celestina-app`, `-app-kit`, `-paint`, `-image`, `-video`, `-wayland`), so `scripts/check-smoke-paths.py` needs no new claim.
- Copy is Spanish, from the Qt build's strings (`fluorita/src/**/copy.rs`, `fluorita-core` copy, QML) unless the preview changed it (§Copy changes).
- `fluorita` is `frozen = "2026-12-18"` in `docs/projects.toml` until its switch; the delivery touches `celestina/crates/*`, so it is a `suite` unit like `GRA-RUST-1` (`unit/suite/FLU-RUST-1`), which the plan settles with the landing contract.
- Machine: `CARGO_BUILD_JOBS=3`, at most two sessions compiling (Calcita runs beside it).
- Siderita owns `celestina-wayland/src/data_device.rs` and `foreign.rs`; Calcita owns its PDF crate. Fluorita never writes them.

## Approaches

| Choice | Picked | Rejected and why |
|---|---|---|
| Gallery | G1: square cells, columns `max(2, floor(w / 170))`, gap 8, radius 12, duration pill, hover checkbox | G2 justified rows: needs every aspect before layout, Siderita cannot share it; G3 month headers: dates are mtimes, EXIF date not catalogued |
| Viewer | V1: grows from the cell, `mediaScrim` capsules (back + name + index; zoom, edit, info, trash), side arrows, filmstrip capsule, all hidden after 2.5 s idle | V2: today, only `Esc` leads back, bare strip over the picture |
| Transport | T1: floating `mediaScrim` capsule ≤ 680, hides after 2.5 s while playing | T2 full-width band; T3 today's bare controls, unreadable on bright film |
| Edit window | E2: save verbs written in the top bar, tools in a bottom capsule | E1: three unlabelled save icons after the swatches |
| Playback | engine keeps the libmpv core and its session thread; the window's `celestina-video` player renders through a second client handle of that core (`Mpv::create_client`) | a host-owned core: rewrites the engine's tested session loop; a raw handle address (today's `RenderHandle`): needs `unsafe` in Rust |
| Grid | new `celestina-app` `grid` over the list's virtual rows (`Rows::Uniform`, a row = a line of cells) | a list of row views built by each app: no 2-D cursor, Siderita would copy it |
| Thumbnails | app module over `fluorita-engine` `artwork` naming: freedesktop cache read, image thumbnails written by Rust (`celestina-image` decode, `image` PNG encode with `Thumb::URI`/`Thumb::MTime`) | keep `fluorita-qt`'s provider: Qt in the Rust app |
| Edit window | second toplevel window with the full control surface (coordinator granted 2026-12-18) | one process per edit window: two loops, two GL contexts, IPC for the library refresh |

## Design

### Library window (sections 1, 2; G1)

- 960×640, min 420×320 (Qt values). App id `org.celestina.FluoritaRust`, binary `fluorita-rust`, activation name the same until the switch; then `org.celestina.Fluorita` / `fluorita`.
- Side list = base `nav` look (208; 56 rail under 720): rows (40, radius `md`) `files` `"Todo"`, then one `folder` row per mapped root (name; full path as tooltip), each with its item count at the end (caption 11 `textMuted`, new); current row `surfaceSelected` + `accentLink` icon; `folder-plus` `"Añadir carpeta…"` pinned at the bottom (`"Eligiendo…"` and disabled while the portal chooser is open; tooltip `"Elige una carpeta para ver los medios compatibles que contiene"`). Folder notices (danger 12) above it, Qt texts. Right click or `Delete` on a folder: menu with one item `x` `"Dejar de mostrar esta carpeta"`.
- Top bar 48: app name; title = folder name, then the summary (`"N imágenes · N vídeos · N pistas · N sin encontrar"`, Qt pluralisation; `warning` plus `" (exploración incompleta: se alcanzó un límite)"` when truncated). At its end the search field (pill 220×32, `search` icon, `"Buscar"`, debounce 150 ms, `Esc` clears); under 720 an icon button `search` `"Buscar"` that opens the same field.
- Gallery (G1): grid of images and films of the selection; columns `max(2, floor(content_w / 170))`, gap 8, cells square, radius `md` in every state (the Qt 20→12 jump is gone). Cell: cover-cropped thumbnail; film → pill bottom-left (`mediaScrim`, `media-play-fill` 12 + duration caption 600, `m:ss`/`h:mm:ss`); missing file → `disabledContent` opacity + `file-image`/`file-video-camera` glyph at 28 %; loading → base pulse. Hover `contentHover` wash; press recoil `rowRecoilScale`. Checkbox 22 top-right (`mediaScrim` disc, white 1.5 px ring) shown on hover, on selected cells, and on all cells while anything is selected; selected = `accent` disc with `check` + 2 px inset `accent` ring + `accentSoft` wash.
- Click opens; `Ctrl`+click or a click on the checkbox toggles selection; with a selection, a click toggles instead of opening. Keys: arrows move the cursor in 2-D, `Home`/`End`, `PageUp`/`PageDown`, `Enter`/`Space` open, `Menu` opens the item menu, `Esc` clears the selection. Cursor = focus ring (keyboard only).
- Hover glance (F14 kept): 700 ms over an available film starts a silent bounded session painted in the cell, with a 3 px `mediaProgress` line at the bottom and a `media-volume-muted` disc; leaving, scrolling or a count change stops it.
- Music folder (music boards): list grouped by artist (section label), rows 52 (`rowHeightLg`): cover 36 radius `sm` (cached cover, else `file-music`), title 15 over album 12 `textMuted`, track number (or the equaliser of `celestina-app-kit` `animated` on the playing row, `accentLink`), duration. Current row `surfaceSelected`, title `accentLink` 600. With images and music in one selection: gallery 2/3, music 1/3 of the height (Qt rule).
- Item menu (app `menu`): `pencil` `"Editar"` (`scissors` `"Recortar"` for a film) `Ctrl+E`, `info` `"Datos del archivo"`, `info` `"Propiedades"`, separator, `user-trash` `"Mover a la papelera"` (`Supr`). Same visibility rules as Qt.
- Batch bar (floating capsule, base notice material, bottom 16): `"1 elegido"`/`"N elegidos"`, divider, icon buttons `rotate-ccw` `"Girar a la izquierda"`, `rotate-ccw` mirrored `"Girar a la derecha"`, `symlink` `"Voltear en horizontal"`, `eye-off` `"Quitar datos personales"`, `user-trash` `"Mover a la papelera"` (new), divider, `x` `"Dejar de elegir"` (`Esc`). Running: `"N de M"`, a 120×4 progress bar (new), capsule `circle-stop` `"Detener"`. Outcome in the base notice (Qt texts).

### Viewer and player stage (sections 3, 4)

- Opening grows the picture from its cell to the window: clip inset from the cell rect to 0 and radius 12→0, 200 ms `curveStandard`; reduced motion: at once. Stepping does not re-grow. `Esc` shrinks back.
- Stage fill `canvas`; ambient light behind: the item's thumbnail at a quarter size, blurred (σ 12), brightness −0.30, saturation −0.20, fading in 350 ms (Qt values); the picture fitted (contain) on top.
- Chrome over media is `mediaScrim` with `mediaScrimInk` (DESIGN §5.2), never `pillFill`:
  - top left capsule 40: `chevron-left` `"Volver a la biblioteca"` (`Esc`), name 13/600, index caption (`"N de M"`);
  - top right capsule: `zoom-in` `"Acercar"`/`"Ver la imagen entera"` (stills; on = `badgeAccentFill` + `accentLink`), `pencil` `"Editar"` or `scissors` `"Recortar"` (`Ctrl+E`), `info` `"Datos del archivo"`, `user-trash` `"Mover a la papelera"`;
  - arrows 40 at the sides (`chevron-left` `"Anterior"`, `chevron-right` `"Siguiente"`), for every kind; hidden at the ends;
  - stills: filmstrip capsule bottom centre (radius `md`, padding 6, frames 72×48 radius 6, current with 2 px inset `accent`), the folder's items around the current one.
- Idle: everything above fades (200 ms; strip 350 ms) after 2.5 s without pointer motion; motion, a key or focus inside brings it back; never hidden while paused, while a menu is open or with keyboard focus in the chrome.
- Zoom (Qt rules): 1–8, `Ctrl`+wheel ×1.15 per notch anchored on the pointer, double click toggles fit ↔ 2× at the point, drag pans while zoomed (clamped), the magnifier toggles at the centre; decode re-sharpens 250 ms after zoom settles (max decode factor 4).
- Keys: `←`/`→` previous/next for stills, seek ∓5 s for films and tracks; `↑`/`↓` volume ±5 %; `Space` play/pause; `Ctrl+E` edit; `Ctrl+Shift+P`/`Ctrl+Shift+S` pacing (Qt overlay, unchanged); `M` mute (new).
- Transport (T1), films and tracks only: capsule bottom centre, width min(680, w − 32), height 52: play/pause 40 (`text` disc, `canvas` icon; `media-pause-fill` `"Pausar"`/`media-play-fill` `"Reproducir"`, `Espacio`), elapsed (caption, tabular), seek bar (track 4 → 6 on hover, `mediaProgressTrack`, buffered white 18 %, fill `mediaProgress`, 14 px knob on hover, time bubble above the pointer; pending-seek mark until the engine confirms), total, volume (`media-volume`/`media-volume-muted` `"Silenciar"`/`"Activar sonido"`, 72 px bar, `mediaScrimInk` fill), `file-image` `"Guardar este fotograma"` (films), `settings` `"Audio, subtítulos y velocidad"`. Seek and volume step as Qt (5 s, 0.05).
- Stream menu (app `menu` over the stage, above the button): sections `"Audio"` (when > 1), `"Subtítulos"` (`"Sin subtítulos"` first), `"Al terminar"` (`"Detenerse"`, `"Seguir con la carpeta"`, `"Repetir"`), `"Velocidad"` as a row of small capsules `"0,5×"`, `"0,75×"`, `"Normal"`, `"1,25×"`, `"1,5×"`, `"2×"` (decimal comma, new); current = `check` or primary capsule.
- Track open (music board 2): ambient of its cover, cover 240 (max 40 % width) radius `lg` with a drop shadow, title 17/600, `"artist · album"` 13 `textMuted`, T1 without the frame button. Replaces the Qt state word.
- Stage states: `"Cargando…"` centred over the ambient until the full decode arrives (the thumbnail is the poster meanwhile); decode refusal (danger, Qt texts); playback error (glyph `circle-alert`, name, danger text; no transport); frame saved → base notice above the transport.

### Shared pieces (Fluorita builds them; Siderita consumes them after `FLU-RUST-1` lands)

| Piece | Where | Public shape (names are the plan's to fix) |
|---|---|---|
| Pointer area | new `ViewKind::PointerArea` in `celestina-ui` (`view.rs`, `tree.rs`, `input.rs`, `interaction.rs`), `celestina-app/src/controls/pointer_area.rs`, `CursorShape` in `celestina-wayland/src/input.rs` | `view::pointer_area(key, PointerSpec { cursor: CursorShape, cursor_regions: Vec<(Rect, CursorShape)> /*node-local; first hit wins, else cursor*/, drag_cursor: Option<CursorShape>, buttons: ButtonMask /*LEFT, MIDDLE, RIGHT*/, wheel: bool, focusable: bool }) -> View`; the host picks the shape from `cursor_regions` on each motion before the event reaches the app, so a cursor follows the hit position with no frame of lag (Calcita: `Text` over glyph runs, `Pointer` over links, `Crosshair` for ink); the app updates the regions with its next view; events `UiEvent::Pointer(Key, PointerEvent { phase, pos: (f32, f32) /*node-local logical px*/, button: Option<PointerButton>, mods: KeyMods, clicks: u8 })`, `PointerPhase::{Enter, Move, Press, Drag, Release, Cancel, Leave, Wheel { dx, dy, notches }}`; `Wheel` carries `mods` like every phase (`Ctrl`+wheel zoom); a press captures the pointer until release: `Drag` and `Release` keep reporting node-local `pos` past the node edge, negative or beyond the size included (autoscroll during a selection); `Cancel` on `Escape` or pointer loss while captured; `cursor` while hovered, `drag_cursor` while captured; no drag threshold and no data-drag `DragStart`; interactive children take their own hits. `CursorShape` keeps `Default`, `Pointer`, `Text` and gains `Grab`, `Grabbing`, `Crosshair`, `Move`, `EwResize`, `NsResize`, `NotAllowed`. Consumers: Fluorita (pan, crop, mark drag, ink), Calcita (page drag-select, ink, moving annotations), Siderita (rubber-band selection) |
| Virtual grid | `celestina-app/src/grid.rs` (+ tests) | `GridState { cursor, scroll }` with `key(ListKey, cols, rows_visible) -> ListOutcome`; `grid(key, &GridState, count, GridLayout { min_cell, gap, aspect }, viewport: (w, h), build_cell: FnMut(usize, cell_size) -> View) -> View`; builds only visible rows + margin over `list`'s row machinery; cells keyed by the app's id |
| Media cell | `celestina-app/src/controls/media_cell.rs` | thumbnail (`ThumbState`), duration pill, missing glyph, checkbox, selected/cursor looks, glance overlay; used by the grid and by Siderita's thumbnail views |
| Media stage | `celestina-app/src/controls/media_stage.rs` + `celestina-app-kit/src/media.rs` | kit (host-free): `ZoomState` (level, centre, `wheel(delta, anchor)`, `toggle(at)`, `pan(dx, dy)`, `clamp`), `IdleClock` (2.5 s, pinned by pause/menu/focus, reduced motion), `GrowFrom` (rect → window, 200 ms); app: `media_stage(picture: Option<ImageHandle>, ambient: Option<ImageHandle>, &ZoomState, chrome: Vec<View>) -> View` |
| Chrome capsule | `celestina-app/src/controls/media_chrome.rs` | `media_capsule(children)` (`mediaScrim`), `media_arrow(dir)`, `filmstrip(items, current)` |
| Transport | `celestina-app/src/controls/transport.rs` | `TransportModel { position, duration, buffered, pending_seek, playing, volume, muted, frame_button, streams_open }` → view; events `PlayPause`, `Seek(t)`, `Volume(v)`, `Mute`, `Frame`, `Streams` |
| Second windows with controls | `celestina-app/src/host/windows.rs`, `app.rs`, `celestina-app-kit/src/window.rs` | `SecondWindowSpec` gains `input: WindowInput::{Raw, Controls}` (default `Raw`, Magnetita unchanged); a `Controls` window gets the main window's routing: hit test, hover, focus ring, keys to the focused control, text fields with IME, its own `modal`/`menu`/`notice` layers, `UiEvent`s delivered through `App::window_event(id, ev, cx)`; `AppCx` gains `close_window(id)`, `raise_window(id)`, `set_window_title(id, …)`; close request → `App::window_close_requested(id) -> bool`. Second consumer: Calcita (one window per document in one process) |
| Player on a client | `celestina-video` | `Player::attach(client: libmpv2::Mpv, cx) -> Result<Player>` (render context on a client handle of an engine-owned core; the core outlives it); `Player::new` unchanged for Magnetita |
| Still formats | `celestina-image` | §Decisions 1 and 2: the extension list and decoders behind `decode_thumbnail_file`/`decode_cover_file` |
| Offscreen raster | `celestina-paint` | §Decisions 3: `render_offscreen(size, draw: FnOnce(&mut Painter)) -> Rgba8` within the GL max texture size, tiled above it |
| Thumbnails | `fluorita/rust/src/thumbnails.rs` (crates under `celestina-rs/` never link `celestina/crates`, so the writer sits in the app; cache naming and keys reused from `fluorita-engine` `artwork`) | `cached(path) -> Option<PathBuf>`, `ensure(path, size) -> Result<PathBuf>` (images: `celestina-image` decode + PNG; films and covers: the engine's artwork pass), freedesktop `normal`/`large` |

Siderita's quick look (`siderita/qml/dialogs/QuickLookView.qml`) maps to `media_stage` + `ZoomState` + `↑`/`↓` stepping; its media preview (`MediaPreview.qml`) to `media_stage` + `transport` over a `celestina-video` player attached to a `fluorita-engine` session; its grid views to `grid` + `media_cell`.

### Edit window (section 6; E2)

- Opened by `fluorita-rust --edit PATH` or `org.celestina.Fluorita1.Edit(s key)` (Rust build: same interface on its own name until the switch): one window per file, title `"Editar — NAME"`, the library window untouched (hidden when started by `--edit`), a second request for the same file raises it. Size: 1280×800, at most nine tenths of the screen; min = the tool capsule's width + 32 (capped at nine tenths), min height 360. niri floats it by the existing title rule.
- From the library (menu `Editar`, viewer `pencil`, `Ctrl+E`) the same editor view fills the main window's stage, as Qt does.
- Top bar 48 (`space.lg` sides): title = file name 17/600, then `"W × H · Sin pérdida"` or `"· Imagen nueva"` (caption, `textMuted`); at its end `undo` `"Deshacer"` (`Ctrl+Z`), `redo` `"Rehacer"` (`Ctrl+Shift+Z`), divider, capsule `"Guardar solo la editada"`, primary capsule `"Guardar ambas"` (`Ctrl+S`), divider, `x` `"Cerrar"` (`Ctrl+W`). Saves off until there is a change; while saving: `loader-circle` spinning + `"Guardando…"`, everything off.
- Room: the picture fitted above the capsule (16 sides, 84 bottom), hairline `hairlineCard`; caption under it: `"Se guardará como PNG"` (format change) or the crop size.
- Tool capsule (glass, bottom 16, height 48): `rotate-ccw` `"Girar a la izquierda"`, `rotate-cw` `"Girar a la derecha"` (new icon), `symlink` `"Voltear en horizontal"`, `symlink` rotated `"Voltear en vertical"`, divider, toggles `crop` `"Recortar"`, `type` `"Texto"`, `pencil` `"Trazo"`, `minus` `"Línea"`, `arrow-right` `"Flecha"`, `square` `"Rectángulo"` (new icon), `circle` `"Elipse"` (new icon), `paintbrush` `"Resaltar"`, `eye-off` `"Ocultar"`, divider, `zoom-in` `"Acercar"`, divider, six ink swatches 24 (inner 14, current 20 with `canvas` + `text` rings): `danger`, `warning`, `success`, `accent`, `text`, `canvas` (was a second `text`). Scrolls when wider than the window (Qt rule).
- Crop (new feedback): while dragging, the outside dims (black 45 %), a dashed `text` frame with four 12 px white corner marks, caption `"W × H · suelta para recortar · Esc cancela"`; release applies as today.
- Marks: as Qt (sizes from the image, ink, highlight 35 %, redaction `surfaceStrong` + `eye-off`); a selected mark has the focus ring and now also moves by drag (new; arrows 1/10 px kept); no resize handles. `[`/`]`, `Delete`, `Esc` as Qt.
- Text: base dialog 360, title `"Texto"`, field `"Escribe aquí"`, ghost `"Cancelar"`, primary `"Colocar"`.
- Close with changes: base dialog, title `"Cambios sin guardar"`, text `"Esta imagen tiene cambios sin guardar."` (`"Este vídeo …"` for a trim), ghost-danger `"Descartar"`, `"Guardar solo la editada"`, primary `"Guardar ambas"` with focus; `Esc`/scrim cancel.
- Saved page: result fitted (60 % width, radius `md`), draggable out as a `text/uri-list` copy (existing `celestina-app-kit` drag + `celestina-wayland` `dnd`); the Qt outcome text; capsules `pencil` `"Seguir editando"`, primary `"Cerrar"`.
- Save outcomes, adoption into Selenita's history, output format rule, Trash on replace: unchanged (`fluorita-engine` `edit`, `landing`; `fluorita/src/adopt.rs` moves to the Rust app as is).

### Trim (section 7)

- Same window and top bar (title = file name, `"Vídeo · m:ss · N fps"`; no undo/redo).
- Film fitted (16 sides, 168 bottom). Under it: clocks row (`"Inicio"` + start, centre `"Se conserva "` + span + `" · Vídeo nuevo"`, `"Final"` + end; values 600, `m:ss,mmm` with comma as Qt); track 52 high of 12 frames (still frames from the existing `ffmpeg` child at even times, dimmed 45 % outside the kept span); kept span framed by a 3 px `accent` border with 14 px side handles carrying a 3×16 `accentInk` grip; playhead 2 px `text` extending 8 above and below; container notice in `warning` (Qt text); play 44 (`text` disc) `"Reproducir el tramo"` (`Espacio`) centred at the bottom.
- Saving: `"Recortando…"`, 256×4 progress, capsule `circle-stop` `"Cancelar"`. Keys and refusals as Qt (one frame, `Shift` one second, `Home`/`End`).

### States (section 8)

| State | Look | Copy |
|---|---|---|
| no folders (new) | centred `folder-plus` 40, title, text, primary `"Añadir carpeta…"` | `"Aún no hay carpetas"`, `"Fluorita enseña las fotos, los vídeos y la música de las carpetas que elijas, y no mira nada más."` |
| scanning | spinner + text | `"Explorando tus carpetas…"` |
| thumbnails pending | cell pulse | — |
| empty folder | `image` glyph + text | `"No hay nada compatible en esta carpeta"` |
| empty library | same | `"No hay medios en tus carpetas"` |
| search, nothing (new) | `search` glyph + text | `"Nada en «FOLDER» se llama «QUERY»"` |
| scan error | `circle-alert` danger + title + line | Qt error text; second line `"Las carpetas siguen como estaban."` (new) |
| missing file | cell look; Propiedades warning | `"Este archivo no está donde la biblioteca lo vio por última vez"` |
| drop over window | `accent` rim + `accentSoft` wash + capsule `files` | `"Suelta para abrir N archivo(s)"` (new); rules and the non-local notice as Qt |
| narrow (420×320) | rail, search button, 2 columns | — |

- Dialogs move to the base modal (360; 440 for the metadata forms) with written verbs: properties dialog `"Propiedades"` (title = name, key–value rows `"Tipo"`, `"Carpeta"`, `"Tamaño"`, `"Medidas"` (new), `"Modificado"`, `"Ubicación"`; primary `"Cerrar"`); file data dialog `"Datos del archivo"` (image: `"Esta imagen lleva"` + rows `pin` `"Dónde se hizo"`, `camera` `"Con qué se hizo"`, `calendar` `"Cuándo se hizo"`; audio: four fields `"Título"`, `"Artista"`, `"Álbum"`, `"Artista del álbum"`, ghost capsule `image` `"Elegir portada…"`; read-only formats: fields off + the Qt reason; buttons ghost `"Cerrar"`, `"Reemplazar"`, primary `"Guardar una copia"`).

### App structure

- New package `fluorita/rust/` (binary `fluorita-rust`), as `grafita/rust/`: `app.rs` (state, messages), `library.rs` (side list, top bar, gallery, music), `stage.rs` (viewer, player, glance), `edit.rs`, `trim.rs`, `dialogs.rs`, `batch.rs`, `copy.rs` (`language-contract: product-copy`), `activation.rs` (`celestina-app` activation + `Fluorita1.Edit`), `workers.rs` (engine worker, library work, thumbnails, `ffmpeg` trim and frames on threads publishing through the window's `Sender`).
- Moved from `fluorita/src` unchanged in logic (copied while Qt builds; Qt copies deleted at the switch): `adopt.rs`, `folders.rs`, `image.rs`, `mpris.rs`, `recipes.rs`, `trim/run.rs`, `library/{project,detail}.rs`, the `copy.rs` files. Rewritten: every CXX-Qt adapter (`library.rs`, `player.rs`, `editor.rs`, `metadata.rs`, `batch.rs`, `trim.rs`, `activation.rs`, `appearance.rs`, `thumbnails.rs`, `main.rs`), and `rasteriser.rs` over the offscreen raster (§Decisions 3).
- `fluorita-engine` additions (additive, Siderita's Qt tests unchanged): `MpvSession::client()` over the existing `Instance::client` (a client handle for `Player::attach`, `None` after close), still frames for the trim track. `RenderHandle` stays for `fluorita-qt` until Siderita's switch.

## Copy changes

New: `"Aún no hay carpetas"` and its line; `"Nada en «FOLDER» se llama «QUERY»"`; `"Las carpetas siguen como estaban."`; `"Suelta para abrir N archivo(s)"`; `"Volver a la biblioteca"`; `"Mover a la papelera"` in the batch bar; `"Medidas"`; `"Cambios sin guardar"` (title); `"Cancelar"`/`"Colocar"` (text dialog); `"Elegir portada…"`; `"Seguir editando"`/`"Cerrar"` as capsules; `"Inicio"`, `"Final"`; `"Reproducir el tramo"`; `"Recortando…"`; `"suelta para recortar · Esc cancela"`; decimal comma in speeds; `"1 elegido"` (Qt had only the plural). Removed: the lowercase player state words as visible text (kept as accessible names).

## Decisions (author, 2026-12-18)

1. **HEIC, AVIF, JXL stills** (604 HEIC in the mapped roots; 0 AVIF, 0 JXL). Chosen (a): decode through an `ffmpeg` child (host 9.1 decodes HEIC tile grids with orientation, AVIF via libdav1d, JXL via libjxl), bounded (time, output size via `-vf scale`, rawvideo RGBA on stdout, size cap), thumbnails cached as PNG so a grid decodes once; lives in `celestina-image` (`external.rs`) so Siderita's quick look gets it. Rejected: (b) link libheif/dav1d; (c) unsupported.
2. **gif, bmp, ico, tiff** (0 files today). Chosen (a): `image` features `gif`, `bmp`, `ico`, `tiff` on the workspace pin `=0.25.6` (pure Rust), with the audited-formats comment in `celestina/Cargo.toml` rewritten; animated GIF shows its first frame. Shared file.
3. **Edit rasterisation.** Chosen: femtovg offscreen in `celestina-paint` (no new dependency; GL on the loop thread for the draw, readback and encode on a worker; tiled above the GL max texture size; text through the same cosmic-text atlas). Rejected: `tiny-skia` on a worker (new dependency).

Also shared: icons `circle`, `square`, `rotate-cw` (Lucide, ISC as the set) into `celestina-style/icons`.

## Risks

| Risk | Answer |
|---|---|
| Render context on a client handle never measured | first chunk proves it in a test with the core's lifetime (render context dropped before the client; engine closes the core after); fallback: `Player` owns the core and the session drives a client handle (§Approaches) |
| A 50 MP HEIC (6120×8160) | decode bounded to the screen size × zoom factor; full decode only for edit/save; `"Cargando…"` meanwhile |
| Grid with 1 500 cells and thumbnails | only visible rows built; loader keyed and cancelled on scroll (`pictures::Loader`); cache hits never decode |
| Offscreen raster on the loop thread | one draw per save, readback on the loop, encode on a worker; measured with `--metrics` |
| Two Fluoritas during validation | different app ids and bus names; same catalogue, sources and recipe files (same formats); the Qt build keeps `org.celestina.Fluorita` and MPRIS name until the switch |
| WebP output | `image` 0.25 writes lossless WebP only; the fixed-quality rule for WebP becomes lossless (larger files), noted in evidence |

## Calls made (author can overrule)

- New copy and looks listed above (counts in the side list, music columns, batch trash and progress, crop feedback, drag to move a mark, black swatch, trim frames, written dialog verbs).
- `M` mutes (new key).
- Unit id `FLU-RUST-1` as a `suite` unit (touches the toolkit); switch `FLU-RUST-2`.
- No fake mode beyond tests: the engine's existing fakes drive the app's tests.

## Settled after the builder check (spec author's calls)

- **Second window:** everything of the edit window (text dialog, menu, modal, `Esc`, `Ctrl+Z`, drag-out of the saved result) runs in the second window; the controls-window chunk comes before the editor chunk. No process fallback.
- **Player on a client:** the first video chunk proves `Mpv::create_client` + `create_render_context` in a test. Any fallback stays additive to `MpvSession` and `RenderHandle` (`fluorita-qt` and Siderita unchanged); a fallback that needs more stops and asks.
- **One video picture at a time per window:** the hover glance and the stage share one `Player` slot; a new glance or opening the stage closes the previous session first.
- **Thumbnails lazily:** `ensure` runs for visible cells (plus the list margin) through the keyed loader, never for a whole root at scan. At most 2 decode workers; at most 1 `ffmpeg` child for stills and frames at a time (trim has its own). The cache follows the freedesktop rules both builds already use (`Thumb::URI` = `file://` URI, `Thumb::MTime` = seconds, write to a temporary name then rename).
- **Two builds side by side:** catalogue, sources and recipes are written by temporary file + rename today (`fluorita-engine` `catalogue_store`, `landing`); the last writer wins, as with two Qt windows today. No lock added. Validation says not to edit the same file in both builds at once.
- **One draw for marks:** the stage overlay and the saved raster use the same walk over `fluorita-core`'s composition (image px → view by one transform), drawn through `celestina-paint`; only the target differs (window vs offscreen).
- **Zoom decode:** no region decode. The full picture is decoded once to at most screen size × 4 (each side ≤ `MAX_TARGET_DIMENSION`), then zoom samples it; 50 MP HEIC through `ffmpeg` with `scale` to that bound. Pass: no decode on the loop thread and the buffer within `celestina-image`'s caps.
- **Tests:** host-free pieces in `celestina-app-kit` unit tests (`ZoomState` anchor maths, `IdleClock`, `GrowFrom`, grid cursor maths); views through `celestina-app` `controls/testing.rs` (layout, hit, keys, focus); pending seek and confirmations in the app's tests over the engine fakes. Look parity is the author's validation (VAL rows); no screenshots.
- **Names until the switch:** MPRIS `org.mpris.MediaPlayer2.fluorita_rust` (the `BUS_NAME` constant becomes a parameter when `mpris.rs` moves), app and activation `org.celestina.FluoritaRust`, `Fluorita1` interface served on that name; the shell and Siderita keep calling `org.celestina.Fluorita` (Qt) until `FLU-RUST-2`.
- **Landing tier and order:** toolkit chunks first, app after; the battery runs once for the delivery; tier and dependent projects come from `land-unit.py` (BLD-2), settled in the plan.

## Amendment (author, 2026-12-18, during FLU-RUST-1)

- `celestina-app` reached the crate size cap (20,000 lines). The grid, media cell, media stage, chrome capsules and transport live in a new crate `celestina/crates/celestina-media` over `celestina-app` (author: "A, crate nuevo"); consumers import `celestina_media::…`. Shapes are unchanged. `ZoomState`, `IdleClock` and `GrowFrom` stay in `celestina-app-kit` `media`. The pointer area's view lives in `celestina-ui` (`view::pointer_area`), re-exported by `celestina-app` `controls`.

## Left to the builder

- Private names; grid key handling details beyond the listed keys; filmstrip length; the glance session's size cap; how the stage interpolates the grow; thumbnail sizes per cell (`normal` 128 vs `large` 256 by device px).
