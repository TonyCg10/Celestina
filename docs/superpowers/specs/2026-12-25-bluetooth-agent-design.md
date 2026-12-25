# BT-1 · Bluetooth pairing, authorization and incoming files in the Island — design

- **Date:** 2026-12-25
- **Request:** the author, 2026-12-25: pairing codes and incoming-file (OBEX) prompts always come
  from the suite, not only while Cuprita is open; `blueman-applet` and `blueman-tray` leave the
  session.
- **Approved preview:** version 2, the Bluetooth sheet, incoming file as its own step (variant A),
  progress in the Island (P1); approved by the author on 2026-12-25:
  `/home/toni/CODIGO/previews/2026-12-25-bluetooth-agent/index.html` (self-contained). Version 1
  (a centred system card, `v1-tarjeta.html` beside it) was set aside: the shell already pairs in the
  sheet.
- **Size:** large. Three projects (Celestina shell, Celestina Rust workspace, Cuprita): one suite
  unit, ledger `docs/plans/active/2026-11-25-cel-tracks-docs.md`, prefix `suite:`.
- **Sources:** network and Bluetooth design `docs/superpowers/specs/2026-12-01-celestina-network-bluetooth-design.md`
  (variant B, CEL-I-025/027); BlueZ `doc/org.bluez.Agent1.rst`, `doc/org.bluez.obex.Agent1.rst`,
  `doc/org.bluez.obex.Transfer1.rst`, `src/agent.c`, `obexd/src/manager.c`.

## 1. Goal

Everything BlueZ and obexd ask the person is asked in the Island's Bluetooth sheet, by the shell,
always. Non-goals: sending files, "always accept from this device", a Bluetooth settings page, trust
and block switches, audio profile choice. Anti-goals: a prompt over the lock screen; a file that
lands or opens without a yes; falling back to blueman.

## 2. Verified facts

| # | Fact | Source |
|---|---|---|
| F1 | The shell already serves `org.bluez.Agent1` with `cuprita_core::bluez::serve_agent` from `celestina/src/connectivity/pairing.rs`, started in `celestina/src/main.rs:414`; the journal logs `bluetooth: the pairing agent is registered` at every shell start. | code, journal |
| F2 | Confirm, passkey and PIN become `PairingAsk` steps in the Bluetooth sheet (`island/page_sheets.rs` `pairing_ask_at`), which opens by itself; an ask that cannot be shown (another sheet, a step of another page, a prompt holding the keyboard, device not listed after `Patience::hold` 3 s) is cancelled at once. | code |
| F3 | `RequestAuthorization` and `AuthorizeService` never reach a window: `agent.rs` answers them itself (`authorised`: paired, or the device the same process is pairing → yes; else `Rejected`). | `cuprita-core/src/bluez/agent.rs` |
| F4 | BlueZ keeps a queue of default agents; the last `RequestDefaultAgent` wins and a removed default hands over to the previous one (`Default agent set to`). Today blueman's `AuthAgent` sits behind the shell and takes over while the shell restarts, or wins when it starts later. | `strings bluetoothd`, `src/agent.c` |
| F5 | Cuprita registers its own agent while its window is open (`cuprita/src/bluetooth/worker.rs` `start_agent`) and shows the codes in its window. | code |
| F6 | `obexd` runs as the user unit `obex.service` (`/usr/lib/bluetooth/obexd`, default root `$XDG_CACHE_HOME/obexd`). Its only agent today is blueman's `TransferService`; obexd accepts one agent (`RegisterAgent` → `AlreadyExists`). | `systemctl --user`, blueman plugins |
| F7 | obex `Agent1`: `Release()`, `AuthorizePush(o transfer) -> s path`, `Cancel()`; manager `org.bluez.obex.AgentManager1` at `/org/bluez/obex`. `Transfer1`: `Status` (`queued`, `active`, `suspended`, `complete`, `error`), `Name`, `Type`, `Size`, `Filename`, `Transferred`, `Session`; `Session1.Destination` is the device address. To be read again at the installed tag in chunk 3 before coding. | BlueZ docs |
| F8 | The shell posts notices of its own with actions (`App::raise_notice`, `NoticeSource::{Storage, Unresponsive, Polkit}`, `ShellNoticeEvent::Invoked`). | `celestina/src/app.rs` |
| F9 | Lock state reaches the prompts through the lock status line (`keyring_lock_verdict`). | `celestina/src/app.rs` |
| F10 | `XDG_DOWNLOAD_DIR` on the author's machine is `~/Descargas`. | `xdg-user-dir DOWNLOAD` |

## 3. Approaches

| | Approach | Verdict |
|---|---|---|
| A | The shell owns both agents; every question is a step of the Bluetooth sheet. | **chosen**: the pairing half exists (F1, F2) |
| B | Turmalina serves the agents and the shell only draws. | rejected: one more process and IPC for prompts the shell already owns; Turmalina reads devices, it asks nothing |
| C | A centred system card (polkit family). | rejected by the author after preview v1: it would replace the approved sheet steps |

## 4. Design

### 4.1 One owner per question

- **BlueZ agent:** the shell's, as today. Cuprita stops registering one (F5); a pairing started in
  Cuprita reaches the shell's agent (the default) and its code shows in the sheet. Cuprita's agent
  wiring and its code dialog go; its row keeps `"Emparejando…"` until `Pair` returns.
- **Agent code:** `cuprita_core::bluez::agent` stays the only `Agent1` implementation. Two new
  `AgentRequest` variants carry what F3 answers silently today:
  - `Authorize { device }` (`RequestAuthorization`), answered `Confirmed` / `Rejected`.
  - `Service { device, uuid }` (`AuthorizeService`), same answers.
  The paired / pairing-now shortcut stays in the agent: those never reach the shell.
- **obex agent:** new `cuprita_core::bluez::obex` (session bus), same slot discipline as `agent.rs`
  (one waiting call, a second refused at once, a dropped call frees the slot). It sends
  `PushRequest { transfer, device, name, size, mime }` and reads `PushAnswer::{Accept, Reject}`. It never
  writes a file: the shell chooses the path.

### 4.2 Steps in the sheet (preview §3)

New `PairingAsk` variants `Authorize(BtAddress)`, `Service { device, service: ServiceName }`,
`Push(PushAsk)`, each a `SheetStep` drawn by `island/pages/steps.rs` beside today's three.

| Step | Title | Body | Controls (focus first) |
|---|---|---|---|
| Authorize | `"Emparejar {alias}"` | `"Pide emparejarse sin código. Acepta solo si lo estás conectando tú."` | `"No permitir"` · `"Emparejar"` |
| Service | `"{alias} pide un servicio"` | rows `"Servicio"` (name), `"Estado"` `"Sin emparejar"` (warning), `"Identificador"` (UUID, mono) | `"No permitir"` · `"Permitir esta vez"` |
| Push | `"Archivo de {alias}"` | file row (name wrapped, never cut; `"{size} · {kind}"`), row `"Se guarda en"` `"Descargas"` | `"Rechazar"` · `"Aceptar"` |
| Withdrawn | the open step's title | `"{alias} lo canceló"` with the warning glyph, 1.5 s, then the list | — |

Service names: `"Audio"` (A2DP 110a/110b/110d), `"Llamadas"` (HFP 111e/111f, HSP 1108/1112),
`"Envío de archivos"` (OPP 1105), `"Teclado o ratón"` (HID 1124, HOGP 1812), `"Red"` (PAN 1115/1116);
else `"Otro servicio"`. Kinds from the MIME prefix: `"Imagen"`, `"Vídeo"`, `"Audio"`, `"Documento PDF"`,
`"Texto"`, else `"Archivo"`. Sizes in decimal units with a comma (`3,2 MB`). Escape answers no.

### 4.3 When a question cannot be shown now

Changes F2's "cancelled at once" for a sheet or step in the way and for a prompt holding the keyboard
(preview §5): the ask is **parked** (one at a time, as the agent allows); the Island's Bluetooth
piece pulses; the step opens when the other sheet closes, the prompt ends, or the piece is pressed.
BlueZ's own timeout (~60 s) withdraws a parked ask (`Withdrawn` clears it silently). A device not
listed after `Patience::hold` is still cancelled (unchanged).

### 4.4 Locked session

While the lock status line says locked, the shell answers every new ask at once: pairing and
authorization `Rejected`, a push `Reject`. A step or parked ask open at lock time is answered the
same way. Each refusal records `(alias, what)`; on unlock one notice per record (cap 5, then one
`"y {n} más"`), source `NoticeSource::Bluetooth`, title `"Mientras estaba bloqueado"`, body
`"{alias} intentó enviarte {name}. Se rechazó."` / `"{alias} pidió emparejarse. Se rechazó."` /
`"{alias} pidió un servicio. Se rechazó."`

### 4.5 Receiving a file

- `"Aceptar"` replies the bare file name (sanitised: no `/`, no leading `.`, no control characters,
  ≤ 255 bytes, empty → `archivo`), so obexd writes under its own root (F6/F7). Chunk 3 confirms on the
  obexd source that a bare name lands in the root; if it does not, the reply is the root path joined
  with the name.
- The shell watches the `Transfer1` object: `Transferred` / `Size` drive the Island capsule
  (glyph `bluetooth`, file name, progress ring); pressing it opens the sheet on a transfer row with
  `Cancelar` (`Transfer1.Cancel`).
- `complete`: the file moves to `XDG_DOWNLOAD_DIR` (fallback `~/Downloads`), with `name (1).ext`
  on a clash, never overwriting (`rename` with `O_EXCL`-style create, copy-and-delete across file
  systems). Notice `"Archivo recibido"` / `"{name} · {size}, en Descargas"` with `"Abrir"` and
  `"Mostrar en la carpeta"` (the storage notice's open path). Nothing opens by itself.
- `error` or cancel: the partial file is deleted; notice `"No se recibió {name}"` /
  `"{alias} canceló el envío."` (or `"El envío se interrumpió."`).
- One transfer at a time; a push while one runs is rejected.

### 4.6 Registration and blueman

- The obex agent registers on shell start and again when `org.bluez.obex` gets a new owner. On
  `AlreadyExists` (blueman still running) it logs once
  `bluetooth: another program receives files (obex agent taken)` and retries on the next owner change.
- The BlueZ agent is unchanged (F1). blueman can still win at login (F4): retiring it is the author's
  step after VAL (`app-blueman@autostart.service`, §7). Nothing in the unit touches autostart.
- Duty: none. Pairing has no duty today; the obex agent follows the pairing agent's start.

### 4.7 Text and logs

Copy in `celestina/src/copy.rs` only, exactly §4.2/§4.4/§4.5. The alias and file name pass
`clean_text` (as today). The journal carries fixed tokens only: no alias, address, file name or
UUID at `info` or above.

## 5. Security notes

- Consent is the person's: no step answers yes by default, focus starts on the negative control,
  Escape is no, nothing is accepted while locked, parked asks never auto-answer yes.
- A file is written only under obexd's root and then under the download dir; names never carry a
  path. A transfer the person did not accept is never moved.
- One waiting request per agent; a flood is refused at the agent (existing slot rule).
- Not a polkit path; keyboard handling is the sheet's (no exclusive keyboard).

## 6. Verification

- Pure tests (no bus): new request kinds, service and kind names, size format, name sanitising,
  clash naming, lock records and their cap, parking rules.
- Private-bus tests (`PrivateBus`, the pairing tests' starter seam): agent → step → answer for the
  two new kinds; obex `AuthorizePush` → accept/reject; a second push refused; `Cancel` withdraws.
- No smoke and no nest unless the author asks (author's rule 2026-12-17). Unseen before VAL: real
  pairing of a phone, a real push, the capsule on DP-1.

## 7. Author's switch after VAL

```bash
mkdir -p ~/.config/autostart && printf '[Desktop Entry]\nHidden=true\n' > ~/.config/autostart/blueman.desktop
systemctl --user stop app-blueman@autostart.service
```

Way back: delete `~/.config/autostart/blueman.desktop` and log in again.
