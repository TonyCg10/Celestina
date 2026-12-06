# Capture menu (CEL-I-032) Implementation Plan

> **For agentic workers:** executed natively in the session that wrote it (small unit, no subagents, one review round; fast lane approved 2026-11-30). Use superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** A bar piece with a camera opens a menu whose rows run the commands of the author's niri `tools` mode, and the piece shows a red stop while Selenita records.

**Architecture:** A new module `celestina/src/screenshot/` holds the actions, their command lines behind a `Runner` trait, the recording test over the niri model, and the menu body (a copy of the session menu's shape without the confirm card). A new piece `pieces/screenshot.rs` opens it as `SheetKind::Screenshot`. The Island keeps a chosen action until the sheet is gone and only then hands it to the app, which runs it.

**Tech stack:** Rust, the shell's own `celestina_ui` views, `launcher::spawn`'s `setsid -f` pattern.

**Spec:** preview <https://claude.ai/artifact/ApVG1iFNcKVxMM1uqmhM2n>, variant A, chosen by the author on 2026-12-01 (private; its source is kept outside the repository).

## Global constraints

- Repository in English; Spanish only in `celestina/src/copy.rs`.
- Dark only, no tooltips, the menu next to its piece.
- `celestina/src/capture/` is the thumbnail capture: do not touch it.
- Never run `selenita`, `celestina` or `niri msg` against the live session. `selenita --help` opens the window.
- Do not edit `~/.config/niri/config.kdl`.
- Session checks only: `bash scripts/check-architecture-contract.sh`, `cargo fmt --check`, `cargo clippy -p celestina -- -D warnings`, `cargo test -p celestina screenshot`. One smoke, at landing.
- Menu: 240 wide; padding 4 top, 8 sides and bottom; subtitle 40; rows 40 high, 12 padding, 12 gap, icon 18, body 13, radius 10; dividers 1 px with 4 px margins after rows 3 and 5. Height 4 + 40 + 8·40 + 2·9 + 8 = 390.
- Recording tint: `Role::Danger` (`#ff746d`).

## Commands (verbatim from config.kdl, 2026-11-30)

| Action | Key | argv |
|---|---|---|
| `Region` | G | `selenita --screenshot region` |
| `Window` | W | `selenita --screenshot window` |
| `Screen` | S | `selenita --screenshot screen` |
| `Record` | R | `selenita --record` |
| `RecordFocused` | V | `selenita --record-focused` |
| `PickColor` | C | `sh -c "niri msg pick-color \| grep -o '#[0-9a-fA-F]\{6\}' \| wl-copy"` |
| `Ocr` | O | `sh -c "grim -g \"$(slurp)\" - \| tesseract - - -l spa \| wl-copy"` |
| `Ruler` | M | `melibea-ruler` (the binding names its absolute path; the menu finds it on `PATH`) |

## Review focus

1. A capture fired while the menu is still on screen: the menu must not be in the shot. Test in Task 3.
2. A `bar.end` that does not name `screenshot`: the piece does not show. It is in no default zone, like `sysmon`; see "Outside the repository".
3. A second click on the piece while the sheet closes with an action pending: the action runs once. Test in Task 3.
4. A Selenita window that is not the recording bar (`Vista previa…`, the main window): not recording. Test in Task 1.
5. A missing program (`tesseract`, `melibea-ruler`): a `tracing::warn!`, no panic, the shell goes on. Test in Task 1.

---

### Task 0: Icons (unit `STYLE-ICONS-4`, project `celestina-style`)

**Files:** `celestina-style/icons/{camera,crop,pipette,ruler,video}.svg`, `icons.qrc`, `CMakeLists.txt`, `CelestinaIcons.qml`, `scripts/sync-lucide-icons.sh`, `tests/tst_iconcatalog.qml`, the icons plan row, evidence, as commit `74363554` did for the media glyphs.

- [ ] Add the five Lucide glyphs by hand with the catalogue's recipe and a row in `scripts/sync-lucide-icons.sh` (the script downloads, so it is not run); mirror `74363554` file by file.
- [ ] Run the style project's fast checks named in its `AGENTS.md`; commit.

Lands first; `CEL-I-032` rebases on it.

### Task 1: Actions, runner and recording test

**Files:** create `celestina/src/screenshot/mod.rs`, `celestina/src/screenshot/runner.rs`; modify `celestina/src/lib.rs` (one `pub mod`), `celestina/src/copy.rs` (labels).

**Produces:**

```rust
pub enum CaptureAction { Region, Window, Screen, Record, RecordFocused, PickColor, Ocr, Ruler }
impl CaptureAction {
    pub const ALL: [CaptureAction; 8];
    pub fn groups(recording: bool) -> [&'static [CaptureAction]; 3];
    pub fn argv(self) -> &'static [&'static str];
    pub fn icon(self, recording: bool) -> &'static str;   // Record → "circle-stop" while recording
    pub fn label(self, recording: bool) -> &'static str;  // Record → copy::CAPTURE_STOP while recording
    pub fn hint(self) -> &'static str;                    // "G", "W", …
    pub fn key(self) -> Key;
}
pub trait Runner { fn run(&mut self, argv: &[&str]) -> io::Result<()>; }
pub struct Detached;                                       // setsid -f, streams on /dev/null
pub fn run(action: CaptureAction, runner: &mut impl Runner);
pub fn recording(model: Option<&NiriModel>) -> bool;      // app_id == "org.celestina.Selenita" && title starts with "Grabando"
```

- [ ] Tests first: `every_action_runs_its_config_command` (the table above, exact argv), `a_failed_start_is_logged_and_not_fatal` (a runner that errs), `only_the_recording_bar_means_recording` (no model, main window, `Vista previa — x`, `Grabando 00:12`), `the_record_row_turns_into_stop`.
- [ ] Implement; `Detached` calls a new `launcher::spawn::spawn_command(argv)`, which shares `start` with the launcher.
- [ ] `cargo test -p celestina screenshot`; commit.

### Task 2: Menu body and piece

**Files:** create `celestina/src/screenshot/view.rs`, `celestina/src/pieces/screenshot.rs` (the core lives in `screenshot/mod.rs`); modify `celestina/src/pieces/mod.rs` (`SheetKind::Screenshot`, registry), `celestina/src/copy.rs`.

**Produces:** `CaptureCore::new(theme, reduced, recording, now)` with the methods `SessionCore` has (`size`, `layout_in`, `paint`, `tree`, `is_animating`, `node_rect`, input) and `Outcome::{Close(Option<CaptureAction>), Keep { changed }}`; `MENU_W = 240.0`; `list_size(theme, recording) -> (f32, f32)`; piece id `"screenshot"`, name `copy::PIECE_CAPTURE` («Captura»).

- [ ] Tests first: `the_list_is_240_by_390`, `rows_follow_the_preview_order_with_two_dividers`, `each_row_shows_its_mode_letter`, `a_click_or_enter_on_a_row_closes_with_its_action`, `escape_closes_with_none`, `the_piece_is_a_camera_28_wide`, `recording_turns_the_piece_into_a_danger_stop`, `a_click_opens_the_menu_and_a_click_while_recording_stops` (primary while recording → `PieceAction` that runs `Record`; context → the sheet).
- [ ] Implement from `session_menu/{mod,view}.rs`, dropping `Mode::Confirm`. If `PieceAction` has no variant that carries a command, add `PieceAction::Capture(CaptureAction)`.
- [ ] The pulse of the preview is left out unless it is free: a steady red glyph is the state. Say so in the evidence.
- [ ] Tests; commit.

### Task 3: Assembly

**Files:** modify `celestina/src/sheet/body.rs` (`SheetBody::Screenshot`, `BodyOutcome::Capture`, every match), `celestina/src/island/sheets.rs` (open the sheet; hold the action until the sheet is gone), `celestina/src/island/mod.rs` (`IslandAction::Capture`), `celestina/src/app.rs` (run it with `Detached`), `celestina/README.md`, `celestina/VALIDATION.md` (`VAL-CEL-I-032`), ledger row, evidence (short template).

- [ ] Tests first: `the_capture_action_leaves_only_after_the_sheet_is_gone` (choose a row; no `IslandAction::Capture` while the close runs; exactly one when it ends), `a_reopen_during_the_close_does_not_run_it_twice`.
- [ ] The default `bar.end` stays as it is: a new default piece would move every bar the tests and the smoke measure, and the author's `shell.json` names its pieces anyway.
- [ ] Implement: the Island keeps the choice in `capture_due` and gives it out of `take_capture(now)` once `Sheets::any_on_screen` is false; the app asks after every input, message and frame. No `capture toggle` verb in this unit (`command.rs` stays untouched): it becomes `CEL-I-033` if the author wants the shortcut. (The author closed `CEL-I-033` on 2026-12-05: no shortcut; the id stays unused.)
- [ ] Guard, fmt, clippy, `cargo test -p celestina screenshot` and the touched island tests; `/simplify`; one `/code-review` round; commit.

## Outside the repository (the author's call)

- The piece shows only when `"screenshot"` is in `bar.end` of `~/.config/celestina/shell.json`, before `"session"`. The author adds it, or allows the session to (with a `.bak`).

## Not verified by this plan

- Whether niri keeps the last window focused after a click on the bar (`Capturar la ventana`). One nest pass, one capture, at 2560×1440, only if the code cannot tell.
- Appearance: the author looks at it live after the landing.
