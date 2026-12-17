# Magnetita: mirror sources and message senders — design

- **Status:** approved 2026-12-17 (look: messages variant A, mirror two buttons).
- **Look reference:** canvas `"Magnetita en Rust · vista previa"`, <https://claude.ai/artifact/Ltn5kyzs4uLgC1RAe9DfZv>, row `"Tras probar MAG-RUST-1"`: boards `Mensajes-clases` (A approved), `Espejo-botones` (approved). `Mensajes-otras` (B, C) rejected. Earlier approved boards still hold where these do not speak.
- **Inputs:** the author's test of `MAG-RUST-1` on 2026-12-17; [`2026-12-16-magnetita-rust-design.md`](2026-12-16-magnetita-rust-design.md); `MAG-RUST-1` evidence `docs/evidence/2026-12-17-mag-rust-1.md` (its `"deviations"` list).
- **Depends on:** `MAG-RUST-2` (Rust is the installed `magnetita`, Qt removed) landed first. Branch from `main` after it.

## Intent

The author tried the Rust Magnetita and asked for three things:
- **Messages:** too chaotic. People and automated senders apart.
- **Mirror:** one button that mirrors the whole phone straight from the PC, with nothing to accept on the phone, and a way to mirror one app, picked either on the PC or on the phone.
- **Mirror input** did not reach the phone. The window they saw was the Qt one, launched by the daemon. Input goes desktop → `magnetitad` → own wire → the phone's accessibility service `MirrorInput`. If that service is off, the phone drops touches silently. Not confirmed.

## Goals

- Messages variant A: a segmented control `"Personas"` / `"Automáticos"` in the top bar, with an unread count per tab. Avatars: initials for people, a bell for automated senders. Time on the right, accent colour when unread. Day separators `"HOY"` / `"ESTA SEMANA"` / `"ANTES"`, newest first. Opens on Personas and remembers the last tab for the session.
- The sidebar's Mensajes count sums Personas only.
- Mirror buttons on the device card:
  - `"Pantalla completa"` (primary).
  - `"Una app"` opens a menu with `"Elegir en el PC"` and `"Elegir en el móvil"`.
  - The settings button stays beside them.
- **Whole phone from the PC:** goes over adb with the scrcpy server; no consent on the phone. Without adb it falls back to the own wire, which asks for consent on the phone.
- **App from the PC:** the phone's launchable apps in a dialog. The chosen app opens on a scrcpy virtual display, so the phone stays free.
- **App from the phone:** today's own-wire path with Android's own `"Una app"` choice.
- **Input over adb paths** goes through scrcpy's control channel: no accessibility service needed.
- The `MAG-RUST-1` deviations the author has not waived:
  - Call-banner icons, and `"Colgar"` in danger red.
  - Times in activity and conversations.
  - An open thread anchored to the newest message.
  - The pairing dialog's `"another code"` action available at any time.
  - The send chooser as a small window (the nest showed a full-height column).

## Non-goals

- No learning or block lists for senders. No change to how the phone reads SMS.
- No app icons in the PC picker. scrcpy's `list_apps` gives a name and a package only, so each tile shows its initial on a tint derived from the package (the board's coloured tiles stood for this).
- No audio over the adb paths (`audio=false`); sound options stay on the own-wire path.

## Anti-goals

- A mirror that starts but takes no input, with nothing on screen saying why.
- Blocking adb or socket IO on the daemon's bus thread or the window's loop thread.
- Touching the author's live `magnetitad` or phone session from a build session. Real-phone proof is the author's (`VALIDATION.md`).

## Sender rule (pure, in `magnetita-client`)

- `SenderKind::Person` when any address of the conversation, digits only after stripping `+`, spaces, `-` and parentheses, has 7 or more digits. A group with several people is also a Person.
- `SenderKind::Automated` otherwise: any letter in the address, or 6 digits or fewer.
- Input: `Conversation.addresses`. Add the field to the client struct; the daemon already sends `addresses` in `SmsConversations`.

## Mirror sources

| Source | Started by | Video | Input | Needs |
|---|---|---|---|---|
| `adb-full` | `"Pantalla completa"` when adb answers | scrcpy server, main display | scrcpy control | adb endpoint (already found for screen-off) |
| `adb-app` | `"Elegir en el PC"` → package | scrcpy server, `new_display`, `start_app=<package>` | scrcpy control | adb; Android 10+ |
| `phone` | `"Elegir en el móvil"`, or `"Pantalla completa"` without adb | own wire (today) | own wire → `MirrorInput` | the accessibility service on |

- The daemon speaks the scrcpy server protocol itself:
  - Push `/usr/share/scrcpy/scrcpy-server` to `/data/local/tmp/`.
  - Open a forward tunnel and run `app_process` with the server version read from `scrcpy --version`.
  - Read raw video into the same FIFO the mirror window already plays. The window does not change.
  - Write control messages: touch, keycode, back or screen-on.
- It does not use the `scrcpy` client binary.
- `list_apps=true` gives the app list. Parse its lines and keep launchable apps only.

## Bus (`org.celestina.Mirror1`, additive)

- `StartLinkFrom(source: s, package: s)`, with `source` one of `adb-full`, `adb-app` or `phone`. `StartLink()` stays: it means `adb-full` when adb answers, else `phone`.
- `ListApps() -> a(ss)`: a list of `(label, package)`. It runs on a worker; it fails with a typed error when adb does not answer.
- Property `AdbReady: b`, which changes when the endpoint answers or is lost.
- `LinkTouch`, `LinkKey` and `LinkGlobal` route to the active source.

## Window copy

- **No-adb line:** `"Sin depuración inalámbrica: «Pantalla completa» pedirá permiso en el móvil y «Elegir en el PC» no está disponible. Actívala en el móvil, en Opciones de desarrollador."`
- **Picker:**
  - Title: `"Reflejar una app de {name}"`.
  - Search field: `"Buscar app"`.
  - Buttons: `"Cancelar"` and `"Reflejar"`.
  - While loading: `"Pidiendo la lista de apps al móvil…"`.
  - Error: `"No se pudo abrir {app} en una pantalla aparte: {reason}"`.
- **Mirror input lost:** a status line in the mirror window when the phone path reports that the accessibility service is off. The phone already knows it; this needs the own wire to say so. Copy: `"El móvil no acepta toques: activa Magnetita en Ajustes → Accesibilidad."`. If the wire has no such signal, add an additive message in the `magnetita-proto` mirror module and send it from `MirrorInput`'s absence. That is the one Android change.

## Risks

- scrcpy server version coupling: the server refuses a mismatched version. Read the version at start and fail with a clear reason.
- A virtual display needs Android 10+, and some apps refuse secondary displays. Show the error line.
- The adb endpoint flaps: the same retry as screen-off; `AdbReady` follows it.

## Calls made

- The daemon speaks the scrcpy protocol rather than running the scrcpy client, because the window must keep playing the FIFO and own the input.
- Tiles use the initial plus a tint, because there are no icons over adb.
- The tab is remembered for the session only, not persisted.

## Left to the builder

- Module split inside `magnetitad`: a new `mirror_adb.rs` is suggested.
- Day boundaries use local time.
- Keyboard handling of the menu and picker follows the existing menu and modal controls.
