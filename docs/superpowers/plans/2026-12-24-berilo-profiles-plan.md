# Berilo profiles: registry, switch, second window, create/edit/delete (BER-5)

**Goal:** every saved profile shows in the picker; picking one switches the window to it; «Abrir en
ventana nueva» opens a second browser window in the same process; profiles can be created, renamed,
recoloured and deleted.

**Approved preview:** `/home/toni/CODIGO/previews/2026-12-24-berilo-perfiles/index.html` (sources
`scenes.js`, `page.html`), variants **1A** (pencil on the picker row, on hover and reachable with
Tab) and **3A** (confirm with one button, focus starts on «Cancelar»), approved by the author on
2026-12-24. It is the reference for the implementation and the final review. 1B, 1C and 3B are dropped.

**Origin:** the author's first use: «Nuevo perfil» does nothing and profiles cannot be edited or
deleted. Cause: the profile registry was never built.

## Facts (2026-12-24, origin/main d655164a)

| Where | Fact |
|---|---|
| `berilo/src/ui/profile_menu.rs:97` | «Nuevo perfil» closes the popover and does nothing. |
| `berilo/src/window.rs:469` | `Effect::SwitchProfile` re-adopts the same profile ("One profile per window until the profile registry lands"). |
| `berilo/src/window.rs:557` | `Effect::NewWindow(_) => {}`. |
| `berilo/src/ui/mod.rs:376` | `Ui::new` lists only the window's profile. |
| `berilo/src/main.rs` | One process, one profile (`--perfil`, default `personal`), one CEF root `data/cef`, one instance per user (`instance::hand_over`). |
| `engine/src/seam.rs:507`, `engine/src/cef/mod.rs:962` | `Engine::data_session(dir)` makes one `DataSession` (request context) per folder in the same process, reused when asked twice. |
| `berilo/src/tabs/lifecycle.rs` | `Lifecycle<E>` owns the engine **and** one profile's views, `shown`, glance, split and size. |
| `berilo/src/guard/mod.rs:41` | `Guard` holds one profile's permissions, protocols, dark sites, shield, packages and downloads (`Loaded::read(dir)`), plus per-view state. |
| `berilo/src/session_io.rs` | `save_merged` keeps the other profiles and windows of `sesion.json`; windows are keyed by profile id. |
| `celestina-app/src/host/windows.rs` | `Controls` second windows run the main routing over their own `Pane` (`in_window` swaps it, `AppCx::window()` / `ViewCx::window()` name the window). |
| `celestina-app/src/host/area.rs:36` | `area_blocked` is true whenever `asks.window.is_some()`, and `AreaState` is not in `Pane`: **raw page areas do not work in a second window**. Berilo's page is a raw area. |
| `scripts/check-crate-size.py` | Cap 20000 lines per crate, tests included. `berilo` is at **19769**, `celestina-app` at **19953**. |

## Decisions

| # | Decision |
|---|---|
| D1 | One delivery, one branch `unit/suite/BER-5`, one landing. The `celestina-app` change (D14) rides in it. |
| D2 | **Registry**: the picker lists every profile of `sesion.json` in file order, plus the window's own if the file lacks it. Entry: id, name, colour, where it is open (this window / another window / closed). |
| D3 | **Colours**: `#6cabff` Azul, `#8ee0b4` Verde, `#f3cf8e` Amarillo, `#f7b27f` Naranja, `#c4b5fd` Violeta, `#95a3b3` Gris. No danger red. A new profile takes the first colour no profile uses (all used: Azul). The existing by-place fallback (`PROFILE_COLOURS`) stays for saved profiles without a colour. |
| D4 | **Name**: trimmed, 1–60 chars (`char` count), unique among the other profiles ignoring case (`to_lowercase`). Errors `NAME_MISSING` and `name_taken(x)` (x = the other profile's saved name). The field caps input at 60. |
| D5 | **Id**: slug of the name, `a-z0-9-`, 1–32 bytes, unique: lowercase; accented Latin letters lose their mark (`"á"` to `a`, `"ñ"` to `n`, `"ü"` to `u`); any other char → `-`; runs of `-` collapse; trim `-`; cut to 32; empty gives the id `"perfil"`; taken → `-2`, `-3`… with the base cut so the whole stays ≤ 32. Validated by the shared `valid_profile_id` (moved from `args.rs`). Renaming never changes the id. |
| D6 | **Create**: the window switches to the new profile at once, with one space «Predeterminado» and one blank tab; notice `profile_created`. |
| D7 | **Edit**: name and colour only, saved to the model of every window showing the profile and to `sesion.json`. |
| D8 | **Delete**: only a profile open in no window. Otherwise `DELETE_PROFILE` is off and a line under it gives `DELETE_OFF_HERE` or `DELETE_OFF_ELSEWHERE`. Confirm (3A): text as the preview (Copy), focus on `CANCEL`, Enter cancels, Escape cancels. Delete removes `perfiles/<id>/`, `cef/<id>/` and the profile's entries in `sesion.json` (`profiles` and `windows`); notice `profile_deleted`. Downloads folder and vault untouched. |
| D9 | **Delete safety**: the id must pass `valid_profile_id` and match a profile in the registry; paths are `data/perfiles/<id>` and `data/cef/<id>` only; a symlink there is removed as a link, never followed (`symlink_metadata` first, then `remove_file` for a link, `remove_dir_all` for a directory). Re-checked on the worker right before removal against the open set sent with the job. Done on a worker; the session-file lock (`session_io::update`) covers the entry removal. A failure shows the notice `profile_not_deleted` and keeps the entry. |
| D10 | **Switch** (same window): the window's views close (its tabs of the old profile go to sleep unless another window shows them), the window takes the new profile's `DataSession` (`data/cef/<id>`), guard, library and model, and `Ui::adopt_profile` restores the `ProfileState` it left. The old profile is saved first; it stays loaded while any window shows it, else it is dropped from memory after the save. |
| D11 | **Second window**: «Abrir en ventana nueva» opens a `Controls` second window (`SecondWindowSpec`, 1248×768, title «Berilo»), same process, with that profile. Each window has its own `Ui`, page size, shown tabs, glance and split, pointer and cursor. |
| D12 | **Same profile in two windows** (design flow 4: shares its model): one `Profile` value, one guard, one library. A tab is on screen in one window at a time: picking a tab another window shows moves it here; that window shows the next tab of its space, or a new blank tab. A tab closed in one window closes its view in the other. |
| D13 | **Closing**: closing a second window saves and drops it. Closing the main window while a second one is open hides it (`hide_window`) and drops its pane; a later launch (`hand_over`) shows it again with the profile of the newest window. The process quits when no window is left. |
| D14 | **`celestina-app`**: raw areas work in `Controls` second windows: `AreaState` moves into `Pane` (swapped by `in_window`), `area_blocked` checks only the menu. Budget ≤ 45 lines with its test (the crate has 47 left); over that, the chunk moves a low-dependency module to `celestina-app-kit` first and says which. |
| D15 | **Crate room**: `berilo/src/tabs/` moves to a new package `berilo/tabs` (`berilo-tabs`) and `berilo/src/session_io.rs` plus the registry to a new package `berilo/profiles` (`berilo-profiles`). The multi-window bookkeeping (D10–D13) lives in `berilo-tabs` as a pure, fake-engine-tested `Panes` type; `window.rs` only calls it. Copy stays in `berilo/src/copy.rs`; the new packages take the words they need as arguments. |
| D16 | **Session file**: one `windows` entry per window, keyed by profile id as today (two windows of one profile write the same entry; the newest wins). A start opens one window, as today. Restoring second windows at start is **not** in BER-5. |
| D17 | Out of scope: `--ventana-nueva` with Berilo running (today it starts a second CEF process on the same root; it should hand a new-window ask to the running one through `instance.rs`, a sensitive file); profile import changes; per-profile settings page. Listed as follow-ups in `berilo/ROADMAP.md`. |

## Copy (`berilo/src/copy.rs`, Spanish, from the preview)

| Const | Text |
|---|---|
| `NEW_PROFILE` (exists) | `"Nuevo perfil"` |
| `EDIT_PROFILE` (title and the pencil's label) | `"Editar perfil"` |
| `PROFILE_NAME` | `"Nombre"` |
| `PROFILE_COLOUR` | `"Color"` |
| `COLOUR_NAMES` | `["Azul", "Verde", "Amarillo", "Naranja", "Violeta", "Gris"]` |
| `CREATE`, `SAVE`, `CANCEL` | `"Crear"`, `"Guardar"`, `"Cancelar"` |
| `DELETE_PROFILE` | `"Borrar perfil"` |
| `NAME_MISSING` | `"Escribe un nombre"` |
| `name_taken(x)` | `"Ya hay un perfil que se llama «{x}»"` |
| `DELETE_OFF_HERE` | `"Es el perfil de esta ventana. Para borrarlo, cambia antes a otro."` |
| `DELETE_OFF_ELSEWHERE` | `"Está abierto en otra ventana. Ciérrala antes de borrarlo."` |
| `delete_title(x)` | `"¿Borrar el perfil «{x}»?"` |
| `DELETE_LEAD` | `"Se borra todo lo que guarda y no se puede deshacer:"` |
| `DELETE_LOST` | `["Sus cookies y sesiones: tendrás que volver a entrar en cada sitio", "Su historial, marcadores, pestañas fijadas y espacios", "Sus permisos de sitios y la lista de descargas"]` |
| `DELETE_KEPT` | `"Los archivos que ya descargaste se quedan en tu carpeta de descargas. Las contraseñas están en tu bóveda y no se tocan."` |
| `profile_created(x)` | `"Perfil «{x}» creado"` |
| `profile_deleted(x)` | `"Perfil «{x}» borrado"` |
| `profile_not_deleted(x)` | `"No se pudo borrar el perfil «{x}»"` |

## Files

| File | Change |
|---|---|
| `berilo/Cargo.toml` | Members `tabs`, `profiles`; deps `berilo-tabs`, `berilo-profiles`. |
| `berilo/tabs/` (new) | `Cargo.toml`, `src/lib.rs`, the moved `lifecycle.rs`, `glance.rs`, `split.rs`, `tests.rs`; new `panes.rs` (+ `panes_tests.rs`). `Lifecycle` no longer owns the engine: methods take `&mut E`. |
| `berilo/profiles/` (new) | `Cargo.toml`, `src/lib.rs`, moved `session_io.rs`, new `registry.rs` (+ tests): `valid_profile_id`, `slug`, `check_name`, `first_free_colour`, `create`, `edit`, `delete`, `list`. |
| `berilo/src/lib.rs`, `src/args.rs`, `src/main.rs` | Re-exports; `args` uses `berilo_profiles::valid_profile_id`; `main` keeps `Engine` in `Browser`. |
| `berilo/src/window.rs` (+ new `src/window/panes_glue.rs` if it passes 2000 lines) | `Browser` holds the engine, the open profiles (profile, session, guard, library, visits, save snapshot) and the `Panes`; routes `event`, `area_input`, `menu_picked`, `modal`, `pressed_outside`, `shortcut`, `secret`, `chosen`, `pasted_typed` by `cx.window()`; `window_view`, `window_event`, `window_close_requested`, `window_closed`; `video` adopts the views of the window being drawn. Effects `SwitchProfile`, `NewWindow`, `CreateProfile`, `EditProfile`, `DeleteProfile`. |
| `berilo/src/ui/profile_menu.rs` | Lists the registry; pencil per row (1A); «Nuevo perfil» opens the dialog. |
| `berilo/src/ui/profile_dialog.rs` (new) | Create/edit dialog and delete confirm (3A), on the space dialog's frame (388 px). |
| `berilo/src/ui/space_dialog.rs` | Shares its frame helper with the profile dialog (no visible change). |
| `berilo/src/ui/mod.rs`, `src/ui/tests.rs` | Dialog state, keys, effects; tests. |
| `berilo/src/copy.rs` | The copy above. |
| `celestina/crates/celestina-app/src/host.rs`, `src/host/windows.rs`, `src/host/area.rs`, `src/host/window_tests.rs` | D14. |
| `berilo/STATUS.md`, `berilo/ROADMAP.md`, `berilo/VALIDATION.md` | State, follow-ups (D16, D17), VAL rows. |

## Delivery → chunks

| Delivery | Chunks | Landing |
|---|---|---|
| BER-5 · Berilo profiles | BER-5.1 … BER-5.7 | one, after BER-5.7, battery, `/simplify`, review |

| Chunk | What | Model | Effort | Why (heuristic estimate) |
|---|---|---|---|---|
| BER-5.1 · Crate room | Move `tabs/` → `berilo/tabs`, `session_io.rs` → `berilo/profiles`, `valid_profile_id` → `berilo-profiles`; no behaviour change. | Sonnet 5.5 (subagent) | medium | Mechanical move, compiler-guided. |
| BER-5.2 · Registry | `registry.rs` and its tests (D2–D5, D8, D9). | Sonnet 5.5 (subagent) | medium | Pure functions plus file removal with a clear contract. |
| BER-5.3 · Shared engine, panes | `Lifecycle` without the engine; `Panes` (D10–D13 bookkeeping) with fake-engine tests; `Browser` split into shared state and panes, one pane at first; no visible change. | Opus 5.5 (this session) | medium | The design core: ownership of engine, guard and views across windows. |
| BER-5.4 · Switch | `SwitchProfile` (D10), picker lists the registry (D2). | Sonnet 5.5 (subagent) | medium | Follows 5.3's seams. |
| BER-5.5 · Second window | D14 in `celestina-app`; `NewWindow`, window hooks, routing, video per window, D12, D13. | Opus 5.5 (this session) | high | Shared toolkit change plus routing every App hook by window. |
| BER-5.6 · Dialog | `profile_dialog.rs`, pencil, confirm, create/edit/delete effects and worker (D3–D9), copy. | Sonnet 5.5 (subagent) | medium | UI on an existing dialog, per the preview. |
| BER-5.7 · Docs | `STATUS.md`, `ROADMAP.md`, `VALIDATION.md`. | this session | low | Short text. |
| BER-5.R · Final review | `/code-review` on the branch, high. | Sonnet 5.5 | high | Different model from the main implementer (Opus). |

## Tests (each fails without its change)

| Package | Test | Proves |
|---|---|---|
| `berilo-profiles` | `the_registry_lists_every_saved_profile` | Trabajo and Personal from an imported file both show (D2). |
| | `a_new_profile_takes_the_first_free_colour` | D3, including all six used → Azul. |
| | `a_name_is_required_trimmed_and_at_most_60_chars` | D4 errors. |
| | `a_name_may_not_repeat_another_ignoring_case` | D4, and editing a profile may keep its own name. |
| | `the_id_is_a_unique_slug_of_the_name` | D5: accents, symbols, 32-byte cut, `-2` suffix, empty → `perfil`. |
| | `deleting_removes_both_folders_and_the_entries` | D8. |
| | `deleting_an_open_profile_is_refused` | D8, D9. |
| | `deleting_never_leaves_the_data_dir` | Bad id refused; a symlinked `perfiles/<id>` is unlinked and its target survives (D9). |
| `berilo-tabs` | existing lifecycle tests, engine passed in | 5.1/5.3 move keeps behaviour. |
| | `switching_shows_the_new_profiles_tabs_in_its_session` | Views are created with the new `DataSession` (D10). |
| | `switching_back_restores_the_tab_it_left` | D10 with `ProfileState`. |
| | `a_second_pane_owns_its_views_and_events` | Engine events reach the pane owning the view (D11). |
| | `a_tab_shown_elsewhere_moves_here` | D12. |
| | `closing_a_tab_closes_its_view_in_every_pane` | D12. |
| | `closing_the_main_pane_hides_it_while_another_lives` | D13. |
| `berilo` (ui) | `new_profile_opens_the_dialog_with_the_first_free_colour` | 5.6, D3. |
| | `the_pencil_is_reachable_with_tab` | 1A. |
| | `delete_is_off_with_the_reason_for_an_open_profile` | D8, both reasons. |
| | `the_confirm_starts_on_cancel_and_enter_cancels` | 3A. |
| | `a_duplicate_name_keeps_the_dialog_open_with_its_error` | D4. |
| `celestina-app` | `a_raw_area_in_a_controls_window_hears_its_input` | D14. |

## Commands

Build load: `CARGO_BUILD_JOBS=3`, at most two sessions compiling.

- While working: `cd berilo && cargo check -p berilo` (or `-p berilo-tabs`, `-p berilo-profiles`);
  `cargo test -p berilo-profiles registry`, `cargo test -p berilo-tabs`, `cargo test -p berilo ui::tests::profile`;
  for D14 `cargo test -p celestina-app --lib host::window_tests`.
- Once, all chunks done: `cargo fmt` then `python3 scripts/session-checks.py berilo` from the repo root
  (and the `celestina-app` project if the checks ask for it).
- Crate size: `python3 scripts/check-crate-size.py` after 5.1 and after 5.6.
- No smoke, nest or captures unless the author asks. Never run `berilo` with the author's profile;
  `--perfil diagnostico` if a run is needed.

## Landing

Ledger row in `docs/plans/active/2026-11-25-cel-tracks-docs.md`, evidence in `docs/evidence/`
(Environment, Artifact, Result), then the author runs from the canonical checkout:
`python3 scripts/land-unit.py unit/suite/BER-5 --kind maintenance --summary "Add Berilo's profile registry, switch, second window and profile dialog"`.

## Left unseen until the author validates

On-screen look of the dialog and pencil, the second window's page input and frames, and a real
delete of a profile with CEF data (VAL rows in `berilo/VALIDATION.md`).
