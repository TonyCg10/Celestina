# Global search by commands Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The launcher's default search also answers open windows and the shell's switches by name, and four commands (`/b`, `/n`, `/p`, `/e`) turn it into a search of files, the web, the clipboard and emoji.

**Architecture:** Each source is a pure module under `celestina/src/launcher/search/` that turns a query and borrowed state into typed hits; only the files source owns a worker thread, which walks the home directory once and filters per query with a generation number. `LauncherState` gains a mode, `view.rs` a chip and a mode row, `mod.rs` the keys, and `app.rs` hands the launcher the niri model, the bubbles and the clipboard rows and carries out four new actions.

**Tech Stack:** Rust on the toolchain of `celestina/rust-toolchain.toml`; `walkdir` (already in `celestina/Cargo.lock`); no other new crate.

**Spec:** `docs/superpowers/specs/2026-12-01-celestina-global-search-design.md`. Approved preview: <https://claude.ai/artifact/P7DBYgpw6d1D1Kwb7TVv6n> (source `/home/toni/CODIGO/previews/2026-11-30-global-search/index.html`), variant B, approved 2026-12-01.

## Global Constraints

- Five units, in order: `STYLE-ICONS-6` (project `celestina-style`), then `CEL-I-028`, `CEL-I-029`, `CEL-I-030`, `CEL-I-031` (project `celestina`). One worktree per unit: `scripts/worktree.sh open <project> <unit>` from the canonical checkout; stack with `--from unit/<project>/<previous>` while the previous unit has not landed. Read `AGENTS.md` and `celestina/AGENTS.md` first.
- Ledger: each shell unit adds only its own row to `celestina/docs/plans/active/2026-11-25-cel-tracks.md` (`| CEL-I-0NN | celestina: | active | ...`), an evidence record under `celestina/docs/evidence/2026-12-..-cel-i-0nn-<slug>.md`, and, for `CEL-I-029` and `CEL-I-031`, a pending `VAL-CEL-I-0NN` row in `celestina/VALIDATION.md`. Kinds: `CEL-I-028` and `CEL-I-030` maintenance, `CEL-I-029` and `CEL-I-031` milestone. Branch commits use `celestina-maintenance: <Imperative> ...`. Never write a `VAL` status, a version or an inventory.
- `CEL-I-028` and `CEL-I-030` must not touch `celestina/src/app.rs`, `copy.rs`, `pieces/mod.rs` or `command.rs`. `CEL-I-029` and `CEL-I-031` do, and other sessions of the program edit them too: rebase on `origin/main` before asking for the landing.
- Repository text in English. Spanish only as string literals in `celestina/src/copy.rs` and in `celestina/src/launcher/search/emoji_es.rs`, whose first line is `// language-contract: product-copy`. No tooltips. Dark scheme only. Colours through `Role`, sizes from `Theme`.
- No `unwrap`, `expect` or `panic!` in production code; no `unsafe`; no shell: every program is started with an argument vector.
- Tests never read the real home, the real clipboard or the network: files tests build a tree under `std::env::temp_dir()` in a directory named after the test and the process id, and remove it.
- Fast checks, from `celestina/`: `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo test --locked -p celestina launcher::` (the unit's own modules; the landing runs the rest); from the root `bash scripts/check-architecture-contract.sh`. Use the shared target `worktree.sh open` configures; never a target under `~/.cache`.
- Fast lane (the author, 2026-11-30): no nest, no screenshots, no smoke in the session; one review round per unit; evidence from the short template when the unit is light, short in any case. Never run `celestina` or `niri msg` against the live session. Landing and pushing need the author's direct word in the session's chat; check `pgrep -af land-unit.py` first.
- Bounds for hostile input: a window title, a file name and a query are cut to 256 characters before matching; a query has at most 8 terms.

## Review Focus

- A window title or file name of 10 000 characters, with newlines, RTL text or emoji: one row, bounded, no panic (`windows.rs`, `files.rs` tests).
- The clipboard history changing between the rows shown and Enter: the verb carries the snapshot shown and a refusal leaves the launcher open and unmarked (`CEL-I-029`, Task 3 test).
- Typing fast in the files mode while the walk is still running: only the last query's answer is shown, and closing the launcher mid-walk stops the thread (`files.rs` tests on generations and on drop).
- A home with a directory loop through symbolic links, an unreadable directory, or more than 200 000 entries: the walk ends, bounded, and says it was cut (`files.rs` tests).
- `/b` followed by a space pasted or composed by the input method, `/B `, and `/b` typed inside the selector (`Mod+K`): the first two enter the mode, the selector never does (`state.rs` tests).

---

## Unit `STYLE-ICONS-6`: two glyphs

### Task 1: `loader-circle` and `smile`

**Files:**
- Create: `celestina-style/icons/loader-circle.svg`, `celestina-style/icons/smile.svg`
- Modify: whatever index of icons the style keeps (follow how `STYLE-ICONS-3`, commit `74363554`, added its glyphs: `git show --stat 74363554`), the style plan's ledger row, a light evidence record.

- [ ] Copy both from Lucide at the stroke the style's other glyphs use (compare with `icons/search.svg`).
- [ ] Run the style's guards as that commit's evidence lists them. Expected: exit 0.
- [ ] Commit.

---

## Unit `CEL-I-028`: sources without disk

### Task 1: modes and commands

**Files:**
- Create: `celestina/src/launcher/search/mod.rs`
- Modify: `celestina/src/launcher/mod.rs` (one line: `pub mod search;`)

**Interfaces (produces):**
- `pub enum Mode { Files, Web, Clipboard, Emoji }`, `Clone, Copy, Debug, PartialEq, Eq, Hash`; `Mode::ALL: [Mode; 4]` in that order.
- `Mode::letter(self) -> char`: `b`, `n`, `p`, `e`. `Mode::icon(self) -> &'static str`: `folder`, `globe`, `clipboard-paste`, `smile`.
- `pub fn enter(text: &str) -> Option<(Mode, &str)>`: `Some` when `text` starts with `/`, one mode letter in either case, and one space; the rest is returned untouched.
- `pub fn modes_for(query: &str) -> Vec<Mode>`: for a trimmed query starting with `/`, the modes whose `/letter` starts with it, folded; `/` alone gives all four; anything else none.
- `pub const MAX_TEXT: usize = 256`; `pub fn bounded(text: &str) -> String` (first line, at most `MAX_TEXT` characters); `pub fn terms(query: &str) -> Vec<String>`: folded with `celestina_shell::launcher::fold`, split on non-alphanumerics, at most 8.
- `pub fn has_terms(folded_text: &str, terms: &[String]) -> bool`.

- [ ] Tests first: `enter("/b informe") == Some((Mode::Files, "informe"))`; `enter("/B ") == Some((Mode::Files, ""))`; `enter("/b")`, `enter("/bandeja ")`, `enter(" /b x")`, `enter("/x y")` are `None`; `modes_for("/") == Mode::ALL`; `modes_for("/b") == [Files]`; `modes_for("/ba")` and `modes_for("b")` empty; `bounded` cuts 10 000 characters and a second line; `terms` gives at most 8.
- [ ] Run `cargo test --locked -p celestina launcher::search` and see them fail, implement, see them pass, commit.

### Task 2: windows, switches by name, web, clipboard

**Files:**
- Create: `celestina/src/launcher/search/{windows.rs,actions.rs,web.rs,clip.rs}`

**Interfaces (produces):**
- `windows.rs`: `pub enum Place { Workspace(u8), Minimised }`; `pub struct WindowHit { pub id: u64, pub title: String, pub app_id: String, pub icon: Option<String>, pub place: Place, pub quality: celestina_shell::launcher::Match }`; `pub const MAX_WINDOWS: usize = 4`; `pub fn hits(model: Option<&NiriModel>, bubbles: &Bubbles, query: &str) -> Vec<WindowHit>`. Match as `selector::rows` does (a probe `DesktopEntry` with the title as name and the application id as generic name). A minimised window (in `bubbles` with a live link) is listed once, as `Minimised`. `Place::Workspace` carries the workspace's `idx` from the model. Best quality first, the model's order within a tier.
- `actions.rs`: `pub struct ActionHit { pub switch: Switch, pub quality: Match }`; `pub const MAX_ACTIONS: usize = 2`; `pub fn hits(query: &str, name: &dyn Fn(Switch) -> &'static str) -> Vec<ActionHit>` (the caller passes the names, so this unit adds no copy; tests pass English stand-ins).
- `web.rs`: `pub const SEARCH_URL: &str = "https://duckduckgo.com/?q=";` `pub fn url(query: &str) -> Option<String>`: `None` for a blank query; otherwise the constant plus the trimmed query with every byte outside `A-Z a-z 0-9 - _ . ~` percent-encoded.
- `clip.rs`: `pub enum ClipHit { Text { index: usize, preview: String }, Image { index: usize, bytes: usize, thumb: Option<Thumb> } }`; `pub fn hits(rows: &[clipboard::worker::Row], query: &str) -> Vec<ClipHit>`: every row for a query without terms; with terms, the text rows whose folded preview has them all, in the rows' order.

- [ ] Tests first, one per rule above, plus: a title of 10 000 characters with a newline gives one bounded hit; `web::url("rust lifetimes ñ&q=1")` ends in `rust%20lifetimes%20%C3%B1%26q%3D1`; `web::url("  ")` is `None`; a `Bubbles` whose link is not live adds nothing; an image row is absent once the query has terms.
- [ ] Fail, implement, pass, fmt, clippy, commit.

### Task 3: row, evidence, review

- [ ] Add the ledger row and the evidence record (commands and exits). One review round by the model in the table; fix; rerun only the tests of what changed.

---

## Unit `CEL-I-029`: default search, modes, web and clipboard

### Task 1: state

**Files:**
- Modify: `celestina/src/launcher/state.rs`, `celestina/src/copy.rs`

**Interfaces (produces):**
- `Row` gains `Window(WindowHit)`, `Action(Switch)`, `Mode(Mode)`, `Web { query: String }`, `Clip(ClipHit)`.
- `pub struct Context<'a> { pub model: Option<&'a NiriModel>, pub bubbles: &'a Bubbles, pub clipboard: &'a ClipboardState, pub clipboard_on: bool }`. `set_query`, `update` and `set_tab` take `&Context` after the index.
- `LauncherState.mode: Option<Mode>`; `pub fn enter_mode(&mut self, mode: Mode, rest: &str, ..)`; `pub fn leave_mode(&mut self, ..) -> char` (returns the letter, the query becomes `/letter`); `pub fn step_mode(&mut self, delta: i32, ..)` (keeps the query); `pub fn note(&self) -> Option<&'static str>` (the one line an empty area shows).
- `set_query` calls `search::enter` first, only for `Source::Apps` and only while `mode` is `None`.
- `answer`: in a mode, that mode's rows; for `/...`, `modes_for` as `Row::Mode` and then the switches as today; otherwise the calculator, then applications merged with windows and actions by the rule of the spec's §5.1 (insert before the first application whose `celestina_shell::launcher::score` tier is strictly lower; windows before actions).
- `grid_lead` counts every leading row that is not an application, so `Window` and `Action` rows are placed before the applications when the view is the grid.
- New copy (Spanish, in `copy.rs`): mode names `"Archivos"`, `"Web"`, `"Portapapeles"`, `"Emoji"`; mode descriptions `"Buscar en tu carpeta personal"`, `"Buscar en internet con tu navegador"`, `"Buscar en lo que has copiado"`, `"Buscar un emoji por su nombre"`; placeholders `"Buscar archivos"`, `"Buscar en la web"`, `"Buscar en el portapapeles"`, `"Buscar emoji"`; switch names `"Notificaciones"`, `"No molestar"`, `"Actividad"`, `"Bandeja"`, `"Sistema"`, `"Reloj"`; details `"Ventana"`, `"Minimizada"`, `"Espacio"`, `"Acción"`, `"Navegador por defecto"`; notes `"Escribe lo que quieres buscar en internet"`, `"El portapapeles está apagado"`, `"El portapapeles está en pausa"`, `"El portapapeles está vacío"`.

- [ ] Tests first: `kitty` with one application and two windows gives the application, then both windows; a window whose title starts with the query precedes an application that matches only loosely; five matching windows give four rows; `no molestar` gives `Row::Action(Switch::NoMolestar)`; `/` gives four `Row::Mode` then six `Row::Switch`; `/b` gives `Mode(Files)` then `Switch(Bandeja)`; `set_query("/p cargo")` sets the mode and the query `cargo`; `leave_mode` gives `/p` back; `step_mode(1)` from the clipboard keeps the query; the selector's state never enters a mode; the clipboard mode with the duty off has no rows and the off note; existing tests still pass with an empty `Context`.
- [ ] Fail, implement, pass, commit.

### Task 2: view

**Files:**
- Modify: `celestina/src/launcher/view.rs`

- [ ] The pill shows a chip before the field in a mode: height 28, radius 14, `Role::ControlFill`, the mode's name in `type_scale.body`, `Role::TextHi`; the clear button shows in a mode even with an empty field; the field's placeholder is the mode's.
- [ ] In a mode `tab_row` builds one pill per `Mode::ALL` with the tab pills' sizes, glyph and name on each, the current one filled; no view button. Keys `mode_key(i)`, `mode_of(key)` beside `tab_key`.
- [ ] `row` draws the new variants with the anatomy of an application row: `Window` (the window's icon; title; `"Ventana · Espacio N"` or `"Ventana · Minimizada"`), `Action` (the switch's icon; its name; `"Acción · /command"`), `Mode` (the mode's icon; `/letter`; name and description), `Web` (`globe`; the query; the browser detail and the Enter key cap of the calculator's row), `Clip` (`clipboard-paste` or the thumbnail at 24 px with radius 5; the preview; nothing on the right; when `state.copied` and selected, the check glyph and the calculator's copied word in `Role::Success`).
- [ ] An empty area shows `state.note()` when there is one, else today's lines.
- [ ] Tests first: the chip exists only in a mode; the mode row has four pills and the open one is filled; a `Window` row's detail text; a clipboard image row builds an icon node, not text. Fail, implement, pass, commit.

### Task 3: input and app

**Files:**
- Modify: `celestina/src/launcher/mod.rs`, `celestina/src/app.rs`

**Interfaces (produces):**
- `LauncherAction` gains `Focus(u64)`, `RestoreWindow(u64)` (reuse `Restore` if its handling fits), `OpenUrl(String)`, `ClipSelect { index: usize, snapshot: u64 }`; `ClipSelect` behaves as `Copy` does (stays open for `COPY_CLOSE`, `copy_refused` on a refusal).
- `Launcher::new` and `Launcher::input` take the `Context`; `Launcher::set_context(&mut self, &Context) -> bool` answers again when the model, the bubbles or the clipboard rows change.

- [ ] Keys: Backspace with an empty field in a mode calls `leave_mode` and sets the field to its result; in a mode Ctrl+Tab and Ctrl+Shift+Tab call `step_mode`, Alt+1 to Alt+4 open that mode, Ctrl+G is ignored; a click on a mode pill opens it; Enter on `Row::Mode` enters it (the launcher stays open); the clear button also leaves the mode.
- [ ] `app.rs`: build the `Context` from `self.model`, the bubbles projection and `self.clipboard_state`; call `set_context` where the app already reacts to niri news, bubbles news and `Message::Clipboard`; `Focus` sends `NiriRequest::FocusWindow`; a minimised window goes through `restore_window`; `OpenUrl` starts `xdg-open <url>` (add `spawn::open(target: &OsStr) -> Result<(), SpawnError>` to `spawn.rs`, built on what `spawn_program` uses, the target passed as one argument); `ClipSelect` runs `ClipboardVerb::SelectShown` through the path the Island's clipboard page uses.
- [ ] Tests first (in `mod.rs`, with the existing key helpers): typing `/`, `p`, space enters the clipboard mode with an empty field; Backspace then restores `/p`; Enter on a clipboard row returns `ClipSelect` with the snapshot of the rows shown; Enter on a window row returns `Focus`; Enter on the web row returns `OpenUrl` with the encoded URL; Ctrl+Tab in the web mode gives the clipboard mode with the same query.
- [ ] Fail, implement, pass, fmt, clippy, `/simplify`, commit.

### Task 4: row, `VALIDATION.md`, evidence, review

- [ ] `VAL-CEL-I-029`: default search finds a window and jumps to it; `no molestar` runs the switch; `/` lists modes and switches; `/n` opens the browser; `/p` copies an entry again; Backspace leaves a mode. Evidence links the approved preview and its date. One review round; fix; rerun the tests of the fixes.

---

## Unit `CEL-I-030`: files worker, emoji table, opener

### Task 1: files

**Files:**
- Create: `celestina/src/launcher/search/files.rs`
- Modify: `celestina/Cargo.toml` (`walkdir`, with a comment justifying it: the bounded walk of the home directory for the files mode; already a transitive dependency)

**Interfaces (produces):**
- `pub struct Limits { pub depth: usize, pub entries: usize }`; `Limits::DEFAULT` is 16 and 200 000. `pub const MAX_HITS: usize = 50`. `pub const SKIPPED_DIRS: [&str; 3] = ["target", "node_modules", "__pycache__"]`.
- `pub enum Kind { Folder, Image, Video, Text, Other }` (by extension, a short table).
- `pub struct FileHit { pub path: PathBuf, pub name: String, pub parent: String, pub kind: Kind }`; `parent` is the directory with the root written `~`.
- `pub enum FilesNews { Results { generation: u64, hits: Vec<FileHit>, cut: bool } }`.
- `pub struct FileSearch`; `FileSearch::start(root: PathBuf, limits: Limits, notify: Box<dyn Fn(FilesNews) + Send>) -> FileSearch` starts the thread, which walks at once; `FileSearch::query(&self, text: &str) -> u64` raises the generation and returns it; `Drop` raises the stop flag and does not join.
- Pure and public for tests: `pub fn list(root: &Path, limits: &Limits, stop: &AtomicBool) -> (Vec<Entry>, bool)` and `pub fn filter(entries: &[Entry], root: &Path, terms: &[String], latest: &AtomicU64, mine: u64) -> Option<Vec<FileHit>>` (`None` when a newer query arrived; checked every 4096 entries).

- [ ] The walk: `walkdir` with `follow_links(false)`, `max_depth`, `filter_entry` dropping hidden names, `SKIPPED_DIRS` and directories holding `CACHEDIR.TAG`; an unreadable directory is skipped; names are bounded and folded once. A query that arrives during the walk is answered when the walk ends.
- [ ] Order of hits as the spec's §5.3.
- [ ] Tests first, over a generated tree: a hidden directory, `target/` and a directory with `CACHEDIR.TAG` are absent; a symbolic link to the parent does not loop; `entries: 10` cuts and reports `cut`; order is exact, prefix, word prefix, substring, then depth; `filter` returns `None` when `latest` moved; two queries in a row deliver the second generation's results (wait on a channel with a 5 s timeout); dropping the search during a walk of 50 000 generated files ends the thread (the notify closure's `Arc` count falls to 1 within 5 s).
- [ ] One cost measure, as an ignored test printed with `--nocapture`: `list` then `filter` over 130 000 generated entries; record both times in the evidence. This is the unit's only measurement.
- [ ] Fail, implement, pass, commit.

### Task 2: emoji and the opener

**Files:**
- Create: `celestina/src/launcher/search/emoji.rs`, `celestina/src/launcher/search/emoji_es.rs`
- Modify: `celestina/src/launcher/spawn.rs` only if `CEL-I-029` has not landed `spawn::open` (then stack on it instead)

**Interfaces (produces):**
- `emoji_es.rs`: line 1 `// language-contract: product-copy`; a head comment with the CLDR version, the two source files (`common/annotations/es.xml`, and `emoji-test.txt` for the fully qualified set and its order) and the Unicode licence's name; `pub const EMOJI: &[(&str, &str)]`, each the emoji and its Spanish name followed by its keywords, space separated; no skin-tone or hair modifiers.
- `emoji.rs`: `pub struct EmojiHit { pub glyph: &'static str, pub name: &'static str }` (`name` is the text up to the first keyword boundary the generator marks with ` | `); `pub fn hits(query: &str) -> Vec<EmojiHit>`: the whole table for no terms, else the entries whose folded text has every term, in table order.

- [ ] Generate the table once with a throwaway script kept in the session's notes folder, not in the repository (everything under `celestina/scripts/` is a sensitive path). It needs the two Unicode files from the network: ask the author before fetching.
- [ ] Tests: the table has more than 1 000 entries and no duplicate glyph; `corazon` finds the red heart; `hits("")` is the whole table; no entry carries a skin-tone modifier (`U+1F3FB` to `U+1F3FF`).
- [ ] From the root, `python3 scripts/check-language-contract.py` must accept the file. Fail, implement, pass, commit.

### Task 3: row, evidence, review

- [ ] As `CEL-I-028` Task 3; the evidence carries the cost measure.

---

## Unit `CEL-I-031`: files and emoji modes, loader

### Task 1: wire both modes

**Files:**
- Modify: `celestina/src/launcher/{state.rs,view.rs,mod.rs}`, `celestina/src/message.rs`, `celestina/src/app.rs`, `celestina/src/copy.rs`

**Interfaces (produces):**
- `Row::File(FileHit)`, `Row::Emoji(EmojiHit)`; `LauncherAction::OpenPath(PathBuf)`; emoji use the existing `LauncherAction::Copy`.
- `Message::LauncherFiles(FilesNews)`; the app passes it to `Launcher::files_news(&mut self, news) -> bool`, which keeps the hits only when the generation is the one the launcher last asked for.
- `Launcher` owns `Option<FileSearch>`, started on first entering the files mode with the home from `celestina_core::xdg` (or `HOME`; none means the mode shows its unavailable note), and a `pending_since: Option<Instant>`.
- New copy: `"Escribe para buscar en tu carpeta personal"`, `"Buscando archivos…"`, `"Copiar"`.

- [ ] State and view: a file row is the kind's glyph (`folder`, `file-image`, `file-video-camera`, `file-text`, `file`), the name, the parent on the right; an emoji row is the glyph as text at 20 px in a 24 px box, the name, the copy word. An empty files query shows the help note; pending for more than 150 ms shows the searching note when there are no rows.
- [ ] The loader: while pending for more than 150 ms the pill's `search` icon is `loader-circle`, turned with `View::rotate` from the frame's time, one turn in 900 ms, redrawn through the tree's ambient wait as the media waves are; under reduced motion it is drawn without turning.
- [ ] Rows that arrive do not move the selection off the row it was on when that row is still there.
- [ ] `app.rs`: `OpenPath` starts `spawn::open`; route `Message::LauncherFiles`; drop the launcher as today (the search stops on drop).
- [ ] Tests first: entering the files mode with a query asks the search once and shows the help or searching note; news of an older generation is ignored; news of the current one become rows; Enter on a file row returns `OpenPath`; `/e corazon` then Enter returns `Copy` with the heart; the selector never starts a file search.
- [ ] Fail, implement, pass, fmt, clippy, `/simplify`, commit.

### Task 2: row, `VALIDATION.md`, evidence, review

- [ ] `VAL-CEL-I-031`: `/b` finds a file by part of its name and opens it; a new file appears without restarting anything after the launcher is reopened; `/e` copies an emoji; the loader shows on a cold disk. One review round; fix; rerun the tests of the fixes.

---

## Models (a heuristic estimate)

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| `STYLE-ICONS-6` | Haiku | low | two files copied from Lucide |
| `CEL-I-028` Tasks 1 and 2 | Sonnet | medium | pure functions with the tests listed |
| `CEL-I-029` Tasks 1 to 3 | Fable | high | the input state machine and the hot files `app.rs` and `copy.rs` |
| `CEL-I-030` Task 1 (files) | Fable | high | a worker with cancellation |
| `CEL-I-030` Task 2 (emoji) | Haiku | low | a generated table |
| `CEL-I-031` Task 1 | Sonnet | medium | follows the pattern `CEL-I-029` set |
| Final review of each unit | Opus (Fable for the Haiku and Sonnet chunks is also allowed) | high | a model other than the implementer |
