# Berilo: the per-site dark choices in sight — design

Date 2026-12-27. Unit BER-16. Extends
[what a page expects](2026-12-26-berilo-web-behaviour-design.md), "Dimmed dark mode".

**Approved preview (2026-12-27):**
`/home/toni/CODIGO/previews/2026-12-27-berilo-oscuro-sitios/index.html` (`build.py`). The author
picked A in both places.

## Why

BER-15 keeps `"Oscuro"`, `"Atenuado"` and `"Original"` per site, but Ajustes lists only the sites kept
original, and the shield menu has no way back to the setting.

## Behaviour

| Where | Now |
|---|---|
| Shield menu | A `"Modo oscuro"` label over `"Según Ajustes"`, `"Oscuro"`, `"Atenuado"`, `"Original"`. The check marks the site's own choice, or `"Según Ajustes"` without one. Unchecked, that row ends with what the setting would give (`"Oscuro"`, `"Atenuado"` or `"Original"`); checked, it has no hint, or the label would be cut at the menu's width (the author's choice after the review, 2026-12-27) |
| Ajustes > Apariencia | The row is `"Modo oscuro por sitio"`; its sheet lists every site with a choice, by site name, the choice under it, an `http:` site with its scheme; `"Quitar"` leaves the site to the setting |

This replaces BER-15's rule that a site with no choice shows the setting's value as picked.

## Approaches

| Question | Options | Picked |
|---|---|---|
| Way back in the menu | A: a fourth option always; B: an action shown only with an own choice | A: the menu says at a glance whether the site has its own choice |
| Sheet | A: one list with the choice under each site; B: grouped by choice | A |

## Build

One chunk. `berilo` is at 19991 of 20000 lines, so the sheet's rows are built in `berilo-copy`.
No persisted format changes.
