# Arranging the pieces of the shell's menus: design

**Approved by the author, 2026-12-31**, on an interactive preview outside the repository: `CODIGO/previews/2026-12-31-organizar-menus/index.html` (source `plantilla.html`). It is the reference for sizes, motion and copy.

**Why:** the menus are loose glass pieces since `CEL-D-056`. A person puts what they use most where they want it, sizes each piece by its kind, and hides the rest.

**Delivery:** its own unit and landing, after `CEL-D-056`. The chunk plan is written once that unit's sheet modules settle; it needs their final names.

## Editing

- In the menu itself. Enter: press and hold a button or a gap for 450 ms, or right click and choose `"Organizar este menú"`. A hold on a level only moves the level. A press on a gap still closes the menu: the hold decides before the release.
- While editing, pieces do nothing but be arranged. Each shows a dashed outline; the chosen one a blue ring, its size list and a corner handle.
- **Move:** drag. Of every place the piece could take in the order, it takes the one nearest the pointer; the others slide aside. A new place must be 10 px nearer than the current one, so pieces do not flicker.
- **Size:** both ways, approved together. The list names the kind's sizes; the corner handle snaps to the nearest of them.
- **Hide:** the piece's cross, or drop it on the tray at the menu's foot. A press on a tray chip brings it back at the end.
- **Leave:** `"Listo"`, Escape, or closing the menu. Each change is saved as it is made. `"Restablecer"` restores this menu's own arrangement.
- **Keyboard:** Tab chooses, arrows move along the order, `+` and `-` size, Delete hides, Escape leaves. Each change is announced by the piece's accessible name.
- Reduced motion: pieces jump to their place.

## Layout

- 12 columns over the menu's width, 8 px gaps, rows of 16 px plus the gap (two rows are 40 px, four 88, eight 184).
- An arrangement is an **order**, not coordinates. Each piece, in order, takes the first free place where it fits, from the top left. So no pieces overlap and any menu width works.
- A half-width piece with nobody beside it takes the whole width.
- One arrangement per page. A page that opens both from the bar and in the Island uses the same one at each width.
- The menu's height follows. When it passes the output's room, the body scrolls as today.

## Kinds and sizes (columns x rows; the first in bold is the default)

| Kind | Sizes |
|---|---|
| Level (volume, microphone, brightness) | **vertical 3x8**, tall 3x10, half 6x2, wide 12x2 |
| Device choice (output, input) | **half 6x4**, compact 6x2 without its label, wide 12x4 |
| List (networks, devices, applications, notices) | 12 wide; the person sets the visible rows, the rest scrolls |
| Button | bubble 2x2, half 6x2, wide 12x2 with its second line; the default is today's |
| Calendar | **month 8x10**, week 8x5, large month 12x12 |
| Hour | **normal 4x5**, small 4x4, wide 12x4 |
| Weather | **normal 4x5**, small 4x4, wide 12x5 with the forecast |
| Meter (processor, memory, temperature) | to be drawn in the plan's first chunk and shown to the author |

- A list moves as one block. Its rows keep the order their data gives them.
- The defaults must draw each menu as `CEL-D-056` leaves it, pixel for pixel. With the 12-column grid that needs care: a level is 68 px today and 75 in the grid. The default arrangement keeps today's layout; the grid starts with the person's first change.

## Never hidden, never moved

- Not hidden: the piece a menu exists for (the output's level, the connected networks, the power button of the session menu). Pieces that ask something or report a failure cannot be arranged at all.
- Not moved: the subtitle, the Island's tabs. The subtitle's buttons change order among themselves.
- Out of scope: the launcher, tray menus (another program draws them), toasts, polkit, keyring and other prompts, the lock screen.

## Storage

- `shell.json`, new key `menus`: `{"<page>": {"order": [..], "size": {"<piece>": "<size>"}, "hidden": [..]}}`, with stable piece and size names. No `menus` key means the defaults.
- Written through the shell's settings writer, as `bar.tray_hidden` is.
- Hostile input: unknown pages, pieces and sizes are ignored on reading and kept on writing; lists are bounded; duplicates keep the first. A hidden piece that may not hide shows. A piece a newer version adds appears in its default place.

## Tests

Layout as a pure function: no overlap and no lost piece over random orders and sizes, the stretch rule, stable result. Reading and writing `menus` with bad input. Editing: hold against press, drag to a new order, both size controls, hide and restore, reset, keyboard, leaving saves. Every kind passes the fit check at each size.
