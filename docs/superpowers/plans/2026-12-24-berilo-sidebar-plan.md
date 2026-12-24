# Berilo resizable sidebar and icon column (BER-2)

**Goal:** the sidebar's width follows a drag (240–420 px), a 64 px icon column sits between the
full sidebar and compact mode, and the address row's buttons always fit inside the field.

**Approved preview:** `/home/toni/CODIGO/previews/2026-12-24-berilo-barra/index.html` (v2,
approved by the author on 2026-12-24: variant 2C with the behaviour of its section 2; 2A and 2B
dropped). It is the reference for the implementation and the final review. Its build sources sit
beside it (`scenes.js`, `extra.css`, `page.html`, `build.py`).

**Origin:** the author's first use of Berilo after BER-1: the shield button drew outside the
address field over the sidebar's edge, and the sidebar could not be resized.

## Decisions

| # | Decision |
|---|---|
| D1 | Three modes: `Full` (width 240–420 px, default 276), `Rail` (64 px), `Compact` (hidden, edge overlay as today). |
| D2 | Full → Rail: drag the full sidebar's handle more than 60 px below 240; the sidebar dims at 35 % past that point; releasing switches. Width stays at 240 while past it. |
| D3 | Rail → Full: drag the rail's handle out more than 40 px and release; the width is the last full width. Rail → Compact: drag it in more than 24 px and release. |
| D4 | Compact overlay: the full sidebar at the last full width, with its own handle; dragging it out more than 40 px pins `Full`. |
| D5 | Ctrl+Alt+S: from `Full` or `Rail` to `Compact`, and from `Compact` back to the mode it left. |
| D6 | Double click on the full sidebar's handle: width 276. |
| D7 | Mode, last non-compact mode and width are saved per window in the session file and kept per profile in `ProfileState`, like the mode today. |
| D8 | Handle: an 8 px band between the sidebar and the page plate, the full height, cursor `EwResize`; a 2×40 px pill at 55 % white on hover, 85 % while dragging. No keyboard drag; Ctrl+Alt+S is the keyboard path. Mode changes animate 250 ms with the standard curve; reduced motion switches at once. |
| D9 | Rail contents, top to bottom: profile dot (opens the profile menu), Back, Reload (Forward only by Alt+→), the address button (44×40, the site's lead glyph: lock, warning or search, with the blocker count), pins 44×40, a divider, tabs 44×36, "+", then the active space chip, Downloads with its ring, Settings. |
| D10 | Rail tab: hover shows its title in a label to the right and a 18 px × at the top-right corner; middle click closes. Audio, asleep, loading and unresponsive show as a 14 px corner badge, dim favicon or spinner, as in preview 2E. Overflow scrolls with a fade at the bottom. |
| D11 | Rail address: the button or Ctrl+L opens the address field as a floating card, 520 px wide, beside the column (x = 72, under the profile row), text selected, with suggestions, key and shield; Esc or a click outside closes it. |
| D12 | Rail space chip opens the existing spaces list popover (preview 1F), anchored beside the chip. |
| D13 | Address row fix: the text's width is the field's inner width minus the lead glyph, the trailing buttons that show (share stop, key, shield) and the gaps, so the buttons never leave the field at any width. |

## Cause of the overlap (D13)

`berilo/src/ui/address.rs` gives the placeholder line `SIDEBAR_INNER - 24.0` and the settings
title `SIDEBAR_INNER - 120.0`, ignoring the 28 px key and shield buttons that follow; the row
overflows the 264 px field and the shield draws past it.

## Files

| File | Change |
|---|---|
| `celestina-rs/crates/berilo-core/src/session.rs` | `SidebarMode::Rail`; `Window.sidebar_width: Option<u16>` and `Window.sidebar_back: Option<SidebarMode>` (serde default, skip if none); width clamped to 240–420 on read; tests. |
| `berilo/src/ui/mod.rs` | `SIDEBAR_WIDTH` becomes `DEFAULT_WIDTH`; `Ui::sidebar_width()`, `inner_width()`; drag state; `toggle_compact` per D5; `page_pointer` uses the live width. |
| `berilo/src/ui/sidebar.rs`, `tabs.rs`, `address.rs`, `sheets.rs`, `panels.rs`, `suggestions.rs`, `compact.rs`, `window.rs` | every `SIDEBAR_WIDTH` / `SIDEBAR_INNER` use takes the live width; D13 in `address.rs`. |
| `berilo/src/ui/resize.rs` (new) | the handle view, the drag state machine (D2–D6), its thresholds. |
| `berilo/src/ui/rail.rs` (new) | the column (D9, D10, D12) and the floating address placement (D11). |
| `berilo/src/ui/profile_menu.rs` | `ProfileState` keeps width and back mode. |
| `berilo/src/window.rs` | `keep_session` restores width and modes; session write includes them; `pub use` updated. |
| `berilo/src/ui/tests.rs` | tests below. |
| `celestina/crates/celestina-app-kit/src/label.rs`, `celestina/crates/celestina-app/src/label_popup.rs` | `Label::beside()`: the label to the right of the control, vertically centred, same gap and delay; `placement` takes the side. |
| `docs/superpowers/specs/2026-12-14-icon-labels-design.md` | §5.3: one line for the beside placement. |
| `berilo/VALIDATION.md` | rows `VAL-BER-2-1`… for what only the screen shows (D8 feel, rail labels, animation). |

## Deliveries → chunks

One delivery, one landing: BER-2.

| Chunk | Content |
|---|---|
| BER-2.1 | Core session fields and their tests; live width through every user; D13 with its test. |
| BER-2.2 | Handle and drag machine (D2–D8), persistence (D7), shortcut (D5). |
| BER-2.3 | `Label::beside()` in the toolkit. |
| BER-2.4 | The rail (D9–D12). |
| BER-2.R | Final review against the preview. |

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| BER-2.1 | Sonnet 5.5 | medium | mechanical threading of a value plus one layout fix |
| BER-2.2 | Sonnet 5.5 | medium | small state machine with clear thresholds |
| BER-2.3 | Sonnet 5.5 | medium | one placement variant in shared code |
| BER-2.4 | Sonnet 5.5 | medium | new view assembled from existing pieces |
| BER-2.R | Opus 5.5 | high | differs from the implementer; checks against the preview |

## Tests (each fails without its change)

- The address row's shield, key and share buttons lie inside the field's rect at 240, 276 and 420 px, with the placeholder, a long host and the settings title (D13; the defect test).
- Session: `Rail`, width and back mode round-trip; a width outside 240–420 clamps; an old file without the fields reads as `Full`, 276.
- Drag machine: each threshold of D2–D4 just below and just past; double click → 276 (D6); width clamped while dragging.
- Ctrl+Alt+S from `Rail` → `Compact` → `Rail` (D5).
- Rail layout: the page plate starts at 64 + 8; every rail tile is 44 px wide; hovering a tab asks for a beside label and shows the ×; middle click closes.
- Floating address: Ctrl+L in `Rail` opens it at x = 72, 520 wide; Esc closes it.
- `Label::beside()` placement: right of the anchor, centred.

## Commands

- While working: `cd berilo && cargo check -p berilo` and `cargo test -p berilo <filter>`; `cd celestina-rs && cargo test -p berilo-core session`; `cd celestina && cargo test -p celestina-app label_popup` and `-p celestina-app-kit label`.
- Once per delivery: `cargo fmt -p <pkgs>` from `berilo/`, then `python3 scripts/session-checks.py berilo` and `python3 scripts/session-checks.py celestina` (the toolkit change).
- Guards before the landing: `bash scripts/check-architecture-contract.sh`.
- Landing (the author runs it): `python3 scripts/land-unit.py unit/suite/BER-2 --kind maintenance --summary "..."`.

## Constraints

- Spanish copy only in `berilo/src/copy.rs`; new strings: the rail's labels reuse the existing ones (`ATRAS`, `RECARGAR`, ...); add only what is missing.
- Berilo is at about 18 700 of the 20 000-line crate cap. If the change goes past it, move `ui/settings` into a nested package as BER-1 did for `blocker` and the others.
- No smoke and no nest; the evidence says what stays unseen on screen.
- Measures come from the preview; any new measure is a "token candidate" constant in `ui/mod.rs`, as today.
