# Turmalina

Celestina's hub for peripherals: one window lists every mouse, keyboard,
earbud, gamepad and other peripheral of the machine, and a resident daemon,
`turmalinad`, applies their settings and runs gestures and button actions.
It replaces Solaar and input-remapper.

Written in Rust on the suite's toolkit. See the
[design](../docs/superpowers/specs/2026-12-24-turmalina-design.md) and the
[plan](../docs/superpowers/plans/2026-12-24-turmalina-plan.md).

## What it drives

- **Logitech over HID++** (Bolt receiver, cable or Bluetooth): pointer speed,
  SmartShift, smooth scrolling, the thumb wheel, button and gesture
  bindings (per application through niri's focus), keyboard backlight, Fn
  inversion, top-row keys, host switching, battery, Bolt pairing.
- **DualSense and DualSense Edge:** light, player lights, mic light,
  trigger resistance, a test rumble. Nothing is written while another
  program (Steam, a game) holds the gamepad.
- **Xbox mode:** with Steam closed, games see an Xbox 360 pad with rumble,
  buttons by position (Cross is A, Square is X). It steps aside while a Steam
  game runs. While it is on, games get no gyro, touchpad or adaptive
  triggers. Pirita hides the DualSense from its sandbox; outside Pirita
  (native games, plain Wine) a program that reads the DualSense's `hidraw`
  node still sees it beside the Xbox pad. One gamepad at a time drives the
  Xbox pad, and Pirita hides every DualSense while it exists, a second one
  included. A program can lease the mode on or off over the bus for as long as
  it stays on it (Pirita's per-game `"Mando"`).
- **Galaxy Buds:** batteries, noise control, equaliser, touch and wear
  settings, over the serial link BlueZ hands over.
- **Everything else:** a row with its name, connection and battery.

A key or mouse-button binding is held while its control is held, so a thumb
button bound to Super gives Super+drag.

## Installing

1. `scripts/build-production.sh`, `scripts/verify-production.sh`, then
   `scripts/deploy-production.sh`. Deploy installs `turmalina`,
   `turmalinad`, the desktop entry, the icon and `turmalinad.service`, and
   enables and restarts the service.
2. The udev rule (deploy prints the two commands when it is missing):
   `sudo install -m 0644 udev/70-turmalina.rules /etc/udev/rules.d/70-turmalina.rules`,
   then `sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw`.
   The rule gives the seated user `/dev/uinput`, the device a gesture types
   keys through. Any program you run can then create a virtual keyboard
   and type into your session, as with input-remapper.
3. The bar piece: add `"peripherals"` to `bar.end` in your `shell.json`.
4. Retire Solaar and input-remapper (VAL-TUR-9): uninstall both, remove
   Solaar's autostart from your niri config, and disable
   `input-remapper.service`. These files are yours, not this repository's.

While Solaar holds the receiver, Turmalina diverts nothing on it and the
window says so.

Not yet: Unifying pairing, keyboard profiles per application and the other
items in [ROADMAP.md](ROADMAP.md).
