# Turmalina status

- **Updated:** 2026-12-24
- **Implementation:** `TUR-1` on `unit/suite/TUR-1`, ready for the author's
  landing.
- **Hardware check:** the daemon, from the branch, passed the author's six
  checks on 2026-12-24 (gesture, held Super, pointer speed, keyboard
  backlight, gamepad light, earbuds noise control).
- **Author validation:** VAL-TUR-1 to VAL-TUR-9 pending.
- **Xbox leases (`PIR-13`):** a bus caller can hold the mode on or off until
  it releases or leaves the bus; the stored setting is not written. Unit tests
  only. While leased the window's switch shows the leased state and does not
  say so: a change there is stored and applies when the lease ends.
- **Xbox mode (`TUR-3`):** built with unit tests only; nothing has run against
  the real gamepad (VAL-TUR-11 to VAL-TUR-13).
