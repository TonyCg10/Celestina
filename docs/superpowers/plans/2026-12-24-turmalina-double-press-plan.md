# Turmalina double press (TUR-2)

Small unit, one landing, executed in the TUR-1 session. Preview approved by the author on
2026-12-24, variant A: `/home/toni/CODIGO/previews/2026-12-24-turmalina-doble/doble.html`.

## Decisions

- Two presses of one button, the second within 300 ms (`DOUBLE_PRESS_WINDOW`) of releasing the
  first, run a second action. Fixed window, no setting.
- The first press acts at once, as today: no delay. The second press does not repeat it; it fires
  the double action as one click. Its release does nothing.
- Only controls with an action of their own (not `Default`, not `Gestures`) take it: a control the
  device keeps is not diverted, and a gesture control already uses the press.
- Model: `Action::DoublePress(DoublePress { single: PlainAction, double: PlainAction })`, serde tag
  `double_press`. It rides the existing `SetBinding`, settings file, profiles and diff; the
  contract version does not change (an unknown tag already fails to decode in old builds, and both
  ends land together).
- Window, variant A: under such a control's row, a nested row "two quick presses" with the
  action drop-down, current "nothing" when unset. Its menu is `action_menu::build(.., nested=true)`.
  Choosing "nothing" writes the plain single action back. Changing the main row keeps the double
  action unless the new action is `Default` or `Gestures`.

## Files

- `celestina-rs/crates/turmalina-core/src/action.rs`: `DoublePress`, `Action::DoublePress`,
  `Action::single()` (the action a press runs), tests.
- `celestina-rs/crates/turmalinad/src/bindings.rs`: per `(device, cid)` the last release instant;
  `control_at(device, event, now)` so tests pass time; `Sink::control` calls it with
  `Instant::now()`.
- `celestina-rs/crates/turmalinad/src/act/mod.rs`: `run` and `held_codes` use `single()`.
- `turmalina/src/`: `pages/parts.rs` `Slot::Double` (code slot 6), `pages/buttons.rs` the nested
  row, `app.rs` `plan` and `open_action_menu`, `action_menu.rs` `name`/`plain`, `copy.rs`
  `DOUBLE_PRESS`, tests in `tests.rs`.

## Commands

- `cd celestina-rs && cargo test -p turmalina-core -p turmalinad` and clippy `-D warnings` on both.
- `cd turmalina && cargo test && cargo clippy --all-targets --locked -- -D warnings`.

## Chunks and models

| Chunk | Model, reasoning |
|---|---|
| 1 core + daemon | Opus 5.5 session, medium |
| 2 window | Opus 5.5 session, medium |
| Review | Sonnet 5.5 subagent, high |
