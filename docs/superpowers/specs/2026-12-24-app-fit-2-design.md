# App fit 2: resizing, grids, corners and Pirita's pages — design

- **Date:** 2026-12-24
- **Unit:** `FIT-2` (one delivery, one landing)
- **Look reference:** the preview the author approved on 2026-12-24 with variants 2A and 3A, sections 1, 4 and 5 as shown, and the minimum and maximum cell widths of its section 2 table. Record and screenshots: [`docs/evidence/2026-12-24-app-fit-2-preview.md`](../../evidence/2026-12-24-app-fit-2-preview.md).
- **Follows:** `FIT-1` ([design](2026-12-24-app-fit-design.md)), on `main` since `d9439abb`.

## Intent

The author used the suite after FIT-1 and found five faults. A segmented control's plate lags while the window is resized. Grid cards keep their size and leave the rest of the row empty. A large window corner radius covers what sits in the corner. Pirita's pages are centred. Berilo's dialogs spill out of their card. Each one is a class that can come back in any app, so each fix goes into the shared piece. A layout test then checks every page of every app at several sizes and radii, as `verification.md` "Defects" asks. The test also covers PIR-3's 0 px scroll area.

## Goals

1. A size change never starts a slide; a choice still slides (section 1).
2. Grid cells grow with the window and fill the row, between a minimum and a maximum per grid (2A).
3. The ends of the top bar and the bottom bar keep clear of the window's corner arc at every radius (3A), and no page is wider than its window.
4. Pirita's Runners, Components and program pages start at the bar title's line (1B, 6A); `"Añadir origen"` moves into its card.
5. A dialog's content never passes its card; Berilo's three dialogs ask for their size.
6. One layout check over every page and dialog of every app, at 720, 1280, 1920 and 2560 wide and radii 0, 32 and 48.

## Non-goals

- No change to the shell (`celestina/src`), lock, greeter, polkit or keyring. The slide rule lives in `celestina-ui`, which the shell uses too: a shell surface also stops sliding on a size change, and nothing else changes for it.
- No new grid look: the cells keep their content, only their size changes.
- PIR-4's console mode, pad glyphs, covers and footer ellipsis (its own delivery, after this one).

## Anti-goals

- A `.still()` per node to hide a slide. Cuprita's four go.
- A grid with its own column arithmetic beside `GridLayout`.
- A margin that grows for the whole window with the radius (3C, rejected).

## Design

### D1 · Slides on a size change (`celestina-ui/src/layout.rs`)

Today `start_slides` slides a node by how far it moved relative to its parent. On a resize the parent widens and its children move inside it, so they slide.

New rule: a layout pass is a **resize pass** when the size it lays out in differs from the previous pass's. In a resize pass, every move jumps. In any pass, a node whose parent's **width** changed jumps on both axes. A `slides()` node handed to a new parent (a segmented choice) still slides from where it was drawn. Height changes alone keep sliding, because expanding a section changes height, not width. `Tree` keeps the last available size and the previous rect width of each parent for this. The existing test `a_resize_without_apply_does_not_slide` stays.

As built (FIT-2): the parent rule is narrower than "its width changed", because the shell's tray and capsules narrow for what they hold and their children must slide. A node jumps when its parent grew into room its siblings left (`flex_grow > 0`) with the same shown children, or when only its parent's padding moved at the same outer width (a bar's end clearing a bigger corner radius). A parent sized by an author's width or by its content still slides its children. `Slot` keeps `prev_w` (previous content width), `inner_w` and `shown`. A resize pass is one whose room's **width** changed: surfaces whose height follows their content (the shell's menus and sheets) keep sliding when it grows. A node that jumps by size passes its real move to its children, and a widened parent's widening passes to its subtree, so a card's rows never trail its fill.

The four `.still()` of Cuprita go: `cuprita/src/cards.rs:64`, `network/view.rs:82`, `bluetooth/view.rs:56`, `appearance/view.rs:115`. The other `.still()` calls in the tree (sliders, fields, lists, Grafita's tabs, the shell's sysmon) are still for other reasons and stay.

### D2 · Grids (2A)

`GridLayout` moves from `celestina-media/src/grid.rs` to `celestina-app-kit/src/grid.rs`. It is arithmetic only and is now used beyond media. Its importers change their `use`, and `celestina-media` keeps the virtual grid view. It gains `max_cell: f32`.

- `columns(width)` is unchanged: `max(2, floor((width + gap) / (min_cell + gap)))` (2A: a column enters as soon as it fits at the minimum).
- `cell_size(width)`: width = `min(max_cell, floor((width − gap·(n−1)) / n))`, height = width ÷ `aspect`. The cells fill the row except when the cell is held at its maximum, which only happens at two columns.

| Grid | min | max | gap | aspect | Content scales with the cell |
|---|---|---|---|---|---|
| Pirita · Biblioteca (`pirita/src/app/library.rs`) | 160 | 220 | 12 (rows 16, as today) | cover 2:3, the name line below | cover |
| Fluorita · `"Galería"` (`fluorita/src/gallery.rs` `LAYOUT`) | 170 | 240 | 8 | 1 | (already) |
| Siderita · Iconos (`siderita/src/window/views.rs` `grid_layout`) | 104 | 144 | 0 | 104 ÷ 132 | tile 72 and glyph 54 scale by width ÷ 104 (72→100, 54→75 at 144) |
| Cuprita · Fondos (`cuprita/src/appearance/view.rs`) | 176 | 260 | 8 | 16:9 | thumbnail |

Pirita keeps its wrap and takes its tile width from `cell_size(width).0`, with the cover height 1.5 × that width. Cuprita's wallpaper grid stops living inside the 760 column. It becomes a full-width band of the content (`page::band`, D4), and `COLUMNS`, `MIN_TILE_WIDTH` and the cap to `CONTENT_COLUMN_MAX` for it go.

### D3 · Corners (3A)

- `celestina-app-kit/src/size.rs` (or the module that holds `WINDOW_MARGIN` reads) gains `corner_inset(radius: f32) -> f32 = max(WINDOW_MARGIN, round(radius·(1 − 1/√2) + 8))`. That gives 16 at 0, 17 at 32, 20 at 40 and 22 at 48.
- The shared top bar (`topbar.rs`: `top_bar`, `title_bar`, `title`) pads its right end by `corner_inset(theme.radius_window)`. Its left end already starts at `WINDOW_MARGIN + BRAND_INSET` (28) or after the side list, and stays there. A bottom bar the kit draws at the window's foot pads both ends the same way. The side list card stays at `WINDOW_MARGIN`: its own radius keeps it inside the arc, and the layout check proves it.
- `theme.radius_window` already follows `shapes.window_radius` (`celestina-app/src/look.rs:40`). A change from Cuprita re-lays out the window.
- Pirita: the page column takes the room it has. It no longer takes `cx.size.0 − nav_width` inside a pane that adds 12 + 12 padding (24 px wider than the window today). Pirita's bar uses the kit's right end, not `spacing::MD`.

### D4 · Pirita's pages (`pirita/src/app/mod.rs`, `runners.rs`, `components.rs`, `program.rs`)

- The centring `pane` closure and the `AlignItems::CENTER` of `pirita-pane` (`mod.rs:1847`) go. Runners, Components and a program are card pages built with `page::cards` at `ui::content_width(cx)`, starting at `page::content_start`.
- Runners: `"Añadir origen"` (`copy::ADD_ORIGIN`) leaves the section label line. It becomes the end of the last row of the origins card (6A).
- A program: the header with its cover sits on top, as wide as the first column. Its settings sections follow as cards. `program.rs` `COLUMN_WIDTH` (720) goes.
- The bottle and import pages keep `cards_pane` without the overflow (D3).
- `ui::centred`, `ui::middle` and `ui::page_width` stay only where something still uses them. One with no caller left goes.
- `celestina-app-kit/src/page.rs` gains `band(prefix: &str, content_width: f32, view: View) -> View`. It is a full-width section that starts at the content line, for Cuprita's wallpapers.

### D5 · Dialogs (`celestina-app/src/modal.rs`, Berilo)

- `modal_root` sets `max_size.width` to 100 % of the card's inner width and `min_size.width` to 0 on `content` itself (a wrapper column did not shrink a child with a fixed width). Content wider than the card shrinks to it and never spills.
- Berilo asks for its sizes with `celestina_app::sized`. The welcome/import dialog (`berilo/src/ui/import.rs`, `CARD_WIDTH` 440) asks for `DialogSize::XWide` (540). The space dialog (`ui/space_dialog.rs:207`, width 388) asks for `Wide` (440). Install package (`ui/settings/packages.rs`, `SHEET_WIDTH` 560) asks for `Sheet`. Their content fills the card, and the three fixed widths go.

### D6 · Scroll area (`celestina-app-kit/src/scroll.rs`)

PIR-3's lesson goes into the shared piece. `scroll_area` sets `width: 100 %` of its parent and `align_self: Stretch`, so a centring parent cannot shrink it to 0. Its height is already set. Pirita's own workaround, the `.width(width)` set on the area in `cards_pane` and the "needs it set" note on `ui::page_width`, goes when it is no longer needed.

### D7 · The layout check (`celestina-app/src/controls/testing/fit.rs`, feature `test-support`)

A shared checker and one test per app:

- `pub const FIT_SIZES: [(f32, f32); 4] = [(720.0, 600.0), (1280.0, 720.0), (1920.0, 1080.0), (2560.0, 1440.0)]`, `pub const FIT_RADII: [f32; 3] = [0.0, 32.0, 48.0]`.
- `pub fn check_fit(build: &dyn Fn(&Theme, (f32, f32)) -> View, size, radius) -> Vec<FitFault>` lays out `build` with the window theme at `radius` and checks:
  1. **No slide on resize.** It lays the same view out again at `size + (37, 23)` and back. Every node's `Tree::offset` must be `(0, 0)` 50 ms later.
  2. **Inside the window and out of the arc.** Each painted node's rect is clipped to its clipping ancestors. Its four corners must sit inside the window's rounded rect of radius `radius`. A node as large as the window or larger (a background niri clips) is exempt.
  3. **No zero scroll.** A clipping node with children has width and height > 0.
  4. **Dialogs.** Under `app-modal-card`, no node passes the card's inner rect.
- `pub fn starts_at_title(tree: &Tree, content: Key, width: f32) -> Option<FitFault>`: the content's x is `page::content_start(width)` ± 0.5.
- `pub fn dialog(content: View, size, theme) -> View` builds the modal layer through `modal_root`, so an app's test can lay out its dialogs.
- `pub enum FitFault { Slid(Key), OutsideWindow(Key, Rect), InCorner(Key, Rect), ZeroScroll(Key), DialogOverflow(Key), ContentStart { key: Key, x: f32, want: f32 } }`, which is `Debug` so a failure names the node.
- Each app with a window has `every_page_fits` in its tests: Cuprita, Magnetita, Hematita, Turmalina, Pirita, Fluorita, Grafita, Calcita, Siderita, Berilo and Selenita. It builds every page its side list reaches, and every dialog it opens, with fixture state of a few items, across `FIT_SIZES × FIT_RADII`. It asserts `check_fit` is empty and `starts_at_title` for each card or grid page. Grid fill is proven once on `GridLayout` (D2) and once per grid app (`grid_fills_the_row`).
- A band the check flags that is meant to touch an edge (a divider, a status strip) gets fixed, or exempted by key in that app's test with the reason in a comment. The final review reads every exemption.

### D8 · DESIGN.md

Two rules no machine checks, in the page-kinds paragraph FIT-1 added:

- A section's action sits inside its card, at the end of its row, never on the label line.
- What grows with the window is the cell, not the gap.

The table of grids (D2) and the corner inset (D3) go to §6.2.

## Defects record

Each fault follows `verification.md` "Defects": a test that fails without the fix, a `Class` line in the evidence, and the lesson in the shared piece.

| Fault | Test that fails without the fix | Class | Home of the lesson |
|---|---|---|---|
| 1 · slides on resize | `celestina-ui`: `a_resize_with_apply_does_not_slide`, `a_parent_widening_does_not_slide_its_children`; `celestina-app`: `segmented_plate_stays_on_resize` | a reconciliation takes a size change for a move | `start_slides`; `check_fit` 1 |
| 2 · cards do not grow | `grid_cells_fill_the_row_between_min_and_max` (kit); `grid_fills_the_row` per grid app | a grid with fixed cells leaves the row unfilled | `GridLayout`, sole owner |
| 3 · arc covers the corner | `bar_ends_clear_the_corner_arc` (kit); Pirita `page_is_not_wider_than_the_window` | content placed without the window's shape, or wider than it | `corner_inset` in the shared bars; `check_fit` 2 |
| 4 · Pirita centres its pages | Pirita `runners_start_at_the_title_line` (and components, program) | an app page that skips the shared page | `page::cards`; `starts_at_title` |
| 5 · Berilo's dialogs spill | `celestina-app`: `wide_content_stays_in_its_card`; Berilo `dialogs_fit_their_card` | content wider than its parent | `modal_root`; `check_fit` 4 |
| PIR-3 · 0 px scroll area | kit: `scroll_area_in_a_centring_parent_is_as_wide_as_it` | a scroll area shrinks to 0 in a centring parent | `scroll_area`; `check_fit` 3 |

## Verification

- The tests above, and `every_page_fits` in eleven apps.
- No nest, smoke or screenshots unless the author asks (rule of 2026-12-17). The evidence says what was not seen on screen: the slide while dragging, the corner at radius 48 under niri's clip, the grids at real sizes.
- The landing rebuilds the shell (inputs `celestina/crates`). The slide rule touches its surfaces, and `session-checks.py celestina` runs.

## Left to the builder

- How `Tree` keeps the previous size per node for D1 (a field on the slot, or a map for the pass).
- The fixture state of each app's pages. Use the app's existing test builders where there are some.
- Whether `Tree` needs a `visible_rect(id) -> Option<Rect>` (rect ∩ clipping ancestors) for check 2. If it does, it goes in `celestina-ui` with its own test.

## Calls made in this design (author may override)

1. The width-only parent rule. Content that grows only in height (a section expanding) keeps sliding.
2. `GridLayout` moves to the kit, rather than Pirita and Cuprita depending on `celestina-media`.
