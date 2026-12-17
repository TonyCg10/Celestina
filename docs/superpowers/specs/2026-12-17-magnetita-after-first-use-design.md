# Magnetita after first use — design

- **Status:** approved 2026-12-17.
- **Look reference:** canvas `"Magnetita en Rust · vista previa"`, <https://claude.ai/artifact/Ltn5kyzs4uLgC1RAe9DfZv>. Row `"Tras probar MAG-RUST-3"`, boards:
  - `Dispositivos-2`: card, media in the Now Bar look, mirror options panel, sidebar footer, animated icons.
  - `Vincular-adb`: QR and code pairing.
  - `Mensajes-2`: `"Contactos"`, `"Códigos"` and `"Otros"`.
  - `Llamadas`: history and dialling.

  These boards replace `Mensajes-clases` and the settings menu of `Espejo-botones`.
- **Inputs:**
  - The author's test of `MAG-RUST-3` on 2026-12-17: three screenshots and a video, with the current state in the boards' `"Hoy"` columns.
  - [`2026-12-17-magnetita-sources-and-senders-design.md`](2026-12-17-magnetita-sources-and-senders-design.md).
  - Now Bar spec [`2026-11-30-celestina-now-bar-design.md`](2026-11-30-celestina-now-bar-design.md), menu variant 2.
  - `MAG-RUST-3` evidence `docs/evidence/2026-12-17-mag-rust-3.md` (its follow-ups).
- **Author's answers (2026-12-17):**
  - Calls = history plus dialling from the PC, with the audio staying on the phone.
  - Messages = three tabs: `"Contactos"`, `"Códigos"` and `"Otros"`.

## What the author found

1. **Sidebar footer:** the dot and the text touch the window edge.
2. **Media card:** the cover is tiny. The author wants it like the Now Bar.
3. **Messages:** still confusing.
   - Rows have no name.
   - US businesses text from 10-digit numbers, so the `"7 digits = person"` rule from `MAG-RUST-3` puts them under Personas.
4. **Hover:** when the list scrolls under a still pointer, the hover stays on the old row and moves with the content.
5. **Scroll feels limited:** there is no inertia, and each wheel notch is a fixed 2 rows (`celestina-ui` `scrolling::WHEEL_STEP`).
6. **Calls** are missing.
7. **The mirror options menu:**
   - It is a text list.
   - Its first line is cut off.
   - Text elsewhere is cut too.
   - There are no animated icons.
8. **adb mirroring never started**, and the app does not say what to do.
   - Magnetita's own pairing QR does not work in Android's `"Vincular dispositivo con código QR"`, because that screen needs a different QR.
   - Code pairing exists in `magnetitad` (`Mirror1.Pair`, `CanPair`), but the window shows it only when the phone already shows that screen, and without steps.
9. **Device card:** it shows `Build.MODEL` (`SM-S938U`) and the storage mount path.

## Goals

- **Device card:**
  - The phone's user-facing name from `Settings.Global.DEVICE_NAME`, falling back to `Build.MODEL`.
  - Second line: transport and address (`"Wi-Fi · 10.0.0.92"`). Never a path.
- **Sidebar:**
  - The app name on top.
  - The footer inside a 16 px bottom inset on a `rgba(255,255,255,.04)` plate, showing the phone's name.
- **Media card in the Now Bar look:**
  - The cover fills the card (height 208) under the `media_scrim` veil.
  - A player chip with an equalizer that animates while playing.
  - A device chip.
  - The title: one line, held for 2 s, then sliding as in the Now Bar.
  - The artist under the title.
  - Previous, play/pause (44 px, light) and next.
  - The wave progress with elapsed time and length.
  - Without a cover, a gradient from the tokens.
- **Mirror options:**
  - A popover panel, not a menu.
  - `"Sonido"` as a segment `"Móvil | PC"`.
  - `"Pantalla del móvil apagada"` as a switch.
  - `"Espejo sin cable"` with a `"Vincular"` button.
- **adb row:** the long no-adb line is replaced by a short row `"Espejo sin cable: sin vincular"` with a `"Vincular"` button.
- **Pairing dialog** with tabs `"Con QR"` and `"Con código"`:
  - Numbered steps for the phone.
  - States: waiting (spinner), phone found (pulsing dot), error and done.
  - **QR:** `magnetitad` makes a service name `studio-<random>` and a password. The window shows the QR of `WIFI:T:ADB;S:<name>;P:<password>;;`. The daemon waits for `_adb-tls-pairing._tcp` with that name, then runs `adb pair <ip:port> <password>` and `adb connect`.
  - **Code:** six boxes. The daemon pairs with the first pairing advertisement and the code, through the existing `Pair`.
- **Messages: `"Contactos"`, `"Códigos"`, `"Otros"`, plus search.** The rule:
  1. **`"Códigos"`:** the body has a verification code. Match a 4–8 digit group (spaces or hyphens allowed inside) near a code word: the word list in `magnetita-client` (English and Spanish: code, verification, OTP, PIN and their Spanish forms). The newest message decides.
  2. **`"Contactos"`:** any address matches a phone contact, comparing the digits of the number (last 9 digits when both are longer).
  3. **`"Otros"`:** everything else.

  Rows:
  - The title is the contact name, else the formatted number (`+1 437 898 4557`). Never empty.
  - Codes show the code in large monospace with `"Copiar"`, which copies the digits only.
  - Contact photos come from the vCard `PHOTO`. Without a photo, initials.
  - Tab counts: `"Contactos"` and `"Códigos"` count unread; `"Otros"` shows no count.
  - The sidebar count sums `"Contactos"`.
- **Calls section** (sidebar, between Dispositivos and Mensajes):
  - Call history from the phone: in, out and missed, with time and duration. Missed calls in danger red.
  - A call button per row.
  - A search field for a name or number, and `"Llamar"`.
  - Dialling: the phone places the call and the audio stays on the phone.
  - While dialling: a card with a ringing phone icon and `"Colgar"`.
  - The sidebar count shows unseen missed calls.
- **Toolkit (all apps):**
  - Hover is re-hit-tested at the last pointer position after every scroll or layout change.
  - Wheel and touchpad scrolling get inertia:
    - A wheel notch starts an eased glide of `WHEEL_STEP` (2 rows), about 180 ms. Notches during a glide add up.
    - A touchpad lift keeps its velocity and decays, about 0.95 per 8 ms frame, stopping under 0.02 px/ms.
    - Both clamp at the ends.
    - Reduced motion: jumps, no glide.
- **Cut-off text:**
  - Every one-line label in Magnetita either fits at the window's minimum width or ellipsizes on purpose with its full text as the accessible name.
  - Long copy is shortened, not wrapped mid-control.
  - A test lays out every page at the minimum width and fails when a non-ellipsized label overflows.
- **Animated icons:**
  - Ringing bell on `"Hacer sonar el móvil"` while the phone rings.
  - Equalizer in the media chip while playing.
  - Spinner while connecting or pairing.
  - Pulsing dot when the phone is found.
  - Ringing phone while dialling.
  - All of them stop under reduced motion.
- **Follow-ups from `MAG-RUST-3`:**
  - The send chooser becomes a small window: `WindowOptions::max_size`, default `None` so the other apps stay unchanged.
  - `ListApps` runs off the mirror worker.
  - `build-native.sh` finds the shared target dir (`cargo metadata` `target_directory`).

## Non-goals

- Call audio on the PC (Bluetooth hands-free). It is a separate piece.
- MMS, group-message sending, message reactions.
- Colour from the cover; the Now Bar defers it too.

## Constraints

- Android:
  - `READ_CALL_LOG` and `READ_CONTACTS` are already declared.
  - Add `CALL_PHONE`.
  - Place calls with `TelecomManager.placeCall`, so the phone does not need to be unlocked. If Android refuses, reply with an error that the window shows.
- Protocol changes are additive: new message kinds in `magnetita-proto` `phone/telephony.rs` and a new `CallLog` request/reply.
- New `Devices1` calls are additive: `CallLog(device) -> aa{sv}`, `Dial(device, number)`, `MarkCallsSeen(device)`.
- New `Mirror1` calls are additive: `PairQr() -> (s qr_text)`, `PairQrCancel()`, and a `PairState` property (`idle`, `waiting`, `found`, `pairing`, `done`, `failed:<reason>`).
- Icons: add Lucide `phone-incoming`, `phone-outgoing`, `phone-missed`, `phone-call`, `qr-code`, `hash` and `shield` to `celestina-style` with their license line, as previous icon units did.
- Copy is Spanish and exactly as on the boards.

## Risks

- Android 14+ may block `placeCall` from the background on some builds. Report it and leave the call to the user.
- The code regex can catch order numbers. It is limited to messages with a code word, and `"Otros"` still shows them.
- Inertia must not fight the toolkit's `scroll_to` reveal: a reveal cancels the glide.

## Calls made

- Code detection runs on the desktop (`magnetita-client`), not on the phone: no protocol change for messages.
- Contacts are matched on the desktop from the synced vCards. The daemon already holds them.
- The QR pairing service name and password are random per dialog, and expire with the dialog (120 s, like Magnetita's pairing).
