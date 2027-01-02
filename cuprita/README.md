# Cuprita

Celestina's settings window for the machine's connections and looks: network,
Bluetooth, audio, and the suite's appearance and wallpaper in one window. It
replaces nm-applet, Blueman and pavucontrol, and it manages the copies the
session falls back to. It is written in Rust on the
suite's own toolkit (`celestina-app`), with no Qt.

## User contract

- Red: Ethernet and Wi-Fi state, joining and forgetting networks, airplane mode
  and the VPNs NetworkManager already defines.
- Bluetooth: the adapter, discovery, pairing, connecting and forgetting devices.
  A pairing's code is asked in the shell's Bluetooth sheet: Cuprita registers
  no agent.
- Audio: default output and input, volume and mute per device and per
  application, the card profile.
- Apariencia: the suite's shared appearance, reduced motion, the text size and
  the wallpaper tint, and the wallpaper itself: its folder, an image and
  a brightness per output, and the fit. Also the curve of the screen's corners,
  which niri draws. Edited here for every first-party window and the shell.
- Arranque: the fallback of the forked niri. Its state, the current and
  previous copies and the old `niri.pre-*` ones; choosing a backup, which
  stays pinned until released, and deleting old copies. What needs root (the
  greeter entry and the `pacman` hook) is only shown.
- Cuprita is a window opened from the launcher or a key binding. It has no
  tray icon, no indicator and no daemon.

Red runs on NetworkManager and Bluetooth on BlueZ; Audio on PipeWire through
WirePlumber. See the [original design](../docs/superpowers/specs/2026-10-08-cuprita-design.md)
for the domain and the [Rust design](../docs/superpowers/specs/2026-12-11-cuprita-rust-design.md)
for the window.

## Architecture

| Area | Responsibility |
|---|---|
| `../celestina-rs/crates/cuprita-core` | Models, the three backend traits, fakes and pure logic; `boot`, the niri fallback copies; no UI toolkit. The NetworkManager client (`nm`, feature `nm`) and the BlueZ client with the pairing and obex agents the shell serves (`bluez`, feature `bluez`) are its D-Bus modules; the audio client (`wpctl`, feature `wpctl`) drives WirePlumber's `wpctl` and PipeWire's `pw-cli` and `pw-mon` |
| `src/` | The window (`App` value, one model per section, the side list, top bar and content column), a worker thread per backend, the real clients' adapters and the adapter of the shared single-instance activation (`celestina_core::activation`) |
| `../celestina/crates/celestina-app` | The window host and the controls the sections are built from; `celestina-ui`, `celestina-paint` and `celestina-image` under it |
| `../celestina-rs/crates/celestina-settings` | The appearance file and `shell.json`, the one way to write either |
| `fixtures/` | Wallpaper pictures the tests read |
| `org.celestina.Cuprita.desktop` | Desktop discovery |

The backends it talks to are NetworkManager and BlueZ over D-Bus, and
PipeWire for audio through WirePlumber's command line.

## Build and use

Cuprita needs Rust (the toolchain `rust-toolchain.toml` pins) and the toolkit
crates it depends on by path. It finds the suite's fonts and icons in the
checkout's `celestina-style/` or, once installed, in `$prefix/share/celestina/`
beside `$prefix/bin`, which the shell's deployment fills. At run time it needs NetworkManager on the system bus for the Red section and
BlueZ (`bluetoothd`, `org.bluez`) for the Bluetooth section, and `pipewire`
and `wireplumber` in the user session for the Audio section (`wpctl`,
`pw-cli`, and `pw-mon` when present for prompt updates); without one, its
section reports itself unavailable; joining or forgetting a network may ask
polkit for authorisation. Cuprita registers itself as BlueZ's default pairing
agent while it runs. `cargo run -p cuprita-core --example snapshot` (in
`celestina-rs/`) prints what NetworkManager, BlueZ and PipeWire report on this
machine. The canonical production workflow is:

```sh
scripts/build-production.sh
scripts/verify-production.sh
scripts/status-production.sh
scripts/complete-production.sh # canonical agent completion; updates ~/.local
```

After completion, launch `cuprita` or use the desktop entry. `CUPRITA_FAKE=1`
runs the window over scripted backends; `--log-sections`
prints each section change on standard error, `--exit-after SECONDS` ends the
window by itself and `--metrics` prints frame metrics. The window's smoke is
the `cuprita` phase of the shell's (`celestina/scripts/smoke/cuprita.sh`).

## Project documents

- [Current status](STATUS.md)
- [Implementation roadmap](ROADMAP.md)
- [Author validation](VALIDATION.md)
- [Local agent delta](AGENTS.md)
