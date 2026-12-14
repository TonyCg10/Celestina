# Evidence: HEM-RUST-FIX-1: what the author saw in the Rust Hematita's Aplicaciones

- **Date:** 2026-12-13
- **Scope:** the defects the author recorded on 2026-12-13 with `hematita/rust/target/release/hematita-rust` (main `9678963f`) on the Aplicaciones page. The fixes bring the window back to the approved preview ([`2026-12-13-hematita-preview/`](2026-12-13-hematita-preview/)) and to the Qt build; no new design, so no preview.
- **Environment:** worktree `suite-HEM-RUST-FIX-1`, branch `unit/suite/HEM-RUST-FIX-1`; nested niri only (`dev-session.sh --own-bus --monitor none`, host-wide nest lock). Nothing ran against the live session. The captures read the real machine's `/proc` from inside the nest (read only; no Terminar, Matar or unit action was pressed).
- **Artifact:** not applicable; `hematita/rust/` is not in `docs/projects.toml`. The toolkit crates change the shell's and Cuprita's inputs; the landing builds their artifacts.
- **Model and reasoning:** Opus 5.5, medium, one session, no subagent wrote code. Review: Sonnet 5.5, high (see "Review").
- **Ledger:** row `HEM-RUST-FIX-1` in TRK-1, born `active`; the landing closes it.

## Defects and causes

| # | Seen | Cause | Fix |
|---|---|---|---|
| 1 | Claude, ZapZap, Bottles and Solaar showed an empty icon tile | `celestina-app`'s host made every window's painter with `IconThemes::SuiteOnly`, which draws nothing for an `IconKey::Theme` | New `WindowOptions::icon_themes`; Hematita (`app::window_options`) asks for `IconThemes::System`, the user's icon theme and hicolor, as the shell does. Cuprita, the gallery and the tests keep `SuiteOnly`. |
| 2 | The row grew, slid right and shrank under the pointer | It was the press recoil: every pressed node sank to the button scale 0.96 about its centre, a 30 px slide on a 760 px row | A `Plate::Row` node sinks by `motion.rowRecoilScale` (0.985, DESIGN §7), and only its plate sinks (fill, wash, edge); what the row shows holds still |
| 3 | After a click the whole list sat in a blue frame | A row click hands the focus to the list (so its arrows work), and the toolkit drew the ring on any focused node | Focus-visible: a pointer press hides the ring until the next key that is not a modifier. A focused node can send its ring to another (`View::ring_on`); `celestina-app::list` sends it to the cursor row, the preview's keyboard state |
| 3b | Found in the nest: the cursor row's ring and the hover plate were cut on the right | taffy 0.15 positions default to `Static`, so the scroll area's absolute children (content, wheel catcher, bar) resolved their insets against the window: rows were window-wide and the bar sat at the window's edge | The scroll area is `position: Relative`, the containing block of its children |
| 4 | `input\x2dremapper\x2dtray`, `nm\x2dapplet` | `parse_cgroup` kept systemd's unit-name escapes in the desktop id | `unescape_unit` undoes `\xNN` after the unit is split; a malformed escape, or one that would put `/` or a control character in the id, keeps the id as spelt. `nm-applet` now finds its entry: `NetworkManager Applet` |
| 5 | `sh` holds Claude Desktop's processes, `Claude` holds `zsh`, `sleep`, `dbus-daemon` | Grouping is by systemd scope, the same `hematita-engine` snapshot the Qt build reads (the Qt board shows `sh 80 procesos` too). The shells run in Claude Desktop's scope `app-com.anthropic.Claude-….scope`; Claude Desktop itself runs in `app-niri-sh-….scope`, the scope niri's `spawn-sh` made | Not changed: the same as the Qt build |
| 6 | The sort icon over `CPU` | Not reproduced: in the video frames the overlap is the mouse pointer over the hovered header cell; with the pointer away icon and text sit apart (the frames at 8, 9, 10 and 12 s) | Not changed |

Defects 2, 3 and 3b are in the toolkit (`celestina-ui`, `celestina-app`) and change every user of it: Cuprita's rows (`controls::layout`, `Plate::Row`) recoil by the row scale on their plate; a focus ring no longer shows after a pointer press until a key is pressed, in the shell's surfaces, Cuprita, the gallery and dialogs opened by a click; every scroll area's content is now as wide as the area. The shell's own code uses no `Plate::Row`.

## Tests that pin them

- 1: `hematita-rust` `tests::the_window_looks_application_icons_up_in_the_user_s_theme`.
- 2: `celestina-ui` `input::tests::a_row_plate_sinks_by_the_smaller_row_recoil`; `celestina-paint` theme test asserts `row_press_scale` 0.985. The plate-only paint has no test (the painter needs GL); the nest's `pressed-x1.png` shows it.
- 3: `celestina-ui` `input::tests::a_click_hides_the_focus_ring_until_a_key`, `a_focused_node_can_send_its_ring_to_another`, `a_key_the_surface_handles_first_still_brings_the_ring_back`; `celestina-app` `list::tests::the_list_rings_its_cursor_row_not_itself`; `hematita-rust` `applications::tests::the_focus_ring_goes_round_the_cursor_row_not_the_whole_list`.
- 3b: `celestina-app` `scroll::tests::the_content_is_as_wide_as_the_area_not_the_window` (a probe gave the row 1000 px in a 300 px area before the fix).
- 4: `hematita-core` `process::tests::an_escaped_unit_names_its_application_unescaped`.

## Procedure

```sh
export CARGO_BUILD_JOBS=3
cargo fmt (celestina, hematita/rust, cuprita, hematita-core)
python3 scripts/session-checks.py hematita
python3 scripts/session-checks.py celestina
cargo clippy -p hematita-core -p hematita-engine --all-targets --locked -- -D warnings   # in celestina-rs
cargo test -p hematita-core -p hematita-engine --locked
cargo clippy --all-targets --locked -- -D warnings   # in cuprita
sh celestina/scripts/smoke.sh --binary target/session-checks/debug/celestina --only hematita
CARGO_TARGET_DIR=target/session-checks cargo build --offline --locked --release --manifest-path hematita/rust/Cargo.toml
# nest: hematita-rust at scale 1, 1000×680, Ctrl+3, a virtual pointer and wtype
```

## Result

| What | Result |
|---|---|
| `session-checks.py hematita` | passed. The worktree counter reads **run 7** across both projects: run 1 hematita, run 2 celestina (both before the scroll fix), run 3 celestina and run 4 hematita after it (run 4 stopped at `cargo fmt --check` on a new test), run 5 hematita after `cargo fmt`, then run 6 celestina and run 7 hematita after the review's fixes. More than two because the scroll fix and the review each changed code the battery covers |
| `session-checks.py celestina` | passed in runs 2, 3 and 6 (6 after the review's fixes): fmt, clippy `-D warnings`, the workspace tests |
| `hematita-core`, `hematita-engine` clippy and tests | clean; 108 + 11 + 36 + 71 tests passed (`session-checks hematita` does not cover these crates) |
| Cuprita clippy | clean (one line changed in `main.rs`) |
| `smoke.sh --only hematita` | `smoke: OK (only: hematita)` twice: before the scroll fix, and after the review's fixes (31 s) |

## Captures

Nest, scale 1, 1000×680, real `/proc`, in [`2026-12-13-hem-rust-fix-1/`](2026-12-13-hem-rust-fix-1/): `rest-x1.png` (icons, unescaped names), `hover-x1.png` (pointer over a row: plate only, rounded inside the card), `pressed-x1.png` (press held: the plate sinks, text still), `clicked-x1.png` (after the click: the row unfolds, the list has the focus, no frame), `keyboard-x1.png` (Down after the click: the ring on the cursor row, whole, and the scroll bar at the list's edge). `side-by-side.png`: rows one and two, the author's video at 2 s and 7 s beside the nest's hover and keyboard captures; row three, the Qt board `qt-3-aplicaciones.png` beside `rest-x1.png`.

## Limits

- Not seen on the real session or at scale 1.5; the Tab path to the list and Cuprita's and the shell's surfaces after the focus-visible change were not opened in a nest.
- A dialog opened by a click now gets its first focus without a ring until a key; the preview's `Matar` sheet shows the ring, opened from the keyboard. No capture of it.
- The ring follows the row's opacity: on a muted (foreign) process row it is muted too.
- `VAL-HR-*` rows stay pending; this unit adds none.

## Review

Round 1 of 1: a Sonnet 5.5 subagent at high reasoning (the implementer is Opus 5.5) read the diff against the `/code-review` recipe by hand; it could not invoke the skill. No blocking defect. Findings and what became of them:

| # | Severity | Finding | Outcome |
|---|---|---|---|
| 1 | medium | `ring_hidden` cleared only in `Interaction::key`; keys the host takes first (shortcuts, the secret field, clipboard, the surface's group and slider keys) never brought the ring back | Fixed: `Interaction::note_key`, called first in `Host::key` |
| 2 | medium | The shell's session menu confirm and the island's pending focus now land without a ring after a click | Accepted: that is focus-visible, and the shell already says a pointer user gets no ring. Not seen in a nest |
| 3 | low | AltGr, `ISO_Level5_Shift`, `Mode_switch` and `Num_Lock` counted as revealing keys | Fixed: `is_modifier` |
| 4 | low | The Rendimiento row's `ring_outside` would be clipped by the new scroll containing block | Fixed: removed, the ring stays inside the row |
| 5 | info | Missing tests: host path, `KeyRepeat`, plate-only paint | Host path and `KeyRepeat` pinned by `a_key_the_surface_handles_first_still_brings_the_ring_back`; plate-only paint still untested (needs GL) |
| 6 | info | The scroll area's `Relative` position also fixes Cuprita; `.absolute()` children under static parents elsewhere (treemap, thumbnail) unchecked | Noted, not changed |

Model and effort: implementer Opus 5.5 (session default effort); reviewer Sonnet 5.5, high. One round, four defects fixed after it, no second reviewer.

## Landing

- **Base revision:** `9678963ff1dfc565bda850b7b5c83a5ab2969e6e`
- **Tier:** medium (maintenance, 423 lines, 6 zones: celestina-rs/crates/hematita-core, celestina/crates/celestina-app, celestina/crates/celestina-paint, celestina/crates/celestina-ui, cuprita/src, hematita/rust)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; artifact digest or set does not match the recorded build
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:fb4c6cdcdeea0d71cefd175c4548d83b3cc6394e0480d19c1d3f0a2fd8b53486, verification_fingerprint sha256:7f0ea1a043f683ea97636bb3f4c23d7cbd2b581627a1cf04a76b3a815cfd2d5d; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:ef6b3d5fafac50288dcae3635125d1ff8acf00136746440cb73b6ece2e23c045, verification_fingerprint sha256:a1cafcc2a9ad6da3dc62b65516fef3c94b806db8b3a55ff92dabb4ea21a36bd8; siderita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:8a6b3937fab7d0c15a0282d5b7f615228728b5aeb108384b512a7902d8dd8727, verification_fingerprint sha256:e02a1be01fe5d93266c79b5dec8b7c04feca4506af5391b8e026883f80eb6621; hematita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:ad19016946defacbdeed4c6a0211bc9ba50db86bef7bbb0b0264cbd69d1de365, verification_fingerprint sha256:341014471574b56a53309f6b2ef2a5dc7007df6351be209d892e764bcc8e9055; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:0582dd41c2c219bb58e9d7e1013c2dd9ac5e95c2466315168b66e47caef5c495, verification_fingerprint sha256:8db6dff0e1c491492da60a727abb9ccba54003d79ceab9c19876b20b3df055d4
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh
