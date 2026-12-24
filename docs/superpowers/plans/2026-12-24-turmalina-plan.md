# Turmalina Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Turmalina, the suite's hub for peripherals (resident daemon, Logitech HID++, DualSense and Galaxy Buds drivers, a row for every other peripheral, the window, the bar piece), landed once, so the author can uninstall Solaar.

**Architecture:** One branch `unit/suite/TUR-1`. Pure crates in `celestina-rs/crates`: `turmalina-core` (model), `turmalina-hidpp`, `turmalina-dualsense`, `turmalina-buds` (protocols over byte transports), `turmalina-client` (bus contract), `niri-client` (niri's socket). The daemon `celestina-rs/crates/turmalinad` does all IO. The window is the package `turmalina/` (own workspace, binary `turmalina`) on `celestina-app`. The shell gains the piece `peripherals` over `turmalina-client`.

**Tech Stack:** Rust (toolchain as `pirita/rust-toolchain.toml`), `celestina-app`, `celestina-app-kit`, `celestina-ui`, `celestina-paint`, `celestina-core` (activation), `zbus` 5 (`async-io`, `blocking-api`; `p2p` in tests), `serde`, `serde_json`, `toml`, `rustix` (`fs`, `event`), `evdev` at the version `magnetitad` locks. No new dependency.

**Spec:** [`docs/superpowers/specs/2026-12-24-turmalina-design.md`](../specs/2026-12-24-turmalina-design.md). Look: `/home/toni/CODIGO/previews/2026-12-24-turmalina/index.html` (approved 1A, 1C, 2, 3, 4, 5, 6, 7, 8A–8D; every string and size is in `template.html` beside it) and `/home/toni/CODIGO/previews/2026-12-24-turmalina/barra.html` (approved variant A and the notice; source `barra-template.html`). Hardware bytes: `/home/toni/CODIGO/spikes/2026-12-24-hub-dispositivos/{dump.txt,buds.txt}`. Precedents: [`2026-12-20-pirita-plan.md`](2026-12-20-pirita-plan.md) (new package, registry, liquid glass window, `Own`/inherit rows), [`2026-12-16-magnetita-rust-plan.md`](2026-12-16-magnetita-rust-plan.md) and `celestina-rs/crates/magnetitad` (daemon, service unit, deploy, `uinput`, bus contract, fake source).

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One session, one worktree: `sh scripts/worktree.sh open suite TUR-1`. Never edit the canonical checkout. `python3 scripts/agent-context.py PATH` and `code-map PATH` before an area, then `rg`.
- Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `TUR-1`, prefix `suite:`, born `active`, evidence `docs/evidence/2026-12-24-tur-1.md`; columns as the `PIR-1` row. Subjects `suite-milestone:`. Landing is the author's: `python3 scripts/land-unit.py unit/suite/TUR-1 --kind milestone --summary "..."`; the session never lands or pushes.
- Deliveries (`docs/standards/verification.md`, "Deliveries"): a chunk is a commit checked only with `cargo check` and filtered tests of what it touched. Battery (`cargo fmt`, then `python3 scripts/session-checks.py turmalina`, plus `celestina` for the shell piece), `/simplify`, review, landing: once, all chunks done. Any extra landing: ask the author first.
- **No smoke, no nest, no screenshots, nothing in the background** (author, 2026-12-17). Evidence says no smoke ran and lists what nobody saw on screen.
- **Hardware.** A test never opens `/dev/hidraw*`, `/dev/uinput`, a Bluetooth socket, the session or system bus, `$NIRI_SOCKET`, `/sys` or `/proc`. Protocol crates take a transport trait; the daemon's discovery and the busy rule take a root path (a temporary tree in tests); buses are p2p `zbus` pairs; niri is a socket pair. The session never runs `turmalinad` or `turmalina` (not even `--help`) against the real session and never writes to a device. The one run on real hardware is the author's, at the hardware check after chunk 15.
- **References.** Solaar, logiops, `dualsensectl`, the kernel's `hid-playstation.c` and GalaxyBudsClient may be read for protocol facts (ids, offsets, orders). No line is copied or translated; structure and names are ours. A fact taken from one is cited in a comment by project and file, not pasted.
- Protocol facts in this plan marked *(recalled)* come from memory, not from the spike. Before the chunk that writes with one, check it against a reference and against `dump.txt`/`buds.txt` where a frame exists; a mismatch goes to the evidence.
- Machine: `CARGO_BUILD_JOBS=3`; at most two sessions compiling; never kill a process found by looking up a parent pid; stop only what the session started.
- No `unsafe`. No production `unwrap`/`expect`/`panic!`, no `#[allow]`. New source files start with a 1–2 line header; comments say only what the code does not (`docs/standards/architecture.md`, "Comments"). Every dependency justified in a manifest comment.
- Bounds: every request to a device has a 1.5 s timeout; every read from a device, a bus peer, niri, `/sys` or the settings file is length-bounded; device and compositor text is truncated (names 64 bytes) before it is stored or sent. A device thread that fails logs once per state change and never takes the daemon down.
- Blocking IO never on the window's UI thread (`celestina-app-kit::worker`) nor on the shell's.
- Writes: temporary file in the same folder, then rename; the settings file is mode 0600.
- Copy Spanish in `turmalina/src/copy.rs` and the shell's `copy.rs` (heads `// language-contract: product-copy`), exactly the previews' strings. Spanish in docs only as quoted code-span literals. The daemon's notification text is product copy too: it lives in `turmalinad/src/copy.rs` with the same head.
- No token change. Missing values are named constants marked `"token candidate"`: side list 240, device tile 72 with radius 18 and glyph 40, key cap 34 with radius 9, swatch 28, nested gesture row inset 42, value column 64, slider width 240.
- Crate size: run `python3 scripts/check-crate-size.py` before chunk 1 and after chunks 16 and 19; record the figures. Controls the window needs and the toolkit lacks are built in `turmalina/src`, not in `celestina-app`.
- Root `AGENTS.md` at its budget: add nothing without removing as much.
- Subagent prompts start `"Responde en modo caveman: frases cortas, sin relleno"`; carry the chunk text, files, these constraints and the commands; say not to read `docs/contracts/landing.md`, the ledger or the root `AGENTS.md` whole, never to write plans, never `git stash`; they run only `cargo check` and filtered tests and report what they did not verify. No `effort` on subagents.

## Review Focus

- A slot that reconnects gets its diverted controls, raw XY and differing settings again, once (`reconnect_reapplies_volatile_state`).
- A press with movement under the threshold is `press`; past it, one direction once per press; a release always ends the gesture (`gesture_table`).
- With a process named `solaar` holding the receiver's node, nothing is diverted (`solaar_holding_the_node_blocks_diverts`).
- With another process holding the gamepad's node, no output report is written (`busy_gamepad_gets_no_report`).
- `Command` runs an argv with no shell, bounded in time and output; a chord has at most 4 keys; device text over 64 bytes is cut (`command_never_reaches_a_shell`, `device_text_is_bounded`).
- A set to the Buds is sent only for a capability the last status frame carried (`no_set_without_status`).
- A profile overlay writes to the device only the fields that differ from what is applied (`focus_change_writes_only_the_difference`).
- The settings file keeps unknown keys, is 0600 and survives a truncated write (`settings_round_trip_keeps_unknown_keys`, `settings_write_is_atomic`).
- A set that fails leaves the window's control at the device's value with one notice.
- The bar piece is absent above 20 %, present at or under it, and shows the charging glyph while charging (`piece_is_absent_above_the_threshold`).

## Deliveries → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| TUR-1 · daemon, drivers, window and bar piece, ready for validation | 1 registry and scaffold; 2 model; 3 actions, gestures, profiles, settings; 4 HID++ base; 5 HID++ mouse features; 6 HID++ keyboard features and receiver; 7 Bolt pairing; 8 DualSense; 9 Buds; 10 niri client; 11 bus contract; 12 daemon core; 13 daemon Logitech; 14 daemon actions and profiles; 15 daemon gamepad, earbuds, notices; hardware check (author); 16 window base; 17 window mouse; 18 window keyboard, earbuds, gamepad, pairing; 19 bar piece; 20 docs and production | 1 |

Retiring Solaar (VAL-TUR-9) is the author's step outside the repository; it is not a landing.

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session TUR-1 | Opus 5.5 | medium | resident daemon: threads per device, key injection, reconnects |
| 1 registry and scaffold | session | medium | registry guards, many small files |
| 2 model; 3 actions, gestures, profiles | Sonnet 5.5 (subagent) | medium | pure, table tests |
| 4, 5, 6 HID++ | Sonnet 5.5 (subagent) | medium | pure codec against recorded frames |
| 7 Bolt pairing | session | high | recalled protocol, first write path to check |
| 8 DualSense; 9 Buds | Sonnet 5.5 (subagent) | medium | pure codecs |
| 10 niri client; 11 bus contract | Sonnet 5.5 (subagent) | medium | small, typed |
| 12–15 daemon | session | medium; high in 13 and 14 | concurrency, IO, bounds |
| 16–18 window | Sonnet 5.5 (subagent) | medium | views from an approved preview |
| 19 bar piece | Sonnet 5.5 (subagent) | medium | one piece and a sheet on existing patterns |
| 20 docs and production | session | medium | scripts, validation rows |
| TUR-1.R final review | Sonnet 5.5 | high | different from the implementer; 2 rounds at most |

## Protocol notes

**HID++ (from the spike unless marked).** Long report `0x11`, 20 bytes: `[0x11, slot, feature index, function << 4 | software id, 16 params]`. Slot 1–6 behind a receiver, `0xFF` for the receiver itself and for a device reached directly. An answer repeats bytes 1–3. Errors: `[.., 0x8F, feature index, function|sw, code]` (HID++ 1.0; code `0x09` = slot empty or asleep) and `[.., 0xFF, feature index, function|sw, code]` (2.0). Root `0x0000`: fn 0 `getFeature(id)` → index, type, version; fn 1 ping → major, minor, echo. Feature set `0x0001`: fn 0 count; fn 1 id at index. Name `0x0005`: fn 0 length; fn 1 chars from offset. Controls `0x1b04`: fn 0 count; fn 1 info at index → cid (2), task (2), flags (`0x01` mouse, `0x02` fkey, `0x04` hotkey, `0x08` fn-toggle, `0x10` reprogrammable, `0x20` divertable, `0x40` persistently divertable, `0x80` virtual), position, group, group mask, more flags (`0x01` raw XY, `0x02` force raw XY). DPI `0x2201`: fn 1 list → `00 00c8 e032 1f40` (200, step 50, 8000); fn 2 current → sensor, dpi, default.

*(recalled)* Firmware info `0x0003` fn 0 → unit id at params 1–4, model ids after. Battery `0x1004` fn 1 → percent, level flags, charging state (0 discharging, 1 charging, 3 full), external power; event 0 is the same payload. `0x1b04` fn 3 `setCidReporting(cid, flags, remap cid)` with flags `0x01` divert + `0x02` valid, `0x10` raw XY + `0x20` valid; event 0 = up to four pressed cids (u16 big-endian, zero-filled), event 1 = raw XY (dx, dy as i16 big-endian). `0x2201` fn 3 set(sensor, dpi). SmartShift `0x2110` fn 0 → mode (1 free spin, 2 ratchet), auto-disengage (`0xFF` never), default; fn 1 set. Hi-res wheel `0x2121` fn 1 mode → bit 0 divert, bit 1 high resolution, bit 2 invert; fn 2 set. Thumb wheel `0x2150` fn 1 status; fn 2 set(divert, invert); event 0 rotation (i16). Backlight `0x1982` fn 0 config, fn 1 set, fn 2 info. Fn inversion `0x40a3` fn 0 get(host `0xFF`) → host, state, default; fn 1 set. Hosts `0x1814` fn 0 → count, current; fn 1 set (no answer: the device leaves). Host names `0x1815` fn 1 host info, fn 3 name chunk. Receiver: connection notice sub-id `0x41` (short report `0x10`); writing register `0x02` value `0x02` asks for a notice per paired slot. Bolt pairing: discovery register `0xC0`, pairing register `0xC1`, notices `0x4F` (device found), `0x4D` (passkey), `0x4E` (status).

**DualSense** *(recalled; check `hid-playstation.c`)*. USB output report `0x02`: flags 0 (bit 0 rumble, bit 2 right trigger, bit 3 left trigger), flags 1 (bit 0 mic light, bit 2 light bar, bit 4 player lights), motors, mic light, right trigger block (mode + 10 params), left trigger block, light-bar setup, brightness, player lights, RGB. Bluetooth: report `0x31`, sequence tag, tag `0x10`, the same body, CRC-32 over `0xA2` plus the report in the last 4 bytes (little-endian), 78 bytes. Trigger mode `0x00` off, `0x01` continuous (start, force).

**Buds** (from `buds.txt`). Frame: `0xFD`, length low, length-and-flags high (`0x40` and `0x80` seen), message id, payload, 2 CRC bytes, `0xDD`. Id `0x61` carries both bud batteries at payload bytes 2 and 3 (`0x64 0x64`); `0x60` is the short status *(recalled)*. Set ids come from the reference for the newest model it lists and are confirmed read-only first (chunk 9, chunk 15).

## Delivery TUR-1

### Chunk 1: registry and scaffold

**Files:** `docs/projects.toml` (new `[[projects]]` "Turmalina" as Magnetita's block: `path = "turmalina"`, `commit_prefix = "turmalina"`, `source_roots`/`commit_roots` with `turmalina/` and the six `turmalina*` crates plus `celestina-rs/crates/niri-client`, component scope `turmalinad`, `cargo_manifests` with the daemon's, `artifact_paths = ["celestina/target/release/turmalina", "celestina-rs/target/release/turmalinad"]`, production inputs as Magnetita's with names changed plus `turmalina/turmalinad.service` and `turmalina/udev/70-turmalina.rules`); `turmalina/{Cargo.toml,Cargo.lock,rust-toolchain.toml,AGENTS.md,README.md,STATUS.md,ROADMAP.md,VALIDATION.md,org.celestina.Turmalina.desktop,turmalinad.service}`; `turmalina/udev/70-turmalina.rules`; `turmalina/scripts/{build,verify,deploy,complete,status}-production.sh` from Magnetita's with names changed; `turmalina/src/{main.rs,lib.rs,copy.rs}`; the seven crates' `Cargo.toml` and `src/lib.rs` (or `main.rs`) and the workspace members; `celestina-style/icons/{mouse,keyboard,headphones}.svg` (Lucide, the suite's 2.5 stroke; shapes in the preview's `build.py`); `celestina-style/icons/apps/org.celestina.Turmalina.svg` (the icon the author approved; ask the coordinator for its path before this chunk, do not draw one); ledger row.

**Interfaces (produced):** every crate compiles empty; `turmalina` parses the shared words (`celestina-app-kit::args`); `copy.rs` holds `APP_NAME = "Turmalina"`. The udev rule: `KERNEL=="hidraw*", ATTRS{idVendor}=="046d", TAG+="uaccess"`; the same for `054c` with products `0ce6` and `0df2`; the Bluetooth forms by `KERNELS=="*:054C:0CE6.*"` and `*:054C:0DF2.*`, and `*:046D:*`; `KERNEL=="uinput", TAG+="uaccess"`.

- [ ] `python3 scripts/check-crate-size.py`; note the figures.
- [ ] Write the files; `bash scripts/check-architecture-contract.sh`; `cargo check --manifest-path turmalina/Cargo.toml`; `cargo check -p turmalinad` in `celestina-rs`.
- [ ] Commit `suite-milestone: Register Turmalina and scaffold its packages`.

### Chunk 2: model (`turmalina-core`)

**Files:** `turmalina-core/src/{lib.rs,id.rs,kind.rs,capability.rs,bounded.rs}` + tests.

`DeviceId` (opaque string built by `logitech(model, unit)`, `bluetooth(addr)`, `usb(vendor, product, serial)`; at most 64 bytes, `[a-z0-9:._-]`). `Kind { Mouse, Keyboard, Earbuds, Gamepad, Other }`. `Capability` as the spec's list, each with range and value, `serde` both ways. `Device { id, name, kind, connection: Connection { Receiver(String), Usb, Bluetooth }, connected, note: Option<Note>, capabilities: Vec<Capability> }` with `Note { SolaarHoldsIt, BusyElsewhere, NoDriver }`. `SetValue` (one variant per settable capability field). `bounded::text(&str, max) -> String` cuts on a char boundary.

- [ ] Tests first: `capability_round_trips_through_serde`, `device_text_is_bounded`, `device_id_rejects_other_bytes`, `set_value_names_one_field`.
- [ ] `cargo test -p turmalina-core`; commit `suite-milestone: Add Turmalina's device model`.

### Chunk 3: actions, gestures, profiles, settings (`turmalina-core`)

**Files:** `turmalina-core/src/{action.rs,gesture.rs,profile.rs,settings.rs,keys.rs}` + tests.

`Action` as the spec; `Gestures { press, up, down, left, right }` holds only non-gesture actions (type-enforced). `NiriAction` the spec's subset. `Chord(Vec<KeyName>)`, at most 4; `keys.rs` maps `KeyName` (letters, digits, F1–F24, modifiers, arrows, Enter, Tab, Space, Escape, Backspace, Delete, Home, End, PageUp, PageDown, media keys) to Linux key codes. `gesture::Recogniser::new(dpi)`, `press()`, `motion(dx, dy) -> Option<Direction>`, `release() -> Option<Press>`; threshold = 50 counts at 1000 dpi, scaled linearly. `Profile { bindings: Map<ControlId, Field<Action>>, pointer_speed, wheel, thumb_wheel }` with `Field<T> = Inherit | Own(T)`; `resolve(base, overlay) -> Effective`; `diff(applied, wanted) -> Vec<SetValue>`. `Settings { hidden: Set<DeviceId>, devices: Map<DeviceId, DeviceSettings { base, apps: Map<AppId, Profile>, values } > }`; `parse(&str)` keeps unknown tables in a side value and `write()` puts them back; input over 1 MiB is refused.

- [ ] Tests first: `gesture_table` (rows: no motion → press; 60 right → Right once; diagonal picks the larger axis; second crossing ignored; release resets), `threshold_scales_with_dpi`, `gestures_cannot_nest`, `resolve_prefers_own`, `diff_is_empty_when_equal`, `settings_round_trip_keeps_unknown_keys`, `chord_over_four_keys_is_refused`.
- [ ] `cargo test -p turmalina-core`; commit `suite-milestone: Add Turmalina's actions, gestures and profiles`.

### Chunk 4: HID++ base (`turmalina-hidpp`)

**Files:** `turmalina-hidpp/src/{lib.rs,message.rs,transport.rs,error.rs,root.rs,device.rs,battery.rs}`, `tests/fixtures/` (frames rebuilt from `dump.txt`: each answer as the 16 printed bytes after the 4-byte head).

`trait Transport { fn send(&mut self, &[u8; 20]) -> Result<()>; fn recv(&mut self, timeout) -> Result<Option<Vec<u8>>>; }`. `Link::call(slot, feature_index, function, params) -> Result<[u8; 16], HidppError>` matches the answer by slot, index and function|sw and skips unrelated reports, returning them as `Event`s through `Link::events()`. `FeatureTable::read(link, slot)`; `Device::identify` → name, unit id, `Kind` (keyboard if `0x40a3`/`0x4521`/`0x4540` present, mouse if `0x2201`). `battery::read` and `battery::from_event`.

- [ ] Tests first, on a scripted transport fed with the fixtures: `feature_table_of_the_mx_master_3s` (index of `0x1b04` is 9, of `0x2201` is 13), `feature_table_of_the_mx_keys_s`, `name_is_read_in_chunks`, `empty_slot_is_error_09`, `unrelated_reports_become_events`, `timeout_is_an_error`, `battery_reads_70_and_20`.
- [ ] `cargo test -p turmalina-hidpp`; commit `suite-milestone: Add the HID++ link and feature table`.

### Chunk 5: HID++ mouse features

**Files:** `turmalina-hidpp/src/{controls.rs,dpi.rs,wheel.rs,thumb_wheel.rs,names.rs}` + tests.

`controls::list` → `Control { cid, task, divertable, raw_xy, virtual_, reprogrammable }` (the 8 of the mouse, 21 of the keyboard); `controls::divert(cid, on, raw_xy)`; `controls::event` → `Pressed(Vec<Cid>)` / `RawXy(dx, dy)`. `dpi::range`, `get`, `set`. `wheel::{get, set}` for SmartShift (`0x2110`; `0x2111` if that is what the device has) and the hi-res mode. `thumb_wheel::{get, set, event}`. `names.rs`: `control_name(cid) -> Option<&'static str>` keys into `copy` ids for the cids of the spike (`0x52` middle, `0x53` back, `0x56` forward, `0xc3` gesture, `0xc4` wheel mode, `0xd7` virtual gesture; the keyboard's 17 by task id); an unknown cid is `"Botón N"` in the window.

- [ ] Check every *(recalled)* function id used here against a reference; note mismatches.
- [ ] Tests first: `controls_of_the_mouse_from_the_dump` (5 with raw XY), `dpi_list_is_200_to_8000_step_50`, `dpi_current_is_800`, `divert_request_bytes`, `pressed_event_lists_cids`, `raw_xy_is_signed`, `smartshift_ff_means_never`.
- [ ] Commit `suite-milestone: Add HID++ controls, pointer speed and wheels`.

### Chunk 6: HID++ keyboard features and receiver

**Files:** `turmalina-hidpp/src/{backlight.rs,fn_inversion.rs,hosts.rs,receiver.rs}` + tests.

`backlight::{get, set}` → on, auto, level, levels, timeout (decode against `01 1d 3d 03 00 01 06 00 06 00 06` and `08 01 05 00 03 00 06 00 3c` of the dump; a field that cannot be placed with confidence is left out of the capability and said in the evidence). `fn_inversion::{get, set}` (`ff 00 01 01`). `hosts::{list, names, switch}`. `receiver::Receiver`: kind (Bolt `c548`, Unifying `c52b`/`c532`), `ask_for_slots()`, `on_report()` → `SlotConnected(slot, wpid)` / `SlotGone(slot)`.

- [ ] Tests first: `backlight_decodes_the_dump`, `fn_inversion_reads_off`, `hosts_are_three_current_zero`, `connection_notice_marks_the_slot`.
- [ ] Commit `suite-milestone: Add HID++ backlight, hosts and the receiver`.

### Chunk 7: Bolt pairing

**Files:** `turmalina-hidpp/src/pairing.rs` + tests.

A state machine: `start(timeout 30 s)` → `Found { name, kind, address }` → `pair(address)` → `Passkey(PasskeyKind::Digits(String) | Clicks(Vec<Side>))` → `Done(slot)` | `Failed(reason)`; `cancel()`. Requests and notices per the references (*(recalled)* ids above). Nothing here is sent in a test.

- [ ] Read the Bolt pairing exchange in two references; write the message layout as a table in the module's header comment (facts, not code).
- [ ] Tests first on a scripted transport: `discovery_then_pair_then_done`, `passkey_digits_for_a_keyboard`, `passkey_clicks_for_a_mouse`, `cancel_stops_discovery`, `timeout_fails`.
- [ ] Commit `suite-milestone: Add Bolt pairing`.

### Chunk 8: DualSense (`turmalina-dualsense`)

**Files:** `turmalina-dualsense/src/{lib.rs,report.rs,crc.rs,busy.rs}` + tests.

`Output { light: Option<Rgb>, brightness: Option<Level>, player: Option<u8>, mic_light: Option<bool>, triggers: Option<Resistance { None, Soft, Medium, Strong }>, rumble: Option<u8> }`; `report::usb(&Output) -> [u8; 48]`, `report::bluetooth(&Output, seq) -> [u8; 78]`; only the flags of set fields are raised. `crc::crc32`. `busy::holders(proc_root, node_path, own_pid) -> Vec<Pid>` reads `<proc_root>/*/fd/*` links.

- [ ] Check offsets against `hid-playstation.c`; tests first: `only_set_fields_raise_flags`, `bluetooth_report_ends_in_its_crc` (CRC-32 of `"123456789"` is `0xCBF43926`), `player_number_maps_to_lights`, `holders_ignores_own_pid` (temporary tree with symlinks).
- [ ] Commit `suite-milestone: Add the DualSense output reports`.

### Chunk 9: Buds (`turmalina-buds`)

**Files:** `turmalina-buds/src/{lib.rs,frame.rs,crc.rs,status.rs,set.rs}`, fixtures from `buds.txt`.

`frame::Decoder::push(&[u8]) -> Vec<Frame { id, flags, payload }>` (resyncs on `0xFD`, drops a frame whose CRC or end byte is wrong, bounds a frame to 1 KiB); `frame::encode(id, payload)`. `status::Extended::parse(payload)` → bud batteries, case battery, noise mode, and the other fields the reference places for this model; a field outside the payload's length is `None`. `set::{noise, ambient_level, equaliser, pinch, volume_swipe, wear_pause, find}` → frames.

- [ ] Find which CRC-16 variant matches the three complete frames of `buds.txt` (`bc ea`, `c8 74`, `8b a1`); that test is the gate for `encode`.
- [ ] Tests first: `decodes_the_recorded_stream` (ids `0x61`, `0x68`, `0x77`, `0xcd`, `0xc2`, `0xf4`), `crc_matches_the_recorded_frames`, `batteries_are_100_100`, `a_bad_crc_drops_the_frame`, `oversized_length_is_dropped`, `encode_then_decode_round_trips`.
- [ ] Commit `suite-milestone: Add the Galaxy Buds frame codec`.

### Chunk 10: niri client (`niri-client`)

**Files:** `celestina-rs/crates/niri-client/src/{lib.rs,request.rs,events.rs}` + tests.

Read `celestina-rs/crates/selenita-core/src/niri.rs` (the request exchange) and `celestina/src/providers/niri.rs` (the event stream) first; neither is changed. `Client::connect(path)`; `action(&NiriAction-shaped enum of this crate) -> Result<()>` (one JSON line, one reply line, 2 s timeout, reply bounded to 64 KiB); `Events::open(path)` → iterator of `Focused { app_id: Option<String> }` and `Windows(Vec<AppId>)`, text bounded to 128 bytes. `turmalina-core::NiriAction` converts into this crate's enum in the daemon.

- [ ] Tests first over a `UnixStream::pair`: `action_sends_one_json_line`, `error_reply_is_an_error`, `focus_change_yields_app_id`, `oversized_line_is_dropped`.
- [ ] Commit `suite-milestone: Add a niri client crate for the daemon`.

### Chunk 11: bus contract (`turmalina-client`)

**Files:** `turmalina-client/src/{lib.rs,contract.rs,proxy.rs,fake.rs}` + tests.

Name `org.celestina.Turmalina.Daemon` (not the window's activation name), path `/org/celestina/Peripherals`, interface `org.celestina.Peripherals1`. Methods: `Snapshot() -> s` (JSON of `Vec<Device>`, version field 1); `Set(device s, value s)`; `SetBinding(device s, app s, control s, action s)` (empty app = base); `SetProfileField(device s, app s, field s)`; `AddProfile(device s, app s)`; `RemoveProfile(device s, app s)`; `OpenApps() -> as`; `Profiles(device s) -> s` (JSON map of app id to profile); `Hide(device s, hidden b)`; `Recheck()`; `PairStart() -> s`, `PairChoose(address s)`, `PairCancel()`; `TestVibration(device s)`; `Find(device s, on b)`. Signals: `Changed(device s)`, `Pairing(state s)`. Every string argument is bounded by the server (device id 64, JSON 16 KiB). `proxy::Client` (blocking) with typed wrappers; `fake::devices()` returns the preview's seven devices with their values.

- [ ] Tests first (p2p pair with a stub server): `snapshot_decodes`, `set_carries_the_typed_value`, `unknown_version_is_an_error`, `fake_matches_the_preview` (names, 70 / 20 / 100, 800 dpi).
- [ ] Commit `suite-milestone: Add Turmalina's bus contract`.

### Chunk 12: daemon core (`turmalinad`)

**Files:** `turmalinad/src/{main.rs,shutdown.rs,registry.rs,discover/{mod.rs,hidraw.rs,bluez.rs,power.rs},store.rs,bus.rs,generic.rs,copy.rs}` + tests. Read `magnetitad/src/{main.rs,shutdown.rs,signals.rs,runtime.rs}` first and follow their shape.

`discover::hidraw::scan(sys_root, dev_root)` → `Node { path, vendor, product, name, descriptor_has_report_11, bus, removable }`; an inotify watch on `dev_root` (rustix `fs::inotify`) turns into `Appeared`/`Gone`. `discover::bluez` over a `zbus` connection given by the caller: paired devices, `Connected`, `Battery1`, class and icon. `discover::power::read(sys_root)` → batteries by HID id or address. `registry::Registry`: devices by `DeviceId`, each with its capabilities and a `Changed` emitter (one owned sender thread, as `magnetitad/src/signals.rs`). `generic`: a device with no driver gets `Info`, `Battery` if published, `Note::NoDriver`; USB nodes with `removable == "fixed"` are skipped; hidden ids are skipped. `store`: loads and saves `Settings` (0600, atomic). `bus`: serves chunk 11's interface from the registry; `Set` routes to the device's driver handle and answers its result.

- [ ] Tests first: `scan_reads_a_temporary_sysfs_tree`, `fixed_usb_devices_are_skipped`, `hidden_devices_are_skipped`, `bluez_paired_device_becomes_a_row` (p2p stub), `battery_from_power_supply`, `settings_write_is_atomic`, `settings_file_is_0600`, `snapshot_over_the_bus_lists_the_registry`.
- [ ] `cargo test -p turmalinad`; commit `suite-milestone: Add the Turmalina daemon's discovery, registry and bus`.

### Chunk 13: daemon Logitech

**Files:** `turmalinad/src/logitech/{mod.rs,transport.rs,receiver.rs,device.rs,solaar.rs}` + tests.

`transport::Hidraw` (a `File` opened read-write; a reader thread feeding a bounded channel) implements `turmalina_hidpp::Transport`. One thread per receiver node owns the `Link`; commands reach it through a bounded channel. On `SlotConnected` and at start: `FeatureTable::read`, build capabilities, then `reapply`: divert each control whose effective binding is not `Default` (raw XY when it is `Gestures`), and send each setting whose stored value differs from the device's. Notifications update battery and hosts. `Set` → the feature's set, then a read-back that updates the registry. `solaar::holds(proc_root, node)`: a process whose `comm` is `solaar` with the node open; while true the driver diverts nothing and sets `Note::SolaarHoldsIt`; `Recheck` re-evaluates. A direct (cable or Bluetooth) device is a link with slot `0xFF`.

- [ ] Tests first on scripted transports: `reconnect_reapplies_volatile_state`, `solaar_holding_the_node_blocks_diverts`, `set_reads_back`, `a_silent_slot_does_not_block_another`, `battery_event_updates_the_registry`.
- [ ] Commit `suite-milestone: Add the daemon's Logitech driver`.

### Chunk 14: daemon actions and profiles

**Files:** `turmalinad/src/{act/{mod.rs,input.rs,niri.rs,command.rs,app.rs},bindings.rs,focus.rs}` + tests. Read `magnetitad/src/link_wire/input.rs` (the `uinput` device and its `InputSink` test seam) and `magnetitad/src/subprocess.rs` first.

`act::Sink` trait (keys, buttons, horizontal scroll) with the `evdev` virtual device behind it, created on first use; tests record. `act::run(&Action)`: `Niri` → `niri-client`; `Keys`/`Media`/`MouseButton` → sink (press in order, release in reverse); `OpenApp` → content activation (`celestina-core`); `Command` → child with argv, no shell, stdin and outputs null, 10 s then killed by the handle the daemon holds; `PointerSpeedCycle` and `WheelModeToggle` → driver commands. `bindings`: `Pressed(cids)` and `RawXy` events of a device feed one `Recogniser` per raw-XY control; a diverted control bound to a plain action fires on press; the thumb wheel, when its action is horizontal scroll with a speed, turns rotation into `REL_HWHEEL_HI_RES`. `focus`: `niri-client::Events` on its own thread, reconnecting with a capped back-off and one log line per state change; on `Focused` → for each pointing device `diff(applied, resolve(base, overlay))` → sets. `OpenApps` answers from the last `Windows`.

- [ ] Tests first: `press_without_motion_runs_the_press_action`, `motion_runs_one_direction_once`, `chord_presses_in_order_and_releases_in_reverse`, `command_never_reaches_a_shell` (an argument with `;` arrives as one argument), `command_is_killed_after_its_timeout`, `focus_change_writes_only_the_difference`, `no_niri_keeps_the_base`.
- [ ] Commit `suite-milestone: Add the daemon's actions, gestures and profiles`.

### Chunk 15: daemon gamepad, earbuds, notices

**Files:** `turmalinad/src/{gamepad.rs,buds.rs,notices.rs}` + tests. Read `magnetitad/src/notify.rs` first.

`gamepad`: matches `054c:0ce6`/`0df2`; battery from `discover::power`; `Set` builds an `Output` and writes the USB or Bluetooth report unless `busy::holders` is non-empty (then `Note::BusyElsewhere` and an error to the caller); settings re-applied on connect when not busy; `TestVibration` = rumble 0.4 s then zero. `buds`: for a connected device whose modalias vendor is `0075`, ask BlueZ for the vendor serial UUID through a registered `Profile1` (client role) and take the socket it hands over; on failure try the standard serial UUID; a reader thread feeds `Decoder`; capabilities come only from status frames; `Set` is refused (`no status yet`) until one arrived. `notices`: per device, a notification through `org.freedesktop.Notifications` when its lowest cell first reaches ≤ 20 % and again at ≤ 10 %; re-armed when it rises over 20 %; summary and body from `copy.rs` (the preview's strings), default action opens Turmalina by activation.

- [ ] Tests first: `busy_gamepad_gets_no_report`, `gamepad_settings_reapply_on_connect`, `no_set_without_status`, `status_frame_builds_the_capabilities`, `notice_once_at_20_and_once_at_10`, `notice_rearms_after_charging`.
- [ ] Commit `suite-milestone: Add the daemon's gamepad, earbuds and battery notices`.

### Hardware check (the author, from the branch)

- [ ] `cargo build -p turmalinad` (dev profile). Give the author, in one message: close Solaar; run `<worktree>/…/turmalinad` in a terminal; then the five checks (a gesture on the thumb button; `busctl --user call … Set` lines the session writes out for pointer speed 1600, keyboard backlight off, gamepad light green, earbuds noise control off). The author pastes the daemon's log.
- [ ] Fix what the check shows with filtered tests added first; one commit per defect. Record the check and its fixes in the evidence. If the Buds' set ids were wrong, the earbuds page ships with the rows the daemon could confirm, and the rest are listed in `turmalina/ROADMAP.md`.

### Chunk 16: window base

**Files:** `turmalina/src/{app.rs,source.rs,side.rs,page.rs,look.rs,pages/{generic.rs,empty.rs,offline.rs}}` + `tests.rs`. Read `pirita/src` (window, plates, rows, `Own` marks) and `magnetita/src/{source.rs,fake.rs,app.rs}` first.

1200×740. Side list 240 (own view, not `nav::side_list`, whose rows have no trailing value): labels `"CONECTADOS"` / `"SIN CONEXIÓN"`, glyph, name with ellipsis, battery at the end in the warning role at ≤ 20 %, offline rows at the disabled opacity, `"Añadir dispositivo"` at the foot. `source`: `turmalina-client` proxy on a worker, or `fake::devices()` under `TURMALINA_FAKE=1`; `Changed` refreshes one device. `page::build(device)`: the head plate (tile 72, state line, meta line, battery bar or the three cells, hosts segment) then one plate per capability group in the spec's order. Boards 7 (no driver, with `"Abrir Bluetooth en Cuprita"` for Bluetooth rows), 8A (offline: plates at the disabled opacity), 8D (empty).

- [ ] Tests first (layout with the fixed-advance measure, `celestina-app` `test-support`): `side_list_orders_connected_first`, `low_battery_is_warning`, `a_missing_capability_draws_nothing`, `no_driver_page_has_three_facts`, `empty_state_has_two_buttons`, `offline_page_is_dimmed`.
- [ ] `cargo test --manifest-path turmalina/Cargo.toml`; `check-crate-size.py`; commit `suite-milestone: Add Turmalina's window, side list and base pages`.

### Chunk 17: window mouse

**Files:** `turmalina/src/pages/{buttons.rs,pointer.rs}`, `turmalina/src/{action_menu.rs,dialogs.rs,profiles.rs}` + tests.

Boards 1A, 1C, 2, 3. Tabs `"Botones"` / `"Puntero y ruedas"`. A row per control with its drop-down; the gesture control's five nested rows (inset 42). Action menu (kit `menu`, submenus `"Espacio de trabajo"`, `"Ventana"`, `"Multimedia"`): the current action checked. `"Tecla o atajo…"`: the 360 modal; the next chord pressed is shown as key names and kept on `"Aceptar"`; a key outside `keys.rs` shows one notice. `"Ejecutar orden…"`: the 360 modal with one field, split into argv on spaces with double quotes honoured, no expansion. Profile selector in the top bar; under a profile, inherited rows read `"Como en todas"` and changed ones carry `"Propio"` and the return control (as Pirita's). `"Nuevo perfil para una aplicación…"` lists `OpenApps()`. Sliders: pointer speed (step 50, value `"800 ppp"`), threshold (dimmed while auto free spin is off), thumb-wheel speed. A failed set restores the device's value and shows one notice.

- [ ] Tests first: `gesture_control_has_five_nested_rows`, `menu_checks_the_current_action`, `chord_dialog_keeps_at_most_four`, `command_field_splits_quoted_arguments`, `own_mark_only_on_changed_rows`, `threshold_is_dimmed_when_auto_is_off`, `failed_set_restores_the_value`.
- [ ] Commit `suite-milestone: Add Turmalina's mouse pages and profiles`.

### Chunk 18: window keyboard, earbuds, gamepad, pairing

**Files:** `turmalina/src/pages/{keyboard.rs,earbuds.rs,gamepad.rs}`, `turmalina/src/{pairing.rs,colour.rs}` + tests.

Boards 4, 5, 6, 8B, 8C. Keyboard: backlight plate (brightness dimmed while automatic), top row as key caps (34, radius 9) with the chosen one's row under it, hosts with `"En uso"` and `"Cambiar"` (disabled on an empty slot). Earbuds: four-way noise segment, ambient level dimmed unless ambient is chosen, the rest as drawn; a row whose capability the daemon did not publish is absent. Gamepad: swatches, brightness segment, player number, mic light, trigger resistance, vibration and `"Vibrar"`; with `Note::BusyElsewhere` the light, trigger and vibration plates dim and the head says who holds it. `colour`: the 360 modal with a hue slider and a hex field. 8B: the Solaar plate with `"Volver a comprobar"` → `Recheck()`. 8C: `"Añadir al receptor Bolt"`, states searching / found (rows to choose) / passkey (digits or left-right clicks) / done / failed, `"Abrir Cuprita"` for Bluetooth.

- [ ] Tests first: `top_row_shows_seventeen_caps`, `empty_host_cannot_be_chosen`, `ambient_level_follows_the_mode`, `busy_gamepad_dims_three_plates`, `hex_field_rejects_other_text`, `pairing_modal_walks_its_states`, `solaar_plate_only_with_the_note`.
- [ ] Commit `suite-milestone: Add Turmalina's keyboard, earbuds, gamepad and pairing`.

### Chunk 19: bar piece

**Files:** `celestina/src/providers/turmalina.rs`, `celestina/src/pieces/peripherals.rs`, `celestina/src/peripherals/{mod.rs,view.rs}`, `celestina/src/pieces/mod.rs` (table, `BarCx` slice, `SheetKind`), `celestina/src/copy.rs`, `celestina/Cargo.toml`, the default bar layout, tests. Read `pieces/mod.rs` ("Adding a piece"), `pieces/storage.rs`, `storage/view.rs`, `pieces/battery.rs` and `providers/magnetita.rs` first, and `docs/standards/traps.md` (drawing, D-Bus).

Provider: `turmalina-client` on a worker thread, a snapshot reduced to `Vec<Peripheral { glyph, name, detail, percent, charging, connected }>`, refreshed on `Changed`, absent when the daemon is. Piece `peripherals` (variant A): drawn only while some connected peripheral's lowest cell is ≤ 20 %; face = that device's glyph and its percent in the warning role (caption 11 semibold tabular, as the battery piece); while it charges, `battery-charging` and the percent in the normal role; the worst device wins. Click → sheet 420: subtitle `"Periféricos"` with the `mouse` glyph, a tall row (52) per connected peripheral (glyph, name, 4 px track in accent or warning, detail line, percent), foot with the offline devices named and `"Abrir Turmalina"` (activation, id with `.desktop`). The piece's `face()` text is a string its view draws (`a_face_text_is_the_string_the_bar_shows`).

- [ ] Tests first: `piece_is_absent_above_the_threshold`, `worst_device_wins`, `charging_shows_the_charging_glyph`, `sheet_lists_connected_devices`, `earbuds_count_by_their_lowest_bud`, the table-wide key test still passes.
- [ ] `cargo test -p celestina peripherals`; `check-crate-size.py`; commit `suite-milestone: Add the peripherals piece to the bar`.

### Chunk 20: docs and production

**Files:** `turmalina/{README.md,STATUS.md,ROADMAP.md,VALIDATION.md,AGENTS.md}`; `turmalina/scripts/*`; `docs/evidence/2026-12-24-tur-1.md`; registry checks.

Deploy: installs `turmalina`, `turmalinad`, the desktop file, the icon and `turmalinad.service` (enable and restart, as Magnetita's `restore_running_service`); prints one line if `/etc/udev/rules.d/70-turmalina.rules` is missing, with the two `sudo` commands; installs nothing under `/etc`. VALIDATION: VAL-TUR-1..9 of the spec. README: the udev step, adding `peripherals` to `bar.end` in the author's `shell.json`, removing Solaar and its autostart from his niri config (his files, not this repo), and that Unifying pairing and keyboard profiles are in the ROADMAP.

- [ ] `bash scripts/check-architecture-contract.sh`; `sh turmalina/scripts/verify-production.sh` if it runs without building release (else say so in the evidence).
- [ ] Commit `suite-milestone: Document Turmalina and its validation`.

### Close of the delivery

- [ ] `cargo fmt`; `python3 scripts/session-checks.py turmalina` and `python3 scripts/session-checks.py celestina` (run count in the evidence; wait for load < 8).
- [ ] `/simplify` in the session; `stop-slop` on the docs.
- [ ] `TUR-1.R` final review with `/code-review`, model per the table; 2 rounds at most.
- [ ] Evidence: models, rounds, defects, runs, the hardware check, every *(recalled)* fact and how it was confirmed; "no smoke ran; nobody has seen the window or the bar piece on screen".
- [ ] Ask the author to land.

## Outside this repository

- `/etc/udev/rules.d/70-turmalina.rules` (author, `sudo`), then `udevadm control --reload` and replug.
- The author's `shell.json`: `peripherals` in `bar.end`.
- Solaar: uninstall and remove its autostart (VAL-TUR-9), after VAL-TUR-1..8.

## Self-review (done)

- Every goal of the spec has a chunk: listing (12), Logitech (4–7, 13), mouse and gestures (5, 14, 17), keyboard (6, 18), profiles (3, 14, 17), Buds (9, 15, 18), DualSense (8, 15, 18), pairing (7, 18), bar (19), new family seam (2, 12's driver match).
- The spec's four open points: niri owner → chunk 10; Buds set ids → chunks 9 and 15 and the hardware check; bar preview → approved (variant A); chord codes and hue slider → `keys.rs` (3) and `colour.rs` (18), both in the app, no toolkit change.
- Dropped from the first sketch, with the author's approval of `barra.html`: the "host changed" notice.
- One landing.
