# Berilo: what a page expects — design

Date 2026-12-26. Unit BER-15. Extends
[the design](2026-12-20-berilo-design.md) and
[the threat model](2026-12-20-berilo-threat-model.md).

**Approved preview (2026-12-26):**
`/home/toni/CODIGO/previews/2026-12-26-berilo-web/index.html` (`build.py` + `template.html`).
The author approved 1A, 2A, 3A and 4A, and leaving input methods out.

**Second approved preview (2026-12-26):**
`/home/toni/CODIGO/previews/2026-12-26-berilo-atenuado/index.html`; the author picked both A and B.

## Why

`<select>` lists never showed (BER-14). A code search found more things a page expects that Berilo
lacks. None had been tried on screen.

## Scope

| Item | Behaviour |
|---|---|
| Full screen (1A) | Compositor fullscreen; page edge to edge, no sidebar, margins or corners; top-centre notice for 3 s: `"<site> está en pantalla completa"` · `"Pulsa Esc para salir"` |
| Link target (2A) | Capsule at the bottom left of the page plate on hover or keyboard focus of a link; bottom right while the pointer is where it would be drawn |
| Page tooltips (3A) | Suite label capsule under the pointer after 500 ms (`LABEL_DELAY`), at most 320 px and 4 lines |
| Drag inside a page (4A) | HTML drag and drop; the engine's drag image at 70 % follows the pointer, inside the plate |
| Files into a page | Files dragged from another app (Siderita) reach the page as a copy |

**Out:** input methods (fcitx, ibus; none installed, excluded by the design). Dead keys and emoji
typed as key events do not use `AreaInput::Text` (read in code, not tried on screen). Dragging out
of a page into another app. Dropping text or links from another app.

## Rules

Full screen (threat model 5.3):

- Entered only with real input to that view within 5 s; otherwise `exit_fullscreen` at once.
- Esc leaves, taken before the page sees it.
- Also leaves on: tab switch or close, top-frame navigation to another site, a Berilo sheet or
  dialog, crash, or the compositor taking the window out of fullscreen.
- Site in the notice from the committed URL through `url_display`, never from the page.

Link target and tooltips:

- Link: the address through `berilo_core::url_display` (registrable domain bold, punycode and
  `"Se parece a <site>"` with a red edge for confusables, `http://` shown); path cut, never the
  domain; `javascript:` and `data:` named, not shown.
- Tooltip: plain text, at most 1024 characters, control and bidi override characters removed;
  clipped to the page plate; hidden on press, key, wheel or leave. Never drawn over the sidebar.

Drag:

- Page-provided drag data re-enters only the view that started it, with file names and file
  contents cleared (a compromised renderer must not name files).
- Outside files: only `file://` URIs of the drop the person made, parsed by
  `celestina_core::file_uri::to_path`, at most 256; allowed operation is copy.
- A drop the page does not take never navigates to `file:`.
- A drop on a sheet, or on a Berilo page (home, settings), is refused.
- A drop counts as real input for the guard.
- Found during execution: the toolkit reads an offer only at the drop, so while the pointer hovers the
  page gets a stand-in path that does not exist; an untaken drop asked for a new tab as well as a
  navigation, and both are refused.

## Dimmed dark mode

Why: auto dark turns text white over a light background image and it cannot be read.

The dim is a black layer at 35 % that Berilo paints over the page picture and its drop-down list,
inside the plate. Never over Berilo's chrome, capsules or pages; no page CSS or script.

| Where | Choices | Behaviour of `"Atenuado"` |
|---|---|---|
| A: shield menu, per site (replaces the dark switch) | `"Oscuro"`, `"Atenuado"`, `"Original"` | Original page (no emulation, no auto dark) under the layer |
| B: Ajustes > Apariencia > `"Modo oscuro"` | `"Automático"`, `"Siempre"`, `"Atenuado"`, `"Apagado"` | A page with its own dark theme gets it, undimmed; no auto dark; a page measured light (bridge `theme` = false) is dimmed; unmeasured is not |

A site's choice wins over the setting. `"Oscuro"` is what `on` gives today. Under B `"Atenuado"`, a
site with no choice shows `"Atenuado"` as picked in the menu.

Accepted by the author with the plan (2026-12-26): the two behaviours of the last column, and no
dimming in full screen, so video is not darkened.

Persisted: `oscuro.toml` gains `dim_sites` and `dark_sites` (a site chosen as `"Oscuro"`, without which
that choice would do nothing under `"Atenuado"` or `"Apagado"`), each written only when not empty, so an
older file reads as before; a Berilo older than this cannot read a file that has them and leaves it
alone. `ajustes.toml` gains the value `dimmed` of `dark`.

## Glance

**Approved preview (2026-12-26):** `/home/toni/CODIGO/previews/2026-12-26-berilo-web/vistazo.html`
(`vistazo-template.html`): 1A and 2A. The card is the `"Vistazo"` approved on 2026-12-20
(`previews/2026-12-20-berilo`), with the domain of its content in its header.

- Finishes the designed Glance: the card over the page, Esc and `"Cerrar (Esc)"`,
  `"Abrir como pestaña"`, Alt+click on a link, Alt+Enter in the address bar. The card's page keeps Tab;
  F6 moves the focus from it to the header's buttons.
- Searches selected text with the search engine of the settings: page menu row
  `"Buscar en un vistazo"` beside the existing search, and Alt+Enter on the page. Without a
  selection the key goes to the page.
- Nothing leaves for the engine before that gesture (threat model, P3).
- The header's domain comes from the committed URL through `url_display`.
- A closed glance closes its view, so nothing keeps playing unseen.

## The icon column's frame and the loading line

Added during execution on 2026-12-26. The author chose these in another session, which passed the
choice to the executing one. In their words, `"si hagamoslo una barra igual de ancha que la lateral
con curva donde se conectan"`.

**Approved previews (2026-12-26):** `/home/toni/CODIGO/previews/2026-12-26-berilo-marco/index.html`,
variant A (the fixed bar), and option 1 of
`/home/toni/CODIGO/previews/2026-12-26-berilo-barra-flotante/index.html` (the loading line). The
floating corner capsules and the floating address bar shown in that session before were replaced by
the frame and are not built.

- Frame: in the icon column's mode (`SidebarMode::Rail`, which the author calls compact) a top bar as
  thick as the column (64 px) joins it, with a 16 px inner curve where the page starts. The page
  begins below the bar; nothing covers it.
- Bar, left to right: space selector (icon and name, opens the spaces menu), back, forward, reload,
  home, address (lock, site, key, shield, one line as BER-13), screen-share stop while sharing,
  downloads, settings.
- Column: profile, pinned tabs, tabs, new tab.
- The titled sidebar and the hidden-sidebar mode do not change.
- Loading line: 3 px accent line along the top of the page while it loads, filled to the engine's
  progress, in every sidebar mode; it moves at once under reduced motion.
- Full screen shows neither bar, column nor line.

Assumptions of the planning sessions, not the author's words: the frame applies only to the icon
column; the space selector sits at the left end; screen-share stop sits in the bar.

## Approaches

| Question | Options | Picked |
|---|---|---|
| Full screen | real compositor fullscreen; page fills the window only | real: what the page asked |
| Overlays | drawn in Berilo's view tree over the page; `xdg_popup` as the suite's labels | view tree: clipped to the plate by construction |
| Drag inside page | CEF drag target only, inside Berilo; Wayland drag source | CEF only: nothing leaves the page |
| Crate cap | move `copy.rs` to a package; move `ui` modules | `copy.rs`: ~950 lines, depends only on packages |
