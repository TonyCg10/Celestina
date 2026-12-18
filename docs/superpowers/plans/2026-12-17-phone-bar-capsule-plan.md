# PHONE-BAR-1 — The phone's own capsule in the bar

> For the executing session: one small delivery, run in one session (`superpowers:executing-plans`). Steps use `- [ ]`.

**Goal:** The bar's phone piece shows what the phone plays, its play/pause button, the two mirror buttons of Magnetita (`"Pantalla completa"`, `"Una app"`) and opens Magnetita. Nothing else: the battery leaves the piece.

**Approved preview:** variant A of <https://claude.ai/artifact/AogZYbxVm6yDXzRbpBvj7D> (board `A-capsula`), approved by the author on 2026-12-17. Today's bar and sheet, captured in a nest with the installed shell: `docs/evidence/2026-12-17-phone-bar-1/today-bar.png`, `today-sheet.png`. The preview is the reference for the build and the review.

**Ledger:** suite plan `docs/plans/active/2026-11-25-cel-tracks-docs.md` (TRK-1), new row `PHONE-BAR-1`, prefix `suite:`, like `MAG-RUST-6`: the unit touches `celestina/`, `celestina-rs/crates/celestina-shell/` and `magnetita/`. Worktree `/home/toni/CODIGO/CELESTINA.worktrees/suite-PHONE-BAR-1`, branch `unit/suite/PHONE-BAR-1` (already open; this plan is its first commit).

## Decisions

| # | Decision |
|---|---|
| D1 | The phone piece becomes a capsule of its own, placed like the Now Bar (`celestina/src/bar/layout.rs`): after the media capsule when there is one, else a `spacing.md` gap after `start`, else at the edge margin. It lives there whichever zone of `bar` lists `phone`; the table still decides whether it shows. |
| D2 | Full capsule (a player is listed): 40 high, radius 20, Haze glass like the Now Bar. Open area: disc 28 (`controlFill`, `phone` 16 in `glyphDevice`) + title 132 wide, `body` 13, one line, `"Artist - Title"` else the player's name, the Now Bar's marquee and 96-grapheme cap. Then play/pause 32 (`media-pause-fill` / `media-play-fill` 16), a 1 px `divider` 20 high, `monitor` 32, `app-window` 32. About 300 wide. Paused: title in `textMuted`. No waves, no other motion. |
| D3 | Compact capsule (no player, or the full one does not fit before the centre capsules or the Island): disc + divider + the two mirror buttons, 112 wide. If the compact one does not fit either, no capsule. No phone connected, duty off or no `magnetitad`: no capsule (as today). |
| D4 | Gestures. Primary on disc or title: open Magnetita. Primary on play/pause, or middle anywhere on the capsule: `PlayPause` (only when a player is listed). Primary on `monitor`: `Mirror1.StartLink`; while the mirror runs, `Mirror1.StopLink`. Primary on `app-window`: the `"Una app"` menu. Nothing else acts. |
| D5 | Icon labels as the recording capsule shows them (`celestina/src/island/bar_tree.rs`, `LabelClock`): `"Pantalla completa"` / `"Detener el espejo"`, `"Una app"`, `"Abrir Magnetita"`, `"Pausar"` / `"Reproducir"`. The `monitor` button is filled with `accent` (glyph `accentInk`) while the mirror runs or connects. |
| D6 | `"Una app"` menu: a capsule sheet like the capture menu (`SheetKind::Screenshot`), new `SheetKind::PhoneApps`, two rows: `"Elegir en el PC"` / `"Abre Magnetita con la lista de apps"` → start `magnetita --pick-app`; `"Elegir en el móvil"` / `"Android pregunta qué app compartir"` → `Mirror1.StartLinkFrom("phone", "")`. Without adb (`AdbReady` false) the PC row is disabled and a line follows: `"Sin depuración inalámbrica: actívala en el móvil, en Opciones de desarrollador."` |
| D7 | Open Magnetita: if niri lists a window with app id `org.celestina.Magnetita`, focus it; else start desktop id `org.celestina.Magnetita` the way `App::open_app` does. `"Elegir en el PC"` always starts `magnetita --pick-app` (`launcher::spawn::spawn_command`); with a window already open this is a second window: Magnetita has no single-instance hand-off yet (follow-up, not this unit). |
| D8 | Mirror state comes from `Mirror1` on the same worker (`celestina/src/providers/magnetita.rs`): `State`, `LinkState`, `AdbReady`, mapped as `magnetita-client`'s `mirror_snapshot` does (`LinkState` `streaming` → running, `starting` → connecting). `magnetitad` sends no signal for the mirror, so the worker reads it with each listing and every 2 s while a phone is connected (Magnetita's own `MIRROR_POLL`); it publishes only a change. A failed read keeps the buttons but treats the mirror as stopped and adb as absent. |
| D9 | `magnetita --pick-app`: the window opens on `"Dispositivos"` and opens the app picker (`open_picker`) for the media device as soon as the first listing has a connected device and `AdbReady` is true; otherwise it opens as usual. |
| D10 | Out of scope: the Island's `"Teléfono"` page and the `phone media` / `island open phone` verbs stay as they are (the phone smoke drives them); the piece no longer opens that page. Retiring the page is a separate ask. |

## Files

- `celestina-rs/crates/celestina-shell/src/phone.rs` (or where `PhoneState` lives): `Phone.mirror: MirrorView { running: bool, connecting: bool, adb_ready: bool }`, default all false; `reduce` keeps it.
- `celestina/src/providers/magnetita.rs`: Mirror1 constants (`/org/celestina/Mirror1`, `org.celestina.Mirror1`), the read, the 2 s poll while present, `PhoneRequest::{MirrorStart, MirrorStop, MirrorFromPhone}` (no device id; the daemon has one phone), and their calls. Extend the existing fake service test with a fake `Mirror1`.
- `celestina/src/pieces/phone.rs`: the capsule view (D2, D3), gestures (D4), labels (D5); `bar()` and `label()`; `face()`; no `page()` link from the piece.
- `celestina/src/bar/view.rs`, `celestina/src/bar/layout.rs`: `PHONE_CAPSULE_W` / `PHONE_COMPACT_W`, `ZoneWidths.phone`, `Placement.phone`, the phone capsule after `media` (D1, D3); hit cells for the new zone.
- `celestina/src/pieces/mod.rs` and the sheet code: `PieceAction::Phone(PhoneAction)` and `SheetKind::PhoneApps`; the sheet's view next to the capture menu's.
- `celestina/src/app.rs`: handle `PhoneAction::{OpenMagnetita, PickOnPc}` (D7) and forward mirror requests to `PhoneHandle`.
- `celestina/src/copy.rs`: the new strings, exactly as in D5 and D6.
- `magnetita/src/args.rs`, `magnetita/src/main.rs`, `magnetita/src/devices.rs` (or `app.rs`): `--pick-app` (D9); usage line; one test in `args.rs`, one in `tests.rs` on the fake phone.
- `celestina/VALIDATION.md`: one row `VAL-PHONE-BAR-1` (author, live: capsule with Spotify playing, start/stop mirror, both `"Una app"` rows, open Magnetita).
- `docs/plans/active/2026-11-25-cel-tracks-docs.md`: the `PHONE-BAR-1` row (status `in progress` until the landing).
- `docs/evidence/2026-12-17-phone-bar-1.md`: short evidence (template), model and effort, review rounds.

## Chunks

| Delivery | Chunks | Landings |
|---|---|---|
| PHONE-BAR-1 · the phone capsule | 1–4 | 1 |

- [ ] **1 · State and worker.** `MirrorView`, Mirror1 read and poll, the three requests. Tests: a fake `Mirror1` with `LinkState` `streaming` gives `running`; `AdbReady` false gives `adb_ready` false; no `Mirror1` object keeps the listing and reads stopped; requests reach the fake; no poll without a phone.
- [ ] **2 · Capsule and placement.** View, gestures, labels, layout. Tests: full / compact / none by state and by width (extend `layout.rs`'s width sweep with a phone capsule, with and without a Now Bar: nothing overlaps, the Island stays centred); a hostile title is cut; each key's action; the `monitor` key's label and fill flip while running.
- [ ] **3 · Menu, actions, copy.** `SheetKind::PhoneApps`, `PhoneAction`, open/focus Magnetita, `magnetita --pick-app` start, disabled PC row. Tests: rows and their actions; adb absent disables the PC row and shows the line.
- [ ] **4 · `magnetita --pick-app`.** Args flag and picker on the fake phone (`MAGNETITA_FAKE=1`). Tests in `magnetita/`.

## Checks (proportional)

- Per chunk: `cargo check -p celestina` (or `-p magnetita`, `-p celestina-shell`) and the filtered tests of the touched module, `CARGO_BUILD_JOBS=3`: `cargo test -p celestina pieces::phone`, `bar::layout`, `providers::magnetita`, `sheet`; `cargo test -p magnetita args`, `pick`.
- No full battery, no smoke and no nest in the session: the landing runs them. One nest capture only if the review finds a layout doubt.
- `/simplify` on the diff, then one review round (`/code-review`, high) by a model other than the implementer.
- Landing: the author runs `land-unit.py`; the session hands him the exact command, double-quoted, after reading `docs/contracts/landing.md`. Measure and land with load < 8.

## Model table (heuristic estimate)

| Chunk | Model | Effort | Why |
|---|---|---|---|
| 1–4, one session | Sonnet 5.5 | medium | small view and bus work with patterns already in the tree (Now Bar, capture menu, recording labels) |
| Review PHONE-BAR-1.R | Opus 5.5 | high | different from the implementer |

## Review focus

1. A phone that disconnects while the `"Una app"` sheet is open: the sheet closes; no stale action fires.
2. `magnetitad` restarts while the mirror runs: the `monitor` button returns to rest within one poll; no request is sent to a dead name.
3. A Now Bar and the phone capsule on a 1920×1080 output at scale 1.5: the phone capsule goes compact or away; nothing overlaps.
4. The poll runs only while a phone is connected and never on the event loop's thread.

## Rules

- Never run `celestina`, `magnetita` or `niri msg` against the author's live session; never touch the live `magnetitad` or the phone. Nests only, with the guard of `spikes/nest-kit-phone-bar/` (it starts a fake `Devices1`; add a fake `Mirror1` there if a capture is needed).
- Never kill a parent pid you looked up.
- Product copy Spanish, as above; repository text English. Every new source file starts with a head comment.
