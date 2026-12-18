# Siderita in Rust: design

- **Status:** approved 2026-12-18. Window: B (today's layout ported) with today's opaque boxes. Menus: M2. Progress: P2, moved to B's info panel. Picker: S1. Read errors: E1.
- **Look reference:** three preview pages, each with today's Qt look rebuilt from the QML beside the proposal:
  - batch 1, `"Siderita en Rust · vista previa 1"`: <https://claude.ai/artifact/X8rKhfNDZusDSZsv11imEQ> (main window);
  - batch 2, `"… vista previa 2"`: <https://claude.ai/artifact/TFRFJ8KcXdS2eaUcb9KpBS> (menus, dialogs, clipboard, drag, progress, notices);
  - batch 3, `"… vista previa 3"`: <https://claude.ai/artifact/L8ZxxstTq3zR3AUvRfYPLM> (progress in B, picker, quick look, editor, usage, phone, states).
- **Sources outside the repository:** the generator is in `/home/toni/CODIGO/docs/planes/2026-12-18-siderita-preview-artefactos/` (`src/*.js` hold every proposed string and size). The Qt reference notes, read from the QML and the adapter, are in its `qt-reference/`: `siderita-qt-main-window.md`, `siderita-qt-menus-dialogs.md` and `siderita-qt-batch3.md`.
- **Rejected:**
  - window A (suite frame with the path in the bar) and C (tabs in the bar);
  - menu M1 (today's order);
  - progress P1 (the corner dock);
  - picker S2 (today's 38 px rows);
  - read error E2 (an error page inside the card).
- **Inputs:**
  - the app base design [`2026-12-06-app-base-design.md`](2026-12-06-app-base-design.md);
  - the Fluorita design [`2026-12-18-fluorita-rust-design.md`](2026-12-18-fluorita-rust-design.md), §Shared pieces;
  - the Grafita design [`2026-12-18-grafita-rust-design.md`](2026-12-18-grafita-rust-design.md): the editor, the portal chooser and the foreign export;
  - `siderita/AGENTS.md`, `STATUS.md`, `VALIDATION.md`;
  - [content activation](../../contracts/content-activation.md).

## Intent

Siderita is the suite's file manager. It is also the desktop's `FileChooser` portal backend (`org.freedesktop.impl.portal.desktop.celestina`) and its `org.freedesktop.FileManager1`. It is the last app of the Rust program. The following go:

- the Qt window: the CXX-Qt adapter `siderita/src`, `siderita/qml` and `siderita/cpp`;
- `celestina-rs/crates/siderita-qt`;
- once nothing links it any more, `fluorita-qt`.

The pure crates stay the owners of the file domain: `siderita-core`, `siderita-ops`, `siderita-archive` and `siderita-embedded`.

## Goals

- Every flow of the Qt window and of the portal picker, in the approved look, on `celestina-app`.
- The toolkit gains what Siderita needs and what later apps reuse:
  - filled content icons;
  - richer menus;
  - wider dialogs and sheets;
  - a file clipboard;
  - drag actions;
  - the foreign import, which parents a window to another app's window.
- Siderita consumes the pieces Fluorita adds: the pointer area and second windows with controls (in `celestina-app`), and the grid, the media cell, the media stage and the transport (in `celestina-media`).

## Non-goals

- No change to the file domain's rules: loss-free operations, conflicts, trash, archives, path keys, search bounds. Crate changes are additive and the Qt build's tests keep their counts.
- No new feature beyond the marked items (§Copy and behaviour changes).
- No light scheme (`tokens.toml` has only `[scheme.dark]`), no AT-SPI (base `A11Y`).
- No indexing search, thumbnails of documents or network locations (none today).

## Anti-goals

- File IO, D-Bus, a scan, a thumbnail decode or an archive pass on the loop thread.
- A write that can lose data, or that skips `siderita-ops`.
- The Rust build claiming `org.freedesktop.impl.portal.desktop.celestina` or `org.freedesktop.FileManager1` before the switch, or touching `portals.conf`.
- A name shown or acted on through a lossy string: names that are not UTF-8 are displayed lossily, but every action uses the path key's bytes.
- `unsafe`, a new C library, or running any app against the author's live session.

## Constraints

- **Landings.** One code landing, `SID-RUST-1`: toolkit and app together. `SID-RUST-2` (claim the names, remove Qt) comes only on the author's word after validation. Siderita lands last of the three apps: after `FLU-RUST-1` and Calcita's delivery.
- **Unit and freezing.** The delivery touches `celestina/crates/*`, so it is a `suite` unit, `unit/suite/SID-RUST-1`, like `FLU-RUST-1`. `siderita` keeps `frozen = "2026-12-18"` in `docs/projects.toml` until `SID-RUST-2`. The new app's `verify-production.sh` takes the dependent form of `cuprita/scripts/verify-production.sh`, and its `production_inputs` lists every linked `celestina/crates/*`.
- **No smoke** (author, 2026-12-17). No smoke phase, no nest, no screenshots. New toolkit code lives in zones the smoke map already claims (`celestina/crates/celestina-app`, `-app-kit`, `-wayland`, `-paint`), so `scripts/check-smoke-paths.py` needs no new claim.
- **Dependency on Fluorita.** Chunks that need Fluorita's shared pieces start after `FLU-RUST-1` is on `main` (plan, Deliveries). Fluorita's pieces are consumed and never edited. Asks go to the coordinator.
- **Ownership** (coordinator, 2026-12-18; all edits additive, existing callers unchanged, test counts the same). Mine:
  - `siderita/` and the `siderita-*` crates;
  - in `celestina-wayland`: `data_device.rs` (clipboard file types), `foreign.rs` (import half), `dnd.rs` and `drop_target.rs` (copy/move actions), `surface.rs` and `runtime.rs` (importer binding, `set_parent_of`);
  - a new module for the filled icons;
  - `celestina-app/src/menu.rs` and `modal.rs` (440, 540 and sheet sizes).
- **Crate size** (`scripts/check-crate-size.py`, cap 20 000 lines, the baseline only goes down). `celestina-app` is near the cap after Fluorita's chunk 1 (19 866 lines). So:
  - Siderita's net change to `celestina-app` is at most zero lines. The host hooks it adds are paid for by host-free code moved out to `celestina-app-kit` (3 822 lines): the menu model and row drawing, and the dialog sizing.
  - Everything new that needs no host goes to `celestina-app-kit` (filled icons, menu rows, dialog sizes) or stays in Siderita (the file clipboard formats).
  - Each chunk that touches `celestina-app` records its line count before and after in the evidence.
  - Fluorita's grid, media cell, stage, chrome and transport live in the new crate `celestina/crates/celestina-media` (author, 2026-12-18); Siderita imports them as `celestina_media::…`.

  `celestina-app/src/app.rs` and `host.rs` are Fluorita's files in `FLU-RUST-1` (second windows, pointer area). Siderita's edits there (file clipboard API, drag actions, `SecondWindowSpec.parent`) go in chunks that start only after `FLU-RUST-1` is on `main`, built on its API.
- **Dependencies:** no new crates expected. Siderita's current ones carry over: `zbus`, `async-channel`, `zip`, `tar`, `grafita-core`, `fluorita-core`, `fluorita-engine`, `hematita-core`, `celestina-settings`, `celestina-core`. A new one needs the author's approval.
- **Copy** is Spanish, taken from the Qt strings (QML, `siderita/src/**`, the domain crates' messages), except where the previews changed it (§Copy and behaviour changes).

## Approaches

| Choice | Picked | Rejected and why |
|---|---|---|
| Window | B: today's layout (side panel 220, info panel, heading that retires, floating path and search pills, card, bottom capsule) in today's boxes | A suite frame (bar 48, side list 208, status line): the author kept today's shape; C tabs in the bar: same |
| Menus | M2: today's items and conditions, grouped by separators, key hints, app icons in `Abrir en` | M1: today's flat order |
| Progress | P2 in B: a row of the info panel, callout above it; the bottom capsule under 820 | P1: rings over the list's corner hide rows |
| Picker rows | S1: the main window's rows (52, filled icons, thumbnails) and a list/grid toggle | S2: a second list to keep, no thumbnails |
| Read errors | E1: stay in the previous folder, one Spanish error notice | E2: enters a location it cannot show, history moves |
| App layout | new package `siderita/rust/` (binary `siderita-rust`), adapter code moved from `siderita/src` where it has no Qt | rewrite of pure modules: 22 of 57 files carry no Qt type |
| Picker window | second toplevel of the Siderita process (Fluorita's `WindowInput::Controls`), parented through the foreign import | a process per request: the portal service would spawn and route windows |
| Rubber band | Fluorita's pointer area over the list | the base `DragWatch`: built for data drags, no capture past the edge |
| Filled icons | new module `celestina-app-kit/src/file_icon.rs` (host-free geometry and colours) and its control, both in `celestina-app-kit` | in `celestina-paint`: the folder recipe is a design rule, not a paint primitive |

## Design

### Window (batch 1, B)

- 1120×720, min 680×480 (Qt values, `settings.rs`).
- App id `org.celestina.SideritaRust`, binary `siderita-rust`, activation name the same until the switch; then `org.celestina.Siderita` / `siderita`.
- Background: compositor glass tint, as every app window.
- Geometry, roles and strings follow `qt-reference/siderita-qt-main-window.md` §1–§10 one to one:
  - side panel 220 at 16,16 (from 820 wide), its rows 34;
  - info panel below the side panel;
  - document region at x 252;
  - heading 60 that retires with wheel travel (span 120, hysteresis 160);
  - path pill and search pill 42 (search expands to `min(360, W·0.42, W−188)`);
  - tabs 36, context pills 40;
  - card radius 20 in `card` fill with `hairlineCard`;
  - details header 29;
  - bottom capsule 102×34 (hidden toggle, view menu, size card).
- **Views:** list (rows 52, tile 34, divider from x 56), details (columns `"Nombre"`, `"Tamaño"`, `"Fecha"`, `"Tipo"`, sortable) and grid (cells 104×132, tile 72). Hidden files at opacity 0.5; cut entries at 0.4 and in italics. Sizes and dates use today's formats (`format.rs`).
- **Content icons:** filled folders following the `CelestinaFolderIcon` recipe (`tokens.toml` `[icon]`), with emblems for the XDG folders and custom ones; files use the `CelestinaIconShapes` outlines with the vertical gradient; tones come from the `glyph*` tokens and the six accents of `Color del icono`.
- **Selection:**
  - click, `Ctrl` toggle, `Shift` range;
  - rubber band over the card (pointer area, threshold 4 px, `selectionMarquee` + accent edge);
  - keys: arrows, `Home`/`End`, `PageUp`/`PageDown`, `Ctrl+A`, `Esc`;
  - inline rename with `F2` or a slow second click.
- **Search:** typing debounces 220 ms and starts a recursive search (`search.rs`, bounded walk). The context pill reads `«q» · N coincidencias · M carpetas exploradas` and has a stop button. Results show their parent path as the subtitle.
- **Path:** `Ctrl+L` turns the pill into a mono field. `~` and `file://` are accepted.
- **Navigation:** back/forward with the mouse buttons and `Alt+←/→`; no new buttons.
- **Tabs and trash:** tabs, middle click for a background tab, `Recientes`, and `Papelera` (two-step empty, restore all), as today.

### Side panel and info panel

- **Sections** `"LUGARES"`, `"DISPOSITIVOS"`, `"MÓVIL"`, `"FAVORITOS"`, `"MARCADORES"`, all collapsible. Rows are 34 high. Volumes have a mount state and an unmount button; phones come from Magnetita's `"Devices1"` contract.
- **Drops on the side panel:** a dropped folder becomes a bookmark, and a capsule `"Añadir «X» a Marcadores"` shows while hovering (new).
- **Info panel** (`qt-reference/siderita-qt-batch3.md` §E):
  - heading `"CARPETA"`, `"ELEMENTO"`, `"SELECCIÓN"`, `"PAPELERA"`, `"RECIENTES"` or `"BÚSQUEDA"`;
  - primary text;
  - detail lines, including `Directo <size>` and dates as `28 jul 2026 · 19:51`.
- **P2 row:** while operations run, the panel gains a last row (divider above, height 32) with an 18 px ring and `<verb> N %`, or `N operaciones` when there are several. Clicking it opens the callout above the panel:
  - for one operation: verb, name, detail, bar, `Pausar`/`Reanudar`, `Cancelar`;
  - for several: one row each.

  Under 820 the ring (26, with the count when there are several) joins the bottom capsule and opens the same callout. Verbs and details are today's (`Copiando…`, `12.4 MiB copiados`, `3 de 12`).

### Menus (batch 2, M2)

- Items and their conditions come from today's QML (`qt-reference/siderita-qt-menus-dialogs.md` §1). Groups: open, edit, mark, trash, properties. Key hints go at the end of the row.
- **Entry menu:**
  - `"Abrir en"` lists Grafita (files), Fluorita (media, or one folder), Calcita (PDFs), Hematita (one folder) and `"Enviar al móvil"`, each with its app icon from `celestina-style/icons/apps`;
  - `"Color del icono"` is a submenu of `"Automático"` plus six swatches;
  - in `Papelera`: `Restaurar` and `Eliminar permanentemente…`, which now confirms (danger).
- **Other menus:** the folder background (`Pegar` lit while the clipboard holds files; `Deshacer …` only when there is something to undo), the path, a place, a volume (`Cambiar nombre`, `Formatear…` only off-system) and a bookmark.
- **Base:** menus hang under their anchor as the base's do (an `xdg_popup` that may leave the window).

### Dialogs (batch 2)

The base modal (scrim and blur over the whole window), widths 360, 440 or 540. Buttons say the verb.

- `"Nueva carpeta"` / `"Nuevo archivo"` (360). An invalid name is shown under the field before creating (new) and the primary button turns off.
- `Renombrar N elementos` (540): find, replace, pattern (`#` numbers), start, a live preview with changes in accent, clashes in danger.
- `Comprimir` (360): name, a ZIP / TAR.GZ segmented control, a help line (new).
- Password (360), with a wrong-password state.
- `Ya existe` (440): `Omitir`, `Conservar ambos`, `Reemplazar` (the old copy goes to the trash, as today), `Cancelar`, and the `Aplicar a los N conflictos` checkbox.
- `"¿Eliminar para siempre?"` (360, new).
- `Formatear` (440): the five file systems with their hint lines, the name rule for FAT32, switches, a danger warning and a filled danger button.
- Properties (440).
- `Abrir con…` (440), with app icons.
- `Elegir icono` (540), the emblem grid.
- **Folder properties** (540, batch 3): the file rows plus `Contenido` and a section listing the four largest entries (usage rows), with `Abrir en Hematita`.

### Clipboard and drag

- **Copy and cut** set the selection with `text/uri-list` and `x-special/gnome-copied-files` (`copy`/`cut` plus URIs). Paste reads either; a cut pasted elsewhere completes as a move. There is no notice on copy or cut, as today.
- **Drag inside the window** moves; `Ctrl` copies.
  - Hovering a folder for 800 ms opens it, and the folder gets a 2 px accent outline.
  - A ghost label `Mover a «X»` follows the pointer (new).
- **Drop from another app** copies; `Shift` moves (wayland drag actions). While hovering, the card has an accent rim and a capsule `"Suelta para copiar N archivos aquí"` (new).
- **Drag out** carries `text/uri-list` and the compositor's drag icon.

### Notices and errors (batch 2, batch 3 E1)

- **The base notice**, centred at the bottom: information 4 s, error 10 s, up to two lines; a click or `Esc` dismisses it. Disk work (`Montando…`, `Formateando…`, `Cambiando el nombre…`) is a notice, not an operation.
- **Read errors (E1):** the window stays in the previous folder and shows one Spanish error notice, for example `No tienes permiso para abrir «root»`, `«planos-viejos» ya no existe` or `«notas.md» no es una carpeta`.
  - The English `scan …` text goes to the log only.
  - There is no second notice `No se pudo leer la carpeta`.
- **Loading:** no spinner. The previous folder stays; after 500 ms the notice `Leyendo carpeta…` appears (today's rule).
- **Empty states**, with today's texts: `"Carpeta vacía"` / `"No hay elementos que mostrar."`, `"Sin coincidencias"` / `"Prueba con otra búsqueda."`
- **Domain errors** are translated in the app, keyed on the domain error variant, never on the English text. The table is in batch 2 §7 and batch 3 §7.

### Quick look, editor, usage, phone (batch 3)

- **Quick look** (`Space`): a sheet `min(720, W−64) × min(H−80, 640)` with the name 15/600 in the header and the hint line of today. Arrows step to the neighbouring entry; `Enter` opens the entry in its app. The body depends on the kind:
  - image: fitted in the media stage;
  - text: mono, gutter, 128 KiB sample, plus `Editar` (new);
  - audio/video: media stage, transport and a player attached to a `fluorita-engine` session (after Fluorita);
  - folder: usage, i.e. crumbs, totals line, `usage_list` (42 %) and `treemap` (58 %), `Ir a la carpeta`, `Abrir en Hematita`, over `hematita-core` on a worker, as today;
  - anything else: `Sin vista previa`.
- **Embedded editor** (`Space` on editable text, `grafita-core` decides by bytes):
  - a sheet of the window minus 16/12;
  - the name, with `•` while dirty;
  - the conflict or error line;
  - the base editor control (Grafita's), wrapped;
  - a footer with `Ln N, Col N`, status, `Deshacer`, `Rehacer`, `Cerrar` and `Guardar`;
  - closing while dirty asks, as today.
- **Phone media** (`Alt+M` in a phone location): a 500 dialog with name, state dot, artwork 112, title, artist, progress, previous / play / next, `Sonar`, `Cerrar`.

### Portal picker (batch 3, S1)

- **Service:** `org.freedesktop.impl.portal.FileChooser` (`OpenFile`, `SaveFile`, `SaveFiles`), answering as today: URIs, `writable`, filters as `name\tpattern|…`, cancel on close, `Close()` withdraws.
- **Window:** a second window of the Siderita process, 780×560 (min 520×380). It is parented with `zxdg_importer_v2.import_toplevel(handle)` and `set_parent_of` when `parent_window` is `wayland:<handle>`, and is a plain window otherwise.
- **Layout:**
  - read-only side panel 190 (from 560 wide);
  - content box;
  - path and search pills;
  - in save mode, a name field 38;
  - the main window's rows (52) with thumbnails, and a list/grid toggle remembered per requesting app id (new);
  - bottom pills: hidden, view, filter (menu above, `"Todos los archivos"` first), the state text in the middle, `"Cancelar"`, the accept button (portal `accept_label`, else `"Abrir"`, `"Guardar"` or `"Elegir carpeta"`).
- **Rules from `qt-reference/siderita-qt-batch3.md` §A:**
  - modes, selection rules, keys;
  - the overwrite dialog `Ya existe` (base 360, today's text);
  - empty, filter, hidden-only and loading states;
  - the error is now Spanish.
- **Title:** the requester's title, else `"Abrir archivo"` / `"Guardar archivo"`.
- **Validation:** until the switch the Rust picker answers only on a private bus (tests and `--portal-bus ADDRESS`); the Qt build keeps the session's names.

### Activation and services

- `siderita-rust PATH…` and `org.celestina.Application1.Open` open tabs; a bare second launch raises the window (`celestina_core::activation`).
- `Abrir en` reaches running apps over `Application1`, as today (`suite.rs`). Send to phone goes through Magnetita.
- `FileManager1` (`ShowFolders`, `ShowItems`, `ShowItemProperties`): served by the Rust build only after the switch. Its handlers are tested on a private bus.

### Toolkit additions (mine)

| Piece | Where | Shape |
|---|---|---|
| Filled icons | new `celestina-app-kit/src/file_icon.rs` (+ control) | `FolderIcon { tone, emblem: Option<Icon> }`, `FileIcon { shape: FileShape, tone }` → paths and gradient stops from `[icon]` tokens; `file_icon(size, &Glyph) -> View`. Fluorita can use it later |
| Menu | menu model and row drawing moved from `celestina-app/src/menu.rs` to new `celestina-app-kit/src/menu.rs`; `celestina-app` keeps the popup and its keys | `MenuItem` gains `icon: Option<Icon>`, `key: Option<String>`, `swatch: Option<Rgba>`, `submenu: Vec<MenuItem>`; `MenuItemKind` gains `Separator` and `Section` (no `app.rs` change); existing constructors unchanged |
| Dialog sizes | new `celestina-app-kit/src/dialog.rs` (sizing maths); `celestina-app/src/modal.rs` calls it | `DialogSize::{Base, Wide /*440*/, XWide /*540*/, Sheet { max: (f32, f32), inset: (f32, f32) }}`, carried by the modal view itself (`modal::sized`), no `app.rs` change; default `Base` |
| File clipboard | `celestina-wayland/src/data_device.rs` (typed offers); `app.rs`, `host.rs` after `FLU-RUST-1` (hooks only); formats in `siderita/rust/src/ops/clipboard.rs` | generic typed offers: `AppCx::copy_typed(Vec<(mime, bytes)>)`, `AppCx::paste_typed(&[mime])`, answer `App::pasted_typed(mime, bytes)`; Siderita encodes `text/uri-list` + `x-special/gnome-copied-files` itself |
| Drag actions | `dnd.rs`, `drop_target.rs`; `UiEvent` in `celestina-ui`; `app.rs`, `host.rs` after `FLU-RUST-1` (hooks only) | source offers copy+move; drop reports the chosen action and position; `UiEvent::Dropped { bytes, action, pos }` |
| Foreign import | `celestina-wayland/src/foreign.rs`, `surface.rs`, `runtime.rs`; `SecondWindowSpec.parent` after `FLU-RUST-1` | `SurfaceCtl::set_parent_handle(&str) -> bool`; `SecondWindowSpec.parent: Option<String>` |

### Consumed (Fluorita, Grafita, Hematita)

- Fluorita: `celestina_app` `pointer_area` (rubber band) and `WindowInput::Controls`; `celestina_media` `grid` + `media_cell` (grid view, picker grid), `media_stage` + `ZoomState`, `transport`; `Player::attach` + `MpvSession::client()`, `WindowInput::Controls` second windows, still formats.
- Grafita: the editor control and `grafita-core` `Session::edit` (embedded editor).
- Hematita: `treemap`, `usage_list`, `hematita-core` usage scan.

### App structure

- New package `siderita/rust/` (binary `siderita-rust`):
  - `app.rs` (state, messages), `window/` (side, info, heading, bar, card, views), `menus.rs`, `dialogs/`, `ops.rs` (jobs, clipboard, drag, undo);
  - `quicklook/` (sheet, text, usage, media), `editor.rs`, `phone.rs`, `picker/` (service, window), `services.rs` (activation, FileManager1);
  - `thumbnails.rs` (freedesktop cache read; image thumbnails written with `celestina-image` and PNG, same keys as Fluorita's writer);
  - `copy.rs` (`language-contract: product-copy`, with the error table).
- **Moved unchanged** (copied while Qt builds; the Qt copies are deleted at the switch): `apps.rs`, `bookmarks.rs`, `devices.rs`, `drives.rs`, `favorites.rs`, `folder_views.rs`, `format.rs`, `fsformat.rs`, `icons.rs`, `localzone.rs`, `ownicon.rs`, `places.rs`, `properties.rs`, `recent.rs`, `search.rs`, `settings.rs`, `usage_session.rs`, `volumes.rs`, `controller/{actions,display,paste,pendingnav,sorting}.rs`.
- **Rewritten over the base:** everything that holds a Qt type, i.e. `controller.rs` and `controller/*` (state, scan, navigation, selection, fileops, jobs, marks, mounts, trash, find, notices, archive, drives, shell, session, view_options, watchreg, glyphs, keys), plus `portal.rs`, `dbus.rs`, `activation.rs`, `appearance.rs`, `media.rs`, `editor.rs`, `usage.rs`, `thumbnails.rs`, `pathkey.rs`, `preferences.rs`, `devicemodel.rs`, `suite.rs`, `main.rs`.
- **Domain crates:** additive changes only: a typed error variant where the app needs one for Spanish text.

## Copy and behaviour changes

New strings or behaviours; the exact text is in the generator sources named:

- M2 grouping and key hints; app icons in `Abrir en` (`src/dialogs.js` `entryItems`).
- `"Eliminar permanentemente…"` confirms: `"¿Eliminar para siempre?"` (`dialogs.js` `purge`).
- Inline name errors before creating; verbs on buttons; compress help line (`dialogs.js`).
- Drop capsules and the drag ghost label (`dialogs.js` `overlays`).
- Domain and scan errors in Spanish, one error notice per read failure (`boards2.js` and `boards3.js` `ERRS`).
- P2 in the info panel: `"Ver la operación"`, `"Ver las operaciones"`, `"N operaciones"` (`extra3.js`).
- `Editar` in the quick look of text; folder properties with the largest entries; picker list/grid toggle `Vista` (`extra3.js`).

## Decisions (author, 2026-12-18)

1. B, with today's opaque boxes behind the places and the content.
2. Batch 2 as proposed: M2, P2, confirm the purge, Spanish errors, `Crear`.
3. P2 moves into B's info panel.
4. S1 picker rows; E1 read errors.

## Risks

| Risk | Answer |
|---|---|
| Fluorita's pieces land late or change shape | chunks split: everything not needing them goes first; consumed interfaces named in the plan; a shape change is the coordinator's |
| Portal and `FileManager1` cannot be tried live before the switch | private-bus tests of every request shape; the author validates the picker after `SID-RUST-2` claims the names, with the Qt build as rollback |
| A window of 22 000 adapter lines rewritten | rewrite only what holds Qt; move the rest; the domain crates' tests are the behaviour lock |
| Two thumbnail writers (Fluorita's app, Siderita's app) | same cache keys and size buckets, tested against each other's file names; lift into a shared crate is a follow-up after both land |
| Non-UTF-8 names | path keys end to end; tests with a Latin-1 file name for rename, copy, trash, search and the picker answer |

## Calls made (author can overrule)

- The filled icons, the menu rows and the dialog sizing live in `celestina-app-kit`; `celestina-app` keeps only host hooks, with a net change of at most zero lines.
- No fake mode: tests use temporary folders, a p2p zbus pair for portal, `FileManager1`, UDisks2 and `Devices1`, and the bench.
- The picker list/grid choice is remembered per requesting app id, in Siderita's settings file under a new key.
- No visible back/forward buttons (B has none today); keys and mouse buttons only.

## Left to the builder

- Private type names.
- The split of `window/` modules.
- How the heading's retire travel is fed from list scroll.
- The callout's width (264 for one operation, 300 for several, from the preview).
