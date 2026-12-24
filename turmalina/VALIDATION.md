# Author validation — Turmalina

This queue contains no implementation work and never blocks `ROADMAP.md`.
Rows are run after the author lands `TUR-1`.

## VAL-TUR-1 — Gestures on the thumb button

- **Status:** pending
- **Related implementation:** `TUR-1`, plan
  `docs/superpowers/plans/2026-12-24-turmalina-plan.md`
- **Requires:** the landed `turmalina` and `turmalinad` deployed, the udev
  rule installed, Solaar and input-remapper closed
- **Procedure:** in the window, set the gesture button to gestures; press it
  alone, then hold it and move up, down, left and right
- **Pass condition:** a press opens the overview; each direction changes
  workspace or column once per press
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-TUR-2 — Mouse settings survive a power cycle

- **Status:** pending
- **Related implementation:** `TUR-1`, plan
  `docs/superpowers/plans/2026-12-24-turmalina-plan.md`
- **Requires:** the landed `turmalina` and `turmalinad` deployed, the udev
  rule installed, Solaar and input-remapper closed
- **Procedure:** change pointer speed, free spin, smooth scrolling and the
  thumb wheel; switch the mouse off and on
- **Pass condition:** each change acts at once and is back after the mouse
  reconnects
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-TUR-3 — A profile for one application

- **Status:** pending
- **Related implementation:** `TUR-1`, plan
  `docs/superpowers/plans/2026-12-24-turmalina-plan.md`
- **Requires:** the landed `turmalina` and `turmalinad` deployed, the udev
  rule installed, Solaar and input-remapper closed
- **Procedure:** make a profile for one open application and change one
  button in it; switch focus between that application and another
- **Pass condition:** the button does the profile's action only while that
  application has the focus
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-TUR-4 — Keyboard

- **Status:** pending
- **Related implementation:** `TUR-1`, plan
  `docs/superpowers/plans/2026-12-24-turmalina-plan.md`
- **Requires:** the landed `turmalina` and `turmalinad` deployed, the udev
  rule installed, Solaar and input-remapper closed
- **Procedure:** change the backlight, Fn inversion and one top-row key;
  switch host and back
- **Pass condition:** each acts on the MX Keys S; the host switch moves the
  keyboard and the window shows it on the other host
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-TUR-5 — Earbuds

- **Status:** pending
- **Related implementation:** `TUR-1`, plan
  `docs/superpowers/plans/2026-12-24-turmalina-plan.md`
- **Requires:** the landed `turmalina` and `turmalinad` deployed, the udev
  rule installed, Solaar and input-remapper closed
- **Procedure:** with the Buds connected, open their page; change noise
  control and the equaliser
- **Pass condition:** both buds' and the case's batteries match the phone;
  each change is heard
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-TUR-6 — Gamepad

- **Status:** pending
- **Related implementation:** `TUR-1`, plan
  `docs/superpowers/plans/2026-12-24-turmalina-plan.md`
- **Requires:** the landed `turmalina` and `turmalinad` deployed, the udev
  rule installed, Solaar and input-remapper closed
- **Procedure:** change the light, trigger resistance and press `"Vibrar"`;
  then open Steam or a game
- **Pass condition:** each change acts on the DualSense; with Steam or the
  game open the light, trigger and vibration rows dim and say who holds it
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-TUR-7 — Pairing to the Bolt receiver

- **Status:** pending
- **Related implementation:** `TUR-1`, plan
  `docs/superpowers/plans/2026-12-24-turmalina-plan.md`
- **Requires:** the landed `turmalina` and `turmalinad` deployed, the udev
  rule installed, Solaar and input-remapper closed
- **Procedure:** add a device to the Bolt receiver from the side list's
  foot; put a Logitech device in pairing mode and follow the window
- **Pass condition:** the device is found, the passkey step matches what the
  device asks, and it shows connected
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-TUR-8 — Bar and low-battery notice

- **Status:** pending
- **Related implementation:** `TUR-1`, plan
  `docs/superpowers/plans/2026-12-24-turmalina-plan.md`
- **Requires:** the landed `turmalina` and `turmalinad` deployed, the udev
  rule installed, Solaar and input-remapper closed
- **Procedure:** with `"peripherals"` in `bar.end`, let a device run down to
  20 % and to 10 %; press the notice's button
- **Pass condition:** the bar piece appears at 20 % with the device's glyph
  and percent; one notice at 20 % and one at 10 %; the button opens
  Turmalina
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-TUR-9 — Solaar and input-remapper retired

- **Status:** pending
- **Related implementation:** `TUR-1`, plan
  `docs/superpowers/plans/2026-12-24-turmalina-plan.md`
- **Requires:** the landed `turmalina` and `turmalinad` deployed, the udev
  rule installed, Solaar and input-remapper closed; VAL-TUR-1 to VAL-TUR-8
  passed
- **Procedure:** uninstall Solaar and input-remapper, remove Solaar's
  autostart, disable `input-remapper.service`, reboot; repeat VAL-TUR-1 and
  hold the forward button with Super bound to it while dragging a window
- **Pass condition:** after the reboot the daemon runs on its own, the
  gestures work and Super+drag works from the forward button
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-TUR-10 — Two quick presses

- **Status:** pending
- **Related implementation:** `TUR-2`, plan
  `docs/superpowers/plans/2026-12-24-turmalina-double-press-plan.md`
- **Requires:** the landed `turmalina` and `turmalinad` deployed; the thumb
  button bound to Super through "Mantener una tecla"
- **Procedure:** in the window, set "two quick presses" under the thumb
  button to the overview; press the thumb button twice quickly, then once
  and turn the thumb wheel, then twice slowly
- **Pass condition:** two quick presses open the overview once; one press
  with the wheel still moves between windows; two slow presses do not open
  the overview
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-TUR-FIT-1 — Turmalina fits the new window sizes

- **Status:** pending
- **Related implementation:** `FIT-1`
- **Requires:** none
- **Procedure:** open Turmalina with a device, with none and with the service stopped; narrow the window under 720 px
- **Pass condition:** the side list is the shared card with groups; the add-device button is its footer (an icon button in the rail); a low battery shows its warning ink and a disconnected device is dimmed; the bar title is the device or the devices section name; the empty and unavailable pages are the welcome block; type follows the window ladder (body 14, title 20) and nothing is cut at text scale larger
- **Result:** not run by hand
- **Evidence:** a screenshot of anything that looks cramped, cut or off, with the window size
