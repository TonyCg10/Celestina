# Turmalina: design

- **Status:** approved 2026-12-24. Plan: [`2026-12-24-turmalina-plan.md`](../plans/2026-12-24-turmalina-plan.md).
- **Look reference:** `/home/toni/CODIGO/previews/2026-12-24-turmalina/index.html` (preview v1; approved
  2026-12-24 with 1A, the button list). `build.py` beside it regenerates the page. Boards: 1A, 1C, 2,
  3, 4, 5, 6, 7, 8A–8D. Board 1B (a drawing of the mouse) is rejected.
- **Hardware findings:** `/home/toni/CODIGO/spikes/2026-12-24-hub-dispositivos/` (`dump.txt`,
  `buds.txt`, the two throwaway probes). Read-only; nothing was written to a device.
- **Inputs:** the app base design [`2026-12-06-app-base-design.md`](2026-12-06-app-base-design.md);
  the Pirita design [`2026-12-20-pirita-design.md`](2026-12-20-pirita-design.md) (newest app, liquid
  glass window, `Own`/inherit marks); `magnetita/` and `celestina-rs/crates/magnetitad` (the suite's
  one app with a resident daemon).

## Intent

Turmalina is the suite's hub for peripherals. One window lists every peripheral of the machine. A
device with a driver shows its controls; any other shows its name, connection and battery. A resident
daemon applies settings and runs gestures and button actions with no window open. It replaces Solaar.

The author wants two things: to use what Solaar does not give him (gestures, per-application buttons)
and one place of the suite for all his peripherals in place of one tool per brand.

## Findings that shape the design

| Finding (2026-12-24) | Consequence |
|---|---|
| Bolt receiver `046D:C548`; HID++ is the `hidraw` node whose report descriptor declares report id `0x11`; the user can open it through an ACL that Solaar's udev rule grants | Turmalina ships its own rule; without it nothing opens once Solaar is gone |
| MX Master 3S (slot 2) and MX Keys S (slot 1) answer HID++ 4.5 while Solaar runs; features listed in `dump.txt` | Read-only queries coexist with Solaar; diverting buttons does not |
| Mouse: five controls are divertable with raw XY (`0x0052` middle, `0x0053` back, `0x0056` forward, `0x00c3` gesture, `0x00c4` wheel mode); DPI 200–8000 step 50 (`0x2201`); SmartShift `0x2110`; hi-res wheel `0x2121`; thumb wheel `0x2150`; hosts `0x1814`/`0x1815`; battery `0x1004` | Gestures work on any of the five; every row of boards 1A and 2 has a feature behind it |
| Keyboard: 17 top-row controls reprogrammable and divertable (`0x1b04`); backlight `0x1982`; Fn inversion `0x40a3`; hosts; battery | Board 4 |
| Buds4 Pro (`bluetooth:v0075pA013`) push Samsung's known frames (`0xFD` … `0xDD`, message `0x61` with both batteries) on RFCOMM without being asked; BlueZ lists the vendor serial UUID `2e73a4ad-332d-41fc-90e2-16bef06523f2` | The known protocol applies. Writing to them is untested |
| DualSense (`054C:0CE6`) is paired and was off | Untested; its reports are documented by the kernel's `hid-playstation` |
| Cuprita pairs, connects and forgets Bluetooth devices; the bar shows Bluetooth and battery | Turmalina does not pair Bluetooth; it links to Cuprita |
| `magnetitad` already serves `org.celestina.Devices1` (the phone) and owns a `uinput` device through `evdev 0.13` | Another interface name; `evdev` is not a new dependency |
| The suite has three niri clients (`celestina/src/providers/niri.rs`, `selenita-core::niri`, `magnetita-client::niri`) | The daemon needs requests and the event stream; the plan names the owner |

## Goals

- Every peripheral listed: USB HID devices and paired Bluetooth devices, with name, kind, connection and
  battery when the system publishes one.
- Logitech HID++ 2.0 driver, by receiver (Bolt, Unifying), cable or Bluetooth. Capabilities come from
  the device's feature set at run time, never from a model table. A model table holds only names of
  controls.
- Mouse: an action per button; gestures (press, up, down, left, right) on any raw-XY button; pointer
  speed; wheel (automatic free spin and its threshold, smooth scrolling, direction); thumb wheel
  (action, speed, direction).
- Keyboard: backlight, Fn inversion, an action per top-row key, the three hosts with their names and a
  switch.
- Per-application profiles for pointing devices: a profile inherits `"Todas las aplicaciones"`; what it
  changes is marked `"Propio"`. The daemon applies the profile of the focused window's application.
- Galaxy Buds: battery of each bud and the case, noise control, ambient level, equaliser preset, pinch
  actions, volume swipe, in-ear pause, find.
- DualSense: battery, light colour and brightness, player number, microphone light, trigger resistance
  preset, vibration strength and a test.
- Bolt pairing from the window, so Solaar is not needed for a new device.
- The bar shows a piece only while a peripheral is at 20 % or less, with a sheet of every peripheral's
  battery; the daemon posts a low-battery notification at 20 % and at 10 %. Look:
  `/home/toni/CODIGO/previews/2026-12-24-turmalina/barra.html`, variant A (approved 2026-12-24).
- A later device family is one new driver crate. The daemon, the bus contract, the window and the bar do
  not change for it unless it brings a capability that does not exist yet.

## Non-goals

- Logitech Flow, firmware updates (`fwupd` does them), Smart Actions, haptics of the MX Master 4.
- Unifying pairing (the driver talks through a Unifying receiver; pairing a new device to one waits).
- Bluetooth pairing, connecting or forgetting (Cuprita).
- The Android phone (Magnetita).
- Per-application profiles for keyboards, earbuds and gamepads.
- Gamepad button remapping, gyro, touchpad, a custom trigger curve.
- A custom equaliser curve; 360 audio; earbud firmware.
- Light theme (the liquid glass design excludes it).
- Compositors other than niri for desktop actions and profiles. Without niri, device settings, key
  chords and commands still work.

## Anti-goals

- Any Python or C++ process or library of Solaar, logiops, `dualsensectl` or GalaxyBudsClient. They are
  read as protocol references; no line is translated from them (GPL).
- Capturing buttons while Solaar runs: two programs diverting the same control fight.
- A setting the device lost on reconnect and nobody re-applied.
- A window that shows a control the device does not have.
- Text from a device, the compositor or the bus used unbounded or as a command.
- The daemon taking a gamepad's light or triggers away from a running game.

## Approaches (chosen by the author, 2026-12-24)

| Question | Options | Chosen |
|---|---|---|
| Base | (a) own code in Rust; (b) Solaar or logiops underneath | (a): the suite drops non-Rust runtime parts; the references stay as documentation |
| What is listed | (a) every peripheral; (b) only those with a driver | (a): it is what makes it a hub |
| Where the work runs | (a) own resident daemon; (b) inside the shell; (c) the window with a background mode | (a): gestures need no window, and a device fault cannot take the bar down |
| Mouse buttons | (1A) list from the device's own controls; (1B) drawing with hotspots | 1A: no art per model, a new mouse gets the page for free |
| Name | Turmalina; Galena | Turmalina (tourmaline is piezoelectric: it answers pressure) |

My calls, for the author to correct:

- Side list 240 px (other apps: 204), so device names fit.
- Three new icons from Lucide in `celestina-style/icons`: `mouse`, `keyboard`, `headphones`.
- Default gestures follow niri: up/down focus the previous/next workspace, left/right the column on that
  side, press toggles the overview.
- Key injection through `uinput` with `evdev`, as `magnetitad` does.
- Bus contract `org.celestina.Peripherals1` on the name `org.celestina.Turmalina.Daemon` (the window owns `org.celestina.Turmalina` for activation).

## Parts

| Part | Where | Role |
|---|---|---|
| `turmalina-core` | `celestina-rs/crates/` | Pure. Device identity and kind, capabilities and their values, the action model, the gesture recogniser, profiles and their resolution, the settings file's shape, the driver trait |
| `turmalina-hidpp` | `celestina-rs/crates/` | Pure. HID++ 1.0/2.0 messages, the features above, the receiver's slots and Bolt pairing, over a transport trait (bytes in, bytes out) |
| `turmalina-dualsense` | `celestina-rs/crates/` | Pure. DualSense output reports (USB `0x02`, Bluetooth `0x31` with its CRC-32) and the busy rule |
| `turmalina-buds` | `celestina-rs/crates/` | Pure. Samsung frame codec (start, length and flags, id, payload, CRC-16, end), the status messages and the set messages |
| `turmalina-client` | `celestina-rs/crates/` | The bus contract's types and proxy. Used by the window and by the shell |
| `turmalinad` | `celestina-rs/crates/` | The daemon. All IO: `hidraw`, BlueZ, `power_supply`, niri, `uinput`, the settings file, the bus |
| `turmalina` | `turmalina/` (own workspace) | The window on `celestina-app`; `TURMALINA_FAKE=1` shows the preview's devices with no daemon |
| Shell piece | `celestina/src` | Peripheral batteries and the low-battery notice, from `turmalina-client` |

A pure crate does no IO and is tested with byte fixtures: the frames of `dump.txt` and `buds.txt`, and
hand-written reports for the DualSense.

## Model (`turmalina-core`)

- **DeviceId**: stable across reconnects. Logitech: model id plus unit id (`0x0003`). Bluetooth: the
  address. USB without a driver: `vendor:product` plus serial when there is one.
- **Kind**: mouse, keyboard, earbuds, gamepad, other. A driver sets it; without one it comes from the
  Bluetooth class or the HID usage, else other.
- **Capability**: a closed enum; each variant carries its range and current value. Battery (one or
  several named cells, level, charging, low). Controls (list of control ids with name, whether it takes
  gestures, and its binding). PointerSpeed (min, max, step, value in dpi). Wheel (free-spin auto,
  threshold, smooth, natural). ThumbWheel (action, speed, inverted). Backlight (on, auto, level and
  levels, timeout). FnInversion. Hosts (slots with name and bus, current). NoiseControl (modes
  available, mode, ambient level, conversation detect). Equaliser (presets, current). EarGestures (pinch
  left, pinch right, volume swipe). WearPause. Find. Light (colour, brightness). PlayerNumber. MicLight.
  TriggerResistance (preset). Vibration (strength). Info (maker, connection, id), always present.
- **Action**: `Default` (the control is not diverted and does what the device does); `MouseButton`
  (middle, back, forward); `Gestures` (five actions, none of them `Gestures`); `Niri` (a typed subset:
  toggle overview; focus workspace up/down; focus column left/right; move column left/right; close
  window; maximise column; fullscreen window); `Keys` (a chord of key codes, at most 4); `Media`
  (play/pause, next, previous, mute, volume up/down); `OpenApp` (a desktop id, through content
  activation); `Command` (an argv, never a shell line); `PointerSpeedCycle`; `WheelModeToggle`;
  `Nothing`.
- **Gesture recogniser**: a state machine over press, raw XY deltas and release. Movement past a
  threshold picks one of four directions once per press; a release under the threshold is `press`. The
  threshold scales with the current dpi. Table tests.
- **Profile**: per device, a base and one overlay per application id (niri's `app_id`). An overlay field
  is `Inherit` or `Own(value)`. `resolve(base, overlay) -> Effective`. Overlays cover bindings, pointer
  speed, wheel and thumb wheel.
- **Settings file**: `$XDG_CONFIG_HOME/turmalina/devices.toml`, mode 0600, written to a temporary file
  and renamed; bounded on read; an unknown key is kept and ignored. Hidden devices and the base and
  overlays of each `DeviceId`.

## Daemon (`turmalinad`)

- A systemd user unit `turmalinad.service`, installed and restarted by the deploy script as
  `magnetitad.service` is. Ends cleanly on `SIGTERM`.
- **Discovery.** `hidraw`: a scan of `/sys/class/hidraw` at start and an inotify watch on `/dev` for
  nodes that appear and go. Bluetooth: BlueZ's object manager over `zbus` (devices, `Battery1`,
  connected). Batteries the kernel publishes: `/sys/class/power_supply`. A USB device whose port says
  `removable = fixed` is not listed (internal controllers); the author can hide any other.
- **Drivers** register a match (bus, vendor, product, descriptor) and build a device from a transport.
  Each connected device has one owned thread; a slow or silent device blocks only itself. Every request
  has a timeout (1.5 s, as the spike) and every read from a device is bounded.
- **Logitech.** A receiver is one transport shared by its slots. On a slot's connection notice, and on
  start, the driver reads the feature set, then re-applies what is volatile: diverted controls, raw XY,
  and each setting whose value differs from the settings file. Battery and host changes arrive as
  notifications.
- **Buds.** The daemon asks BlueZ for the vendor serial profile and receives a socket from it. The plan's
  first Buds chunk verifies that UUID reaches the channel that spoke in the spike, read-only, and falls
  back to the standard serial UUID. Status frames update the capabilities; a set is sent only for a
  capability the last status frame carried.
- **DualSense.** Battery from `power_supply`. Light, player number, microphone light, triggers and
  vibration by output report on its `hidraw` node, re-applied on connect. The device is **busy** when
  another process of the user holds that node open (read from `/proc/*/fd`); while busy the daemon
  writes nothing and the capabilities say why.
- **Actions.** niri requests on `$NIRI_SOCKET`; keys, media keys and mouse buttons through one `uinput`
  device created on first use; `OpenApp` through content activation; `Command` as a bounded child with
  no shell.
- **Profiles.** niri's event stream gives the focused window's `app_id`. On a change the daemon resolves
  each pointing device's effective profile and writes only what differs. With no niri the base applies.
- **Solaar.** If a process named `solaar` holds a receiver's node, the daemon diverts nothing and the
  device says so (board 8B); a recheck is one bus call.
- **Bus.** `org.celestina.Peripherals1` at `/org/celestina/Peripherals`: a snapshot of every device with
  its capabilities, a set call per capability value, binding and profile calls, hide, start and cancel
  Bolt pairing, recheck, and a `Changed(device)` signal. Strings from devices are length-bounded before
  they leave the daemon. The types live in `turmalina-client`.
- **Permissions.** `turmalina/udev/70-turmalina.rules` tags with `uaccess` the `hidraw` nodes of
  Logitech (`046d`) and of the DualSense and DualSense Edge (`054c:0ce6`, `054c:0df2`, USB and
  Bluetooth), and `uinput`. The author installs it with `sudo`; the deploy script only says whether it
  is missing.

## Window (`turmalina`)

Exactly the preview's boards and strings; `turmalina/src/copy.rs` holds the copy.

- 1200×740, side list 240 with `"CONECTADOS"` and `"SIN CONEXIÓN"`, battery at the row's end, low
  battery in the warning colour, `"Añadir dispositivo"` at the foot. The page of a device is built from
  its capabilities in a fixed order; a capability the device lacks draws nothing.
- Mouse (1A, 1C, 2): tabs `"Botones"` and `"Puntero y ruedas"`; the profile selector in the top bar;
  the action menu with submenus `"Espacio de trabajo"`, `"Ventana"`, `"Multimedia"`;
  `"Tecla o atajo…"` and `"Ejecutar orden…"` open the 360 modal with one field (the chord dialog records the next
  chord pressed).
- Profiles (3): menu with the applications that have a profile, `"Nuevo perfil para una aplicación…"`
  (a list of the open windows' applications from the daemon) and `"Quitar el perfil de …"`.
- Keyboard (4), earbuds (5), gamepad (6), no driver (7), states (8A–8D) as drawn. The `+` swatch of the
  gamepad's light opens the 360 modal with a hue slider and a hex field.
- A set call that fails leaves the control at the device's real value and shows one notice.
- Bluetooth rows of a device with no driver, and board 8A, link to Cuprita's Bluetooth page through
  content activation.

## Security

- The bus contract runs commands and injects keys for any process of the session. That is no more than
  such a process can already do as the user; the daemon adds no privilege and runs no shell.
- The settings file is 0600. Device text is bounded and never interpreted.
- The udev rule grants the seated user what Solaar's rule granted, plus the two gamepad ids.

## Validation (author only)

- VAL-TUR-1: with Solaar closed, a gesture on the thumb button changes workspace; press opens the
  overview.
- VAL-TUR-2: pointer speed, free spin, smooth scrolling and thumb wheel change on the mouse and survive
  switching it off and on.
- VAL-TUR-3: a profile for one application changes a button only while that application has the focus.
- VAL-TUR-4: backlight, Fn inversion, one remapped top-row key and a host switch on the keyboard.
- VAL-TUR-5: earbuds: batteries, noise control, equaliser.
- VAL-TUR-6: gamepad: light, triggers, vibration; with a game open the rows dim.
- VAL-TUR-7: pair a device to the Bolt receiver from the window.
- VAL-TUR-8: the bar shows peripheral batteries and the low-battery notice.
- VAL-TUR-9: uninstall Solaar and its autostart, install the udev rule, reboot, repeat VAL-TUR-1.

## Delivery

One unit, `TUR-1`, landed once with the daemon, the drivers, the window and the bar piece. During it,
from the branch and with no landing, the author runs one hardware check with Solaar closed (the daemon
of the branch for five minutes: a gesture, a speed change, the backlight, the gamepad's light, the
earbuds' noise control). Tests cannot stand in for it, and a session never writes to his devices on its
own. Retiring Solaar is VAL-TUR-9, the author's step, outside the repository.

## Settled in the plan

- The daemon's niri client is a new crate, `niri-client`; the three existing clients are not touched.
- The Buds' set messages are confirmed on the device at the hardware check before the page shows them.
- Chord key names and the hue slider live in the app; the toolkit does not change.
- No notice when a device moves to another host: from here it only disconnects.
