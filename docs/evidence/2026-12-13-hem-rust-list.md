# Evidence: HEM-RUST-LIST: virtual lists and list keys for the app toolkit

- **Date:** 2026-12-13
- **Scope:** critical unit (`maintenance`; the shell's input path changes: `UiEvent::Key` is new and every shell `match` on `UiEvent` ignores it); `HEM-RUST-LIST`, suite: unit `LIST` of the plan [`2026-12-13-hematita-rust-plan.md`](../superpowers/plans/2026-12-13-hematita-rust-plan.md) (design §5.2)
- **Environment:** worktree `suite-HEM-RUST-LIST` on `bfe30bb4` (`main` at open)
- **Model and effort:** Sonnet 5.5, high reasoning (implementer); final review `HEM-RUST-LIST.R`: Opus 5.5, high reasoning, `/code-review` not usable by the reviewer (it spawns subagents), read by hand, one round
- **Artifact:** not applicable: toolkit crates and a gallery example, no installed artifact

## Result

- `celestina/src/scrolling.rs` moved to `celestina-ui` (`celestina_ui::scrolling`, `git mv`, tests kept); its five importers (`tray/pane`, `launcher`, `sheet`) now import from there. `THUMB_W`, `THUMB_INSET` and `THUMB_RADIUS` became `pub`. `celestina-app`'s `ScrollState::scroll_to_show` now calls the shared `reveal`.
- `built_varied(offset, tops, viewport, margin)`: rows of different heights over prefix sums, same clamping rules as `built`.
- `UiEvent::Key(Key, ListKey, KeyMods)` from `Interaction::key`, for Up, Down, Left, Right, Home, End, Page Up, Page Down, Delete and BackSpace, only when no built-in rule took the key and no Alt or Super is held, and only with a focused shown node. Held keys (`KeyRepeat`) reach it too. The shell's thirteen exhaustive matches got an explicit `UiEvent::Key(..)` arm that does nothing; no shell behaviour changed.
- `celestina_app::list`: `ListState`, `Rows`, `ListOutcome`, `list`. Added beyond the plan's list: `Rows::tops(heights)` (prefix sums for `Rows::Varied`), `ListState::scroll()` (read the offset). `Rows::Varied` takes the prefix sums (like `built_varied`), not the heights.
- Decision for the next units: `list()` marks the scroll area `focusable`, so a list is one tab stop and its `UiEvent::Key`s and `Activate` are keyed by the list's key; the cursor says which row. Rows need not be focusable, and rows that scroll out of the built range take no focus with them.
- Gallery: new section `list` (10,000 rows, 210 px viewport; Tab focuses, the keys move the cursor, the wheel over it scrolls it, a click puts the cursor on a row).
- `scripts/landing-tiers.toml`: the `shared` list lost `celestina/src/scrolling.rs`, which no longer exists (`celestina/crates/celestina-ui/` was already shared); `check-smoke-paths.py` demanded it.

## Tests (named by the plan)

- ui: `built_varied_covers_the_viewport_plus_margin`, `built_varied_with_no_rows_is_empty`, `arrows_reach_the_product_when_nothing_else_uses_them`, `arrows_in_a_text_field_move_the_caret_and_do_not_reach_the_product`, `arrows_on_a_slider_stay_with_the_slider`, `alt_arrow_is_not_a_list_key`.
- app (`list/tests.rs`): `down_moves_the_cursor_and_scrolls_to_show_it`, `page_down_moves_a_viewport`, `home_and_end_reach_the_ends`, `left_right_delete_are_unused`, `a_list_of_10000_builds_under_60_rows`, `a_refresh_keeps_the_offset_and_cursor`; added: `an_empty_or_shrunk_list_never_panics_and_keeps_the_cursor_inside`, `tab_focuses_the_list_and_its_keys_reach_the_app`.
- Review round 1 (Opus 5.5): one defect of the goal and four small ones, all fixed here:
  - rows built by `list()` faded in and out, which leaves a blank or ghosted list while a long scroll runs: now `at_once` (test `rows_enter_and_leave_without_a_fade`);
  - `built_varied` could return a start past its end for rows of no height or a zero viewport: clamped (test `built_varied_never_returns_an_inverted_range`);
  - the shell's surfaces redrew for every unused `UiEvent::Key` (`changed = !events.is_empty()`): nine sites now ignore `Key` there, so shell behaviour is unchanged in drawing too;
  - gallery doc comment displaced; the earlier "no shell behaviour changed" claim is now true.
- Left for H3 and H5 (reviewer's notes, not defects of this unit): `UiEvent::Key` from a `KeyRepeat` carries no repeat flag, so a product where Delete acts without a dialog must guard against a held key; Shift or Ctrl with an arrow on a toolkit slider or segmented control reaches the product keyed by that control, so a product must filter by key; the gallery's `list_row_of` scans 10,000 keys per wheel or click.
- Test-first was not followed for the `UiEvent::Key` code: the code was written before its tests, and they passed on first run.

## Procedure

```sh
scripts/worktree.sh open suite HEM-RUST-LIST
cd celestina && CARGO_BUILD_JOBS=3 cargo test -p celestina-ui scrolling input
CARGO_BUILD_JOBS=3 cargo test -p celestina-app list::
cargo fmt
python3 scripts/session-checks.py celestina          # five runs
# private release build, load 2.96 before the run
sh scripts/smoke.sh --binary $HOME/.cache/hem-list-tgt/release/celestina --only launcher,appwindow
python3 scripts/check-smoke-paths.py; bash scripts/check-architecture-contract.sh
```

## Exit

- `session-checks.py celestina`: **run 5** (after the review's fixes) is the last; run 4 passed before them (stamped). Runs 1 and 2 stopped on two older tests that the new event changed on purpose (`a_disabled_slider_keeps_its_level_and_takes_no_input` in `slider.rs`, `escape_enter_up_down_and_tab_pass_through_a_focused_field` in `tests/field.rs`: the key now reaches the product as `UiEvent::Key`; both tests updated). Run 3 failed on `a_sigterm_right_after_the_spawn_does_not_kill_the_lock` at load 17+ (the known deadline flake under load; it passes alone, and passed in run 4).
- Smoke `--only launcher,appwindow`, private release build (before the review's fixes; not repeated after them: the shell change was a filter on `UiEvent::Key` in nine `changed` computations, covered by the workspace tests): `smoke: OK` (launcher 7 s, appwindow 17 s, 24 s total), load 2.96 before it. Gallery section `list` was not looked at on screen.
- `check-smoke-paths.py`: OK; `check-architecture-contract.sh`: OK.

## Limits

- The gallery's list section ran only as part of the `appwindow` phase (it opens, exits 0); nobody saw it drawn, and no nest screenshot was taken: the unit changes no look the author approved.
- Shell behaviour with the new event: only the compiler's exhaustive matches and the smoke's `launcher` phase back "unchanged"; there is no test that presses an arrow in each shell surface.
- The unit tests were not written first for `UiEvent::Key` (see above).
- Not done: the push and the landing. The author runs the landing.

## Follow-up

None.

## Landing

- **Base revision:** `319568d49adc02c6e379709a8b2159e2c64dd81b`
- **Tier:** critical (sensitive path scripts/landing-tiers.toml)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; artifact digest or set does not match the recorded build
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:cf42fdadda64b550db2e7cc3c678f63719ffb239f53d7ab578de57b20d2d17cf, verification_fingerprint sha256:b1a8e8467707528dbf8a821d23e37bcfe1b684ff6e09122cb54100ec4e31fd19; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:6f325ce286d3e3ea0a9c68a88b7838b36653bc84604606028e5f9289a2b87cea, verification_fingerprint sha256:74f483943d5e1c44e1b358a78d333e29c4ce1619957cf79d2078b0873a530853
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh
