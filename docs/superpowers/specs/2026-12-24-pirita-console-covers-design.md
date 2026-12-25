# Pirita: console mode that fits, pad glyphs, SteamGridDB covers and footer ellipsis — design

- **Date:** 2026-12-24
- **Unit:** `PIR-4` (one delivery, one landing), stacked on `FIT-2`
- **Look reference:** the preview the author approved on 2026-12-24 with variants 1A, 2A, 2C, 3A, 3C, 4A and section 5, with real PlayStation glyphs from Kenney's Input Prompts (CC0) at the author's request. Record and screenshots: [`docs/evidence/2026-12-24-pirita-console-covers-preview.md`](../../evidence/2026-12-24-pirita-console-covers-preview.md).
- **Follows:** [Pirita design](2026-12-20-pirita-design.md), FIT-1 (its non-goal "SteamGridDB covers, a later unit" is this unit), [FIT-2](2026-12-24-app-fit-2-design.md).

## Intent

After FIT-1 the author found four things in Pirita. Console mode is laid out in fixed pixels for 2560×1440 and breaks in smaller windows. The hint bar shows keys even when a pad is in use. Programs have no covers. A long footer label is cut without an ellipsis, in Pirita, Turmalina and Fluorita. This unit fixes all four, plus two small faults found on the way (section 5).

## Goals

1. Console mode stacks its pieces and scales between 0.72 and 1 of today's sizes; nothing overlaps at any window size (1A).
2. The hint bar shows the glyphs of the device last touched: keys, a Sony pad's PlayStation glyphs, or a generic pad's positional glyphs (2A, 2C).
3. Covers come from SteamGridDB in the background, the highest voted first, with `"Cambiar portada"` to pick another one or an own file (3A, 3C).
4. A capsule label that does not fit its room ends in `"…"` while its accessible name stays whole (4A).
5. `"Gestionar"` gets an icon that exists, and the pad note goes (section 5).

## Non-goals

- No request for the API key on screen. Pirita never writes the key file and never logs the key.
- No hero or square art: one 2:3 grid per program (600×900). The console tiles crop its centre as today.
- No new action for △, □ or the PS button. In the shelf, `Input::Guide` stays `None`. The author may ask for △ → Opciones later, which is one line in `pad/map.rs`.
- No change to how the pad is read beyond its vendor id. No grabbing, as today.

## Anti-goals

- The key in a process's argv, a log line, a panic message or a URL.
- A network call or an image decode on the UI thread.
- A cover the person chose being replaced by a fetched one.

## Design

### D1 · Console layout (1A) — `pirita/src/console/view.rs`

The constants stay as the 2560×1440 design values. A `ConsoleMetrics` derived from the window size scales and places them:

- `k = max(0.72, min(1, H/1440, W/2560 · 1.25))`. Every size constant is multiplied by `k`. The text floors are title ≥ 63 and hints ≥ 17.
- Margin `M = round(clamp(W · 0.0375, 40, 96))`. Top bar at `round(clamp(H · 0.033, 24, 48))`.
- Pieces stack with no overlap: top bar; the tile row at `top + 120k`; title; the environment line; actions (`"Jugar"`, `"Opciones"`); cards. The title follows the row instead of sitting at `BODY_TOP`. The hints sit `48k` from the foot.
- Cards show only if they fit above the hints with `32k` to spare. Without them, `"sin jugar"` (or the played time) joins the environment line.
- The large art uses the height between the body top and the hints, at 2:3, right-aligned at `M`. It shows only when the text column keeps ≥ `900k` and the art is ≥ 300 tall.
- At 2560×1440 every size is today's. `BODY_TOP`, `CARDS_BOTTOM` and `ART_TOP` stop being positions.

### D2 · Pad glyphs (2A, 2C)

- **Vendor.** `pad/devices.rs` `open_pad` reads `device.input_id().vendor()`. `0x054c` gives `PadKind::Sony` (DualSense, DualSense Edge, DualShock 4); any other vendor gives `PadKind::Generic`. The reader posts `(PadKind, PadEvent)`, and `pad::spawn` takes `post: impl Fn(PadKind, PadEvent) -> bool + Send + 'static`.
- **Last device (2C).** The app keeps `last_input: InputDevice { Keys, Pad(PadKind) }`. A key or pointer event sets `Keys`, a pad event sets `Pad(kind)`. The hint bar draws from it and changes with a 200 ms fade, or at once under reduced motion.
- **Glyphs.** Kenney's Input Prompts 1.5a (CC0) are vendored into `celestina-style/icons/` as flat `pad-*` names, not the `icons/pad/` folder the preview named: a semantic icon resolves by file name with no subfolders (`celestina-paint/src/icon.rs` `semantic_path`). `LICENSE-kenney.txt` sits beside the other licences. White becomes the icon's tint. The red Kenney uses to mark a direction or a button becomes a second file, drawn over the first in `Role::Accent`.

| Name | Kenney source | Used for |
|---|---|---|
| `pad-cross` | `playstation_button_cross` | Sony · Accept |
| `pad-circle` | `playstation_button_circle` | Sony · Back |
| `pad-square`, `pad-triangle` | `playstation_button_square`, `_triangle` | glyph sheet only (no action today) |
| `pad-options` | `playstation5_button_options` | Sony · Menu |
| `pad-dpad` | `playstation_dpad` | both · Nav |
| `pad-dpad-lr`, `pad-dpad-lr-mark` | `playstation_dpad_horizontal` (white / red) | both · Nav left-right |
| `pad-south`, `pad-south-mark` | `switch_buttons_down` (white / red) | Generic · Accept (2A, by position) |
| `pad-east`, `pad-east-mark` | `switch_buttons_right` (white / red) | Generic · Back |
| `pad-menu` | `xbox_button_menu` | Generic · Menu |

The PS button has no Kenney glyph. It is `"PS"` at `Weight::Label` in a 2 px ring, drawn by the hint itself.
- **What shows.** Only actions with an effect on that screen. Shelf: Mover, Jugar, Opciones, Salir del modo consola. Game centre (`pirita/src/run/centre.rs` `hints`): Mover, Elegir, Seguir jugando. Glyphs are 52 px, beside today's 44 px key chips, both times `k`. `copy::CONSOLE_PAD_NOTE` goes.

### D3 · SteamGridDB covers (3A, 3C)

- **Key.** `~/.config/pirita/steamgriddb.toml` (`$XDG_CONFIG_HOME/pirita/`, beside `catalogue.toml`; `Dirs` gains `steamgriddb: PathBuf`), holding `api_key = "…"`. It is read on the worker when a batch starts, so the author's edit applies without a restart. It is read with a 4 KiB cap, and a missing file, an unreadable file or an empty key all mean "no key". `Debug` of the key type prints `ApiKey(…)`.
- **IO** (`celestina-rs/crates/pirita-io/src/steamgriddb.rs`, header comment). It uses the host `curl`, as `download.rs` does. The key travels on curl's stdin as a `--config -` header line, never in argv. Every request is HTTPS to `www.steamgriddb.com`, with a 15 s timeout and a 1 MiB JSON cap. Image downloads go through `download::fetch` with an 8 MiB cap, and only to an `https://` host that ends in `.steamgriddb.com`.
  - `search(curl, key, term) -> Result<Vec<GameHit>, SgdbError>`: `GET /api/v2/search/autocomplete/{term}`, with `term` percent-encoded as one path segment.
  - `grids(curl, key, game) -> Result<Vec<Grid>, SgdbError>`: `GET /api/v2/grids/game/{id}?dimensions=600x900&types=static&nsfw=false&humor=false&epilepsy=false`, ordered by `score` descending, then the order SteamGridDB gives (3C: no animated, nsfw, humor or epilepsy grids).
  - `SgdbError { NoKey, Rejected (401/403), Offline (curl could not connect or resolve), NotFound, TooLarge, Malformed, Io }`. JSON goes through `serde_json`, which is already a `pirita-core` workspace dependency; the manifest line justifies it.
  - The builder confirms the paths and field names (`data[].id`, `name`, `url`, `thumb`, `score`) against SteamGridDB's API v2 documentation before writing the parser, and pins them in fixtures.
- **Search term (3C).** The name is cleaned before the automatic search: a trailing `"Launcher"`, `"(x64)"`, `"®"` and `"™"` go, and spaces collapse. The dialog's field starts with the program's full name, and the person edits it.
- **When (3A).** On start, once for every program with no cover; on adding a program; on importing environments. One request at a time, at most one per second, with no notice. A search with no result is remembered for 30 days in `Dirs.art/missing.toml` (program id → date). A `Rejected` key stops all searches until the key file's mtime changes. `Offline` leaves the queue for the next start, or for the dialog's `"Reintentar"`. With no key, nothing is searched.
- **Which (3C).** The first grid of the first hit is the most voted one. It is decoded by `celestina-image` (png, jpeg and webp, bounded) and written atomically to `Dirs.art/<program id>.<ext>`. It sets `Program.cover` and the new `Program.cover_origin`.
- **Persisted.** `Program` gains `#[serde(default, skip_serializing_if = "Option::is_none")] cover_origin: Option<CoverOrigin>` with `CoverOrigin { Imported, SteamGridDb { grid: u64 }, Chosen }`. Old catalogues load as `None`, which is treated as `Imported` when `cover` is set. Automatic search skips `Chosen`, and skips any program with a cover.
- **Arrival.** The tile's cover fades in over 200 ms (reduced motion: at once). The tile keeps its size, so the name and the meta line do not move.
- **`"Cambiar portada"`** (`pirita/src/app/cover_dialog.rs`, header comment). It opens from `"Más acciones"` on the program page, or by pressing the program's cover. It is a `DialogSize::XWide` dialog with:
  - the title `"Portada de `"<name>"`"`;
  - a search field prefilled with the name;
  - a four-column grid of 2:3 thumbnails, most voted first, under the line `"N portadas de SteamGridDB, de más a menos votada"`;
  - `"Elegir archivo…"`, which opens the portal with an image filter, then copies the file (bounded decode, atomic write), with `cover_origin = Chosen`;
  - `"Quitar portada"`, which clears `cover`, sets `cover_origin = Chosen` so no search refills it, and returns to the P2A placeholder;
  - `"Cancelar"` and `"Usar esta"` (main; disabled until a thumbnail is chosen; sets `SteamGridDb { grid }`).
- **Dialog states,** with the copy in `pirita/src/copy.rs` taken verbatim from the preview:
  - Searching: `"Buscando en SteamGridDB…"` with the spinner over empty plates.
  - No key: `"Sin clave de SteamGridDB"` / `"Pon api_key = "…" en ~/.config/pirita/steamgriddb.toml para buscar portadas."`
  - Offline: `"Sin conexión"` / `"Las portadas que ya tienes siguen aquí."` with `"Reintentar"`.
  - No results: `"No hay portadas para `"<term>"`"` / `"Prueba con otro nombre."`
  - Key rejected: `"SteamGridDB no acepta la clave de steamgriddb.toml"`.
  - `"Elegir archivo…"` works in every state.

### D4 · Capsule ellipsis (4A) — `celestina-app/src/controls/button.rs`

- The shared capsule takes an optional maximum width: `controls::button_within(key, icon: Option<&'static str>, label, kind, enabled, max_width: f32, cx) -> View`. A label wider than `max_width` less the padding, the icon and its gap is cut by `nav::ellipsize` at the theme's button text size. The capsule's accessible name is always the whole label. This works for any capped button, not only the footer, so the apps stop calling `ellipsize` on button labels themselves (`rg -n 'ellipsize' --type rust`).
- `controls::footer_button(key, icon, label, cx) -> View` is `button_within` with `ButtonKind::Normal` and `nav::footer_room()`. Pirita (`pirita/src/app/nav.rs`), Turmalina and Fluorita build their nav footers with it. The capsule's doc comment is corrected: it claims a cut that `button` does not make.

### D5 · On the way (section 5)

- 5.1. `"Gestionar"` (`console/view.rs:361`) asks for `grids`, which does not exist. It uses `view-grid`. A new Pirita test, `every_icon_pirita_asks_for_exists`, collects every `view::icon` name under `pirita/src` and checks it against `celestina-style/icons`. Its `Class` line: an icon named by a string that no file backs.
- 5.2. `CONSOLE_PAD_NOTE` and its use in `console/view.rs` `hints` go.

## Defects record

| Fault | Test that fails without the fix | Class | Home |
|---|---|---|---|
| 1 · console overlaps below 1300 tall | `console_pieces_never_overlap` at 1280×800, 1899×1068, 2560×1440 | a layout in absolute pixels for one window size | `ConsoleMetrics`; FIT-2's `check_fit` over the console view |
| 4 · footer label cut without `"…"` | `footer_label_elides_at_larger_text` (kit/app), and per app `nav_footer_elides` | a label cut by a clip instead of by the text | `controls::footer_button` |
| 5.1 · missing icon | `every_icon_pirita_asks_for_exists` | an icon named by a string that no file backs | the Pirita test |

Goals 2 and 3 are features, not defects.

## Verification

- Unit tests per piece, listed in the plan. `pirita-io` parses recorded fixtures and never reaches the network in tests. The curl config test asserts that the key is absent from the argv it builds.
- FIT-2's `every_page_fits` in Pirita gains the console view, the game centre and the cover dialog in every state.
- No nest, smoke or screenshots unless the author asks. The evidence names what was not seen on screen: the real pad glyphs, a real DualSense's vendor, a real SteamGridDB round trip with the author's key, the fade. Each is a `VALIDATION.md` row.

## Left to the builder

- The thumbnail cache for the dialog: in memory, released on close.
- The exact split of the two-colour Kenney files by fill colour.

## Calls made in this design (author may override)

1. `"Quitar portada"` marks the program `Chosen` so the automatic search leaves it empty.
2. The 30-day memory is per program, not per search term. A rename searches again.
