# Turmalina: Xbox mode (TUR-3)

- **Status:** approved by the author on 2026-12-27; delivery `TUR-3`.
- **Look reference:** `/home/toni/CODIGO/previews/2026-12-27-turmalina-modo-xbox/index.html`, variant A (approved 2026-12-27). Copy and layout come from it (`main.html`, `boards.js` beside it).

## Intent

Windows games outside Steam need an XInput pad, so today the author keeps Steam running for Steam Input. Turmalina presents the DualSense as an Xbox 360 pad with Steam closed.

- Goals: one switch on the gamepad page; games see an Xbox pad with rumble; no conflict with Steam games.
- Non-goals: remapping, per-game profiles, other gamepads, gyro or touchpad emulation.
- Anti-goals: a game receiving every press twice; a dead pad after the daemon exits.

## Constraints

No `unsafe`, no new dependencies (`evdev` 0.13.2 already offers `grab`, uinput and FF upload). One delivery, one landing, no smoke or nests. The session never writes to the real device; hand tests are the author's.

## Approaches

| Approach | Trade-off |
|---|---|
| Virtual pad in `turmalinad` (picked) | One daemon owns the pad; rumble and real-pad hiding are ours to write |
| Drive InputPlumber | Already does it; a second daemon, a system service, two owners of the pad |
| `PROTON_USE_SDL=1` only | No code; Proton only, no control over games SDL misses |

## Design

### Daemon (`turmalinad`)

- New per-pad setting "Xbox mode", default off, stored in `devices.toml`, set through the existing bus `Set`.
- Published state: off, on, paused for Steam, failed. Failed has a retry (the existing recheck).
- On: create a uinput pad `045e:028e` whose name carries `Turmalina`, open the DualSense gamepad evdev node (same HID parent as its hidraw), grab it, forward events. Touchpad and motion nodes are not grabbed, so the touchpad still moves the desktop pointer.
- The virtual pad lives while the mode is on, including while the real pad is disconnected; a reconnection is grabbed again. On disconnect every button and axis is released.
- Rumble: FF uploads on the virtual pad are played on the real evdev node, magnitudes scaled by the stored vibration strength. Unit handles upload and erase; a game that is never answered blocks, so every request is answered.
- Daemon exit or crash: the kernel releases the grab and removes the virtual pad.
- Light, triggers and the busy rule are unchanged. Forwarding does not depend on the busy rule.

### Steam pause

While a process has `SteamLaunch` and an `AppId=` argument (Steam's `reaper`, recalled: check against a running game before relying on it), the virtual pad is removed and the grab released. Polled every 2 s. The mode returns when the game ends. Steam merely open does not pause.

### Buttons, by position

| DualSense (`hid-playstation`) | Xbox 360 (`xpad`) |
|---|---|
| Cross `BTN_SOUTH` | A `BTN_SOUTH` |
| Circle `BTN_EAST` | B `BTN_EAST` |
| Square `BTN_WEST` | X `BTN_NORTH` |
| Triangle `BTN_NORTH` | Y `BTN_WEST` |
| L1, R1, L3, R3, Create, Options, PS | TL, TR, THUMBL, THUMBR, SELECT, START, MODE |
| D-pad `HAT0X/Y` | `HAT0X/Y` |
| Sticks 0..255 | `X Y RX RY` -32768..32767 |
| L2, R2 `Z RZ` 0..255 | `Z RZ` 0..255 |

The L2/R2 digital buttons are dropped (XInput has none). The codes are recalled: check both kernel drivers before writing the table into code.

### Pirita

At launch, if a virtual `045e:028e` input device whose name carries `Turmalina` exists, the sandbox does not bind the DualSense's `hidraw` and `input/event*` nodes. No IPC. The mode has to be on before the game starts.

### Window

Variant A: a card above the light card with the switch and the four states; retry button on failed.

## Known limits

- Outside Pirita (native Linux games, plain Wine) a program that reads the DualSense's `hidraw` still sees it beside the virtual pad.
- While on, games get no gyro, touchpad or adaptive triggers.

## Left to the builder

Module split, event loop, how the Steam poll is scheduled, test seams. If SDL or Proton does not map the pad with `Turmalina` in its name, keep the stock name and mark the device another way that Pirita can read from sysfs.

## Proof

`cargo check -p` and filtered tests (mapping table, state changes, rumble requests on a recording sink, sandbox device filter, Steam argv match). By hand, by the author: a game in Pirita sees one Xbox pad with rumble; a Steam game gets no double input.
