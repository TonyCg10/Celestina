# CEL-D-021 Implementation Plan: system load meters and the Wi-Fi icon

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The bar's system load piece shows two icons with vertical meters instead of text, and a connected Wi-Fi shows the `wifi` icon instead of signal bars.

**Architecture:** Both changes are inside the pieces' `bar` views (`pieces/sysmon.rs`, `pieces/network.rs`); sampling, cadence, menus and gestures stay. One small toolkit addition, `View::still`, lets a meter's fill change as a step: without it the tree slides a moved node while its height changes at once, and a falling meter shows a bar floating down its track.

**Tech Stack:** Rust, `celestina/src/pieces`, `celestina/crates/celestina-ui` (view, tree, reconcile, layout), `celestina/src/copy.rs` (a comment).

**Spec:** `docs/superpowers/specs/2026-11-28-celestina-bar-and-workspaces-design.md` §6 and §9. Approved preview: the bar and workspaces preview, version 1, system load S3 and network N1, approved by the author on 2026-11-28 (private artifact; source `cel-d/preview-approved/src25.html` in the sessions' notes: functions `sysmon` mode `s3` and `network` mode `n1`, CSS `.meter`). Where the two differ, the spec wins.

**Branch:** `unit/celestina/CEL-D-021`, opened with `scripts/worktree.sh open celestina CEL-D-021` from `main` **with `CEL-D-020` landed** (hit cells, spec §5). Kind `milestone`. Size: small, executed in the session that runs it.

## Global Constraints

- "System load shows two groups, CPU and memory, 8 px apart. Each group is its 18 px icon (`cpu`, `memory-stick`), 4 px, and a vertical meter 4 px wide and 14 px tall with radius 2: a `ControlFill` track filled from the bottom to the percentage, never less than 6 % of its height."
- "Each group takes its own colour from its own value: `TextHi`, `Accent` from 80 %, `Danger` from 90 %." The colour tints the group's icon and its fill. The thresholds are `Load::of`'s, already in `load_role`.
- "The bar shows no figure. The menu keeps its subtitle with both percentages. The sampling and the bar's 10 s cadence do not change."
- "Network: a connected Wi-Fi shows `wifi` in `TextHi` instead of the signal bars. The other states keep their icons, and the rows of the network page keep their bars. The bar no longer shows signal strength."
- No new icon (`cpu`, `memory-stick` and `wifi` are in `celestina-style/icons`), no new dependency, no tooltip.
- From `CEL-D-020` (spec §5): both pieces answer in the cells and pills that unit built. Do not change a piece's root node, its key, padding, cell or pill, nor `conn_glyph::tap`; replace only what is drawn inside. System load is a piece "with its own drawing": its width follows its content. Network stays a lone icon piece.
- A meter change is a step: no slide, no tween, and no extra frame at rest.
- No `unwrap`/`expect` in production; English only, product strings only in `celestina/src/copy.rs`; never touch `src/lock`, `src/polkit`, `celestina/scripts/`, `.githooks`, any `AGENTS.md` or `docs/contracts|governance|standards`.
- Nested runs only through the guarded kit (`nest_guard`), `env -i`, `--own-bus`, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, fake `wpctl`/`pactl`, the private fake system bus, a private Cargo target under `~/.cache`, one nest at a time, `timeout -k 60 2700` (never `-s KILL`, never `pkill` by name). Never run a `celestina` binary or `niri msg` from the agent's own shell.
- Checks from `celestina/`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`.

## Review Focus

1. **A load that falls** (90 % to 10 %): the fill is drawn at its new place at once and stays on the track's floor. Test in Tasks 1 and 2.
2. **0 % and above 100 %:** a visible stub at 0 (6 %, one laid-out px), a full track at 100 and beyond. Test in Task 2.
3. **One meter loud, the other calm:** each group is coloured from its own value. Test in Task 2.
4. **A weak Wi-Fi signal:** the same bright `wifi` icon as a strong one, still distinct from the faint disconnected state. Test in Task 3.
5. **A fractional scale** (1.25, 1.5): the 4 px meters read sharp, with no spike at the rounded ends and no fill outside the track. Seen in Task 4's nest shots.

---

### Before Task 1 (controller)

- [ ] Confirm `CEL-D-020` is `done` on `origin/main`; if not, stop. Then `scripts/worktree.sh open celestina CEL-D-021` from the canonical checkout.
- [ ] Add the ledger row after `CEL-D-020`'s in `celestina/docs/plans/active/2026-11-25-cel-tracks.md`, changing nothing else in the plan: `| CEL-D-021 | \`celestina:\` | active | \`celestina/src/pieces\`, \`celestina/src/copy.rs\`, \`celestina/crates/celestina-ui\` | pending | Replace the system load text with CPU and memory icons with meters and the connected Wi-Fi's signal bars with the wifi icon (the author's request of 2026-11-28; bar and workspaces preview version 1, S3 and N1, approved 2026-11-28; [design](../../../../docs/superpowers/specs/2026-11-28-celestina-bar-and-workspaces-design.md), [plan](../../../../docs/superpowers/plans/2026-11-28-celestina-cel-d-021-plan.md)) | [evidence](../../evidence/2026-11-28-cel-d-021-meters-wifi.md) | VAL-CEL-D-021 |`
- [ ] Evidence stub `celestina/docs/evidence/2026-11-28-cel-d-021-meters-wifi.md` with Date, Scope, Environment, Artifact, Preview (the line from "Spec" above, with the approval date) and the sections Procedure, Result, Limits.
- [ ] Commit: `celestina-maintenance: Add the CEL-D-021 ledger row and evidence stub`.

### Task 1: a node that does not slide

**Files:**
- Modify: `celestina/crates/celestina-ui/src/view.rs` (`View::still`)
- Modify: `celestina/crates/celestina-ui/src/tree.rs` (`Slot::still`)
- Modify: `celestina/crates/celestina-ui/src/reconcile.rs` (`insert` and `update` copy it)
- Modify: `celestina/crates/celestina-ui/src/layout.rs` (`start_slides`, test)

**Interfaces:**
- Produces: field `pub still: bool` on `View` (false in `View::new`) and the builder `pub fn still(mut self) -> View`. Doc: the node is drawn at its new place at once when a reconciliation moves it; ancestors' slides still carry it.

- [ ] **Step 1: Write the failing test** in `layout.rs`'s tests: `a_still_node_jumps_instead_of_sliding`. A 10 x 20 column holds two absolute children, `moving` and `fixed` (`.still()`), each `size(4, 2)` at y 18; apply and lay out at `t0`; apply again at `t1` with both at y 4 and height 16; lay out. Assert `tree.painted_rect(fixed, t1) == tree.rect(fixed)` and `tree.painted_rect(moving, t1).y` equals 18.0 (the control: it still slides).
- [ ] **Step 2: Run it and see it fail.** From `celestina/`: `CARGO_TARGET_DIR=~/.cache/cel-d-021-tgt cargo test -p celestina-ui --locked a_still_node`. Expected: FAIL (no method `still`).
- [ ] **Step 3: Implement.** In `start_slides`, a node jumps when `slot.still` is set or its key is in the layout's `still` list; the rest of the walk is unchanged.
- [ ] **Step 4: Run** `cargo test -p celestina-ui --locked`. Expected: PASS.
- [ ] **Step 5: Commit:** `celestina-maintenance: Add a view node that jumps to its new place instead of sliding`.

### Task 2: the system load meters

**Files:**
- Modify: `celestina/src/pieces/sysmon.rs` (module doc, constants, `bar`, `load_role`'s doc, tests)
- Modify: `celestina/src/copy.rs` (the doc comment of `bar_sysmon`: it is now the System menu subtitle's text; name, body and test stay)

**Interfaces:**
- Consumes: `View::still` from Task 1; `load_role(Load::of(value))`; `crate::pieces::conn_glyph::ICON` (18.0).
- Produces, private to `sysmon.rs`: `const GROUP_GAP: f32 = 8.0`, `ICON_GAP: f32 = 4.0`, `METER_W: f32 = 4.0`, `METER_H: f32 = 14.0`, `METER_RADIUS: f32 = 2.0`, `METER_FLOOR: f32 = 0.06`; `fn fill_height(percent: u8) -> f32` = `METER_H * max(min(percent, 100) / 100, METER_FLOOR)`; `fn group(slot: u64, icon: &'static str, percent: u8) -> View` (slot 0 CPU, 1 memory).
- Node tree under the unchanged root `sysmon`:
  - row `Key::named("sysmon-groups")`, centred, gap `GROUP_GAP`
    - row `Key::indexed("sysmon-group", slot)`, centred, gap `ICON_GAP`
      - icon `Key::indexed("sysmon-icon", slot)`, `ICON`, tinted by the group's role
      - row `Key::indexed("sysmon-track", slot)`, `METER_W` x `METER_H`, radius `METER_RADIUS`, fill `Role::ControlFill`, `.clip()`
        - row `Key::indexed("sysmon-fill", slot)`, `METER_W` x `fill_height`, `.absolute(0.0, METER_H - fill_height)`, radius `METER_RADIUS`, fill the group's role, `.still()`

- [ ] **Step 1: Write the failing tests.** Replace `the_widget_reads_cpu_and_ram_in_tabular_figures` and `the_colour_follows_the_busier_meter`. Find nodes by key through the whole subtree (a recursive test helper `find(&View, Key) -> &View`), never by child position, so `CEL-D-020`'s root can hold more than this unit knows.

```rust
#[test] fn the_piece_shows_two_icons_with_meters_and_no_figure()
// reading(23, 41): root key widget_key(), interactive, focusable; no ViewKind::Text anywhere in the subtree;
// groups gap 8, each group gap 4; icons "cpu" (slot 0) and "memory-stick" (slot 1), size 18, tint Some(TextHi);
// each track 4 x 14, ViewKind::Box { fill: Some(ControlFill), radius 2.0 }, clip == true

#[test] fn each_group_takes_the_colour_of_its_own_value()
// (cpu, ram) -> (cpu role, ram role), asserted on both the icon's tint and the fill's fill:
// (79, 79) (TextHi, TextHi); (79, 80) (TextHi, Accent); (89, 90) (Accent, Danger); (90, 10) (Danger, TextHi); (100, 89) (Danger, Accent)

#[test] fn a_meter_fills_to_its_percentage_with_a_six_percent_floor()
// within 0.001: fill_height(0) == 0.84, (6) == 0.84, (50) == 7.0, (100) == 14.0, (255) == 14.0;
// for reading(0, 50): the fill's style height is fill_height and its inset top is 14 - fill_height

#[test] fn the_laid_out_fills_stand_on_their_tracks()
// Tree::new + apply + layout_measured((400.0, 40.0), |_, _, _| (0.0, 0.0)) for (0, 23), (99, 100):
// "sysmon-groups" is 60 wide (two groups of 18 + 4 + 4, 8 apart); every track is 4 x 14;
// every fill's bottom equals its track's bottom, its top is not above the track's, its height is at least 1

#[test] fn a_falling_load_steps_the_meter()
// apply reading(90, 90) and lay out at t0, then reading(10, 10) at t1:
// painted_rect(fill, t1) == rect(fill) for both slots

#[test] fn the_menu_subtitle_keeps_both_figures()
// face(cx) of reading(23, 41): text == Some("CPU 23% · RAM 41%")
```

- [ ] **Step 2: Run them and see them fail.** `cargo test -p celestina --locked pieces::sysmon`. Expected: FAIL (no `fill_height`).
- [ ] **Step 3: Implement.** In `bar`, replace the text child with the `sysmon-groups` row; keep the early return for a missing reading and `text_of` for `face`. Drop the imports the text needed.
- [ ] **Step 4: Run** `cargo test --workspace --locked`. Expected: all pass. A test elsewhere that depended on the piece's text width gets its new expected geometry; say which in the commit body.
- [ ] **Step 5: Commit:** `celestina-maintenance: Replace the system load text with two icons and their meters`.

### Task 3: the Wi-Fi icon

**Files:**
- Modify: `celestina/src/pieces/network.rs` (module doc, `Glance`, `glance_of`, `bar`, `face`'s doc, tests)
- Modify: `celestina/src/pieces/conn_glyph.rs` (remove `boxed` and the `JustifyContent` import: the bars were its only user)

**Interfaces:**
- Produces: `Glance::Wifi` as a unit variant (the strength is no longer read).
- Unchanged: `signal_bars` in `island/pages/rows.rs`, which the network page's rows keep.

- [ ] **Step 1: Write the failing tests.** In `each_state_has_its_own_glyph`, expect `Glance::Wifi` and add `assert_eq!(shapes[0].0, Some("wifi"))`. Add:

```rust
#[test] fn a_connected_wifi_shows_the_wifi_icon_in_text_hi()
// the node keyed Key::named("network-glyph"), found by key: ViewKind::Icon { key: Semantic("wifi"),
// tint: Some(Role::TextHi), size: 18.0 }, no children

#[test] fn the_bar_does_not_show_signal_strength()
// two connected Wi-Fi sections built with NetRow::new(NetDraft { signal: 5, .. }) and signal: 95:
// Network.bar gives equal views

#[test] fn the_other_states_keep_their_tint()
// Connecting: "wifi" in Accent; Idle: "wifi" in TextFaint; WifiOff: "unplug" in TextFaint;
// Ethernet: "link" in TextHi; Vpn: "cloud" in TextHi
```

- [ ] **Step 2: Run them and see them fail.** `cargo test -p celestina --locked pieces::network`. Expected: FAIL.
- [ ] **Step 3: Implement:** the Wi-Fi arm is `conn_glyph::icon(glyph, glance_icon(Glance::Wifi), Role::TextHi)`; remove the `signal_bars` import.
- [ ] **Step 4: Run all checks** from `celestina/`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`. Expected: all pass, and `cargo test -p celestina --locked island::pages::rows` still passes the bars' test.
- [ ] **Step 5: Commit:** `celestina-maintenance: Replace the connected Wi-Fi's signal bars in the bar with the wifi icon`.

### Task 4: documents, nest shots and evidence

**Files:**
- Modify: `celestina/README.md` (the glance pieces bullet), `celestina/VALIDATION.md`
- Modify: `celestina/docs/evidence/2026-11-28-cel-d-021-meters-wifi.md`
- Create: shots under `celestina/docs/evidence/2026-11-28-cel-d-021-meters-wifi/`

- [ ] **README:** in the glance pieces bullet replace what `sysmon` "shows ... coloured at 80 % and 90 %" with: `sysmon` shows the CPU and memory icons, each with a vertical meter, coloured from its own value at 80 % and at 90 % (the figures are in its menu's subtitle). Keep the rest of the sentence.
- [ ] **`VAL-CEL-D-021`** at the end of `VALIDATION.md`: status pending; requires the deployed shell after the landing, `sysmon` and `network` in a zone, a Wi-Fi connection and a way to load the CPU. Procedure: read the two groups at rest; load the CPU above 80 % and above 90 % and let it fall; open the system menu and compare its figures with the meters; look at the network piece connected, with Wi-Fi disconnected and with Wi-Fi off; open the network menu. Pass: two icons with meters and no figure in the bar; only the loaded group turns blue, then red; a meter moves in one step about every 10 s; the menu's subtitle has both figures; a connected Wi-Fi shows the same arcs as its menu subtitle, the page rows keep their bars; both pieces are as easy to hit as their neighbours.
- [ ] **Notes** on older rows: `VAL-CEL2-SYSMON` ("since CEL-D-021 the bar shows two icons with meters; read the figures in the menu's subtitle"), `VAL-CEL2-NETWORK` ("since CEL-D-021 the piece shows the wifi icon; compare the signal bars on the page's rows only"), `VAL-CEL-D-017` ("since CEL-D-021 the system load piece has no digits; use a battery or level digit for the width change").
- [ ] **Smoke** from `celestina/`: build in the private target (`cargo build --release --locked --bin celestina`, `-p celestina-lock -p celestina-lock-verify`, `--example fake-mpris-player`, `--offline --example fake_system_bus`), then `timeout -k 60 2700 sh scripts/smoke.sh --binary ~/.cache/cel-d-021-tgt/release/celestina --only bar,osd,notify,glance,connectivity`. Expected: `smoke: OK (only: ...)`. `glance` places `sysmon` and `connectivity` places `network`.
- [ ] **Nest shots** through the kit (copy `cel-d/kit-recovered/` from the sessions' notes to `~/.cache/cel-d-021-nest/`, point `R` at this worktree's `celestina/`), a layout whose end capsule holds `sysmon` and `network`, the fake system bus serving a connected Wi-Fi: the end capsule at rest at scales 1.5 and 1.25, a crop of each at 4x, the system menu open, the network menu open. Set them beside the preview's S3 and N1. Read every crop (Review Focus 5). Real load colours only what the host happens to reach; the tests cover the thresholds, and the evidence says so.
- [ ] **Guards** from the repository root: `bash scripts/check-architecture-contract.sh`, `bash scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`.
- [ ] Fill the evidence; commit `celestina-maintenance: Add the CEL-D-021 evidence and VAL-CEL-D-021`. Show the author the bar shot.

## After the tasks

- [ ] `/simplify` in the session, without subagents; `stop-slop` on the evidence, README and `VALIDATION.md` text.
- [ ] Final review `CEL-D-021.R`: Opus, high reasoning, `/code-review` on `origin/main...unit/celestina/CEL-D-021`, at most 2 rounds.
- [ ] Landing only with the author's word: `python3 scripts/land-unit.py unit/celestina/CEL-D-021 --kind milestone --smoke bar,osd,notify,glance,connectivity --summary "Replace the system load text with CPU and memory icons with meters and the connected Wi-Fi's signal bars with the wifi icon (the author's request of 2026-11-28; bar and workspaces preview version 1, S3 and N1, approved 2026-11-28)"`. If it is the last unit of the series left to land, leave `--smoke` out so the full smoke runs.

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| Before Task 1 | this session | n/a | Ledger row and stub |
| Task 1 | Sonnet | medium | A small toolkit field in a walk that carries slides to children |
| Task 2 | Sonnet | medium | One view with pinned values and layout tests |
| Task 3 | Haiku | low | One arm swapped, one dead helper removed, tests given |
| Task 4 | Sonnet | medium | Guarded nest shots, smoke and documents |
| `/simplify` | this session | n/a | In session, no subagents |
| Final review | Opus | high | `/code-review`, a different model from the implementers; at most 2 rounds |
