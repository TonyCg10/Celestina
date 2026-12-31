# Berilo: focus list, Glance, finder, tab preview, image sizes (BER-22) — design

Date 2026-12-29. Approved preview: <https://claude.ai/artifact/9HRYmm8N8ve2sGpmaCto8r>, variants A and G2
(sources `2026-12-29-berilo-autocompletado-preview/`: sizes and copy). Amends the threat model
`docs/superpowers/specs/2026-12-20-berilo-threat-model.md`; this file wins where they differ.

Non-goals: suggesting a new password, saving a login, fill in cross-site frames, passkeys, frames on disk.

## 1. Vault list on focus

Native card under the focused field, left edges aligned, 10 px below (above when it does not fit), 320 px
wide, clipped to the page area. At most 5 accounts, the rest scroll.

| State | Rows |
|---|---|
| Accounts | `"Berilo · <host>"`; icon, name, user; `"Buscar en la bóveda…"` |
| First fill on this host | The line of 7.5 replaces the rows; a second click or Enter accepts it |
| Locked | `"Desbloquear la bóveda"`, with `"Con tu contraseña propia"` when one is set. After it opens, the accounts |
| None | `"No hay cuentas para este sitio"`; search row |
| Code field | `"<name> · código 481 293"`, `"Quedan 18 s"`. Accounts but none with a code: no list |
| Sharing | `"Oculto mientras compartes pantalla"`, `"Ábrelo desde la llave si lo necesitas"`. No name is read |
| Vault off, setting off, refused by 7.5 | No list. The key menu still says why |

**Opens** only when all hold: setting `vault_on_focus` on; the view is in front, its window active, nothing
of Berilo over the page; real input to that view after the current document committed and within 1 s of the
report; the frame passes `fill::check`; the page's top document is not one of Berilo's.

- Page autofocus opens nothing. A click on a field already focused opens it again.
- A key that types is not such input (a code in one box a digit moves the focus at each). A press, a paste,
  Tab and the like are.
- One opening per real input: a page that moves focus around cannot reopen it.
- Field kinds: `login` (a visible password field shares its form), `user` (first step of a two-step login),
  `code`. A `user` or `code` guessed by name, not by `autocomplete`, opens only when the vault is open and has
  an account for the site: newsletters and postal codes stay quiet. `new-password` never opens.

**Closes**: Escape, press outside, wheel, any typed character, field blur or removal, navigation, tab or
window switch, resize, zoom, lock, share start or stop, opening the menu.

**Keys while open**: ↑ ↓ move the selection; Enter chooses only once a row is selected; Escape closes. These
do not reach the page. Everything else does, Enter without a selection included, so a form still submits.
Change from the preview: no row starts selected, so `↵` shows after the first arrow (decision D1).

**Two-step login**: on a `user` field only the user name is sent; no password is read. Its first-fill line is
`"Vas a enviar tu usuario de «<name>» a <host>"` (new copy) and it records no pair in `vistos.toml`.

**Code**: read when the list opens, without permission to show a dialog, for at most 3 accounts of the site.
An item with master password reprompt fails that read: its row is `"<name> · código"` and the click asks.

### Threat model amendments

- 7.5, replaces "Never: a fill at load, on focus or from a bridge message": **a load, a focus or a bridge
  message never fills. A focus report may make Berilo show its own list; only a click or a key on that list
  fills.** The two routes to a fill are the key menu and this list; both end in the same steps 1 to 5.
- The rectangle comes from the renderer and is hostile. It is sent as fractions of the top viewport, clamped to
  0–1, non-finite values dropped. It only places the card, inside the page area. It never says which frame,
  origin or account.
- The target is the CEF frame the report came from, its committed URL and the commit count at that moment;
  7.5's recheck runs again at the choice and before the secret is sent.
- Arming: clicks and Enter are ignored for 500 ms (`berilo_prompts::ARM_AFTER`) from each time the list
  appears, moves, changes its rows or shows the first-fill line. An ignored click is swallowed; it does not
  reach the page or close the list.
- A page learns nothing: no reply, no event, focus unchanged, same timing of the bridge whatever the vault
  holds. Accepted residue: the pointer leaves the page while over the card, so a page can guess that
  something covers it and roughly how tall it is.
- Memory (7.7): the item list is read when the list opens, filtered to the site at once and the rest wiped;
  what is kept is wiped on every close above. Codes the same. Icons only from the cache: a focus starts no
  network request.
- A read restarts the vault's idle time, as opening the menu does; it needs real input, so a page cannot keep
  the vault open alone.
- Same-origin subframes add their frames' offsets; when a parent is not readable there is no rectangle and no
  list.
- What a hostile script on the same site gains: it can draw a lure and wait for the person's click. It gets
  what the key menu's fill would give it. The first-fill line and arming are what remains.

## 2. Glance (G2)

- Behind: the page blurred 10, scale .95, radius 20, black .45. Home and settings the same.
- Card centred. At 1440×852: 1060×792 at (190, 30). Side margin 13 % of the width within 64–190, top and
  bottom 30.
- Right of the card, 14 px away: `✕`, then `⤢`, 36 px round, gap 8. Domain pill centred on the bottom edge.
- Motion with the toolkit's `glide`; at once under reduced motion.
- Alt+click on a link opens it (today). Alt+click elsewhere in the page with text selected searches it.
  Alt+Enter over a selection goes away; in the address bar it stays.
- Limit: CEF reports the selected text, not where it is. Alt+click anywhere in the page counts while there is
  a selection. The press does not reach the page, so the selection stays.

**Blur: the toolkit has it.** `View::blur_now` + `zoom` + `opacity_now` (`celestina-ui/src/view.rs`), used by
Pirita and Selenita. No toolkit change. Limits: a blur nested in another layer draws plain, so card, pill and
buttons are siblings of the blurred node; the blur is redone in each painted frame, video in the glance
included. Cost not measured (decision in Review Focus 6).

## 3. Finder

- Ctrl+K (setting `key_finder`) and double click on the empty part of the tab list, in sidebar and icon
  column. The menu of that area and single clicks do nothing new.
- Card 896 px (window minus 2×24 when narrower) over the page treated as in Glance. Placeholder
  `"Busca o escribe una dirección"`.
- Empty: the 5 most visited sites (home's ranking). Typed: the address bar's suggestions, same settings.
- **Enter: new tab. Alt+Enter: Glance** (what the bar does today). A suggestion of an open tab switches to it.
  Escape or press outside closes. Ctrl+K again closes.
- One engine: the finder is the address state with another place to draw and another end for Enter. The bar and
  the finder are never open together.

## 4. Tab preview

- After the toolkit's label delay, beside the row, pin or tile: picture 288×180, title, host,
  `"Dormida"`. It takes no pointer. Replaces the icon column's label while on. Off on drag, menu, press, wheel.
- Without a frame: title, host, badge. After a restart every sleeping tab is so.
- The frame is taken when a tab leaves the front, before it sleeps, at 576×360; the tab in front has none.
- **Memory only**: RGBA in a zeroizing buffer; 829 440 B each, at most 40 per process (32 MB), oldest out.
  On the GPU only the one on show.
- **No frame** of a document that reported a password or code field, received a fill, had a certificate
  exception, or is in full screen. Any earlier frame of that tab is dropped then. So a page showing a revealed
  password of its own login form is covered; a secret a page shows without any such field (a token on a
  settings page) is not. Berilo's menu is never in a frame: it is not part of the page's picture.
- Dropped: tab closed, navigation to another site, profile closed, session lock, setting off, exit.
- While any screen share runs the card shows no picture. Setting `tab_preview`, on.

## 5. Image viewer

- Sizes: 35, 50 and 70 % of the viewport's width and height. `+` and `−` change it while it is open; the badge
  says `"Mediano · + / −"`. Setting `image_zoom_size` `"Pequeño"`, `"Mediano"` (default), `"Grande"` in Ajustes.
- **A page cannot write it.** The script only says that a viewer is open; Berilo takes the real `+`/`−` key
  before the page, changes the setting and answers with the size.
- Bridge: `viewer` with `ask`, `open` or `closed`; accepted only with `image_zoom` on, from the view in front.
  `open` only from the main frame or one of the top's site, and again every 500 ms: Berilo forgets a viewer
  after 2 s without it. Reply `viewer-size` with 0, 1 or 2 to that frame. Forging it gains a
  page the loss of `+`/`−` in itself and the size, which it can already measure on the picture. Ctrl++ /
  Ctrl+− stay the zoom.
- `open` is not sent while a text field of the page has the focus, so typing `+` works.

## Bridge and settings summary

| Message | Carries | Effect | Reply |
|---|---|---|---|
| `field` | kind, sure, x, y, w, h | Section 1 | None, ever |
| `field-gone` | — | Closes the list of that frame | None |
| `viewer` | state | Section 5 | `viewer-size` |

Berilo to page adds `fill-user` (user name only) and `viewer-size`.

| Setting | Default | Section |
|---|---|---|
| `vault_on_focus` | on | `"Bóveda"`, group 2. Not a lowered protection: only draws |
| `tab_preview` | on | `"Pestañas"`, group 1 |
| `image_zoom_size` | medium | `"Paquetes"`, group 0 |
| `key_finder` | Ctrl+K | `"Atajos"`, group 2 |

New copy to approve, beyond the preview: `"Vas a enviar tu usuario de «<name>» a <host>"`; setting names
`"Mostrar cuentas al enfocar un campo"`, `"Miniatura al pasar por una pestaña"`, `"Tamaño del ampliador"`,
`"Buscador flotante"`.

## Open decisions of the author

- D1: Enter fills only after an arrow (recommended), or the first row starts selected as the preview draws it.
- D2: no picture of tabs whose page had a password or code field, or was filled (recommended), or pictures of every tab.
- D3: the new copy above.
