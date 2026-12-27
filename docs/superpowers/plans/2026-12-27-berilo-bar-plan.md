# Plan: BER-17, the adjustable frame

Design: [2026-12-27-berilo-bar-design](../specs/2026-12-27-berilo-bar-design.md). One delivery, one
landing. Branch `unit/suite/BER-17` (stacked on `unit/suite/BER-16`; if BER-16 has landed, land this
on main as usual). Sensitive: none expected (no engine, guard or dark change).

## Constraint

`berilo` is at 20000 of 20000 lines (`python3 scripts/check-crate-size.py`). Chunk C1 comes first.

## Chunks

| Chunk | Work | Files | Proof |
|---|---|---|---|
| C1 | Free >= 800 lines: move self-contained code and its tests to a package (`berilo-web`, or a new `berilo-frame` that C3-C5 use). Look first at `src/ui/{import,favicons}.rs`, `src/window/data.rs` and pure geometry in `src/ui/rail.rs` | `berilo/` | `cargo check -p berilo`, moved tests pass, size guard |
| C2 | Test-first: pointer Enter/Leave on `k_header()` sets and clears `Ui::hover` | `src/ui/mod.rs` | filtered `ui::` tests |
| C3 | Settings `BarThickness` (48/56/64) with copy; geometry (element, inset, radius) as a pure function with tests; `rail.rs`, `address.rs` (framed field only), `window.rs`, `sheets.rs`, `panels.rs` read it instead of `RAIL_WIDTH`, `BAR_HEIGHT`, `FRAME_CURVE`, `TAB_RADIUS`, `ADDRESS_HEIGHT` in rail mode | `berilo/settings`, `berilo/copy`, `src/ui/` | geometry tests; UI tests |
| C4 | Same hover plate on every element; column separators | `src/ui/rail.rs` | UI tests |
| C5 | Order: two lists in `ajustes.toml` (unknown or missing items fall back to the default order), an order sheet in `berilo-settings-ui`, bar and column built from them; `address_span` follows the order | `berilo/settings`, `berilo/settings-ui`, `berilo/copy`, `src/ui/` | round-trip, fallback and span tests |

Then: ledger row in `docs/plans/active/2026-11-25-cel-tracks-docs.md`, `VAL-BER-17-*`, `STATUS.md`,
`session-checks.py berilo`, `/simplify`, evidence, final review, landing command.

## Models (estimate; needs the author's yes)

| Chunk | Model | Effort | Why |
|---|---|---|---|
| C1, C2, C4 | Sonnet 5.6 | medium | moves and local changes under tests |
| C3, C5 | Sonnet 5.6 | medium | layout arithmetic with tests |
| Final review | Opus 5.6 | high | not the implementer |
