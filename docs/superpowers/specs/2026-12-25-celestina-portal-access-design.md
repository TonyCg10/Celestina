# CEL-I-071 · The portal's access dialog in the shell — design

- **Date:** 2026-12-25
- **Request:** the author, 2026-12-25: the permission dialogs of the xdg portals (camera, screenshot and
  the rest) stop coming from `xdg-desktop-portal-gtk` and come from the suite; Access first.
- **Approved preview:** variant A, approved by the author on 2026-12-25:
  `/home/toni/CODIGO/previews/2026-12-25-portal-access/index.html` (self-contained; the gtk capture
  of 2026-12-25 is embedded beside it).
- **Size:** large, security path (consent UI; touches `src/polkit`).
- **Sources:** xdg-desktop-portal tag `1.22.2` (the installed version): `data/org.freedesktop.impl.portal.Access.xml`,
  `src/camera.c`, `src/screenshot.c`, `src/location.c`, `src/wallpaper.c`, `src/background.c`,
  `src/xdp-portal-config.c`; spike report `CODIGO/docs/estudios/2026-12-24-calisto-f5-portales-spike.md`;
  polkit design `docs/superpowers/specs/2026-10-17-celestina-polkit-agent-design.md` §5–§6;
  keyring plan `docs/superpowers/plans/2026-12-04-celestina-keyring-prompter-plan.md`.

## 1. Goal

The shell serves `org.freedesktop.impl.portal.Access` under the bus name
`org.freedesktop.impl.portal.desktop.celestina-shell` and asks with the polkit card's family
(dimmed outputs, centred Haze card, exclusive keyboard). Spanish copy written by the shell. The
app's real identity shown; nothing a client controls can pose as it; no client can press `"Permitir"`.

Non-goals: other interfaces gtk serves (AppChooser, Notification, Inhibit, Print, Account, Email,
DynamicLauncher, Lockdown, Settings); a privacy settings page; the parent window (`parent_window`
is ignored). Anti-goals: a dialog any process can raise with its own text; a stored "no" the person
never gave; a card that looks like a notification.

## 2. Verified facts

| # | Fact | Source |
|---|---|---|
| F1 | `AccessDialog(o handle, s app_id, s parent_window, s title, s subtitle, s body, a{sv} options) -> (u response, a{sv} results)`; options `modal` (b, default true), `deny_label` (s), `grant_label` (s), `icon` (s), `choices` (`a(ssa(ss)s)`); result `choices` (`a(ss)`). The backend exports `org.freedesktop.impl.portal.Request` (method `Close`) at `handle`. | Access.xml, Request.xml |
| F2 | The frontend builds `title`/`subtitle` itself with the display name from `<app_id>.desktop` (`g_desktop_app_info_new`), or the id when there is none. The only identity the backend can trust is `app_id`. | camera.c:99-112, screenshot.c:285-310 |
| F3 | The installed Spanish catalogue has none of the titles or bodies; only `Allow`/`Deny`/`Don't allow`/`Grant Access`/`Deny Access` are translated. | `gettext` on `/usr/share/locale/es/LC_MESSAGES/xdg-desktop-portal.mo` |
| F4 | With the permission UNSET, xdp stores YES on response 0 and **NO on any other response**; only a D-Bus error stores nothing. Observed: killing the client while gtk's dialog was up stored `org.calisto.Spike = no`. | camera.c:150-158, screenshot.c:341-358 |
| F5 | Callers and options in 1.22.2: camera `icon=camera-web-symbolic`; screenshot `icon=applets-screenshooter-symbolic`, `modal` from the client, body non-empty only when the permission is UNSET ("at any time"), empty when ASK ("once"); location `icon=find-location-symbolic`; wallpaper `icon=preferences-desktop-wallpaper-symbolic`; background no icon, `subtitle` may be the **app's own reason**. None sends `choices`. `app_id` is `""` for a host app without an id (screenshot). | the five call sites |
| F6 | xdp picks the first `.portal` in `portals.conf` that declares the interface; it does not check that the name has an owner. With `Access=celestina-shell` and no shell, every Access call fails (an error: denied, nothing stored). | xdp-portal-config.c:735-776 |
| F7 | `~/.local/share/xdg-desktop-portal/portals/celestina-shell.portal` (2026-08-05) is left from the retired Qt shell: it declares `Settings` under a name nobody owns. | `busctl --user list`, git log of the Qt removal |
| F8 | Clients on niri's security-context socket get no virtual keyboard, virtual pointer or input method. | spike D7, item 11 |
| F9 | Polkit and the keyring already give: `PromptClock` (proof 500 ms, guard 400 ms, grace 2 s, idle 120 s), `PromptHost::prompt_elsewhere`, `App::prompt_claims_keyboard`, `DumpableWindow`, `display_text::sanitise_display`, `bus_signal::name_owner_change`, the owner-only call filter (`AccessDenied` before the body), `PrivateBus` tests, `check_capsule`, `segmented`, `Anchoring::Centred`. | code |

## 3. Approaches

| | Approach | Trade-off | Verdict |
|---|---|---|---|
| A | The shell serves Access (layer-shell card, polkit family). | Reuses the keyboard proof, guard and lock rules; only a shell can hold an `Exclusive` overlay. The shell must run for Access to work (F6). | **chosen** |
| B | A separate small backend process (`celestina-portal`) with its own layer surface. | Survives a shell restart; duplicates the toolkit wiring and the prompt rules; two overlays would fight for the keyboard with polkit/keyring. | rejected |
| C | Keep gtk, theme it. | No Spanish copy (F3), no identity rule (F2), no keyboard proof. | rejected |

Visual variants (preview §2): A tarjeta del sistema (chosen), B identidad primero, C hoja bajo la
isla (rejected: reads as a notification with actions, which any app can send).

## 4. Design

### 4.1 Who may call

- The shell owns `org.freedesktop.impl.portal.desktop.celestina-shell` while the duty `access` is on.
- It tracks the owner of `org.freedesktop.portal.Desktop` (GetNameOwner, then the driver's
  `NameOwnerChanged`). A method call on its paths from any other sender is answered
  `org.freedesktop.DBus.Error.AccessDenied` before the body is read. A new owner ends every request
  of the old one (card retired, no reply: the old caller is gone).
- `handle` must start with `/org/freedesktop/portal/desktop/request/` and be unique among live
  requests; otherwise an error reply and no card. `Close` on a live handle from the owner retires
  its card, answers the `AccessDialog` with an error and returns `()`.

### 4.2 Request model (pure)

- `app_id`: `""` → `Identity::Host`. Otherwise it must be a valid desktop id (≤ 255 bytes, elements
  split by `.`, each non-empty `[A-Za-z0-9_-]+`; one element and a leading digit allowed, because
  xdp 1.22.2 reads a host app's id from its `app-<id>-<n>.scope`, as `firefox`); invalid → error
  reply, no card.
- Name: read only from `<app_id>.desktop` in the fixed list `/usr/share/applications`,
  `/usr/local/share/applications`, `/var/lib/flatpak/exports/share/applications`, never from
  `XDG_DATA_HOME` or `XDG_DATA_DIRS`. Accepted only when the file (after following symlinks) and
  every directory of its canonical path are owned by uid 0 and not writable by group or others.
  Localized `Name` through `celestina_core::desktop_entry`, sanitised to 60 graphemes / 256 bytes.
  Else `Identity::Unverified(app_id)`; with it `Identity::Verified { name, app_id }`.
- Kind from `icon`: `camera-web-symbolic` → Camera; `applets-screenshooter-symbolic` →
  ScreenshotAlways if `body` non-empty, else ScreenshotOnce; `find-location-symbolic` → Location;
  `preferences-desktop-wallpaper-symbolic` → Wallpaper; anything else or none → Generic, whose quote
  is `title`, then ` — ` and `subtitle` when non-empty, sanitised to 300 graphemes / 1024 bytes.
- `deny_label`, `grant_label` and the incoming `icon` name are never shown or loaded.
- `modal` (default true). `choices`: at most 4, each at most 8 options; ids ≤ 64 bytes; labels
  sanitised to 64 graphemes / 256 bytes; an option list empty → boolean (initial `"true"` or
  anything else = false); else the initial id must be one of the options (else the first). A
  malformed or oversized `choices` → error reply, no card.

### 4.3 The card (preview A)

- Surfaces: namespace `celestina-access-prompt`, layer Overlay. Modal: one `Fill` surface per output
  with `Role::Scrim`, the card on the focused output's surface, `Exclusive` keyboard there, others
  take none. Non-modal: one `Centred` surface sized to the card on the focused output, no scrim,
  still `Exclusive` with the same proof.
- Card: `polkit::view::CARD_W` 440, haze `radius_lg` 20, padding `spacing.lg` 16, gap `spacing.md`
  12. Header centred: glyph 28 tinted `Accent` (Camera `video`, Screenshot* `monitor`, Location
  `pin`, Wallpaper `image`, Generic `shield`), title `type_scale.title` semibold.
- Facts (polkit's label/value pair: caption 11 `TextLo` / `row_secondary` 12 `TextHi`):
  `"Aplicación"` → name, or `circle-alert` 14 + `"Nombre sin verificar"` in `Warning`, or for Host
  `circle-alert` + `"Sin identificar"` in `Warning`; `"Identificador"` → `app_id` in `Weight::Mono` (Geist Mono), wrapped
  anywhere, never cut (absent for Host).
- Body `body` 13 `TextLo`; Generic: label `"Lo que dice la petición"` + the quote (12, `TextLo`: the theme has no
  role for the preview's `textMid` #bfc5ce; 2 px left rule `HairlineControlStrong`, 10 px inset).
- Choices: rows of height `rowHeight` 40: boolean → `check_capsule`; options → `segmented`.
- Buttons right-aligned, gap `spacing.sm`: `"No permitir"` (`ButtonKind::Cancel`), `"Permitir"`
  (`ButtonKind::Main`). Preparing (before the keyboard proof): line `"Preparando…"` and both disabled.

### 4.4 Copy (`src/copy.rs`, product copy)

| Constant | Text |
|---|---|
| `ACCESS_TITLE_CAMERA` | `"¿Permitir el uso de la cámara?"` |
| `ACCESS_TITLE_SCREENSHOT_ALWAYS` | `"¿Permitir capturas de pantalla?"` |
| `ACCESS_TITLE_SCREENSHOT_ONCE` | `"¿Permitir una captura de pantalla?"` |
| `ACCESS_TITLE_LOCATION` | `"¿Permitir el acceso a tu ubicación?"` |
| `ACCESS_TITLE_WALLPAPER` | `"¿Permitir que cambie el fondo de pantalla?"` |
| `ACCESS_TITLE_GENERIC` | `"Una aplicación pide un permiso"` |
| `ACCESS_BODY_REMEMBERED` | `"Se recordará tu respuesta para esta aplicación."` |
| `ACCESS_BODY_SCREENSHOT_ALWAYS` | `"Podrá capturar la pantalla cuando quiera, sin volver a preguntar."` |
| `ACCESS_BODY_SCREENSHOT_ONCE` | `"Solo esta vez."` |
| `ACCESS_BODY_HOST_SUFFIX` | `"Sin identificador, tu respuesta valdrá para todas las aplicaciones sin identificar."` |
| `ACCESS_APP_LABEL` | `"Aplicación"` |
| `ACCESS_ID_LABEL` | `"Identificador"` |
| `ACCESS_UNVERIFIED` | `"Nombre sin verificar"` |
| `ACCESS_HOST` | `"Sin identificar"` |
| `ACCESS_QUOTE_LABEL` | `"Lo que dice la petición"` |
| `ACCESS_DENY` | `"No permitir"` |
| `ACCESS_GRANT` | `"Permitir"` |
| `ACCESS_PREPARING` | `"Preparando…"` |
| `ACCESS_UNSHOWN_SUMMARY` | `"No se pudo mostrar una solicitud de permiso"` |
| `ACCESS_UNSHOWN_BODY` | `"Una aplicación pidió un permiso y no se pudo mostrar. No se ha guardado ninguna respuesta."` |
| `ACCESS_COOLDOWN_SUMMARY` | `"Solicitudes de permiso en pausa"` |
| `ACCESS_COOLDOWN_BODY` | `"Se cerraron varias sin respuesta. Vuelven a mostrarse dentro de un minuto."` |

Bodies by kind: Camera, Location, Wallpaper → `ACCESS_BODY_REMEMBERED`; ScreenshotAlways →
`ACCESS_BODY_SCREENSHOT_ALWAYS`; ScreenshotOnce → `ACCESS_BODY_SCREENSHOT_ONCE`; Generic → none (the
quote). Host appends `ACCESS_BODY_HOST_SUFFIX` after a space. Notice app name: `POLKIT_NOTICE_APP`.

### 4.5 Nobody presses `"Permitir"` for the person

- Keyboard: `PromptClock` as polkit's (proof 500 ms → else `Unshown`; guard 400 ms, and each key pressed
  inside the guard is dropped and starts the 400 ms again, at most 2 s after the enter (the author's
  decision of 2026-12-25, review finding 2: a burst of typing meant for another window answers nothing; a press after a
  400 ms pause, or 2 s after the enter, counts); keys whose press began before the enter are dropped; loss → input refused until the keyboard returns, grace
  2 s → `Unshown`). Initial focus `"No permitir"`. Tab/Shift+Tab cycle choices → No permitir →
  Permitir. Enter and Space act on the focused control only. Escape = deny. No key grants without
  focus on `"Permitir"`.
- Pointer: a click on `"Permitir"` or `"No permitir"` counts only when the pointer moved over the
  card after the guard ended and before the press, and press and release are both on the button. A
  pointer already on the card needs no exit: moving on it, two changes of place, is enough (the author's decision of
  2026-12-26, in CEL-I-072; until then it had to leave and come back). A motion event without a change
  of place, the first place told, and one change alone are no movement; a change of the outputs or of
  the card's size starts the count again. A press before the keyboard left or came back answers nothing. `"Permitir"` is drawn disabled during
  the guard. A click outside the card does nothing.
- Residual (recorded in the decision): an unsandboxed client with `zwlr_virtual_pointer_v1` or
  `zwp_virtual_keyboard_v1` can still act on the card, as on polkit's; restricted clients cannot (F8).

### 4.6 Answers

| Ending | Reply to `AccessDialog` |
|---|---|
| Permitir | `(0, {"choices": a(ss)})` (`choices` only when the request had any) |
| No permitir, Escape | `(1, {})` |
| Proof failed, grace expired, idle 120 s, unmapped (`MAP_TIMEOUT`), session locked, duty turned off, shell shutting down, queue full, rate cap, cool-down | error `org.freedesktop.DBus.Error.Failed` (nothing stored, F4) |
| `Close` from xdp | error, and `Close` returns `()` |

### 4.7 Queue, rate and lock

One card at a time; up to `MAX_QUEUED` 4 wait; at most 6 shown per minute; after 3 cards in a row
ended without a person's answer (proof, grace, idle), a 60 s cool-down answers new requests with an
error and raises the cool-down notice once; a card never takes the keyboard within 3 s of the
previous one ending. A request arriving while locked is answered with an error at once; a card up
when the lock is requested is retired with an error. While polkit's or the keyring's card holds the
keyboard, a request waits in the queue; while an access card is up, those prompts wait
(`prompt_elsewhere`). Proof failure raises the unshown notice.

### 4.8 Install and rollback (the author's word only)

Repository file `celestina/contrib/xdg-desktop-portal/celestina-shell.portal`
(`DBusName=org.freedesktop.impl.portal.desktop.celestina-shell`,
`Interfaces=org.freedesktop.impl.portal.Access;`, no `UseIn`) replaces the stale one (F7) and drops
its dead `Settings`. `portals.conf` gains `org.freedesktop.impl.portal.Access=celestina-shell`, then
`systemctl --user restart xdg-desktop-portal`. Rollback: remove that line and the `Access` interface
from the `.portal`, restart the portal. With the shell down, Access fails closed (F6); the rollback
is the way back to gtk.

### 4.9 Duty

`access` in `shell.json` `duties`, fails closed (`lenient_duty`), **off when absent** until
`VAL-CEL-I-071` passes, like `keyring`. Off: the shell does not own the name.

## 5. Left to the builder

Internal type names beyond the plan's Interfaces blocks; layout of tests inside each file; log
wording (English, `tracing`, never the app's text at `info` or above).
