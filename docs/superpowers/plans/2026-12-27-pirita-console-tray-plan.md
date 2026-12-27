# Pirita console on PS and tray icon, implementation plan

> For agentic workers: REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.

**Goal:** PS freezes and shows the library; Pirita hides into a tray icon while a game runs; the strip follows the game.
**Spec:** `docs/superpowers/specs/2026-12-27-pirita-console-tray-design.md`
**Architecture:** the watcher (`pirita/run`) keeps owning Guide and the strip; the window keeps owning the console; the tray item is host IO in `pirita-io`.
**Stack:** Rust, `celestina-app` (`AppCx::show_window`, `hide_window`), `zbus` 5 (already in the lockfile).

## Global constraints

The spec's "Constraints". Branch `unit/pirita/PIR-8`, one commit per chunk. A chunk runs only `cargo check -p`
and its filtered tests. No smoke. Tests use temporary folders and a private bus or fakes, never the author's session.

## Review focus

1. The window is hidden and there is no way back (tray host gone, shell restarted): it must show itself or register again.
2. Two games: PS pauses the focused one.
3. A game that ends within seconds: the window comes back.
4. PS pressed twice quickly, before the pause arrives: no resume-pause loop, no strip over the console.
5. Game window on another output than the focus.

## Chunks

| Delivery | Chunk | Model | Effort | Why |
|---|---|---|---|---|
| PIR-8 | 1 make room | Sonnet 5.6 | medium | a move, covered by tests |
| | 2 strip on the game's output | Sonnet 5.6 | medium | one choice and a niri query |
| | 3 PS to the console | Sonnet 5.6 | high | state across two processes |
| | 4 hide and tray icon | Sonnet 5.6 | high | new D-Bus server, can strand the window |
| | 5 Turmalina glyphs | Sonnet 5.6 | medium | one rule |
| | R final review | Opus 5.6 | high | differs from implementer |

### 1. Make room

- Move `Edit`, `BottleEdit`, `apply_edit`, `apply_bottle_edit` (`pirita/src/app/state.rs`) to `pirita-core/src/edit.rs`,
  and the runner file operations (`can_delete`, `delete_runner`, `update_runner`, `affected`, `switch_file`,
  `copy_steam`, `utc_stamp`) from `app/runners.rs` to `pirita-io/src/runners.rs`, with their tests. No behaviour change.
- Done: existing tests pass; `pirita` below 19,000 lines.

### 2. Strip on the game's output

- Files: `celestina/crates/celestina-app-overlay/src/lib.rs` (output per show), `pirita/run/src/run/centre.rs`,
  new `pirita-io/src/watch/output.rs`: `output_of(window_id: u64) -> Option<String>` through niri's socket, bounded.
- Tests: `the_output_of_a_window_is_its_workspaces`, `an_unknown_window_leaves_the_choice_to_niri`.
- The overlay crate has other users: check them.

### 3. PS to the console

- Files: `pirita/run/src/run/{mod.rs,centre.rs,state.rs}`, `pirita-io/src/watch/{melibea,pause}.rs`,
  `pirita/src/console/{nav,view}.rs`, `pirita/src/app/console_mode.rs`, `copy.rs`.
- A Guide press: ask to suspend the focused window; on `not_a_game` resume the paused one.
  A pause the watcher asked for by Guide opens the console (`actions::open_console`) and keeps the strip hidden.
- The console puts the paused game first and leaves when that game runs again.
- Tests: `a_guide_pause_opens_the_console_without_the_strip`, `a_bind_pause_shows_the_strip`,
  `guide_over_a_second_game_pauses_it`, `the_console_leaves_when_its_paused_game_resumes`.

### 4. Hide and tray icon

- Files: new `pirita-io/src/tray.rs` (item and dbusmenu: `publish(state) -> handle`, events `Toggle`, `Open`,
  `Hide`, `HideOnLaunch(bool)`, `Quit`), new `pirita/src/app/tray.rs` (glue), `app/mod.rs`, `copy.rs`,
  `pirita/README.md`. Read what `celestina/src/tray/{item,dbusmenu}.rs` asks of an item.
- Preference in `preferences.toml` beside Pirita's data.
- `publish` fails or the watcher name loses its owner: show the window.
- Tests: `the_window_hides_only_with_a_tray_host`, `the_icon_exists_only_when_needed`,
  `the_window_returns_when_no_game_is_live`, `the_menu_lists_every_live_game`.

### 5. Turmalina glyphs

- `pirita-io/src/pad/`: `kind_of(vendor, name)`; a name containing `Turmalina` is Sony. Test `turmalinas_pad_keeps_playstation_glyphs`.

### Close

`cargo fmt`; `python3 scripts/session-checks.py pirita` (and `celestina` for the overlay crate); `/simplify`;
evidence; `VALIDATION.md` rows `VAL-PIR-33..36`; one Opus review; fixes; `python3 scripts/land-unit.py
unit/pirita/PIR-8 --kind maintenance --summary "..."` from the canonical checkout.
