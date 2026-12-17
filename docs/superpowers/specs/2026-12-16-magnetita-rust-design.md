# Magnetita in Rust: design

- **Status:** approved 2026-12-16 (look: variant A with mirror M1).
- **Look reference:** the preview canvas `"Magnetita en Rust · vista previa"`, <https://claude.ai/artifact/Ltn5kyzs4uLgC1RAe9DfZv>: boards `Main` (A, devices), `A-estados`, `A-mensajes`, `A-ajustes`, `Enviar-espejo` (send chooser and M1). Boards `B-columna` and the M2 strip were rejected. `Qt-actual` is the Qt build rebuilt from its QML.
- **Inputs:** app base design [`2026-12-06-app-base-design.md`](2026-12-06-app-base-design.md) (§7 unit `VIDEO`, amendment 1); Selenita precedent [`2026-12-14-selenita-rust-design.md`](2026-12-14-selenita-rust-design.md); spike report `/home/toni/CODIGO/docs/informes-spikes/informe-spike-video-dnd-2026-12-05.md` and patch `/home/toni/CODIGO/docs/parches-prototipos/celestina-spike-video-dnd.patch` (outside the repository); `magnetita/AGENTS.md`, `STATUS.md`, `VALIDATION.md`.

## Intent

Magnetita is the desktop half of the phone link: device card, calls, media, SMS, file send, pairing, settings and the phone's screen in a window. It is the fourth app of the Rust program (Cuprita, Hematita, Selenita done). The Qt client goes; the daemon `magnetitad`, the wire crates and the Android app do not change.

## Goals

- Every flow of the Qt client, in the approved look, on `celestina-app`.
- The base gains what Magnetita needs and later apps reuse: a video picture (libmpv), a drop target, a second toplevel window, a QR control.
- The base takes the code three apps still copy.

## Non-goals

- No change to `org.celestina.Devices1`, `Mirror1`, `magnetitad`, `magnetita-*` crates or Android, except what the Rust client's tests prove missing (additive `a{sv}` keys only).
- No light scheme: `tokens.toml` has only `[scheme.dark]`.
- No hardware decoding for the mirror (see Calls made).

## Anti-goals

- Optimistic truth: the window shows only snapshots `Devices1` confirmed, as today.
- A blocking bus call or a mirror decode on the loop thread.
- `unsafe` outside `celestina/crates/celestina-wayland/src/egl.rs`.
- Running the app against the author's live session.

## Constraints

- One code landing (base and app together, delivery `MAG-RUST-1`); the switch and the Qt removal (`MAG-RUST-2`) only on the author's word.
- ADR 0015 (`docs/decisions/0015-app-windows-on-the-shell-toolkit.md`) point 7 gets the spike's proposed text (report, last section) when the video lands.
- Copy is Spanish, taken from the Qt build's strings unless the preview changed them.

## Approaches

| Choice | Picked | Rejected and why |
|---|---|---|
| Window layout | A: side list Dispositivos / Mensajes / Ajustes, top bar, column ≤ 720 px, rail under 720 px, Ctrl+1…3 | B (one column, segmented control): compact but unlike Cuprita and Hematita |
| Mirror window | M1: picture only, input mapped as today | M2 (hover strip of Back, Home and Recents buttons): more chrome for keys F1–F3 already give |
| Video path | spike's way A: mpv draws in an own FBO, the painter adopts its texture | way B (mpv draws to the window, painter does not clear): ties video to the whole window |
| Where libmpv lives | new crate `celestina/crates/celestina-video` | in `celestina-app`: every app would link libmpv |
| Domain code | Qt-free modules move to `celestina-rs/crates/magnetita-client`, both builds use it until the switch | copying them into the Rust package: two copies during validation |

## Design

### Window (board `Main`)

- 980×800 default, min 420×480; app id `org.celestina.MagnetitaRust` and binary `magnetita-rust` until the switch, then `org.celestina.Magnetita` / `magnetita`.
- Side list (app-kit `nav`): Dispositivos (`phone`), Mensajes (`mail`, accent pill with unread count), Ajustes (`settings`). Foot line: dot + `"N dispositivo(s) conectado(s)"` / `"Ningún dispositivo conectado"` / `"Servicio no disponible"`.
- Top bar: section title; on Dispositivos a trailing icon button `link` `"Vincular un teléfono"`.

### Dispositivos (boards `Main`, `A-estados`)

- Call banner, 64 px, `accentSoft`: phone glyph, caption `"Llamada entrante"` / `"En llamada"` / `"Llamada perdida"`, name 15/600; capsules `"Silenciar"` (`bell-off`), `"Colgar"` (`x`, danger text), `"Responder"` (primary). Only the actions the state allows.
- Device card per connected device: 56 px glyph tile, status dot + `"Conectado"`/`"Desconectado"`, name 15/600, `"Teléfono · Red local"` or the mount path, mono `"Verifica en ambos dispositivos · KEY"` when the daemon gives a key, battery ring 54 px (`success` ring, `battery-charging` when charging). Hairline, then icon buttons `folder-open` `"Abrir los archivos del móvil"`, `key` `"Emparejar el móvil"` (only unpaired), `bell` `"Hacer sonar el móvil"`, `unplug` `"Desvincular el móvil"`; right: primary capsule `"Reflejar la pantalla"` / pressed `"Detener el espejo"`, icon button `settings` `"Ajustes del espejo"`.
- Mirror menu (app `menu`, 232 px, under its anchor, right-aligned): disabled line with the mirror label, section `"SONIDO"` with radios `"En el móvil"` / `"En el PC"`, check `"Apagar la pantalla del móvil"`, note `"El espejo está abierto: los cambios se aplican la próxima vez."` while open.
- Wi-Fi mirror pairing row, only while `can_pair`: `"Código de vinculación"`, 6-digit field, capsule `"Vincular"`.
- Media card (`mediaSurfaceStart/Mid/End`): artwork 112×63, `"AHORA SUENA"` / `"CONTROL MULTIMEDIA"`, title or `"Nada reproduciéndose"`, `"artist · album"` or `"Controla el audio del dispositivo"`, progress with times or `"EN DIRECTO"`, icon buttons Anterior / Reproducir|Pausar (40 px light disc) / Siguiente.
- Activity card: `"ACTIVIDAD"`, `"Hoy"`, rows 32 px with time, `circle-alert` in danger for failures; empty `"Sin actividad todavía"`, `"Actividad no disponible"`.
- No phone: card `"Sin ningún teléfono. Vincula uno con su código."` + primary `"Vincular un teléfono"`.
- Pairing: app `modal` 360 px: `"Vincular un teléfono"`, QR (25-module class, 200 px, light plate), `"Escanéalo con Magnetita en el móvil · N s"` / `"El código caducó. Genera otro."` / `"NAME ya está vinculado"`, ghost `"Cerrar"`, capsule `"Generar otro código"`.
- Service down: card with `circle-alert` (danger) `"El servicio Magnetita no está disponible."`; no action, the window recovers on the next snapshot.
- Drop: `text/uri-list` over a device card rings it (2 px `accent` inset, `accentSoft` fill, scrim with `"Suelta para enviar N archivo(s) a NAME"`); on drop, `SendFileUri` per local file. Notice line under the cards for 4 s: `"Enviando…"`, `"No se pudo enviar: %1"`, `"Solo se envían archivos locales: %n elemento(s) ignorado(s)"`, `"Hay un envío en curso"`.
- Icon-only controls carry their label (LBL-1 popup, hover and focus).

### Mensajes (board `A-mensajes`)

- List rows 56 px: name 15 (600 when unread), time, one-line snippet, pill `"%n sin leer"`. Opening the page asks the phone once (`RefreshSms`); `Changed` rereads the cache.
- Thread: top bar with `chevron-left` `"Volver a las conversaciones"` and the name; Escape goes back. Bubbles ≤ 78 % width, radius 12: mine right `accent` with `accentInk` text, theirs left `controlFill`, sender name in groups, time under the text. Field `"Escribe un mensaje"` + primary `"Enviar"` (`corner-down-left`); Enter sends.
- Empty texts unchanged: `"Sin teléfono conectado."`, `"Sin conversaciones todavía. El móvil las envía cuando la app tiene permiso de SMS."`, `"El servicio Magnetita no está disponible."`

### Ajustes (board `A-ajustes`)

- `"DISPOSITIVOS EMPAREJADOS"`: rows 66, dot, name, mono `"Huella del certificado · FP"` / `"Huella del certificado no disponible"`, capsule `"Olvidar"` (`unlink`, danger text); empty `"Ningún dispositivo emparejado todavía."`
- `"ÓRDENES DESDE EL MÓVIL"`: rows 56, name, mono program line, icon button `list-x` `"Quitar la orden"`; add row fields `"Nombre"` (30 %), `"Programa"`, `"Argumentos"`, capsule `"Registrar"` (`plus`); line `"El móvil solo ve el nombre; el programa y sus argumentos se quedan aquí."`; empty `"Ninguna orden todavía."`
- `"PLUGINS"`: the 12 rows of `PLUGINS` in `magnetita/src/controller.rs`, in two columns, 46 px, the whole row toggles.

### Send (board `Enviar-espejo`, left)

- `magnetita-rust --send PATH…`: one connected device sends with no window; several open a 420 px window `"Enviar N archivo(s) a…"`, file names line, one 44 px button per device `"Enviar a NAME"`, ghost `"Cancelar"`; states `"Enviando…"` (buttons off) and danger line `"No se pudo enviar: %1"` with `"Cerrar"`. Exit code 0 only when the chosen send reached the phone. A file given without `--send` is ignored with the Qt build's stderr line.

### Mirror (board `Enviar-espejo`, M1)

- Second toplevel titled `"Espejo · NAME"` (the Qt build's niri rule matches the prefix `"Espejo"`), picture only, window radius and hairline, sized to the phone's aspect through niri IPC as today.
- Input as today: left press/drag/release touch, right and back buttons Back, middle Home, forward Recents, wheel scroll, F1/F2/F3 Back/Home/Recents, other keys to the phone; one bus connection, drags merged (`mirror_input.rs`).
- States over the picture: `"Conectando con NAME…"` with spinner; `"Espejo no disponible"` (the projection's texts) on failure.
- `--mirror`: no main window; the process ends when the mirror closes. The daemon keeps launching the installed `magnetita` until the switch.

## Risks

| Risk | Answer |
|---|---|
| libmpv long sessions, restart, shutdown never measured (spike) | tests and a nest run: 10 start/stop cycles, 30 min fake stream, render context dropped before `Mpv` with GL current |
| Hardware surface shows black in the GL render (Qt build's note) | `hwdec=no` kept for the mirror |
| Drop sources sending slowly or > 1 MiB | reader thread, cap 1 MiB, deadline 2 s, never on the loop |
| Two builds talking to one daemon during validation | both are clients of `Devices1`; the daemon launches only `magnetita` for `--mirror` |

## Calls made (author can overrule)

- `magnetita-client` crate for the Qt-free modules (`devices.rs`, `projection.rs`, `send.rs`, `pairing.rs`, `messages.rs`, `commands.rs`, `mirror_input.rs`, Qt-free halves of `controller.rs` and `mirror_view.rs`).
- The video picture is a toolkit image (`ImageHandle`) the app shows like any picture; the mirror window's view is that image plus the state overlay.
- The mirror keeps the Qt build's mpv options (`engine_options` in `mirror_view.rs`), including `hwdec=no`, and passes `RenderParam::WaylandDisplay` anyway.
- Lifts in the same delivery: Selenita's own `top_bar` (`selenita/src/app.rs`) into app-kit's, the shared worker body of Cuprita and Hematita, and the test helpers (`measure`, `laid_out`, `rect_of`, `texts`) into `celestina-app`'s testing bench.
- Smoke and nests use `MAGNETITA_FAKE=1`: scripted snapshots and, for the mirror, a raw H.264 file the fake writes into the FIFO.

## Left to the builder

- Names of private types; how the fake scripts its snapshots; the QR crate's error level (match the Qt build).
- Exact niri IPC call reuse from `mirror_view.rs`.
