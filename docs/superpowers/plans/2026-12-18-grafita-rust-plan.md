# Grafita in Rust Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Grafita (the suite's text editor) written in Rust on `celestina-app`, in the approved look, landed once with what the base lacks; then, on the author's word, made the installed `grafita` with the Qt build removed.

**Architecture:** One branch `unit/suite/GRA-RUST-1` holds the base work (lifts, `celestina-syntax`, `grafita-core` edit API, editor node and control, portal chooser with exported parent) and the app (`grafita/rust/`, binary `grafita-rust`). `GRA-RUST-2` switches and removes Qt.

**Tech Stack:** Rust (toolchain `celestina/rust-toolchain.toml`), `celestina-ui`, `celestina-paint`, `celestina-wayland`, `celestina-app`, `celestina-app-kit`, `cosmic-text 0.19` (`Editor`, feature `shape-run-cache` from Grafita only), new `celestina-syntax` (`syntect`, `two-face`, `regex-fancy`), `grafita-core`, `celestina-core` (activation, URI codec), `celestina-settings`, `zbus` 5 blocking API, `chardetng`.

**Spec:** [`docs/superpowers/specs/2026-12-18-grafita-rust-design.md`](../specs/2026-12-18-grafita-rust-design.md). Look: <https://claude.ai/artifact/1c54VwCfB31gNLJYj9bYkN> (A, F2, `Ctrl+G`). Spike: `/home/toni/CODIGO/docs/informes-spikes/informe-spike-editor-2026-10-16.md`, code `/home/toni/CODIGO/editor-spike` (`src/main.rs` `Preedit`, `src/hl.rs`, `src/grammars.rs` `ROLES`): read, never copy blindly. Precedent: [`2026-12-16-magnetita-rust-plan.md`](2026-12-16-magnetita-rust-plan.md).

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One session, one worktree: `scripts/worktree.sh open suite GRA-RUST-1`; never edit the canonical checkout. `python3 scripts/agent-context.py PATH` and `code-map PATH` before an area, then `rg`.
- Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `GRA-RUST-1`, prefix `suite:`, born `active`, evidence `docs/evidence/2026-12-DD-gra-rust-1.md`; columns as the `MAG-RUST-1` row. Subjects `suite-maintenance:`. Landing is the author's: `python3 scripts/land-unit.py unit/suite/GRA-RUST-1 --kind maintenance`; the session never lands or pushes.
- Deliveries (`docs/standards/verification.md`, "Deliveries"): a chunk is a commit checked only with `cargo check -p <crate>` (or `--manifest-path`) and filtered tests of what it touched. Battery, `/simplify`, review, landing: once, all chunks done. Any extra landing: ask the author first.
- **No smoke, no nest, no screenshots, nothing in the background** (author, 2026-12-17). Do not touch `celestina/scripts/smoke*` or add a smoke phase. New code stays in zones the smoke map already claims or outside `celestina/` (see spec, Constraints). The evidence says no smoke ran and lists what nobody saw on screen.
- Machine: `CARGO_BUILD_JOBS=3`; at most two sessions compiling; measure and hand over only with load < 8. Never kill a process found by looking up a parent pid.
- Never run `grafita`, `grafita-rust` or any app (even `--help`) against the real session. No release build.
- No `unsafe`. No production `unwrap`/`expect`/`panic!`, no `#[allow]`. New source files start with a 1–2 line header; comments say only what the code does not (`docs/standards/architecture.md`, "Comments"). Every dependency justified in a manifest comment.
- Copy Spanish in `grafita/rust/src/copy.rs` (head `language-contract: product-copy`), from the Qt strings (`grafita/qml`, `grafita/src/session.rs`, `grafita-core` messages) unless the spec changed them. Spanish in docs only as quoted code-span literals.
- No token change: missing values are named constants marked `"token candidate"` (tab 32/72/220, status line 28, find card 360/236, gutter pad 26, line height 1.54).
- Root `AGENTS.md` at its budget: add nothing without removing as much.
- Strangler: Qt stays the installed `grafita`; Siderita untouched.
- Subagent prompts start `"Responde en modo caveman: frases cortas, sin relleno"`; carry the chunk text, files, these constraints and commands; say not to read `docs/contracts/landing.md`, the ledger, the root `AGENTS.md` whole, or write plans; they run only `cargo check` and filtered tests and report what they did not verify. No `effort` on subagents.

## Review Focus

- A file with CRLF, mixed terminators and a non-UTF-8 encoding: open, type, Enter, paste `"a\nb"`, undo all, save: bytes identical to the original after undo; Enter and paste used the dominant terminator (`edits_keep_terminators`, `undo_all_restores_the_bytes`).
- IME preedit then commit, then undo: one history step, preedit never in the history (`preedit_stays_out_of_history`).
- A 50 MB file with 100 000-char lines: open off the loop, first frame without colouring the giant lines, a keystroke in a normal line reshapes only that line (`giant_lines_are_plain`, `typing_cost_does_not_grow_with_the_file`).
- An edit that changes the parse state of a line above the screen: visible lines recoloured, stale worker results dropped (`a_stale_parse_is_dropped`, `cascade_stops_at_a_matching_state`).
- Close with two dirty tabs, dismiss the chooser of the first: no tab closes, the quit stops (`a_dismissed_chooser_stops_the_quit`).
- Siderita after the `grafita-core` additions: same test count. Cuprita, Hematita, Selenita, Magnetita after the lifts: same test counts.

## Deliveries → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| GRA-RUST-1 · base + app ready for validation | 1 lifts; 2 `celestina-syntax`; 3 `grafita-core` edits; 4 editor node; 5 editor control; 6 portal chooser; 7 package and guards; 8 window, tabs, pages; 9 documents and colouring; 10 find; 11 docs and run script | 1 |
| GRA-RUST-2 · switch and Qt removal (author's word) | 12 switch; 13 removal | 1 |

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session GRA-RUST-1 | Opus 5.5 | medium | toolkit node, IME, byte preservation |
| 1 lifts | Sonnet 5.5 (subagent) | medium | mechanical, test counts as checklist |
| 2 `celestina-syntax` | Sonnet 5.5 (subagent) | high | spike's colourer to product, grammars |
| 3 `grafita-core` edits | Sonnet 5.5 (subagent) | high | history and terminators under two hosts |
| 4 editor node | Opus (session) | high | focus, IME, paint walk, cosmic-text |
| 5 editor control | Opus (session) | medium | host clipboard and terminators |
| 6 portal chooser | Sonnet 5.5 (subagent) | medium | D-Bus request/response, foreign export |
| 7 package and guards | Sonnet 5.5 (subagent) | medium | Magnetita pattern |
| 8, 10 window, find | Sonnet 5.5 (subagent) | medium | views over the base |
| 9 documents | Opus (session) | medium | editor ↔ core ↔ worker ordering |
| 11 docs | Sonnet (session) | medium | text |
| `.R` review | Sonnet 5.5 for 4, 5, 9; Opus 5.5 for the rest | high | a model other than the implementer; `/code-review` |
| Session GRA-RUST-2 | Sonnet 5.5 | medium | moves and removals |

Raise reasoning before model. Evidence records model, reasoning, rounds and defects per chunk.

---

## Delivery GRA-RUST-1

### Chunk 1: lifts

**Files:** `celestina/crates/celestina-app-kit/src/nav.rs` (the section boilerplate `shortcut_id`, `from_shortcut`, `marker_key` of `cuprita/src/section.rs`, `hematita/src/section.rs`, `magnetita/src/section.rs`, as default methods over an `ALL` list); `celestina/crates/celestina-app/src/app.rs` or a new `fields.rs` (the field get/set trait over `AppCx`: Cuprita `Fields`, Magnetita `Cx` field half); `celestina/crates/celestina-app/src/args.rs` (the shared wrapper of `hematita/src/args.rs`, `selenita/src/args.rs`, `magnetita/src/args.rs` errors). Only identical semantics move; each difference left in an app is one line in the evidence.

- [ ] Characterise: `cargo test --manifest-path <app>/Cargo.toml` for `cuprita`, `hematita`, `selenita`, `magnetita`; record counts.
- [ ] Move; `cargo check -p celestina-app -p celestina-app-kit` (in `celestina/`), each app's `cargo check --manifest-path`; counts unchanged. Commit `suite-maintenance: Move the section, field and argument code the apps copy into the app toolkit`.

### Chunk 2: `celestina-syntax`

**Files:** new `celestina-rs/crates/celestina-syntax/{Cargo.toml,src/lib.rs,src/grammar.rs,src/colourer.rs,src/brackets.rs,syntaxes/{KDL,Desktop,Systemd,Meson}.sublime-syntax}`; `celestina-rs/Cargo.toml` members; `celestina-rs/Cargo.lock`.

**Interfaces (produced):**
- `enum Role { Keyword, Function, Type, BuiltIn, Attribute, String, Escape, Number, Comment, Operator, Warning, Error }`.
- `Grammars::load() -> Result<Grammars, SyntaxError>` (two-face set + `syntaxes/` via `SyntaxSetBuilder::add_from_folder`; blocking, call on a worker); `Grammars::pick(&self, file_name: &str, first_line: &str) -> Option<GrammarId>`.
- `Colourer::new(grammars: Arc<Grammars>, id: GrammarId)`; `edit(&mut self, first_line: usize, removed: usize, inserted: usize)`; `line(&mut self, n: usize, text: &str) -> Option<&[(Range<usize>, Role)]>` (visible line; `None` until its start state is known); `advance(&mut self, lines: &dyn Lines, budget: Duration) -> bool` (background slice; `true` when more is left). Checkpoints every 256 lines tied to line identity; cascade stops when the context stack matches; lines over `GIANT_LINE = 10_000` chars stay plain.
- `brackets::partner(lines: &dyn Lines, at: (usize, usize), roles: impl Fn(usize) -> …) -> Option<(usize, usize)>`: `()[]{}`, depth across lines, 100 000-char bound, skipping `String` and `Comment` roles (rule of Qt `cpp/highlighter.cpp`).
- Role selectors: the spike's `grammars.rs` `ROLES` table.

- [ ] Failing tests: `kdl_desktop_toml_markdown_rust_pick_their_grammars`, `shebang_picks_by_first_line`, `unknown_name_stays_plain`, `rust_sample_gets_each_role` (`fn`/`let` keyword, `println!` function, `0x1f` number, `\n` escape, `#[cfg(test)]` attribute, `///` comment), `cascade_stops_at_a_matching_state`, `inserted_lines_shift_checkpoints`, `a_stale_parse_is_dropped`, `giant_lines_are_plain`, `brackets_pair_by_depth_and_skip_strings`.
- [ ] Implement; `cargo check -p celestina-syntax`, `cargo test -p celestina-syntax` (in `celestina-rs/`). `cargo tree -p celestina-syntax -e normal | rg -i onig` prints nothing. Commit `suite-maintenance: Add the syntax colourer crate`.

### Chunk 3: `grafita-core` edits

**Files:** `celestina-rs/crates/grafita-core/src/{session.rs,document.rs,history.rs}`, `tests/sessions.rs`.

**Interfaces (produced):** `pub enum Edit { Insert { at: Position, text: String }, Delete { span: Span } }`; `Session::edit(&mut self, edits: &[Edit]) -> Outcome` (one history step for the batch; no UTF-16 projection, no whole-text diff); undo/redo outcomes gain `changed: Option<Changed { span: Span, text: String }>` (the span now holding `text`). Additive: `apply_display_text` and every existing outcome field unchanged.

- [ ] Characterise: `cargo test -p grafita-core`; `cargo check --manifest-path siderita/Cargo.toml`.
- [ ] Failing tests: `edits_keep_terminators`, `an_edit_batch_is_one_undo_step`, `undo_reports_what_it_changed`, `undo_all_restores_the_bytes`, `edit_out_of_range_is_refused`.
- [ ] Implement; `cargo check -p grafita-core`, filtered tests, Siderita `cargo check --manifest-path`. Commit `suite-maintenance: Let a host edit a Grafita document by position`.

### Chunk 4: editor node

**Files:** `celestina/crates/celestina-ui/src/{editor.rs,view.rs,tree.rs,input.rs,paint.rs,lib.rs}`, new `celestina-ui/tests/editor.rs`; `celestina/crates/celestina-paint/src/{painter.rs,text.rs}` (draw a laid-out buffer's visible runs with per-glyph colour, rectangles behind; no femtovg type in the API); `celestina-ui/Cargo.toml` feature `run-cache = ["celestina-paint/run-cache"]` forwarding `cosmic-text/shape-run-cache` (shell, greeter and lock never enable it).

**Interfaces (produced):**
- `EditorId(pub u64)`; `view::editor(key: Key, id: EditorId, style: EditorStyle) -> View`; `EditorStyle { font_px: f32, line_height: f32, wrap: bool, gutter: bool }`.
- `Tree::editor(&self, id) -> Option<&TextEditor>`, `Tree::editor_mut(&mut self, id) -> Option<&mut TextEditor>`.
- `TextEditor`: `set_text(&str)`, `text_lines() -> impl Iterator<Item = &str>`, `cursor() -> (usize, usize)`, `selection() -> Option<((usize, usize), (usize, usize))>`, `selected_text(newline: &str) -> Option<String>`, `insert(&str)`, `delete_selection()`, `apply(changed span, text)` (mirror of core undo/redo), `take_changes() -> Vec<EditChange>` (insert/delete in line/char coordinates, drained by the app), `set_colours(line, &[(Range<usize>, Role)])` via a role → `celestina_paint::Role` table, `set_marks(Vec<Mark>)` (`Mark { line, range, kind: Bracket | Match | CurrentMatch }`), `scroll_to(line)`.
- Input: keys, text, `Preedit`/`CommitText` routed to the focused editor; click, double (word), triple (line), drag select, wheel both axes; Tab inserts (Ctrl+Tab passes); `UiEvent::EditorChanged(EditorId)`.
- Host rules (spec "Editing surface"): Backspace by grapheme, word motion to start of next word, cursor validation, preedit outside history with underline (spike `Preedit`), `MAX_IME_BYTES`.
- Paint: gutter, current line, selection, marks, caret; giant lines unwrapped; reduced motion keeps the caret steady.

- [ ] Failing tests (`tests/editor.rs`, fixed-advance measure): `typing_reaches_the_focused_editor`, `backspace_removes_a_grapheme`, `word_motion_goes_to_the_next_start`, `a_cursor_inside_a_char_is_moved_to_its_start`, `preedit_stays_out_of_history`, `double_and_triple_click_select_word_and_line`, `selected_text_uses_the_given_newline`, `changes_are_reported_in_line_coordinates`, `the_gutter_numbers_logical_lines`, `typing_cost_does_not_grow_with_the_file` (50 MB generated text: a keystroke reshapes one line, counted, not timed).
- [ ] Implement; `cargo check -p celestina-paint -p celestina-ui`; `cargo test -p celestina-ui editor`. Commit `suite-maintenance: Add a multi-line editor node to the UI tree`.

### Chunk 5: editor control

**Files:** `celestina/crates/celestina-app/src/controls/{editor.rs,editor/tests.rs,mod.rs}`, `host.rs` (Ctrl+C/X/V for a focused editor: copy with the document's real terminators handed by the app, paste inserts through the editor; `set_text_input_rect` from the cursor), `app.rs` (`AppCx::editor_mut(id)`, `App::editor_newline(&self, id) -> &'static str` default `"\n"`); gallery `examples/gallery.rs` section with a 200-line sample.

- [ ] Failing tests: `ctrl_c_copies_with_the_document_terminator`, `ctrl_x_cuts_through_the_editor`, `paste_goes_to_the_editor_not_a_field`, `the_ime_rect_follows_the_cursor`, `the_menu_items_follow_the_selection`.
- [ ] Implement; `cargo check -p celestina-app`, filtered tests. Commit `suite-maintenance: Add the editor control to the app toolkit`.

### Chunk 6: portal chooser

**Files:** `celestina/crates/celestina-wayland/src/{foreign.rs,runtime.rs,surface.rs}` (`zxdg_exporter_v2` bound when present; `SurfaceCtl::export_handle(&mut self) -> Option<String>`, the handle valid while the window lives); `celestina/crates/celestina-app/src/portal.rs` + `portal/tests.rs`; `app.rs` (`AppCx::choose_open(multiple: bool, tag: u32)`, `AppCx::choose_save(current_name: &str, folder: Option<&Path>, tag: u32)`; answer `App::chosen(&mut self, tag: u32, paths: Vec<PathBuf>, cx)`; empty `paths` = dismissed).

**Rules:** `org.freedesktop.portal.FileChooser` `OpenFile`/`SaveFile` over zbus blocking API on thread `celestina-portal`; parent `wayland:<handle>` or `""`; wait for `org.freedesktop.portal.Request::Response`; URIs through `celestina_core::file_uri::to_path`; one request in flight per window (a second is refused, logged); the thread joins on window close.

- [ ] Failing tests (fake bus via `celestina-fake-system` or a p2p zbus pair, as the greeter tests do): `open_returns_local_paths`, `dismiss_returns_nothing`, `non_local_uris_are_dropped`, `a_second_request_is_refused`, `the_parent_handle_is_sent_when_exported`.
- [ ] Implement; `cargo check -p celestina-wayland -p celestina-app`, filtered tests. Commit `suite-maintenance: Add the file chooser through the portal to the app toolkit`.

### Chunk 7: package and guards

**Files:** `grafita/rust/{Cargo.toml,Cargo.lock,rust-toolchain.toml}`, `src/{lib.rs,main.rs,app.rs,copy.rs,args.rs,activation.rs,tests.rs}`; `grafita/rust/org.celestina.GrafitaRust.desktop`; `docs/projects.toml` (grafita `source_roots` gains `grafita/rust/src` and `celestina-rs/crates/celestina-syntax`, `commit_roots` gains `celestina-rs/crates/celestina-syntax/`, prefix entry `{ prefix = "celestina-syntax", roots = ["celestina-rs/crates/celestina-syntax/"], include_workspace_manifests = true }`); `scripts/session-checks.py` (grafita checks also `--manifest-path rust/Cargo.toml`, as `MAG-RUST-1` did; `scripts/test-session-checks.py`); `scripts/check-lock-alignment.py` `PAIRS` gains `("celestina/Cargo.lock", "grafita/rust/Cargo.lock")` (+ `scripts/test-lock-alignment.py`); `scripts/activation_contract.py` if it flags the app id; `scripts/language-baseline.tsv` only if the language guard asks.

**Interfaces (produced):** `struct Grafita: App`; `WindowOptions { size: (900, 640), min_size: (480, 320), drop_mime: Some("text/uri-list"), .. }`; `Args { common: CommonArgs, paths: Vec<PathBuf> }`; activation name `org.celestina.GrafitaRust`; `cosmic-text` direct dep only to enable `shape-run-cache` (via `celestina-ui` feature `run-cache`).

- [ ] Prove the layout first: `bash scripts/check-architecture-contract.sh`, `python3 scripts/check-lock-alignment.py`, `python3 scripts/check-smoke-paths.py`. A refusal that is not mechanical stops the delivery with the alternative for the author.
- [ ] Failing tests: `paths_on_the_command_line_open_tabs`, `a_second_launch_hands_its_paths_over`, `the_desktop_entry_names_the_app_id`, `every_icon_control_has_a_label`.
- [ ] Implement the empty window; `cargo check --manifest-path grafita/rust/Cargo.toml`, filtered tests. Commit `suite-maintenance: Add the Rust window of Grafita`.

### Chunk 8: window, tabs, pages

**Files:** `grafita/rust/src/{tabs.rs,topbar.rs,status.rs,start.rs,close.rs}`; spec §Window, §Pages and states are the checklist (sizes, tokens, copy).

- [ ] Failing tests: `the_top_bar_holds_tabs_then_actions`, `a_dirty_tab_shows_a_dot_and_x_on_hover`, `tabs_shrink_to_72_and_scroll`, `drag_reorders_tabs`, `middle_click_closes_a_tab`, `ctrl_tab_cycles`, `the_new_tab_page_lists_existing_recents`, `no_recents_no_card`, `closing_a_dirty_tab_asks`, `a_dismissed_chooser_stops_the_quit`, `save_is_off_when_clean_or_saving`.
- [ ] Implement; checks; commit `suite-maintenance: Add Grafita's tabs, top bar and start page`.

### Chunk 9: documents and colouring

**Files:** `grafita/rust/src/{document.rs,worker.rs,colour.rs,preferences.rs,encoding.rs,drop.rs}` (`encoding.rs` from `grafita/src/encoding.rs`, unchanged logic: `git mv` is wrong while Qt builds; copy and delete at chunk 13, noted in the evidence).

**Rules:** one `grafita_core::Session` per tab; its worker as the Qt adapter drives it (`grafita/src/session.rs` is the reference for outcome handling, generations, revisions and close); editor `take_changes()` → `Session::edit` each frame; undo/redo through core, mirrored with `apply`; save and save-as via chunk 6; `Grammars::load` on a worker at start; colourer `advance` in `App::tick` with a 2 ms budget; bracket marks on cursor move; text size `Ctrl`± / `Ctrl` wheel and wrap `F10`/`Alt+Z` through `grafita_core::preferences`; conflict banner; imported caption; drop opens local files, notice for the rest.

- [ ] Failing tests: `edits_reach_the_core_in_order`, `undo_mirrors_the_core_change`, `save_as_goes_through_the_chooser`, `a_stale_open_is_ignored`, `the_conflict_shows_a_banner`, `an_imported_document_shows_its_container`, `a_dropped_open_file_focuses_its_tab`, `non_local_drops_raise_the_notice`, `text_size_and_wrap_survive_a_relaunch`, `brackets_box_beside_the_caret`, `colours_arrive_after_the_grammar_loads`.
- [ ] Implement; checks; commit `suite-maintenance: Open, edit, colour and save documents in Grafita's Rust window`.

### Chunk 10: find

**Files:** `grafita/rust/src/find.rs`; spec §Find.

- [ ] Failing tests: `ctrl_f_opens_the_card_without_moving_the_text`, `enter_and_shift_enter_step`, `no_match_marks_the_field_and_disables_steps`, `ctrl_h_shows_the_replace_row`, `replace_all_is_one_undo_step`, `ctrl_g_goes_to_the_line`, `escape_returns_focus_to_the_text`.
- [ ] Implement; checks; commit `suite-maintenance: Add Grafita's find, replace and go-to-line cards`.

### Chunk 11: docs and run script

**Files:** `grafita/VALIDATION.md` rows `VAL-GRA-RUST-1` (tabs, new tab, recents, close sweep), `-2` (editing: CRLF file, legacy encoding, IME, selection, clipboard to other apps), `-3` (colours: `config.kdl`, a `.desktop`, Markdown, `Cargo.toml`, a shebang script; brackets), `-4` (find, replace, `Ctrl+G`), `-5` (open/save-as through the portal, drop from Siderita, second launch); `grafita/STATUS.md`; `grafita/AGENTS.md` (the Rust build colours with `celestina-syntax`; the KSyntaxHighlighting rule holds for the Qt build until the switch); new `grafita/scripts/run-rust.sh` (release build of `grafita/rust`, installs `grafita-rust` and `org.celestina.GrafitaRust.desktop` into `~/.local`, as `grafita/scripts/run.sh` does; the author runs it, the session never does).

- [ ] Commit `suite-maintenance: Add the validation rows and run script of Grafita in Rust`.

### Delivery GRA-RUST-1, once every chunk is done

- [ ] `cargo fmt`; `python3 scripts/session-checks.py celestina`, `... grafita`, `... siderita`, `... cuprita`, `... hematita`, `... selenita`, `... magnetita` (run 1; more than 2 runs explained). Load < 8.
- [ ] `/simplify` (session, no subagents); `stop-slop` on docs; review `GRA-RUST-1.R` with `/code-review`, cap 2 rounds; evidence: models per chunk, rounds, defects, **no smoke, no nest, no screenshots**, unseen on screen (the whole window, colours, IME, portal dialog, drop, scale 1.5, giant-file feel); landing command. The author validates with `grafita-rust` installed by `grafita/scripts/run-rust.sh` beside the Qt build.

---

## Delivery GRA-RUST-2 (only on the author's word)

### Chunk 12: switch

**Files:** `git mv grafita/rust/* grafita/` over the removed Qt files (13 first if paths collide); package and binary `grafita`, app id and activation name `org.celestina.Grafita`; `grafita/org.celestina.Grafita.desktop`; `docs/projects.toml` (`kind`, `toolchains = ["rust"]`, `production_inputs` as Magnetita's Rust entry plus `celestina-rs/crates/celestina-syntax`, `celestina-rs/crates/grafita-core`); `grafita/scripts/{build,verify,deploy,complete}-production.sh`; `session-checks.py`, `check-lock-alignment.py`, `activation_contract.py`.

- [ ] Commit `suite-maintenance: Make the Rust build the installed Grafita`.

### Chunk 13: Qt removal

**Files:** delete `grafita/{qml,cpp,build.rs}` and the Qt `src/`; drop `cxx`, `cxx-qt*`; remove `grafita/scripts/run-rust.sh`; rewrite `grafita/AGENTS.md` (colouring rule: `celestina-syntax`, no KSyntaxHighlighting), `README.md`, `STATUS.md`; the `syntax-highlighting` package leaves Grafita's run-time dependencies (Siderita never used it).

- [ ] Commit `suite-maintenance: Remove the Qt build of Grafita`.
- [ ] `cargo fmt`; `session-checks.py grafita`, `... siderita`; `/simplify`; review `GRA-RUST-2.R` (cap 2); evidence (rollback: last Qt release artifact path; no smoke); landing command.

## Self-review (done)

- Spec coverage: Window → 8; Editing surface → 4, 5, 9; Colours → 2, 9; Find → 10; Pages and states → 8, 9; Files and activation → 6, 7, 9; core additions → 3; lifts → 1; validation → 11; switch → 12–13.
- Interfaces: `Edit`, `Changed`, `EditorId`, `take_changes`, `apply`, `Role`, `Colourer`, `choose_open`/`choose_save`/`chosen` used in 8–10 as defined in 2–6.
- Landings: two, the second on the author's word; no smoke or nest anywhere.
