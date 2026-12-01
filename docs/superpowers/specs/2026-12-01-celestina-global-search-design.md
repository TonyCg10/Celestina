# Celestina: global search from the launcher, by commands

- **Date:** 2026-12-01
- **Entries:** `CEL-I-028` to `CEL-I-031` on the shell's standing plan `CEL-TRACKS`, `STYLE-ICONS-6` on the style plan; documents by `CEL-TRACKS-DOCS-25`
- **Approved preview:** the author approved version 2 of the preview on 2026-12-01, with variant B (the modes shown in the tab row). It is a private artifact, <https://claude.ai/artifact/P7DBYgpw6d1D1Kwb7TVv6n>; its source is kept outside the repository at `/home/toni/CODIGO/previews/2026-11-30-global-search/`
- **Plan:** [the task plan](../plans/2026-12-01-celestina-global-search-plan.md)

## 1. Intent

The author listed what the shell lacks beside a mature one and said of global search that it should be there. The launcher finds applications only. He wants the same card to find open windows, clipboard entries, files and emoji, and to start a web search, without the default search getting noisier or slower.

The first preview mixed every source into one list. The author chose another shape: the default search stays as it is, and each further source is a command typed after `/`, so more sources can be added later the same way (he named a quick web search as the next one).

## 2. Goals, non-goals, anti-goals

- **Goals**
  - the default search also answers open windows and the six shell switches by name;
  - four modes entered by a command: files (`/b`), web (`/n`), clipboard (`/p`), emoji (`/e`);
  - typing never waits for the disk: only the files mode reads it, on a worker that a newer query cancels;
  - a new mode later is one more source module and one more enum variant.
- **Non-goals**
  - an indexer or a database of files; live web suggestions or any network request by the shell; searching the full text of a clipboard entry; new shell actions (lock, log out) as search rows; a setting for the web search engine.
- **Anti-goals**
  - a default search that shows clipboard content while the person types an application's name;
  - a keystroke that blocks on a directory walk;
  - a test that reads the author's home or clipboard.

## 3. Today (1.54.0), from the code

- `celestina/src/launcher/state.rs` answers a query from the desktop index (`celestina_shell::launcher_search`), the `/` switches (`commands.rs`, six of them, by prefix) or the tab, and puts the calculator's row first. Everything is answered on the loop's thread; there is no worker.
- `view.rs` draws a card of 560 by 444 logical px: the search pill (48), the tab row (36, dimmed to 45 % while a query answers) and an area of eight rows of 40.
- `mod.rs` owns the input: the field, Up and Down, Ctrl+Tab and Alt+digit for tabs, Ctrl+G for the grid, Enter, Escape.
- The same overlay is the `Mod+K` selector of minimised windows (`selector.rs`), which matches titles with `celestina_shell::launcher::score`.
- `app.rs` holds what the new sources need: the niri model (`self.model`: windows with title, application id, workspace and icon; `NiriRequest::FocusWindow`), the minimised windows (`Bubbles`, `restore_window`), the clipboard's published rows (`clipboard_state`: at most 50 previews of 160 units, and the snapshot number `ClipboardVerb::SelectShown` needs) and `copy_to_clipboard`.
- Nothing in the shell opens a file or a URL yet; `spawn.rs` starts programs through `setsid -f` and never a shell.

## 4. Approaches

| Approach | What it is | Why not, or why |
|---|---|---|
| One mixed list | every source ranked together, a type label on each row | rejected by the author: clipboard and files add noise to every query |
| Mixed list with filters | the same, with the tab row as filters | the first preview's recommendation; set aside for the same reason |
| **Commands** | default search unchanged plus the in-memory sources; one mode per command | chosen by the author on 2026-12-01; the slow source leaves the default path and the set of modes can grow |

Files, decided with the author: walk his home directory when the mode is first used, keep the names in memory while the launcher is open, and filter them per keystroke on the worker. `plocate` was the alternative: its index is a day old and covers the whole disk. Nothing is kept after the launcher closes, so this is not an indexer.

## 5. Design

### 5.1 Default search

- A query that is not a command answers, besides applications and the calculator: open windows (title, then application id, matched with `celestina_shell::launcher::score` as the selector does) and the six switches by their label, with no slash.
- Order: applications keep the order `launcher_search` gives them. A window or switch row is placed before the first application whose `launcher::score` tier is strictly lower than its own; windows come before switches. At most 4 windows and 2 switches.
- A window row shows the window's icon, its title and, on the right, `"Ventana · Espacio N"` or `"Ventana · Minimizada"`. Enter focuses it; a minimised one is restored as the selector restores it. A window in both the niri model and the bubbles is listed once, as minimised.
- A switch row shows the switch's icon, its label and `"Acción · /command"`. Enter runs it as the `/` command does.
- In the grid view these rows are full-width rows above the cells, like the calculator's.
- The empty query, the tabs, the grid, the calculator and the placeholder do not change.

### 5.2 Entering and leaving a mode

- The command is one letter: `b` files, `n` web, `p` clipboard, `e` emoji. **The letter and a space** at the start of the field (`/b `) enter the mode: the field is emptied, a chip with the mode's name sits in the pill before the field, and what is typed next is the mode's query. The letter is matched without case.
- `/b` without the space lists the mode first and the switches that start so (`/bandeja`) under it, as today. `/` alone lists the four modes, then the six switches. Enter on a mode row enters it.
- Leaving: Backspace with the field empty leaves the mode and puts `/b` back in the field; the clear button leaves it and empties the field; Escape closes the launcher as always.
- Inside a mode the tab row shows the four modes as pills with their glyph and name, the current one filled (variant B). Ctrl+Tab and Ctrl+Shift+Tab step through them and a click opens one; the query is kept. Alt+1 to Alt+4 open the mode at that position. Ctrl+G does nothing in a mode: modes are always lists.
- The pill's placeholder in a mode names it (the exact copy is in the plan).

### 5.3 Files (`/b`)

- Scope: the home directory. Skipped: hidden names, symbolic links, directories named `target`, `node_modules` or `__pycache__`, and any directory holding a `CACHEDIR.TAG`. Bounds: depth 16, 200 000 entries; when a bound cuts the walk the results still show and the log says so once.
- The walk starts on entering the mode. Each query is filtered on the worker; a newer query cancels the one in flight, and a late answer is dropped by its generation number. The worker ends when the launcher closes.
- Match: every term of the query must be in the file's name (case and accents folded). Order: exact name, name prefix, word prefix, substring; then the shallower path; then the name. At most 50 rows.
- A row shows a glyph by kind (folder, image, video, text or code, other), the name and, on the right, the parent directory with the home written `~`. Enter opens it with `xdg-open`, started as `spawn.rs` starts programs.
- An empty query shows one help line. While an answer takes longer than 150 ms the pill's search glyph is replaced by a turning loader and the area says that it is searching.
- Measured on the author's machine on 2026-11-30: `fd` walks the whole home (46 000 entries with its ignore rules, 129 000 without) in 10 to 46 ms with a warm cache.

### 5.4 Web (`/n`)

- One row: the query, and on the right the default browser with an Enter key cap. Enter opens `https://duckduckgo.com/?q=<query, percent-encoded>` with `xdg-open`. The shell makes no request.
- An empty query shows one help line.

### 5.5 Clipboard (`/p`)

- Rows come from the published previews the loop already holds. An empty query lists them newest first; a query keeps the text entries whose preview has every term. Images are listed only for the empty query, with their thumbnail and size.
- Enter makes the entry the selection again with `ClipboardVerb::SelectShown` and the rows' snapshot, shows the "copied" state the calculator's row uses for 350 ms and closes. A refused verb leaves the launcher open and unmarked.
- The rows follow the history while the launcher is open. With the duty off, paused or unavailable, the mode shows one line saying so instead of rows.
- Only the preview is searched: the full content never leaves the clipboard worker (the clipboard privacy design).

### 5.6 Emoji (`/e`)

- A table of emoji with Spanish names and keywords, generated once from Unicode CLDR's Spanish annotations and committed as product copy. Fully qualified emoji only, without skin-tone variants.
- An empty query lists the table in CLDR order; a query keeps the emoji whose name or keywords have every term (accents folded). Enter copies the emoji through the path the calculator uses.

### 5.7 Icons (`STYLE-ICONS-6`)

`loader-circle` and `smile` from Lucide, drawn as the style's other glyphs. `globe`, `folder`, `clipboard-paste` and the file glyphs exist.

### 5.8 What the preview cannot show

The compositor's blur, the shell's text shaping and the real thumbnail of a copied image. The author checks them live (`VALIDATION.md`).

## 6. Units and order

| Order | Unit | Kind | What |
|---|---|---|---|
| 1 | `STYLE-ICONS-6` | maintenance | the two glyphs |
| 2 | `CEL-I-028` | maintenance | the sources that need no disk, as modules under `celestina/src/launcher/search/`, not yet used |
| 3 | `CEL-I-029` | milestone | the default search with windows and switches; the modes, with web and clipboard |
| 4 | `CEL-I-030` | maintenance | the files worker, the emoji table and the opener, not yet used |
| 5 | `CEL-I-031` | milestone | the files and emoji modes and the loader |

Units 2 and 4 touch neither `app.rs`, `copy.rs`, `pieces/mod.rs` nor `command.rs`, so they can land while other sessions of the program hold those files. Units 3 and 5 are short and wait their turn in the program's queue.

## 7. Verification

Each unit runs fmt, clippy and the tests of its own modules in the session; the landing runs the smoke once. The author is the visual check: land, restart the shell, look. No nest is planned; the files worker's cost is measured once, in a test over a generated tree, because it is the only source that could slow typing.

## 8. Left to the builder

- The exact widths of the chip and of the mode pills, from the tokens the tab pills use.
- How the loader turns (the tree's ambient redraw, as the media waves do), and its speed, close to one turn in 900 ms; no turn under reduced motion.
- The names of tests and private helpers.

## 9. Calls made without the author, for him to correct

- DuckDuckGo as the web search, fixed in code.
- The walk's skip list and bounds (§5.3).
- Windows listed once when minimised; 4 windows and 2 switches at most.
- No builder check by a second reader was run on this document: the author asked for a lighter path on 2026-11-30.
