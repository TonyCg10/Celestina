# Evidence: CEL-I-049 — the updates button is whole

- **Date:** 2026-12-05
- **Scope:** light unit; `CEL-I-049`, bug: `celestina/src/session_menu/view.rs` and `mod.rs`, tests in `celestina/src/island/tests/session_updates.rs`
- **Environment:** worktree `celestina-CEL-I-049` on `da6491ff`; toolchain pinned by `celestina/rust-toolchain.toml`; the session's dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies

The author saw the updates step's button cut at the bottom. The step sized its list at up to `LIST_CAP` (392 px, the page lists' room), so with a long list the step was 508 px tall, but the sheet opens at rest at most `geometry::max_height` of the 560 px surface: 496 px. The window clipped the last 12 px, the footer's margin and part of the button; with the error panel above the list the cut grew by the panel's height.

`list_height` now takes whether the panel shows and caps the list at the room left in that tallest window by the rest of the step (`step_chrome`), still never above `LIST_CAP`. The scroll's window follows the same height.

## Procedure

```sh
RUST_TEST_THREADS=3 cargo test -p celestina --lib -- session_updates session_menu
python3 scripts/session-checks.py celestina
```

## Result

- **Red first:** `the_terminal_button_is_inside_the_sheet` failed on `da6491ff`: "40 updates: the button ends at 500 in a sheet 496 tall"
- **Exit:** both commands 0; `the_step_is_420_wide_and_the_list_is_capped_to_the_sheets_room` replaces the test that pinned the 392 px list
- **Review:** one round, the diff read in session (light unit)

## Limits

- Not looked at on screen; the author's check is `VAL-CEL-I-049`.

## Landing

- **Base revision:** `da6491ff431bd103b4edfd317bcd37057e46c9cf`
- **Tier:** medium (bug, 116 lines, 2 zones: celestina/src/island, celestina/src/session_menu)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:7e8377783f56cf858a7f6a539fe30096814b40446dd0daf285783e859ffc2aaa, verification_fingerprint sha256:7deed5414b5120b8a09283803e933fe552d58a18d6f83e890884f64b2590522b
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
