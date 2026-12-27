# Turmalina Xbox mode (TUR-3) Implementation Plan

> **For agentic workers:** execute with superpowers:subagent-driven-development or superpowers:executing-plans. The author's global flow rules win: one delivery, one landing, chunks are commits, no per-chunk review.

**Goal:** a switch that presents the DualSense to games as an Xbox 360 pad, without Steam.
**Architecture:** `turmalinad` grabs the pad's evdev node and drives a uinput pad; Pirita hides the real nodes from its sandbox; the gamepad page gets a card.
**Tech Stack:** `evdev` 0.13.2, `rustix` poll. No new dependencies.
**Spec:** [`../specs/2026-12-27-turmalina-xbox-mode-design.md`](../specs/2026-12-27-turmalina-xbox-mode-design.md). Look: `/home/toni/CODIGO/previews/2026-12-27-turmalina-modo-xbox/index.html`, variant A (strings in `main.html`, `boards.js`).

## Global constraints

- No `unsafe`, no new dependencies, no production unwrap/expect/panic, no `#[allow]`.
- `CARGO_BUILD_JOBS=3`. No smoke, nests or captures. The session never runs `turmalinad`/`turmalina` against the real session nor writes to a device.
- Product copy Spanish, only in `copy.rs`; all other repo text English. Commit subjects `suite-maintenance: <imperative> ...`.
- New source files start with a header comment. Comments say why only.
- Id `TUR-3`: confirm it is free in the Turmalina ledger before adding the row.
- Per chunk only `cargo check -p` and filtered tests. Battery once, plus the crate-size guard, when all chunks are done.

## Delivery and chunks

| Delivery | Chunk | Model, effort | Why |
|---|---|---|---|
| TUR-3 | 1 model and mapping | Sonnet, medium | pure code with tests |
| | 2 virtual pad in the daemon | Sonnet, high | threads, FF handshake, hardware |
| | 3 Steam pause | Sonnet, medium | small, tested on a fake `/proc` |
| | 4 window card | Sonnet, medium | follows an approved preview |
| | 5 Pirita hides the real pad | Sonnet, medium | filter on a fake sysfs |
| TUR-3.R | final review | Opus, high | different model from the implementer |

Estimate by heuristic.

## Review focus

1. Pad disconnects or mode goes off with buttons held: every button released, axes centred.
2. FF upload or erase while the real pad is absent: still answered (an unanswered one blocks the game).
3. A Bluetooth DualSense also lives under `/sys/devices/virtual`: Pirita identifies by ids and name, never by that path.
4. A process that only mentions `SteamLaunch` (a `grep`) does not pause the mode.
5. Mode stored on, daemon starts with no pad: no virtual pad until the first connection; with two pads only the first is mapped.

### Task 1: Model and mapping

**Files:** modify `celestina-rs/crates/turmalina-core/src/{capability.rs,lib.rs}`; create `.../turmalina-core/src/xbox.rs`.

**Produces:**
- `enum XboxState { Off, On, PausedForSteam, Failed }` (serde snake_case)
- `Capability::XboxMode { state: XboxState }`; `SetValue::XboxMode(bool)`, `field() == "xbox_mode"`; `apply`: `false` → `Off`, `true` → `On` (the daemon overwrites with the real state)
- `pub struct PadEvent { pub kind: PadKind, pub code: u16, pub value: i32 }`, `enum PadKind { Key, Abs }`
- `pub fn map(event: PadEvent) -> Option<PadEvent>`: the spec's button table. Sticks `0..=255` to `-32768..=32767` (`v * 257 - 32768`); triggers and hats pass through; `BTN_TL2`/`BTN_TR2` give `None`.

- [ ] Before the table: read `drivers/hid/hid-playstation.c` and `drivers/input/joystick/xpad.c` and confirm the codes; cite both in the header.
- [ ] Tests: `square_becomes_x` (`BTN_WEST`→`BTN_NORTH`), `triangle_becomes_y` (`BTN_NORTH`→`BTN_WEST`), `stick_ends_and_centre` (0→-32768, 255→32767, 128→128), `digital_triggers_are_dropped`.
- [ ] `cargo test -p turmalina-core xbox` passes; commit.

### Task 2: Virtual pad in the daemon

**Files:** create `celestina-rs/crates/turmalinad/src/xbox/{mod.rs,device.rs,rumble.rs}`; modify `gamepad.rs`, `main.rs`.

**Produces:**
- `trait PadSink: Send { fn emit(&mut self, events: &[PadEvent]); }`, real one over `evdev::uinput::VirtualDevice`: name `Turmalina Xbox 360 pad`, ids `045e:028e`, the Xbox 360 keys and axis ranges, FF `FF_RUMBLE`.
- `fn pad_node(sys: &Path, hidraw: &Path) -> Option<PathBuf>`: the `event*` child of the same HID device whose name ends neither in `Motion Sensors` nor `Touchpad`.
- `fn release_all() -> Vec<PadEvent>`; `fn scale(magnitude: u16, percent: u8) -> u16`.
- `Gamepad` owns at most one Xbox thread, keyed by `DeviceId`, outside `Pad` so it outlives a disconnection. The thread polls the grabbed node and the uinput fd.
- `SetValue::XboxMode` is handled before the busy check and before `fill`, stored like other values, and publishes `XboxState`; `Command::Recheck` retries `Failed`.
- Exactly one of the two pads reaches the virtual device (the first connected).

- [ ] Tests: `pad_node_skips_motion_and_touchpad` (fake sysfs tree), `disconnect_releases_every_control` (recording sink), `rumble_is_scaled_by_strength` (`scale(u16::MAX, 70)`, `scale(x, 0) == 0`), `upload_without_a_pad_is_answered`, `xbox_mode_sets_while_the_node_is_held` (`proc_holding`), `stored_mode_waits_for_a_pad`.
- [ ] `cargo test -p turmalinad xbox` and `gamepad` pass; commit.
- [ ] **Real stop.** Give the author the command to run the dev `turmalinad` from the worktree with the mode set over `busctl`, and ask: does a game in Pirita see an Xbox pad and rumble? (Pirita still shows both pads here.) Fix before Task 4. If SDL or Proton does not map the pad by that name, use the stock name and another sysfs mark, and update Task 5.

### Task 3: Steam pause

**Files:** create `.../turmalinad/src/xbox/steam.rs`; modify `xbox/mod.rs`.

**Produces:** `pub(crate) fn game_running(proc_root: &Path) -> bool`: some `<pid>/cmdline` has one argument equal to `SteamLaunch` and one starting `AppId=`. Bounded reads. Checked every 2 s by the Xbox thread only while the mode is on; true destroys the virtual pad, releases the grab, publishes `PausedForSteam`; false restores.

- [ ] Ask the author for `pgrep -af SteamLaunch` with a Steam game running; adjust the match to what it prints.
- [ ] Tests: `reaper_argv_matches`, `a_grep_for_it_does_not`, `pause_releases_and_resume_restores`.
- [ ] `cargo test -p turmalinad steam` passes; commit.

### Task 4: Window card

**Files:** modify `turmalina/src/{page.rs,pages/gamepad.rs,pages/parts.rs,app.rs,copy.rs,tests.rs}`, `celestina-rs/crates/turmalina-client/src/{fake.rs,proxy.rs}` as needed.

**Produces:** `Group::Games` before `Group::Light`, `gamepad::games_plate(device, key, cx) -> View`, `Part::XboxMode` (switch) and `Part::XboxRetry` (button, `Failed` only, sends the existing recheck). Never dimmed by `BusyElsewhere`. Paused keeps the switch on with the warning detail.

- [ ] Tests: `xbox_toggle_sends_the_value`, `failed_shows_retry`, `busy_pad_keeps_the_switch_live`.
- [ ] `cargo test --manifest-path turmalina/Cargo.toml xbox` passes; commit.

### Task 5: Pirita hides the real pad

**Files:** create `celestina-rs/crates/pirita-io/src/sandbox/pads.rs`; modify `sandbox/mod.rs`.

**Produces:** `pub(crate) fn hidden(found: Vec<PathBuf>, sys: &Path) -> Vec<PathBuf>`, applied in `devices()`. Only when some `class/input/event*/device` has `id/vendor` `045e`, `id/product` `028e` and `name` containing `Turmalina`: drop `event*` with vendor `054c` and product `0ce6`/`0df2`, and `hidraw*` whose `class/hidraw/*/device/uevent` `HID_ID` carries those.

- [ ] Tests: `without_the_virtual_pad_nothing_is_hidden`, `real_nodes_are_hidden_usb_and_bluetooth` (`HID_ID=0003:` and `0005:`), `another_xbox_pad_hides_nothing`.
- [ ] `cargo test -p pirita-io pads` passes; commit.

## Close

Turmalina and Pirita `VALIDATION.md` rows (Xbox pad with rumble in a Pirita game; no double input in a Steam game; touchpad still moves the pointer), ledger row, README limits from the spec. Then battery, `/simplify`, evidence, TUR-3.R, landing command for the author.
