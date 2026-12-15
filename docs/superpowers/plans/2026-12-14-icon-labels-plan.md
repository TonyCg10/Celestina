# Icon Labels Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** every icon-only control of the suite's Rust app windows shows its name under it after the pointer rests or the keyboard arrives, and Cuprita and Hematita carry those names, in one delivery.

**Architecture:** `celestina-ui` gains a node label (accessible name and label text) and a hover-only mode for switched-off controls. `celestina-app` gains `controls::Label`, makes it a required argument of `icon_button` and `icon_toggle`, adds `icon_switch` (Hematita's local `toggle` lifted), and its window host shows one label per window as an `xdg_popup` without a grab, in the menu's glass. Cuprita and Hematita pass their labels from `copy.rs`; the shell passes names it never draws.

**Tech Stack:** Rust (toolchain pinned by `celestina/rust-toolchain.toml`), `celestina-ui` (`View`, `Interaction`, hit test), `celestina-app` (`host.rs`, `menu.rs`, `controls`), `celestina-wayland` (`xdg_popup`, positioner), `cuprita/`, `hematita/`.

**Spec:** [`docs/superpowers/specs/2026-12-14-icon-labels-design.md`](../specs/2026-12-14-icon-labels-design.md) (approved 2026-12-14). Look reference: variant A of the preview approved 2026-12-14, screenshots in [`docs/evidence/2026-12-14-icon-labels-preview/`](../../evidence/2026-12-14-icon-labels-preview/).

**Before:** nothing. **After:** the Selenita in Rust plan (`2026-12-14-selenita-rust-plan.md`) starts once this delivery has landed; its windows use `Label` and `icon_switch` from the start.

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One delivery, one session, one worktree: `scripts/worktree.sh open suite LBL-1` run inside the repo; never edit the canonical checkout. Run `python3 scripts/agent-context.py PATH` and `code-map PATH` before touching an area, then `rg`.
- Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `LBL-1`, prefix `suite:`, born `active`, linking its evidence `docs/evidence/2026-12-DD-lbl-1.md`. Commit subjects start `suite-maintenance:`. The landing is the author's: `python3 scripts/land-unit.py unit/suite/LBL-1 --kind maintenance`; the session never lands or pushes.
- Deliveries rule (root `AGENTS.md`, "Compile rules"): a chunk is a commit checked only with `cargo check -p <crate>` and `cargo test -p <crate> <filter>`. Battery, smoke, nest screenshots, `/simplify`, review and landing happen once, with every chunk done. `CARGO_BUILD_JOBS=3`; at most two sessions compiling; one smoke at a time; measure and hand over only with load under 8.
- No new `unsafe`. No production `unwrap`, `expect`, `panic!`; no `#[allow]`. Every new source file starts with a header comment. Product copy only in `cuprita/src/copy.rs` and `hematita/src/copy.rs` (head `language-contract: product-copy`); the toolkit holds no product words.
- No token change. `LABEL_DELAY` 500 ms, `LABEL_GRACE` 300 ms, `LABEL_GAP` 6, `LABEL_HEIGHT` 26, `LABEL_MAX_WIDTH` 320 are named constants in the toolkit, each marked "token candidate".
- Never run `celestina`, `cuprita`, `hematita`, the gallery or any app (even `--help`) against the real session. Nests only through `scripts/nest-run.sh` / `celestina/scripts/dev-session.sh --own-bus`.
- Subagent prompts start with "Responde en modo caveman: frases cortas, sin relleno"; they say what they did not do or could not verify; they run only `cargo check` and filtered tests. Do not set `effort` on subagents.

## Review Focus

- A switched-off icon button: hover shows the label with its reason; a click does nothing, Tab skips it, Enter cannot reach it (`celestina-ui` test `a_hover_only_node_takes_hover_and_nothing_else`).
- Sweeping the pointer along Hematita's storage toolbar (eight icons): one popup surface is created, reused for each label, and destroyed when the pointer leaves the toolbar; no flicker (host test `a_sweep_reuses_one_label_surface`; nest recording).
- The label never takes the pointer: a click where the label is drawn reaches the control under it (`the_label_has_an_empty_input_region`).
- The shell: its three callers compile with names, the shell shows no label, and its input tests still pass (`session-checks.py celestina`, smoke `--only launcher,appwindow`).

## Delivery → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| LBL-1 · icon labels in the toolkit, Cuprita and Hematita | LBL-1.1 node label and hover-only; LBL-1.2 `Label`, required arguments, `icon_switch`, callers named; LBL-1.3 the label popup in the host; LBL-1.4 Cuprita's labels; LBL-1.5 Hematita's labels; LBL-1.6 `DESIGN.md` row and gallery | 1 |

One delivery, because LBL-1.2 changes signatures that Cuprita, Hematita and the shell call: the toolkit cannot land without its callers. Total landings: 1.

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| LBL-1.1 | Sonnet 5.5 | high | shell input path (hit test) |
| LBL-1.2 | Sonnet 5.5 | medium | signature change with the compiler as the checklist |
| LBL-1.3 | Opus 5.5 | medium | a new popup lifecycle on Wayland, timing, reuse |
| LBL-1.4 | Sonnet 5.5 | medium | copy and call sites |
| LBL-1.5 | Sonnet 5.5 | medium | copy and call sites, the helper's removal |
| LBL-1.6 | Sonnet 5.5 | medium | docs and a gallery section |
| LBL-1.R | Opus 5.5 (if the session ran in Sonnet) | high | `/code-review` |

The session runs in Opus 5.5 (LBL-1.3 is the hard chunk); chunks LBL-1.1, 1.2, 1.4, 1.5, 1.6 go to Sonnet subagents. The estimate is heuristic: raise the reasoning before the model; the evidence records model, reasoning, rounds and defects.

---

## Chunk LBL-1.1: node label and hover-only

**Files:** Modify `celestina/crates/celestina-ui/src/view.rs` (a node's `label: Option<LabelText>`), the hit test and interaction (`rg -n 'fn interactive|fn focusable|hovered' celestina/crates/celestina-ui/src`), their tests.

**Interfaces (produced):** `View::label(self, text: impl Into<LabelText>) -> View`; `View::hover_only(self) -> View` (the node answers hover; never press, focus or activation); the interaction reports the hovered node's key whether it is interactive or hover-only; `Tree::label_of(key) -> Option<&LabelText>` for the host.

- [ ] **Step 1: Failing tests:** `a_hover_only_node_takes_hover_and_nothing_else`, `tab_skips_a_hover_only_node`, `a_label_is_kept_on_the_laid_out_node`, `an_interactive_node_inside_a_hover_only_one_still_takes_presses`.
- [ ] **Step 2:** Implement; every exhaustive `match` the compiler names is updated with an explicit arm.
- [ ] **Step 3:** `cargo check -p celestina-ui`, `cargo test -p celestina-ui hover`, `cargo check -p celestina`. Commit `suite-maintenance: Let a node carry a label and answer hover while disabled`.

## Chunk LBL-1.2: `Label`, required arguments, `icon_switch`

**Files:** Create `celestina/crates/celestina-app/src/controls/label.rs`, `controls/switch.rs` and `switch/tests.rs`. Modify `controls/{mod.rs,button.rs,toggle.rs}` and their tests, `examples/gallery.rs`, the shell's three callers (`celestina/src/island/pages/rows.rs`, `celestina/src/island/view.rs`, `celestina/src/storage/view.rs`), every call in `cuprita/src` and `hematita/src` (with a placeholder name from `copy.rs` until LBL-1.4 and 1.5 write the words).

**Interfaces (produced, in `celestina_app::controls`):**
- `struct Label` with `Label::new(name: &'static str)`, `Label::owned(name: String)`, `.key(k: &'static str)`, `.off_because(why: &'static str)`; `fn text(&self, enabled: bool) -> String` joins name, reason (only when disabled) and key with `" · "`.
- `icon_button(key: Key, icon: &'static str, label: Label, enabled: bool, cx: &ViewCx<'_>) -> View`: disabled → `hover_only()`; always `.label(...)`.
- `icon_toggle(key: Key, glyph: ToggleGlyph, label: Label, on: bool, enabled: bool, cx: &ViewCx<'_>) -> View`.
- `icon_switch(key: Key, icon: &'static str, label: Label, on: bool, enabled: bool, cx: &ViewCx<'_>) -> View`: 32 px circle, `Plate::Piece`; on → fill `SurfaceSelected`, icon `AccentLink`; off → icon `TextLo`; disabled → `opacity::DISABLED`, hover-only.

- [ ] **Step 1: Failing tests:** `label_text_joins_name_reason_and_key`, `the_reason_shows_only_while_disabled`, `a_disabled_icon_button_is_hover_only`, `icon_switch_on_draws_the_selected_plate_and_accent_icon`, `icon_switch_off_draws_the_low_icon`, `icon_switch_activates_from_the_keyboard`.
- [ ] **Step 2:** Implement; move Hematita's `services::toggle` body into `icon_switch` and delete it (its `storage/view.rs` import goes too).
- [ ] **Step 3:** `cargo check -p celestina-app -p celestina`, `cargo check --manifest-path cuprita/Cargo.toml`, `cargo check --manifest-path hematita/Cargo.toml`, `cargo test -p celestina-app label switch`. Commit `suite-maintenance: Require a label on every icon control and add the icon switch`.

## Chunk LBL-1.3: the label popup

**Files:** Create `celestina/crates/celestina-app/src/label_popup.rs` and `label_popup/tests.rs`. Modify `host.rs` (watch hover and focus, own the popup), `menu.rs` (share its glass material function, do not copy it), `lib.rs`; `celestina/crates/celestina-wayland/src/popup.rs` (a popup spec without a grab: today `open_popup` grabs whenever it has a seat and a serial; the label's popup sets an empty input region with `set_input_region(&[])`; `reposition` already exists, use it for the sweep).

**Interfaces (produced):** none public beyond the behaviour; constants `LABEL_DELAY`, `LABEL_GRACE`, `LABEL_GAP`, `LABEL_HEIGHT`, `LABEL_MAX_WIDTH` (token candidates).

**Behaviour (spec §5.3, §5.4):** pointer rest 500 ms → show; within 300 ms of the last hide → show at once; keyboard focus move → show at once; hide at once on leave, press, a non-focus key, scroll, focus loss, menu or modal; one popup per window, reused across a sweep; empty input region; fade `motion.fast` with a 2 px settle, none under reduced motion; positioner anchored on the control's rect grown by `LABEL_GAP` above and below, gravity bottom, offset 0, the menu's flip and slide; level 3 glass, `glassTintStrong` when the compositor cannot blur.

- [ ] **Step 1: Failing tests** (host bench with a fake clock): `the_label_waits_500_ms_of_rest`, `a_sweep_within_300_ms_shows_the_next_at_once`, `a_keyboard_focus_move_shows_the_label_at_once`, `a_press_hides_the_label`, `scrolling_hides_the_label`, `an_open_menu_hides_and_blocks_the_label`, `a_sweep_reuses_one_label_surface`, `the_label_has_an_empty_input_region`, `reduced_motion_shows_the_label_whole`, `a_long_name_is_elided_at_320`.
- [ ] **Step 2:** Implement; the popup is created without a grab.
- [ ] **Step 3:** `cargo check -p celestina-app`, `cargo test -p celestina-app label`. Commit `suite-maintenance: Show an icon control's label in a glass popup under it`.

## Chunk LBL-1.4: Cuprita's labels

**Files:** Modify `cuprita/src/copy.rs` (a `labels` module), `cuprita/src/network/view.rs`, `cuprita/src/bluetooth/view.rs`, `cuprita/src/nav.rs` (rail items), tests beside them.

- [ ] **Step 1:** Write the copy of the table "Labels of Cuprita and Hematita" below; pass it at each call; the rail's items carry their section titles.
- [ ] **Step 2: Tests:** `every_icon_control_of_cuprita_has_a_label` (walk the built views of each screen with the fake backend; any node with an icon and no text must have a label), `the_wifi_switch_says_why_it_is_off_in_airplane_mode`.
- [ ] **Step 3:** `cargo check --manifest-path cuprita/Cargo.toml`, `cargo test --manifest-path cuprita/Cargo.toml label`. Commit `suite-maintenance: Name Cuprita's icon controls`.

## Chunk LBL-1.5: Hematita's labels

**Files:** Modify `hematita/src/copy.rs` (a `labels` module), `hematita/src/{performance/mod.rs,processes/table.rs,services/mod.rs,storage/view.rs,storage/analysis.rs,storage/browse.rs,nav.rs}`, tests beside them.

- [ ] **Step 1:** Write the copy of the table below; `toggle`/`filter` calls become `icon_switch`; the rail's items carry their section titles.
- [ ] **Step 2: Tests:** `every_icon_control_of_hematita_has_a_label` (same walk, each section with `HEMATITA_FAKE` data), `terminate_and_kill_say_why_they_are_off`.
- [ ] **Step 3:** `cargo check --manifest-path hematita/Cargo.toml`, `cargo test --manifest-path hematita/Cargo.toml label`. Commit `suite-maintenance: Name Hematita's icon controls`.

## Chunk LBL-1.6: the design language and the gallery

**Files:** Modify `celestina-style/DESIGN.md` §6.2 (the `Tooltip` row becomes `Label`: the accepted specification of spec §5, in the style's English), `celestina/crates/celestina-app/examples/gallery.rs` (a section with an enabled, a disabled-with-reason and a keyed icon button, and an `icon_switch` pair).

- [ ] **Step 1:** Rewrite the row; `stop-slop` on it.
- [ ] **Step 2:** Gallery section; `cargo check -p celestina-app --examples`. Commit `suite-maintenance: Accept icon labels in the design language`.

## The delivery, once every chunk is done

- [ ] **Step 1:** `cargo fmt`; `python3 scripts/session-checks.py celestina`, `... cuprita`, `... hematita` (run 1; again only after a fix from them or the review).
- [ ] **Step 2:** Smoke, one at a time, private build: `--only launcher,appwindow` (shell input), then `--only cuprita`, then `--only hematita`.
- [ ] **Step 3: Nest screenshots** (scale 1 and 1.5): Hematita Procesos with the pointer on the switched-off `"Matar el proceso"`, Servicios with `"Reiniciar"` reached by Tab, Cuprita Bluetooth on `"Desconectar"`, the gallery section; and a short recording of a sweep along Hematita's storage toolbar. Each beside the preview's matching board.
- [ ] **Step 4:** `/simplify` on the code in the session (no subagents); `stop-slop` on `DESIGN.md` and the evidence.
- [ ] **Step 5:** Final review `LBL-1.R` with `/code-review`, a model other than the implementer, high reasoning. Rounds: 2 (the second rereads the fixes only).
- [ ] **Step 6:** Evidence `docs/evidence/2026-12-DD-lbl-1.md` (model and reasoning per chunk, rounds, defects, last `run N`, what stays unseen: the real session and Orca); `VALIDATION.md` row `VAL-LBL-1` for the author (hover, sweep, keyboard, a switched-off control, in Cuprita and Hematita installed). Hand the author the landing command; the tier is critical (shell input path).

## Labels of Cuprita and Hematita

Starting copy; the review reads it on screen. `"why"` is the reason shown while the control is off.

| App · place | Icon | Label | Why (when off) |
|---|---|---|---|
| Cuprita · Red, Wi-Fi switch | Wi-Fi | `"Apagar Wi-Fi"` / `"Encender Wi-Fi"` | `"modo avión activado"` |
| Cuprita · Red, network row | link / unlink | `"Conectar"` / `"Desconectar"` | `"red WEP, no admitida"` |
| Cuprita · Red, known Wi-Fi | user-trash | `"Olvidar la red"` | |
| Cuprita · Bluetooth switch | Bluetooth | `"Apagar Bluetooth"` / `"Encender Bluetooth"` | |
| Cuprita · Bluetooth, device | plus / link / unlink | `"Emparejar"` / `"Conectar"` / `"Desconectar"` | `"espera a que termine"` |
| Cuprita · Bluetooth, paired device | chevron-down | `"Más opciones"` | |
| Hematita · Rendimiento, CPU | view-grid / gauge | `"Ver los núcleos"` / `"Ver el total"` | |
| Hematita · Procesos | circle-stop / x | `"Terminar el proceso"` / `"Matar el proceso"` | `"elige uno en la lista"` |
| Hematita · Servicios, filters | monitor / app-window / view-list | `"Servicios del sistema"` / `"Servicios de usuario"` / `"Solo servicios"` | |
| Hematita · Servicios, actions | media-play / circle-stop / view-refresh | `"Arrancar"` / `"Detener"` / `"Reiniciar"` | `"elige un servicio"` |
| Hematita · Almacenamiento, filters | copy / folder / info | `"Duplicados"` / `"Carpetas vacías"` / `"Detalles"` | |
| Hematita · Almacenamiento, actions | gauge / view-refresh | `"Analizar el uso"` / `"Analizar de nuevo"` | `"espera a que termine"` |
| Hematita · Almacenamiento, actions | folder-open / user-trash / x | `"Abrir"` / `"Mover a la papelera"` / `"Borrar para siempre"` | `"marca algo primero"` |
| Hematita · Almacenamiento, running action | x | `"Cancelar"` | |
| Hematita · Almacenamiento, bar | view-refresh | `"Recargar"` | |
| Hematita · Almacenamiento, crumbs | hard-drive | `"Raíz"` | |
| Hematita · Almacenamiento, duplicates group | check / files | `"Comprobar el grupo"` / `"Marcar todos menos uno"` | `"espera a que termine"` |
| Both · side list rail (under 720 px) | section icon | the section's title | |

## Self-review (done)

Spec coverage: §5.1 → table and LBL-1.2 `Label::text`; §5.2 → LBL-1.1, 1.2; §5.3, §5.4 → LBL-1.3; §5.5 → LBL-1.4, 1.5; §3 `DESIGN.md` → LBL-1.6. Every test named in Review Focus appears in a chunk.
