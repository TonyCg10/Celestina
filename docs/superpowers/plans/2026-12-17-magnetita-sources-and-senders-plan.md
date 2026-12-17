# Magnetita mirror sources and message senders — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use `- [ ]`.

**Goal:** Messages split into people and automated senders. Mirror of the whole phone or of one app, started from the PC over adb, with input through scrcpy's control channel. Close the `MAG-RUST-1` deviations.

**Architecture:**
- A pure sender rule in `magnetita-client`.
- A new adb source in `magnetitad` that speaks the scrcpy server protocol and feeds the existing mirror FIFO.
- Additive `Mirror1` calls.
- Window changes in `magnetita/rust`.

**Tech stack:** Rust; zbus; scrcpy server 5.x (`/usr/share/scrcpy/scrcpy-server`); `adb`; `celestina-app`.

**Spec:** [`../specs/2026-12-17-magnetita-sources-and-senders-design.md`](../specs/2026-12-17-magnetita-sources-and-senders-design.md). The approved boards are listed in its header.

## Global Constraints

- Branch from `main` after `MAG-RUST-2` landed; open the session worktree with `scripts/worktree.sh open <project> MAG-RUST-3`. Prefix and kind follow the ledger and `docs/contracts/landing.md`; read them only at landing.
- One delivery, one landing.
- `cargo` jobs: 3 (`CARGO_BUILD_JOBS=3`). At most two sessions compiling. One smoke at a time. Measure and land with load < 8.
- Never run against the author's live session, live `magnetitad` or the phone. Real-phone checks are `VALIDATION.md` rows.
- Never kill a parent pid you looked up.
- `land-unit.py` is refused by the permission classifier: hand the author the exact command.
- Product copy is Spanish and exactly as in the spec. Repo text is English.
- `unsafe` stays where it is today. No new dependency unless the manifest justifies it.

## Review Focus

1. A mismatched scrcpy server version, or a missing `/usr/share/scrcpy/scrcpy-server`: `StartLinkFrom` fails with a reason the window shows; no hang.
2. adb lost mid-mirror: the source ends, `LinkState` goes to failed with a reason, and the next `StartLink` retries.
3. A drag faster than the control socket: moves coalesce as in `mirror_input.rs`, and releases are never dropped.
4. A conversation with mixed addresses (one long number plus one alpha sender): Person.
5. `ListApps` on a slow phone: the picker shows loading, and Cancel works while the call is in flight.

## Delivery → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| MAG-RUST-3 · fuentes del espejo y remitentes | 1–7 | 1 |

## Model table (heuristic estimate)

| Chunk | Model | Effort | Why |
|---|---|---|---|
| Session MAG-RUST-3 | Opus 5.5 | medium | protocol work and concurrency in the daemon |
| 1 sender rule + messages A | Sonnet 5.5 | medium | pure rule and views |
| 2 scrcpy protocol codec | Sonnet 5.5 | medium | byte formats with tests |
| 3 adb source in the daemon | Opus 5.5 (session) | high | process, socket and thread lifetimes |
| 4 Mirror1 calls + routing | Sonnet 5.5 | medium | additive bus |
| 5 window: buttons, menu, picker | Sonnet 5.5 | medium | views over the existing controls |
| 6 deviations | Sonnet 5.5 | medium | small view fixes |
| 7 input-off signal + VAL rows | Sonnet 5.5 | medium | additive proto message, Kotlin one-liner |
| Review MAG-RUST-3.R | Opus 5.5 for Sonnet chunks; Sonnet 5.5 for chunk 3 | high | different from the implementer |

### Chunk 1: sender rule and messages variant A

- Files:
  - `celestina-rs/crates/magnetita-client/src/devices.rs`: add `Conversation.addresses: Vec<String>`, parsed from the existing `addresses` key.
  - `celestina-rs/crates/magnetita-client/src/messages.rs`: add `pub enum SenderKind { Person, Automated }` and `pub fn sender_kind(addresses: &[String]) -> SenderKind`.
  - `magnetita/rust/src/messages.rs`, `copy.rs`, `app.rs` (sidebar count), `fake.rs` (the board's ten conversations).
- Tests `sender_kind_*`:
  - `"+34 612 48 31 07"` → Person.
  - `"BBVA"` → Automated.
  - `"22374"` → Automated.
  - `["+34600000000", "BBVA"]` → Person.
  - `"(612) 483-107"` → Person.
- Tests `messages_tabs_*`:
  - Personas is first.
  - The count per tab is right.
  - The sidebar sums Personas.
  - Separators follow local days.
- `cargo test -p magnetita-client sender_kind`; `cargo test -p magnetita-rust messages`.

### Chunk 2: scrcpy protocol codec (pure)

- File: `celestina-rs/crates/magnetitad/src/mirror_adb/proto.rs`.
- Server arguments: `scid`, `log_level=info`, `video=true`, `audio=false`, `control=true`, `tunnel_forward=true`, `send_device_meta=false`, `send_frame_meta=false`, `send_dummy_byte=true`, `video_codec=h264`, and for an app `new_display` plus `start_app=<package>`.
- Control encoding: inject touch, inject keycode, back or screen-on. List-apps output parser.
- Take the formats from scrcpy's `doc/develop.md` and the server sources of the installed version. Pin them in tests with byte literals.
- `cargo test -p magnetitad mirror_adb::proto`.

### Chunk 3: adb source

- File: `mirror_adb.rs`. Reuse the existing endpoint search and `connect` (`mirror.rs` `spawn_screen_off`), and `subprocess::spawn_grouped`.
- Steps:
  1. `adb push`.
  2. `adb forward tcp:0 localabstract:scrcpy_<scid>`.
  3. `adb shell CLASSPATH=… app_process / com.genymobile.scrcpy.Server <version> …`.
  4. Connect the video socket, then the control socket.
  5. A reader thread copies video into the FIFO path the window gets in `LinkVideo`.
  6. A writer thread drains a bounded control queue.
- Stop removes the forward and reaps the group.
- The screen-off scrcpy is not started while the adb source runs. The server's `power_off_on_close=false` / `screen_off` options are left to the builder.
- Tests against a fake server (a loopback listener playing the dummy byte, a video blob and a control sink): `adb_source_starts`, `adb_source_reports_version_mismatch`, `adb_source_ends_on_eof`.

### Chunk 4: Mirror1 calls and routing

- `StartLinkFrom`, `ListApps`, `AdbReady` as in the spec. `LinkTouch`, `LinkKey` and `LinkGlobal` go to the adb source when it is active, else to the own wire.
- Client side: `magnetita-client` adds `start_link_from`, `list_apps` and an `adb_ready` watch.
- Tests on the existing stand-in `Mirror1` in `devices.rs`.

### Chunk 5: window

- Device card:
  - `"Pantalla completa"` and `"Una app"` with its menu.
  - The no-adb line.
  - The picker as a modal (search, a grid of initial tiles, loading, error).
- `MAGNETITA_FAKE=1`:
  - The apps are the board's twelve.
  - `AdbReady` toggles with `MAGNETITA_FAKE_ADB=0`.
- Smoke `celestina/scripts/smoke/magnetita.sh` gains the picker.

### Chunk 6: MAG-RUST-1 deviations

- The spec's list.
- Screenshots in the nest, beside the boards.

### Chunk 7: input-off signal and validation

- An additive mirror message `InputUnavailable` in `magnetita-proto`.
- `MirrorInput.kt`'s absence sends it when a touch arrives and no service instance exists. `magnetita-android` builds with its own script; do not install it on the phone.
- The window shows the spec's line.
- New `VALIDATION.md` rows in `magnetita/`:
  - `VAL-MAG-RUST-6`: messages tabs on the real phone.
  - `VAL-MAG-RUST-7`: whole phone from the PC with no tap on the phone, plus input.
  - `VAL-MAG-RUST-8`: one app from the PC on a virtual display, plus input.
  - `VAL-MAG-RUST-9`: one app from the phone.
  - `VAL-MAG-RUST-10`: the input-off line with the accessibility service off.

### Delivery end

- [ ] `cargo fmt`; `python3 scripts/session-checks.py magnetita` (and every project whose crate changed).
- [ ] Smokes, one at a time.
- [ ] Nest screenshots at scale 1 and 1.5 beside the boards.
- [ ] `/simplify`; `stop-slop` on the docs.
- [ ] Review `MAG-RUST-3.R`, at most 2 rounds.
- [ ] Evidence `docs/evidence/<date>-mag-rust-3.md`, with model, effort, rounds and defects.
- [ ] The ledger row.
- [ ] The landing command for the author.
