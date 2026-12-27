# Berilo: the icon column's frame, adjustable — design

Date 2026-12-27. Unit BER-17, stacked on BER-16. Changes "The icon column's frame and the loading
line" of [what a page expects](2026-12-26-berilo-web-behaviour-design.md).

**Approved preview (2026-12-27):**
`/home/toni/CODIGO/previews/2026-12-27-berilo-barra-grosor/index.html` (`build.py`). The author
approved it with its defaults: thin bar, line-and-icon separators, `Soft` roundness being theirs.

## Why

The author: the top bar is too thick and only code can change it; the space selector has no hover;
hover sizes and corners do not match each other or the window; the order should be theirs; the column
should say what each block is. Everything possible is to be adjustable.

## Rules (icon column mode only unless said)

| Item | Rule |
|---|---|
| Thickness | Ajustes > Apariencia > `"Grosor de la barra"`: `"Fina"` 48 (default), `"Media"` 56, `"Ancha"` 64. The column is as wide as the bar is tall |
| Element size | One hover plate size for bar and column: 36, 40, 44 for those three. The address field has the same height; the key and shield inside it stay 28 |
| Inset | (thickness - element) / 2, at both ends of the bar and above the column |
| Radius | min(element / 2, max(3, window radius - inset)), from the theme's window radius, so it follows Cuprita's roundness. Hover plates, address field and frame curve use it |
| Hover | Every element, `"pestaña nueva"`, the profile and the space selector included: the same wash and fade as the suite's icon buttons |
| Order | `"Orden de las barras"` > `"Editar…"`: a sheet with up and down buttons for the bar (space, back, forward, reload, home, address, downloads, settings) and for the column (profile, pinned, tabs, new tab). Screen-share stop stays beside the address |
| Separators | Between column blocks, none before the first nor before new tab: a line with the block's icon (`folder`, `pin`, `app-window`) |

Defect found on the way, fixed here: `Ui::pointer` returns early for `k_header()` and never records
its hover (`berilo/src/ui/mod.rs`), in the titled sidebar's header too.

## Approaches

| Question | Options | Picked |
|---|---|---|
| Thickness | three presets; typed px | presets: each has a matching element size |
| Order | sheet with up/down; drag in the bar | sheet: keyboard works, less code |
| Separators | line with icon; text caption; line | line with icon: a caption does not fit 48 px |

**Out:** hiding items; ordering or captions in the titled sidebar.
