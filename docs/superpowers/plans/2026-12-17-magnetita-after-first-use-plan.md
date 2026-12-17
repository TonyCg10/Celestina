# Magnetita after first use — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use `- [ ]`.

**Goal:** fix what the author found in the first real use of Magnetita.
- Devices page in the Now Bar look, with the mirror options panel.
- adb pairing inside the app, with QR and code.
- Messages in `"Contactos"`, `"Códigos"` and `"Otros"`.
- A Calls section.
- Toolkit scroll inertia and hover after scroll.
- No cut-off text, and animated icons.

**Architecture:**
- Desktop-side message rules in `magnetita-client`.
- Additive protocol and bus calls for calls and QR pairing.
- Android: call log, dialling and the device name.
- Toolkit fixes in `celestina-ui` and `celestina-app`, which every app gets.

**Spec:** [`../specs/2026-12-17-magnetita-after-first-use-design.md`](../specs/2026-12-17-magnetita-after-first-use-design.md). The approved boards are listed in its header.

## Global Constraints

- **Unit:** `MAG-RUST-4`, one delivery, one landing. Branch from `main` (aeb7abfd or later) with `scripts/worktree.sh open suite MAG-RUST-4`.
- **App paths:** the app is `magnetita/src/` (package and binary `magnetita`). The daemon is `celestina-rs/crates/magnetitad`. Android is `magnetita-android/`.
- **Build limits:** `CARGO_BUILD_JOBS=3`, at most two sessions compiling, one smoke at a time, measure with load < 8.
- **No live testing:**
  - Never run against the author's live session, `magnetitad` or phone.
  - Do not install the APK.
  - Real-phone checks become `VALIDATION.md` rows.
- **Processes:** never kill a parent pid you looked up.
- **Landing:** `land-unit.py` is refused for sessions. Hand the author the exact command, with double quotes when the summary has an apostrophe.
- **Copy:** product copy is Spanish and exactly as on the boards. Repo text is English. In docs, quote copy as single-backtick `"..."`: the language guard does not see double-backtick spans.
- **Code:** no new `unsafe`. Justify any new dependency in its manifest.

## Review Focus

1. **Inertia vs reveal:** a `scroll_to` (keyboard focus, search jump) during a glide cancels the glide. No tug-of-war.
2. **Hover after scroll:** after a scroll or a list reload under a still pointer, the hovered row is the one under the pointer. No `HoverChanged` storm while gliding: at most one pair per row crossed.
3. **Code detection false positives:** an order number without a code word stays in `"Otros"`. A message with two numbers picks the one next to the code word.
4. **QR pairing:**
   - The dialog closed mid-wait stops the browse.
   - A second dialog makes a new name and password.
   - An expired QR cannot pair.
5. **Dial refused by Android:** the window shows the reason and keeps the number in the field.

## Delivery → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| MAG-RUST-4 · Magnetita tras el primer uso | 1–9 | 1 |

## Model table (heuristic estimate)

| Chunk | Model | Effort | Why |
|---|---|---|---|
| Session MAG-RUST-4 | Opus 5.5 | medium | toolkit and cross-crate work |
| 1 toolkit: inertia + hover after scroll | Opus 5.5 (session) | high | shared input path of every app |
| 2 `max_size` + label overflow test helper | Sonnet 5.5 | medium | small toolkit API |
| 3 icons in `celestina-style` | Haiku 5.5 | medium | copy SVGs, register, license |
| 4 message rules (client) | Sonnet 5.5 | medium | pure rules with tests |
| 5 calls: proto + daemon + client | Sonnet 5.5 | medium | additive wire and bus |
| 6 Android: call log, dial, device name, PHOTO | Sonnet 5.5 | medium | Kotlin with unit tests |
| 7 QR pairing in the daemon + follow-ups | Opus 5.5 (session) | high | adb, mDNS, timing |
| 8 window: Dispositivos, options, pairing dialog | Sonnet 5.5 | medium | views |
| 9 window: Mensajes, Llamadas, cut text, VAL rows | Sonnet 5.5 | medium | views |
| Review MAG-RUST-4.R | Opus 5.5 on Sonnet chunks; Sonnet 5.5 on 1 and 7 | high | different from the implementer |

### Chunk 1: scroll inertia and hover after scroll (`celestina-ui`, `celestina-app`)

- `scroll.rs`:
  - A glide state with target, velocity and start, advanced per frame.
  - `wheel()` with notches adds `WHEEL_STEP` to the glide target, eased over 180 ms (`ease-out` from tokens if one exists, else cubic).
  - Touchpad: track velocity over the last 50 ms of deltas. On the axis-stop or lift event, coast with a 0.95 decay per 8 ms, and stop under 0.02 px/ms.
  - Clamp at the ends. `scroll_to` cancels the glide.
  - Reduced motion: no glide.
- `input.rs`: keep the last pointer position. After any frame where a scroll offset or layout moved, hit-test again and emit `hover()` changes.
- The host requests frames while a glide runs, and none at rest.
- Tests:
  - `wheel_notches_glide_and_add_up`
  - `touchpad_lift_coasts_and_stops`
  - `glide_clamps_at_ends`
  - `scroll_to_cancels_glide`
  - `reduced_motion_jumps`
  - `hover_follows_pointer_after_scroll`
  - `no_frames_at_rest_after_glide`
- Run: `cargo test -p celestina-ui scroll`; `cargo test -p celestina-ui hover`.

### Chunk 2: `WindowOptions::max_size` and overflow check

- `celestina-app`:
  - `WindowOptions::max_size: Option<(u32, u32)>`, default `None`, sent as the xdg max size.
  - Fix the struct-literal sites; `..Default::default()` where possible.
- `celestina-app` test helper: `assert_no_cut_labels(view, width)`. It lays out at `width` and fails for any text node whose measured width exceeds its box, unless it is marked ellipsis.

### Chunk 3: icons

- Copy these Lucide SVGs into `celestina-style/icons/`: `phone-incoming`, `phone-outgoing`, `phone-missed`, `phone-call`, `qr-code`, `hash`, `shield`.
- Register them the way the previous icon unit did (`STYLE-ICONS-3`).

### Chunk 4: message rules (`magnetita-client/src/messages.rs`)

- Replace `SenderKind` with `enum MessageGroup { Contact, Code, Other }`.
- `fn group(conv: &Conversation, newest_body: &str, contacts: &ContactIndex) -> MessageGroup`.
- `fn extract_code(body: &str) -> Option<String>`: digits only, 4–8 of them.
- `ContactIndex::from_vcards`: number → name and photo bytes. Match on digits, using the last 9 when both numbers are longer.
- `fn format_number(raw: &str) -> String` for E.164 (`+1 437 898 4557`, `+34 612 48 31 07`, `+33 6 74 72 53 90`). Group by country-code length; leave unknown numbers as they are.
- Tests:
  - The author's examples from `Mensajes-2`.
  - `"Your Michigan Eye Institute check-in verification code: 281600."` → `Code`, `281600`.
  - `"Order #48213 shipped"` → no code.
  - A contact match with the `+1` prefix and without it.

### Chunk 5: calls on the wire and the bus

- `magnetita-proto/src/phone/telephony.rs`:
  - `CallLogRequest { since_ms }` and `CallLog { entries: Vec<CallEntry { number, name: Option, kind: In|Out|Missed|Rejected, start_ms, duration_s }> }`, bounded with `MAX_LIST`.
  - `CallAction::Dial(number)`.
  - A `CallError { reason }` reply.
  - Additive kinds; codec round-trip tests.
- `magnetitad/src/devices.rs`: `CallLog(device) -> aa{sv}`, `Dial(device, number)`, `MarkCallsSeen(device)`. Missed-unseen is kept in daemon state.
- `magnetita-client`: the matching calls; `Conversation` and calls use the contact index.

### Chunk 6: Android

- `phone/Calls.kt`:
  - Answer `CallLogRequest` from `CallLog.Calls`, at most 200 entries, newest first.
  - Dial with `TelecomManager.placeCall(Uri.fromParts("tel", n, null), Bundle())` behind `CALL_PHONE`. A `SecurityException` or a refusal becomes a `CallError`.
- `AndroidManifest.xml`: add `CALL_PHONE`. `PhonePermissions.kt` asks for it with the others.
- `core/Core.kt` `deviceName()`: `Settings.Global.getString(cr, Settings.Global.DEVICE_NAME)`, else `Build.MODEL`.
- Contacts vCard: include `PHOTO` (thumbnail, base64 JPEG ≤ 96 px) if it is not already sent. The proto bound may need raising: check `MAX` for vCard.
- Tests: `gradle testDebugUnitTest` for the call-log mapping and the dial errors. Build with `CARGO_TARGET_DIR` set as `MAG-RUST-3` did (chunk 7 fixes the script).

### Chunk 7: QR pairing in the daemon and the `MAG-RUST-3` follow-ups

- `magnetitad/src/mirror.rs`:
  - `PairQr()` makes `studio-<8 random alnum>` and a 10-char password, and returns `WIFI:T:ADB;S:<name>;P:<password>;;`.
  - Browse `_adb-tls-pairing._tcp` for that name (existing `mirror_discovery.rs` parse), then `adb pair ip:port password`, then `adb connect` to the connect advertisement, and remember the endpoint.
  - `PairState` follows each step.
  - Expires at 120 s. `PairQrCancel()` stops it.
  - Code pairing: `Pair(code)` also sets `PairState`.
  - Tests with a fake avahi output and a fake adb.
- `ListApps` moves to its own worker thread.
- `magnetita-android/.../build-native.sh`: find the target dir from `cargo metadata --format-version 1` `target_directory`.

### Chunk 8: window, Dispositivos

- All from board `Dispositivos-2`:
  - Sidebar: the app name on top, and the footer plate inside the 16 px bottom inset.
  - Device card: name, `"Conectado · cifrado"`, `"Wi-Fi · <ip>"`.
  - Media card in the Now Bar look.
  - The options popover.
  - The adb row.
- Pairing dialog from board `Vincular-adb`: QR via `controls::qr`, the code boxes and the four states.
- Animated icons per the spec, all honouring reduced motion.
- Opening the dialog from Ajustes too.

### Chunk 9: window, Mensajes and Llamadas, cut text, validation

- `Mensajes-2`:
  - Tabs, search, the code rows with `"Copiar"` (clipboard), photos and formatted numbers.
  - The sidebar count sums `"Contactos"`.
- `Llamadas`: history, the search field and `"Llamar"`, the dialling card, `MarkCallsSeen` on open, and the sidebar count.
- `assert_no_cut_labels` over every page at the window's minimum width and at 940 px.
- `MAGNETITA_FAKE=1`: the boards' data. Extend the smoke with Llamadas and the pairing dialog.
- `VALIDATION.md` rows:
  - `VAL-MAG-RUST-12`: Devices page and media card on the real phone.
  - `VAL-MAG-RUST-13`: QR pairing from the app, then `"Pantalla completa"` with no tap on the phone, and input.
  - `VAL-MAG-RUST-14`: code pairing.
  - `VAL-MAG-RUST-15`: Mensajes tabs with real SMS, codes copied.
  - `VAL-MAG-RUST-16`: call history and dialling from the PC.
  - `VAL-MAG-RUST-17`: scroll inertia and hover in Magnetita and one other app.

### Delivery end

- [ ] `cargo fmt`; `python3 scripts/session-checks.py magnetita celestina` (plus `celestina-style` guards); gradle unit tests.
- [ ] Smokes one at a time: `--only magnetita`, and the shell's, because the toolkit changed.
- [ ] Nest screenshots at scale 1 and 1.5 beside the boards.
- [ ] `/simplify`; `stop-slop` on the docs.
- [ ] Review `MAG-RUST-4.R`, at most 2 rounds.
- [ ] Evidence `docs/evidence/<date>-mag-rust-4.md` with model, effort, rounds, defects and the run count.
- [ ] The ledger row.
- [ ] The landing command for the author.
