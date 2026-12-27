# Aligned marks and Updates card (COH-5)

Preview: `etiquetas-preview` (option A), approved by the author on 2026-12-27. Small unit, one session, Sonnet.

## Rule

A badge in a list row starts at the same x on every row of its list.

| Chunk | Change |
|---|---|
| A1 | `celestina-app-pieces`: `MARK_COLUMN` share and `mark_column(words) -> View` (words take a fixed share of the row, so what follows lines up); test laid out with two title lengths. Rule added to `AGENTS.md` "Layout rules". |
| A2 | Malaquita Updates: group rows in a grid `[Auto, Auto, Share(1)]`; summary card blocks `spacing.md` apart with a rule between state, reboot and notes. Malaquita leftovers: chip and size in fixed columns. Turmalina and Pirita «Propio» rows and Barita block rules: `mark_column`. Barita watched folders: room of the × kept on rows without it. |

## Change after review

At 480 px a fixed share does not fit beside wide controls: «Propio» goes under the title (approved by the author on 2026-12-27), `mark_column` is not built, and block rules take a width from the card.

## Checks

`cargo check -p`, tests of each touched module, then `session-checks.py suite` once.
