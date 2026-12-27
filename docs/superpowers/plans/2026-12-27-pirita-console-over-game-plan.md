# Pirita console over the game, implementation plan

> For agentic workers: REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.

**Goal:** PS shows console mode over the frozen game; options and starting feedback live inside it.
**Spec:** `docs/superpowers/specs/2026-12-27-pirita-console-over-game-design.md`
**Architecture:** console mode becomes a crate hosted twice: in the window, and by `--sobre <id>` on the overlay host. The watcher starts the second.
**Stack:** `celestina-app`, `celestina-app-overlay` (`run_overlay`, `AppCx::set_main_output`), `pirita_io::watch::output`.

## Global constraints

The spec's "Constraints". Branch `unit/pirita/PIR-10`, one commit per chunk. A chunk runs only `cargo check -p`
and its filtered tests. No smoke. Tests use temporary folders and fakes, never the author's session or data.

## Review focus

1. The layer holds the keyboard with no way out: game gone, watcher dead, resume from outside.
2. PS twice quickly: no second layer, no freeze of the layer's own process, no resume-pause loop.
3. The window process and the layer both reading the pad: one press, one action.
4. A game whose launcher opens a window and then another: "Abriendo…" ends once, and never hangs.
5. Two outputs: the layer is on the game's.

## Chunks

| Delivery | Chunk | Model | Effort | Why |
|---|---|---|---|---|
| PIR-10 | 1 console crate | Sonnet 5.6 | medium | a move, covered by tests |
| | 2 layer over the game | Sonnet 5.6 | high | new process and its exits |
| | 3 options panel | Sonnet 5.6 | medium | one approved screen |
| | 4 Abriendo… | Sonnet 5.6 | high | a signal across processes |
| | R final review | Opus 5.6 | high | differs from implementer |

### 1. Console crate

- Move `pirita/src/console/` and what only it uses to a new workspace member `pirita/console`
  (`pirita-console`, registered where `pirita/run` is). Shared state it reads (`Activity`, `Live`)
  moves to `pirita-core`. No behaviour change.
- Done: existing tests pass; `pirita` below 17,500 lines.

### 2. Layer over the game

- Files: `pirita/src/args.rs` (`Mode::Over(ProgramId)`, `--sobre ID`), new `pirita/src/over.rs`
  (`run_overlay`, no single-instance claim, no tray; a runtime lock so only one layer lives),
  `pirita-console` view (scrim instead of the blurred background), `pirita/run/src/run/centre/{bridge,actions}.rs`
  (a Guide pause starts `--sobre <id>` instead of `open_console`).
- Exits: its game runs or ends, Escape, ○, `"Más ajustes en la ventana"` (hands off to the window, new
  `activation` path for a program page).
- Tests: `sobre_parses_with_its_id`, `a_guide_pause_starts_the_layer_for_that_game`,
  `the_layer_leaves_when_its_game_runs_or_ends`, `a_second_layer_does_not_start`,
  `over_a_game_the_console_draws_no_background_picture`.

### 3. Options panel

- Files: `pirita-console` (`options.rs`: state, view, pad and key navigation), its two hosts, `copy.rs`,
  `check_fit` cases. "Entorno" and "Runner" are lists inside the panel; "Cambiar portada" is a grid of
  covers inside it, from the search the window's dialog uses; without a key it says so.
- The choices are saved with the writes the program page already uses, with their claims.
- Tests: `options_by_pad_go_back_one_level`, `close_is_listed_only_for_a_live_game`,
  `picking_a_runner_saves_the_environment`, `the_panel_fits`.

### 4. Abriendo…

- Files: `pirita-io/src/watch/output.rs` (`has_window(pids) -> bool` through niri), the watcher records
  `window_up` in its session, `Activity` gains `Live::Starting`, console and library views, `copy.rs`.
- A game with no window after 60 s counts as running. Ending before its window: the reason is shown.
  "Cancelar" asks the watcher to close.
- Tests: `a_game_is_starting_until_it_has_a_window`, `a_game_that_ends_starting_says_so`,
  `starting_offers_cancel`, `reduced_motion_keeps_the_text_still`.

### Close

`cargo fmt`; `python3 scripts/session-checks.py pirita`; `/simplify`; evidence; `VALIDATION.md` rows
`VAL-PIR-40..43`; update `pirita/README.md`; one Opus review; fixes; `python3 scripts/land-unit.py
unit/pirita/PIR-10 --kind maintenance --summary "..."` from the canonical checkout.
