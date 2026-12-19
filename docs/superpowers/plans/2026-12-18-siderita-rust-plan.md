# Siderita in Rust Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Siderita (the suite's file manager, portal file chooser and `FileManager1`) written in Rust on `celestina-app`, in the approved look, landed once with what the toolkit lacks; then, on the author's word, made the installed `siderita` (claiming the portal and `FileManager1` names) with the Qt build removed.

**Architecture:** One branch `unit/suite/SID-RUST-1` holds the toolkit work (filled icons, menu and dialog extensions, file clipboard, drag actions, foreign import) and the app (`siderita/rust/`, binary `siderita-rust`) over the unchanged `siderita-core`, `siderita-ops`, `siderita-archive`, `siderita-embedded`, consuming Fluorita's shared pieces once `FLU-RUST-1` is on `main`. `SID-RUST-2` claims the names, switches and removes Qt (`siderita/{src,qml,cpp}`, `siderita-qt`, and `fluorita-qt` when nothing else links it).

**Tech Stack:** Rust (toolchain `celestina/rust-toolchain.toml`), `celestina-ui`, `celestina-paint`, `celestina-wayland`, `celestina-app`, `celestina-app-kit`, `celestina-image`, `celestina-video` (via Fluorita's `Player::attach`), `siderita-*` crates, `grafita-core`, `fluorita-core`, `fluorita-engine`, `hematita-core`, `celestina-core` (activation, URI codec), `celestina-settings`, `zbus` 5, `async-channel`.

**Spec:** [`docs/superpowers/specs/2026-12-18-siderita-rust-design.md`](../specs/2026-12-18-siderita-rust-design.md). Look: batch 1 <https://claude.ai/artifact/X8rKhfNDZusDSZsv11imEQ>, batch 2 <https://claude.ai/artifact/TFRFJ8KcXdS2eaUcb9KpBS>, batch 3 <https://claude.ai/artifact/L8ZxxstTq3zR3AUvRfYPLM>. Qt reference (sizes, copy, keys, rules): `/home/toni/CODIGO/docs/planes/2026-12-18-siderita-preview-artefactos/qt-reference/` (`siderita-qt-main-window.md`, `siderita-qt-menus-dialogs.md`, `siderita-qt-batch3.md`); proposed strings and sizes: same folder `src/{dialogs,extra3,boards2,boards3}.js`. Precedents: [`2026-12-18-fluorita-rust-plan.md`](2026-12-18-fluorita-rust-plan.md) (shared pieces, chunk 1 second windows, chunk 2 pointer area), [`2026-12-18-grafita-rust-plan.md`](2026-12-18-grafita-rust-plan.md).

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One session, one worktree: `sh scripts/worktree.sh open suite SID-RUST-1` (the design worktree `siderita-SID-RUST-1` carries only the spec and this plan). Never edit the canonical checkout. `python3 scripts/agent-context.py PATH` and `code-map PATH` before an area, then `rg`.
- Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `SID-RUST-1`, prefix `suite:`, born `active`, evidence `docs/evidence/2026-12-DD-sid-rust-1.md`; columns as the `MAG-RUST-1` row; the row is `active` with its evidence link before landing. Subjects `suite-maintenance:`. Landing is the author's: `python3 scripts/land-unit.py unit/suite/SID-RUST-1 --kind maintenance`; the session never lands or pushes. Siderita lands last: after `FLU-RUST-1` and Calcita's delivery.
- `siderita` stays `frozen = "2026-12-18"` in `docs/projects.toml` until chunk 21.
- Deliveries (`docs/standards/verification.md`, "Deliveries"): a chunk is a commit checked only with `cargo check -p <crate>` (or `--manifest-path`) and filtered tests of what it touched. Battery, `/simplify`, review, landing: once, all chunks done. Any extra landing: ask the author first.
- **No smoke, no nest, no screenshots, nothing in the background** (author, 2026-12-17). No smoke phase added; new toolkit code stays in zones the smoke map claims (spec, Constraints). Evidence says no smoke ran and lists what nobody saw on screen.
- Machine: `CARGO_BUILD_JOBS=3`; at most two sessions compiling (ask the coordinator `local_c4cca705` before any build while Fluorita or Calcita run); hand over only with load < 8. Never kill a process found by looking up a parent pid; stop only what the session started.
- Never run `siderita`, `siderita-rust` or any app (even `--help`) against the real session. Never claim `org.freedesktop.impl.portal.desktop.celestina` or `org.freedesktop.FileManager1` before chunk 21; never install portal files or touch `portals.conf`. Tests use temporary dirs and p2p zbus pairs. No release build.
- Ownership (coordinator, 2026-12-18; additive, existing callers unchanged, same test counts): mine are `siderita/`, the `siderita-*` crates, `celestina-wayland/src/{data_device.rs,foreign.rs,dnd.rs,drop_target.rs,surface.rs,runtime.rs}`, new `celestina-app-kit/src/{file_icon.rs,menu.rs,dialog.rs}`, `celestina-app/src/{menu.rs,modal.rs}`. `celestina-app/src/{app.rs,host.rs}` are Fluorita's files in `FLU-RUST-1`: Siderita edits them only in chunk 15, after `FLU-RUST-1` is on `main`, on its API. Never write Fluorita's pieces (`controls/pointer_area.rs`, `host/windows.rs`, `celestina-app-kit/src/window.rs`, `celestina/crates/celestina-media`, `celestina-video`, `celestina-image`), `fluorita*`, `calcita*`, `celestina-style/icons/*`. Anything else shared: ask the coordinator.
- **Crate size:** `celestina-app` is at 19 866 of 20 000 lines after Fluorita chunk 1 (`scripts/check-crate-size.py`, tests included, the baseline only goes down). `celestina-app` keeps only host hooks; Siderita's net change there is ≤ 0 lines. Leaf code goes to `celestina-app-kit` (3 822 lines, no host) or to `siderita/rust`. Budget, estimated from today's files (measure before and after each chunk with `wc -l` and `check-crate-size.py`; record both in the evidence):

  | Chunk | Out of `celestina-app` | Into `celestina-app` | Goes elsewhere |
  |---|---|---|---|
  | 1 filled icons | 0 | +2 (re-export) | `celestina-app-kit/src/file_icon.rs` (geometry, control) |
  | 2 menu | −350 (`MenuItem`, `MenuItemKind`, `menu_view`, `item_row` of `menu.rs` lines 37–238, and their tests from `menu/tests.rs`) | +120 (submenu popup and keys in `MenuCore`) | `celestina-app-kit/src/menu.rs` (model, rows, separators, sections, key hints, swatches, icons) |
  | 3 dialog sizes | −90 (`dialog_width`, `Fade`, `Entrance` maths of `modal.rs`, their tests) | +10 (calls) | `celestina-app-kit/src/dialog.rs` (`DialogSize`, widths, sheet maths, fades) |
  | 15 host hooks | 0 | +210 (`App`/`AppCx` methods in `app.rs`, routing in `host.rs`, tests) | `celestina-wayland` (typed offers, drag actions, import: chunks 4–6), `celestina-ui` (`UiEvent` variants), `siderita/rust` (clipboard codec) |
  | Total | −440 | +342 | net ≈ −98 |

  The moves (2, 3) land before any hook (15). If a measured move frees less than its row, or a hook needs more, the chunk stops and asks the coordinator before going over net zero.
- **Fluorita's media crate:** the grid, media cell, stage, chrome and transport are in `celestina/crates/celestina-media` (author, 2026-12-18): import `celestina_media::…`, add it to `siderita/rust/Cargo.toml` and to `production_inputs` at the switch. The pointer area and second windows stay in `celestina-app`.
- **Fluorita gate:** chunks 15–19 start only after `FLU-RUST-1` is on `main`; merge `main` into the branch first (ours for code, theirs for landed docs and version files).
- Existing callers unchanged: Cuprita, Hematita, Selenita, Magnetita, Grafita, Fluorita, Calcita and the Qt Siderita keep their test counts after every toolkit or domain-crate chunk (record counts before, compare after).
- New dependencies: none without the author's approval.
- No `unsafe`. No production `unwrap`/`expect`/`panic!`, no `#[allow]`. New source files start with a 1–2 line header; comments only say what the code does not (`docs/standards/architecture.md`, "Comments"). Every dependency justified in a manifest comment.
- Copy Spanish in `siderita/rust/src/copy.rs` (head `language-contract: product-copy`), from the Qt strings (`siderita/qml`, `siderita/src/**`, domain crate messages; the Qt reference lists them) unless the spec's "Copy and behaviour changes" changed them. Spanish in docs only as quoted code-span literals.
- No token change: missing values are named constants marked `"token candidate"` (side panel 220, picker side 190, heading 60, retire span 120 + 160, pills 42, card radius 20, rows 34/52/38, cell 104×132, capsule 102×34, dialog 440/540, sheet insets, callout 264/300, drag-open 800 ms, loading notice 500 ms).
- Path keys end to end: every action on an entry uses its byte path (`siderita-core` path key); display text is lossy only on screen.
- Root `AGENTS.md` at its budget: add nothing without removing as much.
- Strangler: Qt stays the installed `siderita` with the portal and `FileManager1` names; its tests and `siderita-qt`, `fluorita-qt`, `RenderHandle` stay until chunk 22.
- Subagent prompts start `"Responde en modo caveman: frases cortas, sin relleno"`; carry the chunk text, files, these constraints and commands; say not to read `docs/contracts/landing.md`, the ledger, the root `AGENTS.md` whole, or write plans; they run only `cargo check` and filtered tests and report what they did not verify. No `effort` on subagents.

## Review Focus

- Cut in Siderita, paste in another app reading `x-special/gnome-copied-files` and the reverse: a cut pasted completes as a move once, a copy never deletes; a paste with three conflicts and «Aplicar a los 3 conflictos» settles each through `siderita-ops` (`cut_paste_moves_once`, `gnome_copied_files_round_trips`, `apply_to_all_settles_every_conflict`).
- A Latin-1 file name: rename, copy, trash, search hit and a picker answer all act on the original bytes (`non_utf8_name_survives_every_action`).
- A read error on `/root`, a vanished bookmark, a file typed as a path: the window stays, one Spanish error notice, the English text only in the log (`read_error_stays_with_one_notice`).
- Portal `SaveFile` with an existing name, `OpenFile` with filters and `multiple`, `SaveFiles`, `Close()` mid-request, window closed: answers byte-identical to the Qt backend's tests on the same inputs; nothing claimed on the session bus (`portal_answers_match_the_qt_backend`, `no_name_claimed_before_the_switch`).
- Quick look stepped quickly across a film, a track and an image: one player, released before the next opens; the folder usage scan stops on leave (`one_player_across_steps`, `usage_scan_stops_on_leave`).
- Every existing app's test count after the toolkit additions.

## Deliveries → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| SID-RUST-1 · toolkit + app ready for validation | before Fluorita lands: 1 filled icons; 2 menu; 3 dialog sizes; 4 file clipboard (wayland); 5 drag actions (wayland); 6 foreign import (wayland); 7 package and guards; 8 window B; 9 folder model; 10 menus and actions; 11 dialogs; 12 operations, progress, notices; 13 devices, trash, search, services; 14 quick look (text, folder, none), editor, folder properties, phone. After `FLU-RUST-1` on `main`: 15 app host API (clipboard, drag actions, window parent); 16 clipboard and drag in the window; 17 rubber band, grid view, thumbnails; 18 quick look media; 19 portal picker. Then 20 docs and run script | 1 |
| SID-RUST-2 · names, switch and Qt removal (author's word) | 21 switch and names; 22 Qt removal | 1 |

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session SID-RUST-1 | Opus 5.5 | medium | toolkit host, loss-free file work, portal |
| 1 filled icons | Sonnet 5.5 (subagent) | medium | geometry port from QML, OKLCH maths |
| 2 menu, 3 dialog sizes | Sonnet 5.5 (subagent) | medium | additive, callers unchanged |
| 4 file clipboard, 5 drag actions | Opus (session) | medium | wayland offers, pipes off the loop |
| 15 app host API | Opus (session) | medium | on Fluorita's host, callers unchanged |
| 16 clipboard and drag | Sonnet 5.5 (subagent) | high | conflicts, move once, spring-open |
| 6 foreign import | Sonnet 5.5 (subagent) | medium | mirror of the export half |
| 7 package and guards | Sonnet 5.5 (subagent) | medium | Grafita/Fluorita pattern |
| 8 window B | Sonnet 5.5 (subagent) | high | many measures, retire travel |
| 9 folder model | Opus (session) | medium | scan generations, watches, deferred navigation |
| 10 menus, 11 dialogs | Sonnet 5.5 (subagent) | medium | views over the base, rules copied |
| 12 operations | Opus (session) | high | loss-free writes, conflicts, undo, jobs |
| 13 devices, trash, search, services | Sonnet 5.5 (subagent) | medium | D-Bus as today, moved modules |
| 14 quick look, editor, usage, phone | Sonnet 5.5 (subagent) | medium | consumed controls |
| 17 rubber band, grid, thumbnails | Sonnet 5.5 (subagent) | medium | consumed pieces |
| 18 quick look media | Opus (session) | medium | player lifetimes across steps |
| 19 portal picker | Opus (session) | high | request lifetimes, parent, answers |
| 20 docs | Sonnet (session) | medium | text |
| `.R` review | Sonnet 5.5 for 4, 5, 9, 12, 15, 18, 19; Opus 5.5 for the rest | high | a model other than the implementer; `/code-review` |
| Session SID-RUST-2 | Sonnet 5.5 | medium | moves, names, removals |

Raise reasoning before model. Evidence records model, reasoning, rounds and defects per chunk.

---

## Delivery SID-RUST-1

### Chunk 1: filled icons

**Files:** new `celestina/crates/celestina-app-kit/src/file_icon.rs` (+ `file_icon/tests.rs`), `lib.rs`; the control in the same module (`celestina-app` re-exports it in one line); gallery section. Sources: `celestina-style/qml/CelestinaFolderIcon.qml`, `CelestinaIconShapes.qml` (Phosphor paths, 256 box), `tokens.toml` `[icon]` (gradientLift .05, gradientDrop .05, gradientTurn 5, gradientChroma .05, backdropDrop .13, sheet `#fbf7ee`, emblemInkThreshold .62, emblemInkLightness .26, folderCorner .10, folderTab .52, folderShoulder .12). The preview's `src/app.js` `folderIcon`/`fileIcon` shows the same maths in JS.

**Interfaces (produced):** `FileShape` (the `CelestinaIconShapes` names: `File`, `FileDoc`, `FilePdf`, `FileText`, `FileXls`, `FileArchive`, `FileJpg`, `FileVideoCamera`, `FileMusic`, `FileCode`, …); `Glyph::{Folder { tone: Rgba, emblem: Option<Icon> }, File { shape: FileShape, tone: Rgba }}`; `folder_geometry(size) -> FolderParts` (back, tab, front, sheet shown at size ≥ 20); `gradient(tone) -> (Rgba, Rgba)` and `backdrop(tone)` (OKLCH, gamut by chroma reduction); `emblem_ink(tone) -> Rgba`; control `file_icon(size: f32, &Glyph) -> View`.

- [ ] Failing tests: `folder_parts_follow_the_tokens`, `sheet_only_from_20_px`, `gradient_lifts_and_turns_the_tone`, `out_of_gamut_tones_reduce_chroma`, `emblem_ink_flips_at_the_threshold`, `every_shape_parses`.
- [ ] Implement; `cargo check -p celestina-app-kit`, filtered tests. Commit `suite-maintenance: Add the filled folder and file icons to the app toolkit`.
- Amended (coordinator, 2026-12-18): chunk 1 ships the maths and shapes only. The `file_icon(size, &Glyph) -> View` control needs a literal-colour ink, a vertical gradient fill and an even-odd fill in `celestina-ui` and `celestina-paint` (Fluorita's files while `FLU-RUST-1` is open): it moves to chunk 15. Chunks 8–14 draw semantic icons behind one `file_icon` call site in `siderita/rust`, so the swap is one place.

### Chunk 2: menu

**Files:** new `celestina/crates/celestina-app-kit/src/menu.rs` (+ tests): the menu model (`MenuItem`, `MenuItemKind`) and row layout and drawing, moved from `celestina-app/src/menu.rs` with any host-free helper they use (`controls::field` parts, if needed); `celestina-app/src/menu.rs` keeps the popup, keys and re-exports, and must shrink by at least what chunk 15 will add. Look: batch 2 §2, §3 (rows 38, separator 9, section label 26 in `mini` 600 tracking 1.4 `textFaint`, key hint caption `textMuted` right-aligned, swatch 14 with `swatchOutline`, submenu chevron and side popup, app icon 18 from an image).

**Interfaces (produced):** `MenuItem` gains `icon: Option<MenuIcon>` (`Icon` or app image), `key: Option<String>`, `swatch: Option<Rgba>`, `submenu: Vec<MenuItem>`; `MenuItemKind` gains `Separator` and `Section` (no `app.rs` change; existing calls compile unchanged); a submenu opens beside its row (flips left at the edge), `→`/`←` enter and leave it.

- [ ] Characterise: test counts of `celestina-app`, Cuprita, Hematita, Selenita, Magnetita, Grafita.
- [ ] Failing tests: `separators_and_sections_take_no_focus`, `key_hints_end_the_row`, `a_swatch_row_marks_the_current`, `submenu_opens_beside_and_flips`, `arrow_keys_enter_and_leave_a_submenu`, `old_item_lists_still_open`. If the submenu needs a host change, that part moves to chunk 15.
- [ ] Record `celestina-app` lines before/after; `python3 scripts/check-crate-size.py`.
- [ ] Implement; `cargo check -p celestina-app-kit -p celestina-app`; counts unchanged. Commit `suite-maintenance: Move menu rows to the app kit and let them carry icons, keys, sections and submenus`.

### Chunk 3: dialog sizes

**Files:** new `celestina/crates/celestina-app-kit/src/dialog.rs` (+ tests): `DialogSize` and its maths, plus the dialog width maths moved from `celestina-app/src/modal.rs`; `modal.rs` calls it (net ≤ 0 lines); no `app.rs` change.

**Interfaces (produced):** `DialogSize::{Base, Wide, XWide, Sheet { max: (f32, f32), inset: (f32, f32) }}` (Base 360 = `control.dialogWidth`; Wide 440; XWide 540; Sheet = `min(max.0, w − inset.0) × min(max.1, h − inset.1)`); `modal::sized(size: DialogSize, body: View) -> View`; today's calls stay `Base`.

- [ ] Failing tests: `base_stays_360`, `wide_and_xwide_clamp_to_the_window`, `a_sheet_follows_the_window`. Counts unchanged.
- [ ] Implement; `cargo check -p celestina-app-kit -p celestina-app`; record lines. Commit `suite-maintenance: Add wider dialogs and sheets to the app modal`.

### Chunk 4: file clipboard (wayland)

**Files:** `celestina/crates/celestina-wayland/src/data_device.rs` (+ tests). The `AppCx` side is chunk 15.

**Rules:** offer `text/uri-list` and `x-special/gnome-copied-files` (`copy\n` or `cut\n` then URIs, `\n`-joined) besides text; read either on paste on the worker with the existing bound and deadline; prefer `x-special/gnome-copied-files` when offered.

**Interfaces (produced):** generic typed offers, no file knowledge in the toolkit: `DataDevice::set_typed(Vec<(String, Vec<u8>)>)` (text stays as today), `DataDevice::read_typed(prefer: &[&str])` → `ClipboardEvent::Typed { mime, bytes }`; `DataDevice::offered_types() -> &[String]`. The `text/uri-list` and `x-special/gnome-copied-files` codec is Siderita's (chunk 16).

- [ ] Failing tests: `typed_offers_serve_each_type`, `read_typed_takes_the_first_preferred`, `text_copy_still_offers_text`.
- [ ] Implement; `cargo check -p celestina-wayland`, filtered tests. Commit `suite-maintenance: Offer and read typed data on the wayland clipboard`.

### Chunk 5: drag actions (wayland)

**Files:** `celestina/crates/celestina-wayland/src/{dnd.rs,drop_target.rs}` (+ tests). The `AppCx`/`UiEvent` side is chunk 15.

**Interfaces (produced):** `DragActions { copy: bool, moves: bool }` on the drag source; the drop target accepts `copy` and `move`, `Shift` preferring move (`wl_data_offer.set_actions`), and reports `DropEvent { bytes, action: DropAction, pos }` and motion with the action; the source learns the final action when the drag ends.

- [ ] Failing tests: `shift_prefers_move`, `a_copy_only_source_never_moves`, `the_drop_reports_its_position`, `old_single_type_drags_still_copy`. Counts unchanged (Selenita, Magnetita drags).
- [ ] Implement; `cargo check -p celestina-wayland`. Commit `suite-maintenance: Let wayland drags and drops choose copy or move`.

### Chunk 6: foreign import

**Files:** `celestina/crates/celestina-wayland/src/foreign.rs` (import half), `surface.rs`, `runtime.rs`. `SecondWindowSpec.parent` is chunk 15.

**Interfaces (produced):** `zxdg_importer_v2` bound when present; `SurfaceCtl::set_parent_handle(&mut self, handle: &str) -> bool` (imports, `set_parent_of`, keeps the import for the window's life; `false` without the global or with a dead handle).

- [ ] Failing tests: `import_without_global_is_false`, `a_dead_handle_is_dropped`, `parent_lives_with_the_window`.
- [ ] Implement; `cargo check -p celestina-wayland`. Commit `suite-maintenance: Parent a window to another app's window through xdg-foreign`.

### Chunk 7: package and guards

**Files:** `siderita/rust/{Cargo.toml,Cargo.lock,rust-toolchain.toml}`, `src/{lib.rs,main.rs,app.rs,copy.rs,args.rs,services.rs,tests.rs}`; `siderita/rust/org.celestina.SideritaRust.desktop`; `docs/projects.toml` (siderita `source_roots` gains `siderita/rust/src`; stays `frozen`); `scripts/session-checks.py` (siderita also `--manifest-path rust/Cargo.toml`, + `scripts/test-session-checks.py`); `scripts/check-lock-alignment.py` `PAIRS` gains `("celestina/Cargo.lock", "siderita/rust/Cargo.lock")` (+ test); `scripts/activation_contract.py` if it flags the app id; `scripts/language-baseline.tsv` only if the guard asks.

**Interfaces (produced):** `struct Siderita: App`; `WindowOptions { size: (1120, 720), min_size: (680, 480), drop_mime: Some("text/uri-list"), .. }`; `Args { common: CommonArgs, paths: Vec<PathBuf>, portal_bus: Option<String> }`; activation name `org.celestina.SideritaRust`.

- [ ] Prove the layout first: `bash scripts/check-architecture-contract.sh`, `python3 scripts/check-lock-alignment.py`, `python3 scripts/check-smoke-paths.py`. A refusal that is not mechanical stops the delivery with the alternative for the author.
- [ ] Failing tests: `paths_on_the_command_line_open_tabs`, `a_second_launch_hands_its_paths_over`, `the_desktop_entry_names_the_app_id`, `every_icon_control_has_a_label`, `no_name_claimed_before_the_switch`.
- [ ] Implement the empty window; `cargo check --manifest-path siderita/rust/Cargo.toml`, filtered tests. Commit `suite-maintenance: Add the Rust window of Siderita`.

### Chunk 8: window B

**Files:** `siderita/rust/src/window/{mod.rs,side.rs,info.rs,heading.rs,bar.rs,card.rs,views.rs,capsule.rs,tabs.rs}`. Checklist: spec §Window, §Side panel and info panel; `qt-reference/siderita-qt-main-window.md` §1–§10 (every measure, role and string); batch 1 board B and batch 3 boards.

**Rules:** opaque boxes (`card` + `hairlineCard`, radius 20) behind the side panel, the info panel and the content; heading retire by wheel travel (span 120, hysteresis 160, 25 ms easing; resets on a new folder; reduced motion: no easing); list over `celestina-app` `list` (rows 52), details with sortable header 29; the bottom capsule's view menu and size card; tabs strip 36 when > 1 tab; context pills for search, trash, recent; filled icons from chunk 1; status of the info panel by selection.

- [ ] Failing tests: `side_panel_hides_under_820`, `the_heading_retires_with_travel_and_returns_late`, `pills_follow_the_heading`, `search_pill_expands_to_its_rule`, `details_header_sorts`, `the_info_panel_follows_the_selection`, `tabs_show_from_two`, `hidden_entries_dim_and_cut_entries_italic`.
- [ ] Implement; checks. Commit `suite-maintenance: Build Siderita's window in today's layout`.

### Chunk 9: folder model

**Files:** `siderita/rust/src/{folder.rs,scan.rs,navigation.rs,watch.rs,view_options.rs,places.rs,marks.rs,format.rs,settings.rs,…}`; moved unchanged (copied; Qt copies deleted in chunk 22, listed in evidence): `bookmarks.rs`, `favorites.rs`, `folder_views.rs`, `format.rs`, `icons.rs`, `localzone.rs`, `ownicon.rs`, `places.rs`, `recent.rs`, `settings.rs`, `controller/{display,pendingnav,sorting}.rs`. Reference: `siderita/src/controller/{scan,navigation,watchreg,view_options,session,state}.rs`.

**Rules:** scans on a worker with generations (a superseded scan is dropped); navigation deferred until the scan succeeds (`pendingnav`); one watch per folder shared across tabs; per-folder view options; E1: a failed read keeps the location and raises one error notice from `copy.rs` keyed on the error kind; loading notice after 500 ms; history, back/forward, `Ctrl+L` path (`~`, `file://`, relative).

- [ ] Failing tests: `a_superseded_scan_is_dropped`, `navigation_moves_only_after_a_scan`, `read_error_stays_with_one_notice`, `loading_notice_waits_500_ms`, `watch_is_shared_by_tabs`, `typed_paths_resolve`, `view_options_are_per_folder`, `non_utf8_name_survives_every_action` (navigation part).
- [ ] Implement; checks. Commit `suite-maintenance: Read, watch and navigate folders in Siderita's Rust window`.

### Chunk 10: menus and actions

**Files:** `siderita/rust/src/{menus.rs,actions.rs,suite.rs,apps.rs,shell.rs}` (`apps.rs` moved unchanged). Checklist: spec §Menus; `qt-reference/siderita-qt-menus-dialogs.md` §1 (items, conditions, order); batch 2 `src/dialogs.js` `entryItems`, `folderItems`, `PATH_ITEMS`, `PLACE_ITEMS`, `VOLUME_ITEMS`, `MARK_ITEMS` (M2 grouping, keys).

- [ ] Failing tests: `entry_menu_groups_follow_m2`, `open_in_lists_only_applicable_apps`, `multi_selection_hides_open_and_properties`, `extract_only_when_all_are_archives`, `trash_menu_offers_restore_and_purge`, `colour_submenu_marks_the_current`, `paste_lights_with_files_on_the_clipboard`.
- [ ] Implement; checks. Commit `suite-maintenance: Add Siderita's menus in grouped order`.

### Chunk 11: dialogs

**Files:** `siderita/rust/src/dialogs/{name.rs,batch.rs,compress.rs,password.rs,conflict.rs,purge.rs,format.rs,properties.rs,open_with.rs,icon.rs}`; `properties.rs`, `fsformat.rs` moved unchanged. Checklist: spec §Dialogs; batch 2 §4 boards; `qt-reference/siderita-qt-menus-dialogs.md` §2.

- [ ] Failing tests: `invalid_names_show_before_creating`, `batch_preview_marks_clashes`, `compress_switches_zip_and_targz`, `wrong_password_keeps_the_dialog`, `conflict_offers_apply_to_all`, `purge_asks_first`, `fat32_name_limit_shows_under_the_field`, `properties_rows_match_today`, `open_with_lists_app_icons`.
- [ ] Implement; checks. Commit `suite-maintenance: Add Siderita's dialogs`.

### Chunk 12: operations, progress, notices

**Files:** `siderita/rust/src/ops/{mod.rs,clipboard.rs,paste.rs,jobs.rs,drag.rs,undo.rs,archive.rs}`, `window/info.rs` (P2 row), `window/capsule.rs` (ring under 820); `paste.rs`, `actions.rs` moved unchanged; `copy.rs` error table. Reference: `siderita/src/controller/{fileops,paste,jobs,archive,notices}.rs`. Copy, cut and paste work inside the window here (an app-local file clipboard); the system clipboard and drags are chunk 16.

**Rules:** every write through `siderita-ops`/`siderita-archive` on workers; conflicts through the dialog; undo as today; P2 row and callout (spec §Side panel and info panel); error notices Spanish, keyed on the domain error.

- [ ] Failing tests: `cut_paste_moves_once`, `apply_to_all_settles_every_conflict`, `replace_sends_the_old_copy_to_the_trash`, `undo_reverses_the_last_write`, `the_info_panel_shows_running_jobs`, `the_callout_pauses_and_cancels`, `under_820_the_ring_joins_the_capsule`, `domain_errors_read_in_spanish`.
- [ ] Implement; checks. Commit `suite-maintenance: Run file operations and show their progress in Siderita's Rust window`.

### Chunk 13: devices, trash, search, services

**Files:** `siderita/rust/src/{devices.rs,volumes.rs,drives.rs,phones.rs,trash.rs,search.rs,services.rs}` (`devices.rs`, `volumes.rs`, `drives.rs`, `search.rs` moved unchanged); `FileManager1` handlers in `services.rs` (served only on a given bus until chunk 21). Reference: `siderita/src/{dbus.rs,devicemodel.rs}`, `controller/{mounts,drives,trash,find}.rs`.

- [ ] Failing tests: `mount_on_click_then_open`, `unmount_offers_only_for_removable`, `rename_and_format_go_through_udisks`, `trash_lists_and_restores`, `empty_trash_asks_in_two_steps`, `search_reports_its_scope`, `filemanager1_show_items_opens_and_selects` (p2p bus), `phone_rows_follow_devices1`.
- [ ] Implement; checks. Commit `suite-maintenance: Add volumes, phones, trash, search and FileManager1 to Siderita's Rust window`.

### Chunk 14: quick look, editor, folder properties, phone

**Files:** `siderita/rust/src/quicklook/{mod.rs,text.rs,usage.rs}`, `editor.rs`, `phone.rs`, `dialogs/properties.rs` (folder variant); `usage_session.rs` moved unchanged. Consumes chunk 3 (`Sheet`), Grafita's editor control, Hematita's `treemap`/`usage_list`. Checklist: spec §Quick look, editor, usage, phone; `qt-reference/siderita-qt-batch3.md` §B, §C.

- [ ] Failing tests: `space_opens_the_sheet_and_arrows_step`, `text_shows_a_sample_with_a_gutter`, `edit_opens_the_embedded_editor`, `closing_a_dirty_editor_asks`, `folder_usage_scans_and_stops_on_leave`, `ctrl_enter_goes_to_the_entry`, `folder_properties_list_the_largest`, `phone_dialog_follows_the_device`.
- [ ] Implement; checks. Commit `suite-maintenance: Add quick look, the embedded editor and folder usage to Siderita's Rust window`.

### Fluorita gate

- [ ] `FLU-RUST-1` on `main`; merge `main` into `unit/suite/SID-RUST-1`; `cargo check --manifest-path siderita/rust/Cargo.toml`.

### Chunk 15: app host API

**Files:** `celestina/crates/celestina-app/src/{app.rs,host.rs}` (+ tests), on Fluorita's API as landed; `celestina-ui` for the `UiEvent` variants. Hooks only: logic stays in the wayland crate (4–6) and in Siderita. Consumes chunks 4, 5, 6. Net `celestina-app` change for the delivery ≤ 0 (chunks 2, 3 freed the room).

**Also (moved from chunks 1 and 2, coordinator 2026-12-18):** additive `celestina-ui`/`celestina-paint` support for a literal-colour `Ink`, a vertical gradient fill on `DrawShape::Area` and an even-odd fill flag; the `file_icon` control over it (chunk 1) and the menu swatch drawn in its colour (chunk 2); the submenu popup drawing and item picking in the host (chunk 2 left them out). Chunks 2 and 3 freed 82 `celestina-app` lines, not 440: before going over net zero, ask the coordinator.

**Interfaces (produced):** `AppCx::copy_typed(offers: Vec<(String, Vec<u8>)>) -> bool`; `AppCx::paste_typed(prefer: &[&str])`; `App::pasted_typed(&mut self, mime: &str, bytes: Vec<u8>, cx)` (default empty); `AppCx::clipboard_types() -> Vec<String>`; `AppCx::start_drag` takes `DragActions` (old calls copy only); `UiEvent::Dropped { bytes, action: DropAction, pos }`, `UiEvent::DropMotion { pos, action }`; `SecondWindowSpec.parent: Option<String>` (a `wayland:` handle, through chunk 6).

- [ ] Characterise: test counts of `celestina-app` and every app.
- [ ] Failing tests: `typed_copy_reaches_the_clipboard`, `pasted_typed_reports_the_mime`, `old_drags_still_copy`, `drops_carry_action_and_position`, `a_second_window_takes_its_parent`.
- [ ] Implement; `cargo check -p celestina-app`, filtered tests; counts unchanged; `check-crate-size.py`, lines recorded. Commit `suite-maintenance: Expose typed clipboard, drag actions and window parents to apps`.

### Chunk 16: clipboard and drag in the window

**Files:** `siderita/rust/src/ops/{clipboard.rs,drag.rs}`, `window/card.rs`, `window/side.rs`. Consumes chunk 15.

**Rules:** `ops/clipboard.rs` encodes and decodes `text/uri-list` and `x-special/gnome-copied-files` (`copy\n`/`cut\n` + URIs); copy and cut go to the system clipboard through `copy_typed` (no notice); paste reads either type; a cut pasted elsewhere completes as a move; drag inside moves (`Ctrl` copies), spring-open 800 ms with a 2 px accent outline, ghost label; drop from other apps copies (`Shift` moves) with the rim and capsule; a folder dropped on the side panel becomes a bookmark; drag out `text/uri-list`.

- [ ] Failing tests: `gnome_copied_files_round_trips`, `a_uri_list_paste_is_a_copy`, `cut_paste_moves_once` (across apps), `paste_from_another_file_manager`, `drag_over_a_folder_opens_it_after_800_ms`, `ctrl_drag_copies`, `shift_drop_moves`, `a_folder_dropped_on_the_side_becomes_a_bookmark`.
- [ ] Implement; checks. Commit `suite-maintenance: Copy, paste and drag files between Siderita and other apps`.

### Chunk 17: rubber band, grid view, thumbnails

**Files:** `siderita/rust/src/{window/views.rs,selection.rs,thumbnails.rs}`. Consumes `celestina_app::pointer_area`, `celestina_media::{grid, media_cell}`, still formats.

**Rules:** rubber band over the card through `pointer_area` (threshold 4 px, autoscroll past the edge, `selectionMarquee` + accent edge, `Ctrl` adds); grid view (cells 104×132, tile 72) over `grid`; thumbnails: freedesktop cache read, image thumbnails written on a worker (same keys and buckets as Fluorita's writer), films and covers through `fluorita-engine` artwork, never on the loop.

- [ ] Failing tests: `band_selects_what_it_crosses`, `band_autoscrolls_past_the_edge`, `ctrl_band_adds`, `grid_cursor_moves_in_2d`, `thumbnails_share_fluorita_keys`, `a_missing_thumbnail_is_written_once`.
- [ ] Implement; checks. Commit `suite-maintenance: Add the rubber band, the grid view and thumbnails to Siderita's Rust window`.

### Chunk 18: quick look media

**Files:** `siderita/rust/src/quicklook/media.rs`. Consumes `celestina_media::{media_stage, ZoomState, transport}`, `Player::attach`, `MpvSession::client()`.

- [ ] Failing tests: `images_fit_the_stage`, `audio_shows_cover_and_transport`, `one_player_across_steps`, `closing_releases_the_player`, `a_playback_error_shows_no_transport`.
- [ ] Implement; checks. Commit `suite-maintenance: Play media in Siderita's quick look`.

### Chunk 19: portal picker

**Files:** `siderita/rust/src/picker/{service.rs,window.rs,rows.rs,filters.rs}`; second window over Fluorita's `WindowInput::Controls` with `SecondWindowSpec.parent` (chunk 15). Reference: `siderita/src/portal.rs`, `qt-reference/siderita-qt-batch3.md` §A; spec §Portal picker.

**Rules:** `impl.portal.FileChooser` `OpenFile`/`SaveFile`/`SaveFiles` on the bus given by `--portal-bus` (tests: p2p); one window per request; parent from `wayland:<handle>`; rows from chunks 8 and 17 (S1) with the list/grid toggle remembered per app id; filters menu above its button; save name field; overwrite dialog; states (error in Spanish, filter, hidden-only, loading); answers as the Qt backend (URIs, `writable`); cancel on close; `Close()` withdraws.

- [ ] Failing tests: `portal_answers_match_the_qt_backend`, `open_multiple_returns_every_choice`, `folder_mode_dims_files_and_answers_the_folder`, `save_over_an_existing_name_asks`, `filters_apply_and_todos_comes_first`, `close_withdraws_the_window`, `the_parent_handle_is_imported`, `view_choice_is_kept_per_app`.
- [ ] Implement; checks. Commit `suite-maintenance: Serve the file chooser portal from Siderita's Rust window on a private bus`.

### Chunk 20: docs and run script

**Files:** `siderita/VALIDATION.md` rows `VAL-SID-RUST-1` (window B, views, selection, band, tabs, search, path), `-2` (menus, dialogs), `-3` (clipboard with another file manager, drag in/out, operations and P2), `-4` (devices, phone, trash, errors E1), `-5` (quick look, editor, usage, media), `-6` (portal picker and `FileManager1`, after `SID-RUST-2` only); `siderita/STATUS.md`; `siderita/AGENTS.md` (the Rust build's boundary: `rust/` adapts, domain in `siderita-*`; the QML rules hold for Qt until the switch); new `siderita/scripts/run-rust.sh` (release build of `siderita/rust`, installs `siderita-rust` and `org.celestina.SideritaRust.desktop` into `~/.local`; never the portal files; the author runs it).

- [ ] Commit `suite-maintenance: Add the validation rows and run script of Siderita in Rust`.

### Delivery SID-RUST-1, once every chunk is done

- [ ] Ask the coordinator before the battery. `cargo fmt`; `python3 scripts/session-checks.py celestina`, `... siderita`, `... cuprita`, `... hematita`, `... selenita`, `... magnetita`, `... grafita`, `... fluorita`, `... calcita` (run 1; more than 2 runs explained). Load < 8.
- [ ] `/simplify` (session, no subagents); `stop-slop` on docs; review `SID-RUST-1.R` with `/code-review`, cap 2 rounds; evidence: models per chunk, rounds, defects, **no smoke, no nest, no screenshots**, unseen on screen (the whole window, heading retire, band, drag with other apps, clipboard with another file manager, quick look media, picker parented to an app, scale 1.5); landing command. The author validates `VAL-SID-RUST-1..5` with `siderita-rust` from `siderita/scripts/run-rust.sh` beside the Qt build; `-6` waits for `SID-RUST-2`.

---

## Delivery SID-RUST-2 (only on the author's word)

### Chunk 21: switch and names

**Files:** `git mv siderita/rust/* siderita/` over the removed Qt files (22 first if paths collide); package and binary `siderita`, app id and activation name `org.celestina.Siderita`; the portal service claims `org.freedesktop.impl.portal.desktop.celestina` and `org.freedesktop.FileManager1` on the session bus; `siderita/portal/*` installed as today; `siderita/org.celestina.Siderita.desktop`; `docs/projects.toml` (`kind = "rust-application"`, `toolchains = ["rust"]`, remove `frozen`, `production_inputs` as Fluorita's Rust entry plus every linked `celestina/crates/*` (`celestina-media` included), `siderita-*`, `grafita-core`, `fluorita-core`, `fluorita-engine`, `hematita-core`; drop `siderita/cpp`, `siderita/qml`, `siderita-qt` from the lists); `siderita/scripts/{build,verify,deploy,complete}-production.sh` (verify in the dependent form of `cuprita/scripts/verify-production.sh`); `session-checks.py`, `check-lock-alignment.py`, `activation_contract.py`.

- [ ] Commit `suite-maintenance: Make the Rust build the installed Siderita and its portal`.

### Chunk 22: Qt removal

**Files:** delete `siderita/{qml,cpp,build.rs,tests/qml}`, the Qt `src/` and `scripts/qml-tests.sh`; drop `cxx`, `cxx-qt*`; delete `celestina-rs/crates/siderita-qt`; delete `fluorita-qt` and `fluorita-engine` `RenderHandle` if Fluorita has switched and nothing else links them (else leave and say so); remove `siderita/scripts/run-rust.sh`; rewrite `siderita/AGENTS.md`, `README.md`, `STATUS.md`.

- [ ] Commit `suite-maintenance: Remove the Qt build of Siderita`.
- [ ] `cargo fmt`; `session-checks.py siderita`, `... fluorita`, `... celestina`; `/simplify`; review `SID-RUST-2.R` (cap 2); evidence (rollback: last Qt release artifact path and the portal files; no smoke); landing command. The author validates `VAL-SID-RUST-6`.

## Self-review (done)

- Spec coverage: Window → 8, 17; side and info panel → 8, 12, 16; menus → 2, 10; dialogs → 3, 11; clipboard and drag → 4, 5, 15, 16; notices and errors → 9, 12; quick look, editor, usage, phone → 3, 14, 18; picker → 6, 15, 19; activation and services → 7, 13, 21; toolkit additions → 1–6, 15; consumed pieces → 14, 17–19; app structure and moves → 7–19; copy changes → 10–12, 14, 16, 19; switch → 21–22.
- Interfaces: `Glyph`/`file_icon`, `MenuItemKind`, `DialogSize`/`modal::sized`, typed clipboard offers, `DragActions`/`DropAction`, `set_parent_handle` defined in 1–6; `copy_typed`/`pasted_typed`, `UiEvent::Dropped`, `SecondWindowSpec.parent` in 15; used in 8–19. Fluorita's names as its spec gives them.
- Ownership: `app.rs`/`host.rs` touched only in 15, after the Fluorita gate.
- Crate size: `celestina-app` net ≈ −98 by estimate (2, 3 move out before 15 adds hooks); leaf code in `celestina-app-kit`, `celestina-wayland`, `celestina-ui`, `siderita/rust`; media pieces from `celestina-media`.
- Landings: two, the second on the author's word; no smoke or nest anywhere.
