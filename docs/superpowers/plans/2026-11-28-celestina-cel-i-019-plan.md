# CEL-I-019 Implementation Plan: a held Backspace deletes one character per repeat

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In the launcher, a held Backspace deletes one character on the press and one on each key repeat, with no sweep band.

**Architecture:** The sweep of `CEL-I-014` is removed from `Launcher` and from its view. With the special Backspace arms gone, a Backspace press, repeat and release take the generic key arm to the field, as every other key does. `Launcher::advance` and `Launcher::frame` lose the `index` argument that existed only for the sweep.

**Tech Stack:** Rust, `celestina/src/launcher`, `celestina/src/app.rs`.

**Spec:** `docs/superpowers/specs/2026-11-28-celestina-bar-and-workspaces-design.md` §4 and §9. Reference behaviour: the text box in the author's recording (one character on the press, a pause of about 290 ms, then one about every 21 ms: the compositor's key repeat). The sweep it removes is §5.3 of `docs/superpowers/specs/2026-11-26-celestina-launcher-design.md`.

**Branch:** `unit/celestina/CEL-I-019`, opened with `scripts/worktree.sh open celestina CEL-I-019` from `main` (celestina 1.42.0, `d6ebe670`, or later, with the spec and this plan committed). Kind `milestone`. Size: small, executed in the session that runs it. Depends on no other unit.

## Global Constraints

- "A Backspace repeat reaches the query field as any other repeat does and deletes one character."
- "The sweep leaves the code: its state, its two timings, its wash in the view and its tests."
- "The clear button and Ctrl+Backspace and Ctrl+Delete stay."
- "The selector, the preedit and the fields of polkit and the lock behave as they do today."
- "`celestina/VALIDATION.md` no longer asks the author to check a sweep."
- No change in `celestina/crates/`: the field and the repeat delivery (`CEL-I-018`) already do what is asked. No new dependency and no new timer.
- Evidence records and inventories of landed units are history: do not edit them. Nothing under `docs/superpowers/` is edited by this unit (it is outside the `celestina:` commit roots).
- No `unwrap`/`expect` in production; English only; never touch `src/lock`, `src/polkit`, `celestina/scripts/`, `.githooks`, any `AGENTS.md` or `docs/contracts|governance|standards`.
- Nested runs only through the guarded kit (`nest_guard`), `env -i`, `--own-bus`, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, fake `wpctl`/`pactl`, a private Cargo target under `~/.cache`, one nest at a time, `timeout -k 60 2700` (never `-s KILL`, never `pkill` by name). Never run a `celestina` binary or `niri msg` from the agent's own shell.
- Checks from `celestina/`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`.

## Review Focus

1. **A long query held to the end:** it empties one grapheme per repeat, further repeats on the empty field change nothing, and the launcher stays open. Test in Task 1.
2. **A composition in progress:** a Backspace ends the preedit and deletes as the field does, today's behaviour. Test in Task 1.
3. **The selector (`Mod+K`):** press and repeats delete as before. Test in Task 1.
4. **Ctrl+Backspace held:** each repeat deletes one word. Test in Task 1.
5. **Cost per repeat:** every repeat now answers the query and rebuilds the rows. In a release build the deletion keeps pace with the repeat rate and stops at the release, with no queued deletions afterwards. No unit test can show this; the nest run of Task 2 does.

---

### Before Task 1 (controller)

- [ ] `scripts/worktree.sh open celestina CEL-I-019` from the canonical checkout.
- [ ] Add the ledger row after the last row of the table in `celestina/docs/plans/active/2026-11-25-cel-tracks.md`, changing nothing else in the plan: `| CEL-I-019 | \`celestina:\` | active | \`celestina/src/launcher\`, \`celestina/src/app.rs\` | pending | Replace the launcher's hold-Backspace sweep with the plain key repeat, one character on the press and one on each repeat (the author's request of 2026-11-28; bar and workspaces preview version 1 approved 2026-11-28; [design](../../../../docs/superpowers/specs/2026-11-28-celestina-bar-and-workspaces-design.md), [plan](../../../../docs/superpowers/plans/2026-11-28-celestina-cel-i-019-plan.md)) | [evidence](../../evidence/2026-11-28-cel-i-019-plain-backspace.md) | VAL-CEL-I-019 |`
- [ ] Evidence stub `celestina/docs/evidence/2026-11-28-cel-i-019-plain-backspace.md` with the header lines Date, Scope, Environment, Artifact, Preview (the bar and workspaces preview, version 1, approved by the author on 2026-11-28, private artifact, source `cel-d/preview-approved/src25.html` in the sessions' notes; the behaviour's reference is the author's recording of the same day) and the sections Procedure, Result, Limits.
- [ ] Commit: `celestina-maintenance: Add the CEL-I-019 ledger row and evidence stub`.

### Task 1: remove the sweep

**Files:**
- Modify: `celestina/src/launcher/mod.rs` (constants, `Hold`, `Launcher`, `frame`, `advance`, `apply`, `show_tab`, `handle_event`, tests)
- Modify: `celestina/src/launcher/view.rs` (`launcher`, `card`, the sweep's items, tests)
- Modify: `celestina/src/app.rs` (the `open.frame(..)` call of the launcher, near line 3697)

**Interfaces:**
- Produces: `pub fn Launcher::frame(&mut self, cx: &mut FrameCx<'_>, painter: &mut Painter, reduced: bool)`; `fn Launcher::advance(&mut self, now: Instant) -> bool`; `pub fn view::launcher(fit: Fit<'_>, theme: &Theme, state: &LauncherState, surface: (f32, f32), scroll: &ListScroll) -> View`; `pub fn view::card(fit: Fit<'_>, theme: &Theme, state: &LauncherState, scroll: &ListScroll) -> View`.

- [ ] **Step 1: Write the failing test** in `mod.rs`'s tests, beside the existing `backspace`, `repeat`, `text` and `MS` helpers:

```rust
#[test]
fn repeated_backspace_deletes_one_grapheme_each_repeat() {
    let index = [entry("aa", "Aa")];
    let mut l = launcher(&index);
    typed(&mut l, "abc", &index);
    let t0 = Instant::now();
    // One grapheme of two scalars at the end.
    l.handle(&InputEvent::Paste("e\u{301}".to_owned()), &index, t0);
    l.handle(&backspace(true, false, false), &index, t0);
    assert_eq!(text(&l), "abc", "the press deletes the whole grapheme");
    for (i, want) in [(0, "ab"), (1, "a"), (2, "")] {
        let at = t0 + MS(290 + 21 * i);
        let o = l.handle(&repeat(XKB_KEY_BACKSPACE, None), &index, at);
        assert!(o.changed && o.action.is_none());
        assert_eq!(text(&l), want);
        assert_eq!(l.state().query.text(), want);
    }
    let past = l.handle(&repeat(XKB_KEY_BACKSPACE, None), &index, t0 + MS(353));
    assert_eq!(past.action, None, "the launcher stays open");
    assert_eq!(text(&l), "");
    let up = l.handle(&backspace(false, false, false), &index, t0 + MS(360));
    assert_eq!(up.action, None);
    assert_eq!(text(&l), "");
}
```

- [ ] **Step 2: Run it and see it fail.** From `celestina/`: `CARGO_TARGET_DIR=~/.cache/cel-i-019-tgt cargo test -p celestina --locked repeated_backspace_deletes`. Expected: FAIL at the first repeat (today it starts the sweep, so the text stays `abc`).
- [ ] **Step 3: Remove the sweep from `mod.rs`.**
  - Delete `SWEEP`, `HOLD_DELAY`, `enum Hold`, the field `Launcher::hold` with its initializer, and `advance_sweep`, `start_sweep`, `sweep` and `composing` (its only callers are the sweep's).
  - Move `const XKB_KEY_BACKSPACE: u32 = 0xff08;` into the tests module.
  - In `handle_event` delete the four Backspace arms (release, press, repeat) and the separate `InputEvent::Key { pressed: false, .. }` arm, and delete every `self.hold = Hold::Idle`. The generic arm (`InputEvent::Key { .. } | InputEvent::KeyRepeat { .. } | Preedit | CommitText | Paste`) then reads only `self.input.key(&mut self.tree, ev)`.
  - `advance` keeps calling both `advance_copy` and `advance_thumb` (neither short-circuited away) and returns whether either is due. `frame` drops `index` and `sweep_due`. `apply` no longer asks for a sweep.
  - Update the doc comments that name the sweep (`advance`, `frame`, the `names` field: "each rebuild").
- [ ] **Step 4: Remove the wash from `view.rs`:** `sweep_key`, `struct Sweep`, `SWEEP_INSET`, the `sweep` parameter of `launcher` and `card`, the block that inserts the wash into the pill, the test `the_sweep_is_a_wash_that_grows_from_the_texts_end_inside_the_pill`, and the `None` argument at every test call of `card`.
- [ ] **Step 5: Update `app.rs`:** the call becomes `open.frame(cx, &mut painter, self.appearance.reduced_motion)`.
- [ ] **Step 6: Rewrite the tests of `mod.rs`.**
  - Delete: `a_repeated_backspace_starts_the_sweep_then_is_swallowed`, `a_repeated_backspace_with_no_hold_deletes_as_the_field_does`, `holding_backspace_sweeps_then_clears`, `releasing_before_the_end_keeps_the_text_and_a_new_query_answers`, `repeats_never_delete_letters`, `a_repeat_on_an_empty_query_starts_no_sweep`, `another_keys_release_keeps_the_hold`, `a_hold_with_no_repeats_sweeps_after_the_delay`, `a_ctrl_backspace_is_not_a_hold`, `a_preedit_blocks_the_hold`, `shift_backspace_deletes_one_and_a_single_press_never_sweeps`, `focus_loss_during_the_sweep_leaves_no_hold_behind`, `any_other_key_ends_the_hold`, `the_selector_has_no_sweep`, and the helper `sweeping`.
  - Change every remaining `advance(at, &index)` to `advance(at)`.
  - Keep the clear button's test unchanged.
  - Add:

```rust
#[test] fn a_held_backspace_with_no_repeat_deletes_once()
// type "steam", press at t0: "stea"; assert!(!l.advance(t0 + MS(2000))) (no timer left); text and query still "stea"

#[test] fn a_repeated_ctrl_backspace_deletes_a_word_each_repeat()
// type "one two three"; backspace(true, false, true): "one two "; a KeyRepeat of XKB_KEY_BACKSPACE with
// Modifiers { ctrl: true, ..Default::default() }: "one "; a second one: ""

#[test] fn shift_backspace_repeats_delete_too()
// type "steam"; backspace(true, true, false): "stea"; a KeyRepeat with shift: true: "ste"

#[test] fn a_backspace_during_a_composition_edits_as_the_field_does()
// type "abcdef"; Preedit { text: "ni", cursor: 2 }; field.preedit() is Some; press: preedit() is None, text "abcde";
// repeat: text "abcd"; query "abcd"

#[test] fn the_selector_repeats_backspace_as_the_field_does()
// selector(&bubbles(&[1, 2])); typed "abc"; press: "ab"; repeat: "a"
```

- [ ] **Step 7: Run all checks** from `celestina/` with the private target: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`. Expected: all pass.
- [ ] **Step 8: Confirm nothing is left:** `rg -n -i 'sweep|HOLD_DELAY|Hold::|composing' celestina/src/launcher celestina/src/app.rs` prints nothing.
- [ ] **Step 9: Commit:** `celestina-maintenance: Remove the launcher's hold-Backspace sweep so a held Backspace deletes one character per repeat`.

### Task 2: validation, nest check and evidence

**Files:**
- Modify: `celestina/VALIDATION.md` (`VAL-CEL-I-014`, `VAL-CEL-I-018`, new `VAL-CEL-I-019` at the end)
- Modify: `celestina/docs/evidence/2026-11-28-cel-i-019-plain-backspace.md`
- Create: shots under `celestina/docs/evidence/2026-11-28-cel-i-019-plain-backspace/`

- [ ] **`VAL-CEL-I-014`:** add `- **Note:** since CEL-I-019 a held Backspace deletes one letter on each key repeat and nothing sweeps (see VAL-CEL-I-019)`. Replace its procedure with "open the launcher; type a word and press the clear button; type two words and press Ctrl+Backspace" and its pass condition with "the button shows only with text and empties the field; Ctrl+Backspace removes the last word". Leave its related implementation and evidence lines.
- [ ] **`VAL-CEL-I-018`:** in pass condition (1), replace "a tap deletes one letter and a hold sweeps the query empty as before" with "a tap deletes one letter and a hold keeps deleting at that rate (since CEL-I-019)".
- [ ] **`VAL-CEL-I-019` — A held Backspace deletes like any text box.** Status pending; related implementation CEL-I-019; requires the deployed shell after its landing. Procedure: open the launcher, type a sentence, hold Backspace to the end; type again, hold and let go midway; compare with a text box of another application; type two words and press Ctrl+Backspace; type again and press the clear button; hold Backspace in the `Mod+K` selector with text typed. Pass: one letter goes on the press, then, after the usual delay, one per repeat at the other application's pace; no blue band appears; letting go stops at once; the empty field keeps the launcher open; Ctrl+Backspace, the clear button and the selector work as before. Result not run; evidence link to this unit's record.
- [ ] **Smoke** from `celestina/`: build in the private target (`cargo build --release --locked --bin celestina`, `-p celestina-lock -p celestina-lock-verify`), then `timeout -k 60 2700 sh scripts/smoke.sh --binary ~/.cache/cel-i-019-tgt/release/celestina --only launcher`. Expected: `smoke: OK (only: launcher)`. It only opens and closes the launcher.
- [ ] **Nest check** through the guarded kit (copy `cel-d/kit-recovered/` from the sessions' notes to `~/.cache/cel-i-019-nest/`, point `R` at this worktree's `celestina/`), release binary, with the nest's niri set to `repeat-delay 290` and `repeat-rate 47` (the recording's figures) in the kit's own config copy: open the launcher, type 40 characters, hold Backspace with `wtype -P BackSpace`, take `grim` shots at about 0.2 s, 0.5 s and 0.8 s, release with `wtype -p BackSpace` midway through a second run and take two shots 0.5 s apart. Read every shot: no wash, the text shortens at a steady pace, the two shots after the release are equal, the empty field keeps the launcher open.
- [ ] **Guards** from the repository root: `bash scripts/check-architecture-contract.sh`, `bash scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`.
- [ ] Fill the evidence (commands, summed test counts, smoke line, shots, what the nest could not show); commit `celestina-maintenance: Add the CEL-I-019 evidence and VAL-CEL-I-019`.

## After the tasks

- [ ] `/simplify` in the session, without subagents; `stop-slop` on the evidence and `VALIDATION.md` text.
- [ ] Final review `CEL-I-019.R`: Opus, high reasoning, `/code-review` on `origin/main...unit/celestina/CEL-I-019`, at most 2 rounds.
- [ ] Landing only with the author's word: `python3 scripts/land-unit.py unit/celestina/CEL-I-019 --kind milestone --smoke launcher --summary "Replace the launcher's hold-Backspace sweep with the plain key repeat, one character on the press and one on each repeat (the author's request of 2026-11-28; bar and workspaces preview version 1 approved 2026-11-28)"`. If it is the last unit of the series left to land, leave `--smoke` out so the full smoke runs.

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| Before Task 1 | this session | n/a | Ledger row and stub |
| Task 1 | Sonnet | medium | A removal with every item named, plus six tests |
| Task 2 | Sonnet | medium | Guarded nest run and evidence from the known kit |
| `/simplify` | this session | n/a | In session, no subagents |
| Final review | Opus | high | `/code-review`, a different model from the implementer; at most 2 rounds |
