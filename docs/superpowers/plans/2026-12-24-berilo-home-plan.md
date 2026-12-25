# Berilo home button and home page (BER-6)

**Goal:** a home page drawn by Berilo (search field and the profile's most visited sites) that every
new tab opens, and a home button with Alt+Home that takes the active tab there.

**Approved preview:** `/home/toni/CODIGO/previews/2026-12-24-berilo-inicio/index.html`, approved
by the author on 2026-12-24: page A (search and most visited) with the button at P1 (top row,
after Reload); B, C, P2 and P3 dropped. It is the reference for the implementation and the final
review. Its build sources sit beside it (`scenes.js`, `extra.css`, `page.html`, `build.py`).

**Origin:** the author's first use of Berilo as the default browser: no home button, and a new tab
is a blank white `about:blank`.

## Decisions

| # | Decision |
|---|---|
| D1 | Home is a native view, like Ajustes: it replaces the engine's page area inside the page plate (`ui/window.rs::frame`) whenever the front tab's URL is `about:blank` or empty and Ajustes is closed. The engine keeps its `about:blank` view behind it; no page input reaches it while home shows. No `berilo://` scheme. |
| D2 | Home is the new tab page: `Ui::new_tab` keeps creating an `about:blank` tab, and home shows for it. |
| D3 | The home button and Alt+Home (`Shortcut::Home`, keysym `0xff50`, alt only) load `about:blank` in the active tab through `Effect::Navigate`, so Back returns to the page before. With no active tab they open a new tab. On a tab already at home they only focus the field. No setting for a custom home address (author, 2026-12-24). |
| D4 | Button P1: full sidebar top row after Reload, `icon_button` with `go-home` and the label `"Inicio · Alt+Inicio"`; the profile chip's name width shrinks by the button and its gap so the row stays inside its 264 px. Rail (64 px): a tile under Reload, the label beside. Compact: the overlay is the full sidebar, so it is there. |
| D5 | A home tab is called `"Inicio"` and draws the `go-home` glyph instead of the globe, in tab rows, rail tiles and pins (`ui/tabs.rs`, `ui/favicons.rs`, `ui/rail.rs`). |
| D6 | Page layout (preview A): background `Role` of the internal pages (as the interstitials, `#101115` dark), content centred horizontally, top padding 168 px. Search field 560×48, radius 14, lead `search` 18 px, placeholder `"Buscar con {buscador} o escribir una dirección"` (the profile's engine name). Under it, gap 28: the caption `"MÁS VISITADAS"` (mini, letter spacing as the sidebar labels), then a grid of 4 columns × 112 px, gap 12, tiles 96 px high, radius 16: a 48×48 radius 14 plate (`ControlFill`-like at 6.7 % white) with the site's first letter (20 px, semibold), and the name (12 px, `TextLo`, one line, cut with `"…"` at 100 px). Measures not in tokens are "token candidate" constants in `ui/home.rs`. |
| D7 | The field is the address bar. At rest it is an interactive, focusable plate; a click, Ctrl+L while home shows, a new tab and the home button start editing in it (`Address::in_page = true`): the toolkit field `address::FIELD` with key `k_address_field` is drawn in the page instead of in the sidebar (the sidebar's bar stays at rest with its placeholder), the suggestions card hangs 8 px under the field, 560 wide, and Enter/Up/Down/Esc behave as in the bar. In rail mode no floating address card opens while `in_page`. Editing ends as today (focus lost, Esc, a pick). |
| D8 | Tiles: up to 8 sites from `berilo_core::home::top_sites` (D9). A click loads the site's root (`https://host/`, or the most visited URL's scheme and host) in this tab; middle click opens it in a new tab (`UiEvent::MiddleClick`); Ctrl+click too only if the click path already carries modifiers (otherwise middle click alone, said in the evidence). Hover: the tile lightens and a 22 px × (`x`, label `"Quitar de Inicio"`) shows at its top right; Tab focus draws the focus ring; Delete on a focused tile removes it; Left/Right/Up/Down move focus over the grid if the toolkit's focus path reaches the page view, else Tab order only (said in the evidence). |
| D9 | `top_sites(history, visited, pinned_urls, engine_host, hidden, n)`: web `http(s)` entries only; grouped by host with a leading `www.` dropped; visits summed, ties by latest time; hosts of pinned tabs, the search engine's host and `hidden` hosts left out; first `n`. The tile name is that host (no `www.`); its letter is the host's first letter after `www.`, upper case. Pure, in `celestina-rs/crates/berilo-core/src/home.rs`. |
| D10 | The × removes a host: it goes into `Settings.home_hidden: Vec<String>` (serde default, skipped when empty), the profile saves as today, and a notice `"Quitado de Inicio"` with `"Deshacer"` shows at the lower left for 5 s like the sleep notice (undo takes the host out again). Ajustes → General gets a row `"Sitios quitados de Inicio"` with a `"Restablecer"` button, dimmed when the list is empty. |
| D11 | States: loading — until `Message::Library` arrived (`Ui::library_loaded`), 8 skeleton tiles (plate at 4.5 % white, a 64×10 bar), no pulse under reduced motion; empty — no tile left: `clock-arrow-up` 32 px, `"Todavía no hay sitios aquí"` and `"Los que más visites con este perfil aparecerán en Inicio. Las pestañas fijadas no salen, porque ya las tienes en la barra."`; few — only the tiles there are, no placeholders. |
| D12 | Letters, not favicons: favicons live only while their tab does (`ui/favicons.rs`); a disk cache is out of scope. |

## Crate cap

`berilo` holds 19 769 of its 20 000 lines on origin/main (d655164a) and BER-5 adds to it. BER-6
first moves `berilo/src/session_io.rs` (371 lines, depends on `berilo-core` and `std` only) into a
nested package `berilo/session-io` (`berilo-session-io`), as `settings-io` and `print` were; the
browser keeps a `use` of it. The top-sites logic and its tests go to `berilo-core`. Check with
`python3 scripts/check-crate-size.py`.

## Files

| File | Change |
|---|---|
| `berilo/session-io/{Cargo.toml,src/lib.rs}` (new) | `session_io.rs` moved as is, its tests with it; header comment; workspace member in `berilo/Cargo.toml`; dependency of `berilo`. |
| `berilo/src/session_io.rs`, `berilo/src/lib.rs`, `berilo/src/window.rs`, `berilo/src/main.rs` | file removed; uses point at `berilo_session_io`. |
| `celestina-rs/crates/berilo-core/src/home.rs` (new), `lib.rs` | D9 and its tests. |
| `celestina-rs/crates/berilo-core/src/profile.rs` | `Settings.home_hidden` (D10); round-trip test, old file reads empty. |
| `berilo/src/ui/home.rs` (new) | the page view (D6, D11), its keys, `Ui::is_home`, clicks, hide and undo (D8, D10), the card origin under the field (D7). |
| `berilo/src/ui/window.rs` | page swap (D1), the home notice, no floating address while `in_page`, suggestions card origin. |
| `berilo/src/ui/address.rs` | `Address::in_page`; `bar_in` stays at rest while `in_page`; `card_origin` defers to home. |
| `berilo/src/ui/mod.rs` | `mod home;`, `k_home()`, `Shortcut::Home` (id 38) and its combo, one dispatch line in `click` and `shortcut_effects`, `new_tab` starts editing in page, `library_loaded`. Keep the edits few: BER-5 changes this file. |
| `berilo/src/ui/sidebar.rs`, `rail.rs` | the button (D4). |
| `berilo/src/ui/tabs.rs`, `favicons.rs` | D5. |
| `berilo/src/ui/settings/general.rs` | the restore row (D10). |
| `berilo/src/window.rs` | `library_loaded` set on `Message::Library`; `Effect` arms for home (navigate `about:blank`, save profile on hide). |
| `berilo/src/copy.rs` | `HOME` `"Inicio"`, `HOME_LABEL` `"Inicio · Alt+Inicio"`, `HOME_SEARCH_PLACEHOLDER` (fn with the engine name), `HOME_MOST_VISITED` `"MÁS VISITADAS"`, `HOME_REMOVE` `"Quitar de Inicio"`, `HOME_REMOVED` `"Quitado de Inicio"`, `HOME_EMPTY_TITLE`, `HOME_EMPTY_HINT`, `HOME_HIDDEN_ROW` `"Sitios quitados de Inicio"`, `HOME_RESTORE` `"Restablecer"`. BER-5 changes this file: add at its end. |
| `berilo/src/ui/tests.rs` | tests below. |
| `berilo/VALIDATION.md`, `berilo/STATUS.md` | rows `VAL-BER-6-1`… for what only the screen shows; status line. |

## Deliveries → chunks

One delivery, one landing: BER-6. The plan document lands first as text.

| Chunk | Content |
|---|---|
| BER-6.1 | `session-io` package move; `berilo-core` `home.rs` and `Settings.home_hidden` with tests. |
| BER-6.2 | The page (D1, D6, D7, D11), tab identity (D5), new tab focus (D2). |
| BER-6.3 | Button, shortcut (D3, D4), tiles' actions, hide, undo and restore (D8, D10). |
| BER-6.R | Final review against the preview. |

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| BER-6.1 | Sonnet 5.5 | medium | mechanical move plus a small pure function with tests |
| BER-6.2 | Sonnet 5.5 | medium | new view from existing pieces; the field move needs care |
| BER-6.3 | Sonnet 5.5 | medium | wiring of keys, effects and one settings row |
| BER-6.R | Opus 5.5 | high | differs from the implementer; checks against the preview |

## Tests (each fails without its change)

- `top_sites`: groups `www.a.com` and `a.com`; sums visits; leaves out pinned hosts, the engine host, hidden hosts, `about:`, `file:` and `data:`; caps at `n`; ties by time.
- `Settings`: `home_hidden` round-trips; an old profile file reads it empty; empty is not written.
- Home view: an `about:blank` front tab draws `home-search` and the tiles; a web tab draws the engine page; Ajustes open wins over home.
- Loading: before `set_library` the view has 8 skeleton tiles and no tile key; after it, the tiles.
- Empty: a profile with no history draws the empty title and hint.
- New tab: `new_tab` returns `Show` and `FocusAddress("")` with `in_page`; the sidebar bar stays at rest; in rail mode no floating card.
- Home button click and `Shortcut::Home`: on a web tab → `Navigate("about:blank")`; with no tab → a new tab; on a home tab → focus only. Alt+Home is in the shortcut table.
- Top row at 276 px with the button: the chip, Back, Forward, Reload and Home lie inside the 264 px inner width (rects through the control surface).
- Tab identity: an `about:blank` tab's row reads `"Inicio"` and draws `go-home`.
- Hide: × on a tile adds its host to `home_hidden`, the tile is gone and the next one fills; undo restores; Ajustes `"Restablecer"` empties the list and is dimmed when empty.
- Tile click → `Navigate` of the site root; middle click → a new tab with it.
- Suggestions while `in_page`: the card origin is under the home field, 560 wide.

## Commands

- `CARGO_BUILD_JOBS=3` always.
- While working: `cd berilo && cargo check -p berilo`, `cargo test -p berilo <filter>`, `cargo test -p berilo-session-io`; `cd celestina-rs && cargo test -p berilo-core home` and `-p berilo-core profile`.
- Once per delivery: `cargo fmt` of the touched packages, then `python3 scripts/session-checks.py berilo` (and `celestina-rs` if its checks are separate there).
- Guards: `python3 scripts/check-crate-size.py`, `bash scripts/check-architecture-contract.sh`.
- Plan as text (the author runs it): `python3 scripts/land-text.py unit/suite/BER-6-plan --summary "Add the Berilo home page plan"`.
- Landing (the author runs it): `python3 scripts/land-unit.py unit/suite/BER-6 --kind maintenance --summary "Add Berilo's home page and home button"`.

## Constraints

- Spanish copy only in `berilo/src/copy.rs`.
- No `unwrap`, `expect`, `panic` or `#[allow]`; no `unsafe` outside `berilo/engine`.
- Every new source file starts with a one or two line header comment.
- No smoke and no nest; the evidence says what stays unseen on screen.
- BER-5 runs in parallel on `profile_menu.rs`, `ui/mod.rs`, `copy.rs` and a new profile dialog. If it lands first, rebase on origin/main and keep its changes in `copy.rs` and `ui/mod.rs`.
