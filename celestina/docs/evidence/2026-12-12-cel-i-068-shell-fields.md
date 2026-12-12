# Evidence: CEL-I-068, the shell's password and name fields

- **Date:** 2026-12-12
- **Scope:** unit SC5 of `docs/superpowers/plans/2026-12-11-shell-controls-plan.md`: `celestina/crates/celestina-app/src/{controls/field.rs,controls/mod.rs,surface.rs,motion.rs}`, `celestina/src/island/{page_sheets.rs,pages/steps.rs,pages/network.rs}`, `sheet/body.rs`, `polkit/{view,state}.rs`, `keyring/{view,state}.rs` and their tests
- **Environment:** toolchain pinned by `celestina/rust-toolchain.toml`, `cargo -j 3 --locked`, session worktree `unit/celestina/CEL-I-068`, debug build
- **Artifact:** not applicable (no production build run in the worktree)
- **Approved preview:** `docs/superpowers/specs/2026-12-11-shell-controls-preview/index.html`, variant V2, the field section

## Procedure

```sh
cd celestina
cargo test -p celestina-app --locked -j 3
cargo test -p celestina --locked -j 3
cargo clippy -p celestina-app -p celestina --locked -j 3 --all-targets
cargo fmt --all -- --check
cd .. && bash scripts/check-architecture-contract.sh
python3 scripts/session-checks.py celestina
```

## Result

- **Exit:** see "Final run" at the end.
- **Observed:**
  - The connection step's password and name fields, the polkit answer field and the two keyring password fields are the suite's 34 px box (`control::FIELD_HEIGHT`) with the hairline, `InputFill` and a 2 px line (`control::FIELD_FOCUS_LINE`) that grows along the lower edge while the field has the keyboard. The polkit and keyring cards keep the toolkit ring on their buttons and the keyring's choice box; the field gets the ring too while an error shows under it or the card checks (its line cannot mark the focus then).
  - A wrong password, a polkit failure and a keyring mismatch show as the field's error: the line stays in the danger tone, with or without the focus, and the message shows once below the box.
  - A field of a card that is checking the answer takes no pointer, no focus and no keys and shows at the disabled opacity with no line (an error under it keeps its danger line).
  - Seam: `text_field_of`, `secret_text_field_of_enabled` and `ControlSurface::build_focused` in `celestina-app`. The shell's focus is held outside the tree (the steps and the cards move it themselves), so the controls are lit from the owner's focus (`StepState::focus`, the card's `Focus`), not the tree's.
  - Secret handling untouched: `SecretField`, `SecretFieldState`, the wipe on focus loss, the refusal of paste, copy, cut, select-all and input-method text, the node keys (`field_key`, `field1_key`, `field2_key`) and the PAM code. The view reads only `SecretFieldState::dots()` and draws that many bullets; no character of the secret reaches a node, a debug output or a log.
  - Tests that pin the rules (one per review focus 3 of the plan): `focus_loss_wipes_the_secret_and_the_dots_vanish`, `a_paste_ctrl_c_ctrl_x_ctrl_a_and_input_method_text_do_nothing_and_wipe_the_text`, `enter_on_an_empty_secret_submits_nothing`, `the_polkit_and_keyring_prompts_keep_their_field_keys`, `no_secret_is_printed_by_the_views_debug_output`, `no_typed_secret_reaches_the_view_or_any_debug_output` (seam), and the field-height tests at text scale 1.0 and 1.3.
  - A test found a real gap: a sheet's field line did not leave when Tab moved the keyboard to a button, because the body was lit from the tree and the tree takes the button's focus only after the build. The step's own focus now lights every control of its page (`Island::step_focus_key`).

## Visible differences from the preview (variant V2)

| Difference | Cause |
|---|---|
| The password fields show no placeholder | the prompt line above names the field; the polkit card holds no string literal but its keys |
| No caret in a focused password field, and the box keeps `InputFill` instead of `--input-focus` | the owner draws the dots as one text; not built, for the author to decide |
| The dots are the U+2022 glyph of the 13 px body, not 7 px circles with a 5 px gap | the field shows one text node; the old dots were 8 px |
| In the connection step a field that shows an error has no mark of its focus beyond the danger line | the tree's ring would be clipped by the box; the polkit and keyring cards paint the ring outside the tree and have it. Needs a decision of the author (caret or ring) |
| The polkit field is at 55 % opacity during `Preparing` (the 400 ms focus guard) after each opening | the card does not ask yet, so its field takes nothing |
| The polkit failure shows under the field, before the PAM line | it is the field's error now |
| The Island's search pills keep their shape | outside the unit's list; the plan says they stay |

The author accepted these differences on 2026-12-12: no caret, no `--input-focus` fill, and no focus mark on a connection-step field that shows an error.

## Limits

- No nest capture was taken: the rule forbids a build at a load average above 8 and other sessions kept it above that, and the nest kit has no fake polkit agent or connection step to drive. Nothing was seen on screen; the focus line, dots and error tone are covered by `Tree` tests without GL only. The two themes and output scale 1.5 are not seen.
- The keyring card and the greeter's field were not captured. The greeter and the lock draw their own fields; this unit does not touch them.
- The author validates on screen (`VAL-CEL-I-068`).

## Follow-up

`SECRET_DOT` and the pill helpers are gone from the shell. None other.

## Deviation from the plan

The plan names `controls::text_field` for the name field. The step owns the name's keys and the value, so it uses `text_field_of` (no caret, no selection). Three public symbols are new in `celestina-app`: `text_field_of`, `secret_text_field_of_enabled`, `ControlSurface::build_focused`.

## Final run

2026-12-12, after the review's round 1 fixes (the field's ring while an error shows or the card checks):

- `cargo test -p celestina-app --locked -j 3`: exit 0, 217 passed.
- `cargo test -p celestina --locked -j 3` (lib, binary, the guards under `celestina/tests/` included): exit 0, 3958 passed, 0 failed.
- `cargo clippy -p celestina-app -p celestina --locked -j 3 --all-targets`: no warning.
- `cargo fmt --all -- --check`: clean.
- `bash scripts/check-architecture-contract.sh`: OK (run before the round 1 fixes; the fixes touch no guarded contract).
- `python3 scripts/session-checks.py celestina`: not run yet (full workspace rebuild; it runs after the rebase onto `origin/main`).
- Final review: Fable 5.2, high, round 1 of 3. Fixed: the field's focus mark with an error or while checking (polkit, keyring), the evidence's missing result and differences. Declared, not fixed: no caret and no `--input-focus` fill, and the connection step's error field without a ring.

## Landing

- **Base revision:** `c917632aa1af094b208b357f5ea53afc9bb43283`
- **Tier:** critical (sensitive path celestina/src/keyring/state.rs)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:a6f69b4d6f4b6057543c0434ef0d65fe055d42d3055cd25a8f7e9f71bdd232bd, verification_fingerprint sha256:7320286690ec79c49101cda3cf5175201cbca5e4fec40a1b30a07656dd531075
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
