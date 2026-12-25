# SID-AC-1 · The portal's app chooser in Siderita — design

- **Date:** 2026-12-25
- **Request:** the author, 2026-12-25: the portal's «Abrir con» looks like libadwaita, not like the
  suite. It is `org.freedesktop.impl.portal.AppChooser`, served today by `xdg-desktop-portal-gtk`
  1.15.3 (GTK3, theme `adw-gtk3-dark`, through `default=gtk;gnome` in `portals.conf`).
- **Approved preview:** variant A, approved by the author on 2026-12-25:
  `/home/toni/CODIGO/previews/2026-12-25-appchooser/index.html` (self-contained; the gtk capture of
  2026-12-25 is embedded beside it; §3 states, §4 `UpdateChoices`, §5 copy, §7 owner).
- **Assumed with the approval** (the author answered «A»; these follow the preview's
  recommendations and the author may still change them): the owner is Siderita; «Buscar en la
  tienda» exists only while Malaquita is installed; no line about xdp's threshold under the list.
- **Size:** small-to-large boundary, one delivery; not a security path (choosing an app grants no
  permission).
- **Sources:** xdg-desktop-portal tag `1.22.2` (installed): `data/org.freedesktop.impl.portal.AppChooser.xml`
  (= `/usr/share/dbus-1/interfaces/…AppChooser.xml`), `src/open-uri.c`; Siderita
  `src/picker/service.rs`, `parts/src/dialogs/open_with.rs`, `model/src/apps.rs`,
  `model/src/ownicon.rs`; CEL-I-071 spec (`2026-12-25-celestina-portal-access-design.md`) F6.

## 1. Goal

Siderita serves `org.freedesktop.impl.portal.AppChooser` under its existing portal name
`org.freedesktop.impl.portal.desktop.celestina`, in a window of its own that looks and behaves as
its «Abrir con…» dialog. Spanish copy of its own; the list is exactly what xdp sends.

Non-goals: the system default application (the portal never changes it: no «Predeterminar y abrir»);
a list of apps xdp did not send; the parent window (`parent_window` is ignored, as gtk fails to use
it today: «Unhandled parent window type»); any other gtk interface.

## 2. Verified facts

| # | Fact | Source |
|---|---|---|
| F1 | `ChooseApplication(o handle, s app_id, s parent_window, as choices, a{sv} options) -> (u response, a{sv} results)`; options `last_choice` (s), `modal` (b, default true), `content_type` (s), `uri` (s), `filename` (s, a basename), `activation_token` (s); results `choice` (s), `activation_token` (s). `UpdateChoices(o handle, as choices)`. Interface version 2. The backend exports `org.freedesktop.impl.portal.Request` (`Close`) at `handle`. | AppChooser.xml |
| F2 | `choices` and `choice` are app ids **without** `.desktop`. | open-uri.c `get_app_id`, `launch_application_with_uri` (`g_strconcat (choice_id, ".desktop")`) |
| F3 | Response 0 with `choice`: xdp launches the app and, if that succeeds, writes `desktop-used-apps` (key = content type, per requesting app) = chosen id, count. Same id again: count + 1 (capped at the threshold); another id: count = 1. | open-uri.c:287-340, 343-396 |
| F4 | Count ≥ threshold (default 3): xdp opens directly, without the chooser, unless the caller passes `ask=true` or the entry says always-ask. | open-uri.c:822-844 |
| F5 | Any response other than 0: nothing is launched, nothing is stored. (Unlike Access, no stored "no".) Observed 2026-12-25: closing gtk's chooser gave response 1. | open-uri.c:360; live probe |
| F6 | The chooser opens with **zero** choices too; exactly one choice skips it. | open-uri.c:815-820 |
| F7 | `last_choice` = the stored latest id, else the system default. The backend cannot tell which; it compares with the `xdg-mime` default to label the row. | open-uri.c:883-886 |
| F8 | `UpdateChoices` is sent when xdp's `GAppInfoMonitor` reports a change while the chooser is open. | open-uri.c:553-571, 905-907 |
| F9 | xdp picks the first `.portal` that declares the interface and does not check the name has an owner (CEL-I-071 F6). Siderita's portal name is D-Bus activatable (`siderita --portal`), so the name always has an owner when called. | CEL-I-071 spec; `siderita/portal/*.service` |
| F10 | From the host, `OpenURI` with a `file://` URI answers 2 at once; with `https://` it opens the chooser. The caller must stay on the bus: the request dies with it. | live probe 2026-12-25 |
| F11 | Siderita already has the parts: `OpenWithDialog` (rows 40 px, icon 20 px, badge, keys), `apps.rs` (`xdg-mime` default, `desktop_entry::scan`), `ownicon::resolve_icon` (private today), second windows (`SecondWindowSpec`, the picker), the `FileChooser` service pattern (`RequestObject`, `Message::Pick`, an answer the service awaits). | code |
| F12 | `celestina-wayland` can only activate its own surface (`Shell::request_activation`); there is no API that hands back an `xdg_activation` token for another app. | `celestina-wayland/src/activation.rs`, `runtime.rs:568` |
| F13 | Malaquita (branch `unit/suite/MAL-1`, not on `main` yet) takes `--search <text>`. | `malaquita/src/args.rs` on that branch |

## 3. Owner (decided)

| Option | Why | Verdict |
|---|---|---|
| Siderita | Has the dialog, the app scan, the icons and the activatable portal name; a plain window is enough because nothing is granted. | **chosen** |
| Shell | Its strength (exclusive keyboard, guard) adds nothing here; without a running shell every call fails (F9); it would need a list with search and app icons it lacks. | rejected |

## 4. Design

### 4.1 Service

- `AppChooser` joins `FileChooser` on the existing connection (`services.rs` serves both objects at
  `/org/freedesktop/portal/desktop`). `celestina.portal` declares
  `Interfaces=org.freedesktop.impl.portal.FileChooser;org.freedesktop.impl.portal.AppChooser;`.
- Each call becomes `Message::Choose(ChooseRequest)` for the window and awaits its answer, as
  `Message::Pick` does. `UpdateChoices` becomes `Message::ChooseUpdate { token, choices }`.
  `Close` on the handle withdraws the window and answers 1.
- Only the owner of `org.freedesktop.portal.Desktop` may call: a call from any other sender is
  answered `org.freedesktop.DBus.Error.AccessDenied` and opens nothing (otherwise any process could
  raise a chooser that says «Lo pide <anything>»).
- Hostile input, bounded: at most 512 choices (the rest dropped); an id must be a valid desktop-file
  id (`[A-Za-z0-9._-]`, at most 255 bytes, no `/`); `filename` and `uri` shown only after
  sanitising (control characters removed, 120 characters, ellipsis). A choice
  whose `<id>.desktop` cannot be read, or is `NoDisplay`/`Hidden`, has no row.
- Answer: response 0 with `choice` = the row's id (no `.desktop`) and `activation_token` (§4.5);
  response 1 for Cancelar, Esc, closing the window, «Buscar en la tienda» and `Close`.

### 4.2 Window

- A second window of the process (`SecondWindowSpec`), app id `org.celestina.Siderita`, title
  «Abrir con», fixed width 440 (`dialog::WIDE_WIDTH`), height of its content, clamped to 560; niri
  floats it centred. Canvas fill, window radius 32, padding `spacing::XL` (20), gap `spacing::MD`
  (12). No scrim; `modal` is ignored (there is no parent).
- Layout top to bottom: title (`type.rowTitle` 15, semibold); line `«description» · <type>` in
  `rowSecondary` 12, `TextLo`, type in mono; «Lo pide <name>» (11, `TextLo`) when `app_id` is not
  empty and `<app_id>.desktop` has a name; search field when there are 8 or more rows; the list;
  divider and the store row when Malaquita is installed and the list is not empty; buttons.
- Row: as `OpenWithDialog` (height 40, padding `MD`×`SM`, radius `SM` 8, icon 20, the generic
  `app-window` glyph tinted `TextLo` while or when there is no icon); badge «predeterminada» when
  the id equals the `xdg-mime` default for `content_type`, else the last-choice badge when it equals
  `last_choice`. Selected: fill `AccentSoft`, name `Accent`. Hover: `SurfaceHover`. Keyboard focus:
  the focus ring. List scrolls past 7 visible rows (296 px).
- Buttons: «Cancelar» (cancel kind) and «Abrir» (main; disabled while no row is visible). With zero
  choices the list is replaced by the `app-window` glyph and the empty text
  of §4.4, and the main button is the store label with the `package` glyph
  (when Malaquita is missing: only «Cancelar»).

### 4.3 Behaviour

- Initial selection and focus: the row of `last_choice`, else the first row.
- ↑/↓ move the selection (stop at the ends); Intro or a double click opens; Esc cancels. A printable
  key with the search field present goes to the field. Hover never moves the selection.
- Search: case-insensitive substring of the name; the selection jumps to the first match; no match
  shows the no-match text of §4.4 and disables the open button.
- `UpdateChoices`: the list is rebuilt from the new ids; the selection follows its id; if that id
  left, it falls to `last_choice`, else the first row. Entering rows grow in 200 ms with the
  `standard` curve, leaving rows shrink in 160 ms linear. A reduced-motion setting skips both.
- Store row: runs `malaquita --search <content_type>` detached (as `apps::launch_with` starts apps) and
  answers 1. It is shown only when `org.celestina.Malaquita.desktop` is found by the application
  scan. That Malaquita matches a content type against AppStream `<mimetypes>`/`<provides>` is a
  Malaquita question, written in its state file, not this unit's work.

### 4.4 Copy (Spanish, `siderita/model/src/copy.rs`)

| Key | Text |
|---|---|
| title, file | `Abrir «{filename}» con` (`copy::open_with_title`, reused) |
| title, link | `Abrir {host} con` (host of `uri`, when there is no `filename`) |
| window title | `Abrir con` |
| subtitle | `{description} · {content_type}`; description = the `xml:lang="es"` comment of `/usr/share/mime/<content_type>.xml`, else the English comment, else the type alone |
| requester | `Lo pide {name}` |
| badges | `"predeterminada"` (reused) · `"la última vez"` |
| empty | `"Ninguna aplicación instalada abre este tipo de archivo."` |
| search placeholder | `"Buscar aplicación"` |
| no match | `"Ninguna aplicación coincide con «{texto}»."` |
| store | `Buscar en la tienda` |
| buttons | `Cancelar` (reused) · `Abrir` (reused) |

### 4.5 Activation token — question for the author

Contract: when the choice involved interaction, return a **new** token; otherwise the incoming one
may be returned.

- **T1 (recommended): a new token.** Add to `celestina-wayland` a request for an `xdg_activation`
  token for another app (`Shell::request_launch_token(app_id) -> u64`, answered by an
  `InputEvent::LaunchToken { id, token }`), with the serial of the press that chose. The chosen app
  then takes the focus. Cost: the toolkit joins the delivery (more crates in the landing reach).
- **T2: pass the incoming token through.** No toolkit change; niri may mark the launched app urgent
  instead of focusing it, because the token belongs to the requesting app's last input.

### 4.6 Switch and rollback (author, after VAL)

Install `siderita/portal/celestina.portal` (the deploy script already copies it) and add to
`~/.config/xdg-desktop-portal/portals.conf`:
`org.freedesktop.impl.portal.AppChooser=celestina`; restart `xdg-desktop-portal`. Rollback: remove
that line and restart. The session never edits either file.

## 5. Tests that matter

- Service over a private peer pair: a call from a non-owner gets `AccessDenied`; a call with 3
  choices delivers one `Message::Choose` with ids, `last_choice`, type, filename; the window's pick
  answers `(0, {choice, activation_token})`; Cancelar answers `(1, {})`; `Close` answers 1 and
  withdraws; 600 choices keep 512; an id with `/` is dropped.
- Model: badge rule (default vs last vs both), initial selection, ↑/↓ ends, search filter and the
  selection jump, `UpdateChoices` keeps the id or falls back, empty list switches the main button.
- MIME description: Spanish comment chosen over English; missing file gives the type alone.
- Copy: every string of §4.4 through the language contract.
