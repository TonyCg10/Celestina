# Celestina

The desktop shell of the suite for the author's niri session, in pure Rust on
Wayland: an Island on the top edge of every output that grows into pages, a
launcher, a notification server with banners, and a system tray, painted with
the Celestina visual language over the compositor's glass. It is built in
[CEL-1](docs/plans/archive/2026-10-14-cel-1-island.md), whose units are landed:
today it draws one Island capsule per output that grows into the Activity,
Notifications and Tray pages, opens the launcher, serves notifications and the
tray when no other program owns those names, and answers its command verbs.
Since the cutover (CEL-2-M) it is the session's shell: what Noctalia did, what
does it now, how the session is switched over and how it is switched back are
in [the handover note](docs/handover.md).

## User contract

- The Island, the launcher, the banners, the tray and the keymap dot are the
  shell's surfaces, with the wallpaper when its duty is on; a notification
  grows the Island below its clock, which stays (older live ones wait as sheets
  under it), and the Island's page shows the newest one as a card; there is no
  dock, and the windows kept in the Island are not one
  ([ADR 0003](docs/decisions/0003-no-dock.md)).
- The Island shows what is running (CEL-D-049). The time, the date and the
  weather never leave. Beside them go up to two activities, in this order: a
  phone call, a recording, a file coming over Bluetooth, a disk eject, a
  notification with a progress `value` hint, music, the kept windows. The rest
  are counted in a `"+1"`.
  - A new activity opens a card under the clock for a moment and then
    collapses; the pointer over its segment opens the card again. A call
    keeps its card open for as long as it rings. What has no
    side leaves a trace of its progress on the clock.
  - The microphone in use and a shared screen are dots beside the time: they
    take no side and nothing hides them. Their card mutes the applications that
    record, or stops the share when niri can: a PipeWire one, not one through
    `xdg-desktop-portal-wlr`.
  - Each activity can be hidden, or moved to the bar when it has a capsule
    there (music, recording, transfer), and brought back. Hiding never ends
    it. The `"En vivo"` page lists everything that runs, hidden or not, and is
    the page the Island opens on while something does.
  - `island` in `shell.json` holds the places, the trace, the times and the
    sizes; it is read live, and a bad value is that key's default.
  - A locked session draws none of it.
- The wallpaper duty (`duties.wallpaper` in `~/.config/celestina/shell.json`)
  is on unless the file says `off` (since the cutover, CEL-2-M). When it is
  on, the shell paints one still image per output from the folder
  `wallpaper.folder` names, on a `celestina-wallpaper`
  surface in the Background layer, scaled by `wallpaper.mode` (`fill`, `fit`,
  `stretch` or `center`). An output that another client holds in the
  Background layer, such as Noctalia's wallpaper, gets no surface and the
  shell logs the holder. The shell checks the holder only when the duty turns
  on, when an output appears and on `celestina wallpaper retry`; a holder that
  arrives later is not detected. Accepted formats are PNG, JPEG and WebP; lossless
  WebP is refused. A source is at most 8192 px a side and 40 MP, and the decode
  needs at most about 322 MiB.
- The glance pieces `sysmon`, `weather` and `clock` are in no default zone.
  Place them by id in the `bar` zones of `~/.config/celestina/shell.json`,
  for example `{"bar": {"end": ["sysmon", "weather", "clock", "tray"]}}`
  (zones are `start`, `centre` and `end`). `sysmon` shows the CPU and memory
  icons, each with a vertical meter, coloured from its own value at 80 % and
  at 90 % (the figures are in its menu's subtitle), and opens the Sistema
  page; `clock` shows the short date and opens the Reloj page (a Monday-first
  month calendar with Previous, Today and Next, then the weather: the
  reading and the next three days, or a line saying that no place is set or
  that the place has no fresh reading); `weather` shows the temperature and
  opens the Reloj page, and is absent without a fresh reading.
  The Spanish condition words are fixed by Open-Meteo's code:

  | Code | Words shown |
  |---|---|
  | 0 | Despejado |
  | 1 | Mayormente despejado |
  | 2 | Parcialmente nublado |
  | 3 | Nublado |
  | 45, 48 | Niebla |
  | 51 to 57 | Llovizna |
  | 61 to 67 | Lluvia |
  | 71 to 77 | Nieve |
  | 80 to 82 | Chubascos |
  | 85, 86 | Chubascos de nieve |
  | 95 to 99 | Tormenta |
  | any other | Sin determinar |

- The capture piece `screenshot` is in no default zone either: named in
  `bar.end`, it is a camera whose menu runs the commands of the compositor's
  tools mode (a capture of a region, the window or the screen, a recording of an area,
  a window or a monitor
  with Selenita, a colour, a text, the ruler) once the menu has left the
  screen. While Selenita records it stays a camera: the recording capsule
  shows the recording, and the menu has the stop row.
- The weather is the only thing in the shell that uses the network. The place
  is picked on the Reloj page (the weather block's `Elegir lugar` button: type a
  name, press Enter, pick from the list; `Quitar lugar` removes it), which
  writes it to `shell.json`; the search request leaves only on that Enter. It
  can also be written by hand: `"weather": {"latitude": 40.42, "longitude":
  -3.70, "label": "Madrid"}`. Without a valid location there is no
  request, no `curl` and no piece content; the shell never works out where the
  person is, and a reading older than 15 minutes is hidden
  ([ADR 0016](docs/decisions/0016-weather-is-the-only-network-and-manual.md)).
- The clipboard duty (`duties.clipboard`) is on unless the file says `off`
  (since the cutover, CEL-2-M); it fails closed, so a value that is neither
  `on` nor `off` reads as off, and a `shell.json` that exists but cannot be
  read starts the shell with every duty off until the file reads cleanly.
  When it is on, the shell keeps a history of the regular selection (never
  the primary one):
  up to 200 texts of 256 KiB and 20 PNG images of 8 MiB, for seven days. A
  selection that offers `x-kde-passwordManagerHint` is skipped unread; no
  other heuristic exists, so a secret copied without the hint is kept. Text is
  persisted to `$XDG_STATE_HOME/celestina/clipboard.json` (mode 0600) and the
  file is deleted when the duty goes off; images stay in memory. A shell
  whose clipboard duty is off (also in a nest or a script that does not name
  its own state home) therefore deletes
  `$XDG_STATE_HOME/celestina/clipboard.json` at start, and one whose duty is
  on records into the history file of whichever state home it runs in:
  scripts that start the binary export a throwaway `XDG_STATE_HOME` and name
  every duty in their `shell.json`. The Island page `clipboard` and
  the bar piece show previews; the verbs `clipboard select N [S]`, `remove N
  [S]`, `clear`, `pause` and `resume` are answered `ok` by the bus as soon as
  the worker has queued them, and how they ended (a stale snapshot `S`, a
  missing entry) is told to the journal only; no verb returns an entry.
- The OSD duty (`duties.osd`, on unless the file says `off`) shows a short
  on-screen display for volume, microphone and brightness changes on a
  `celestina-osd`
  overlay surface that exists only while it shows, and gives the `volume` and
  `brightness` bar pieces their readings. Audio is observed through
  `pactl subscribe` and read with `wpctl`; brightness through sysfs and,
  lazily, `ddcutil` (never with `CELESTINA_DDC=0`; a backlight is neither
  opened nor written with `CELESTINA_BACKLIGHT=0`): nothing runs before the
  first use, unless the `brightness` piece is placed, which asks for one
  detection and one read per monitor when the duty's workers start, so the
  piece has a level to show. The default layout places the piece and the
  duty is on by default, so a start that chooses nothing runs that detection
  and those reads. Once something was detected, outputs that
  appear or go are followed by one more detection after they have settled
  for 5 s, and while the piece is placed by one read of each monitor whose
  level is then unknown. `osd.position` is `bottom` by default (also
  `bottom-right`); `island` shows the level inside the Island instead, for
  `osd.timeout_ms`. The lock-keys OSD is not
  delivered. With the duty off, the `volume`, `microphone` and `brightness`
  verbs are rejected. See
  [the evidence](docs/evidence/2026-10-17-osd.md).
- The media duty (`duties.media` in `~/.config/celestina/shell.json`) is on
  unless the file says `off`. When it is on, the shell follows the MPRIS
  players on the session bus and shows the media piece and the Medios page: a
  card that the shown player's cover fills under a dark veil (a gradient with a
  note without one), with the player's name, the title (a long one runs while
  the player plays), the artist, previous, play/pause and next, and waves that
  are also a read-only progress bar between the elapsed time and the length.
  The menu opened from the piece is that card, under the piece, with no
  subtitle row over it; the Island's page shows the
  same card with rounded corners. With two or more players a row per player
  follows, as many as fit, and pins it; the pin lasts for the session only.
  With the duty off, the bus unavailable or nothing playing, the page shows one
  line that says so instead. The waves move, at most 30 frames a second, only while the
  player plays and the card is on screen, and never with reduced motion. Keys
  stay with `playerctl`. The piece (`media` in
  the `bar` table, which the default table does not list) is a capsule of its
  own after the start capsule, whichever zone lists it: the round cover, the
  title (a long one runs while the player plays), a play or pause button and
  waves that move while the player plays, at most 30 frames a second; none is
  drawn for them while it is paused, hidden or absent, or with reduced motion.
  A click on the cover or the title opens the menu, a click on the button or a
  middle click plays or pauses. An output too narrow for the whole capsule does
  not show it.
- The polkit duty (`duties.polkit` in `~/.config/celestina/shell.json`) is
  on unless the file says `off`; it fails closed, so a value that is neither
  `on` nor `off` reads as off
  ([ADR 0026](docs/decisions/0026-lock-and-polkit-on-by-default.md)). When it
  is on, the shell is the session's polkit
  authentication agent: a card over a dimmed overlay takes the keyboard
  exclusively, asks for the password (two attempts per prompt) and hands it
  only to polkit's own helper, which verifies it; the shell never decides a
  success, and every failure is a refusal. The helper is not contacted until
  the password is submitted: cancelling the card before the first Enter, and
  every other way a prompt can end before that (idle timeout, lost keyboard,
  polkit's own cancel, the duty off), never touches PAM and so cannot count
  as a failed login. After a submit a few cases can still count, listed in
  ADR 0021's amendment (a second prompt of the PAM stack, the shell exiting
  in the instant before PAM's first prompt, PAM not asking within five
  seconds of a cancel). If another agent holds the session, such as
  Noctalia's, the shell refuses to register, logs it and does not retry or
  evict, so nothing changes for that agent; polkitd keeps whichever agent
  registered first, so set `"polkit": "off"` to leave the session to an
  agent that starts after the shell. Recovery is to set the duty to `"off"` (the
  shell cancels every request and unregisters) or stop the shell, then
  re-enable Noctalia's agent; without any agent, polkit refuses what needs
  interaction. The live check is `VAL-CEL2-POLKIT-LIVE` in
  [VALIDATION.md](VALIDATION.md).
- The keyring duty (`duties.keyring` in `~/.config/celestina/shell.json`) is
  **off** unless the file says `on`, until its live row passes; it fails
  closed, so a value that is neither `on` nor `off` reads as off
  ([ADR 0031](docs/decisions/0031-keyring-prompter.md)). When it is on, the
  shell owns `org.gnome.keyring.SystemPrompter` on the session bus and draws
  the password prompts of `gnome-keyring-daemon` with the polkit card's look
  (a second field for a new keyring, the auto-unlock checkbox, the mismatch
  and wrong-password lines), sealing the password with gcr's secret exchange.
  It obeys only the daemon's owner, shows nothing while the session is locked
  and never with the polkit card. While a running `gcr-prompter` holds the
  name the shell waits for it. With the duty off, or the shell gone, D-Bus
  starts `gcr-prompter` as before. The live check is `VAL-CEL-I-047` in
  [VALIDATION.md](VALIDATION.md).
- The access duty (`duties.access` in `~/.config/celestina/shell.json`) is
  **off** unless the file says `on`, until `VAL-CEL-I-071` passes; it fails
  closed ([ADR 0032](docs/decisions/0032-portal-access-dialog.md)). When it is
  on, the shell owns `org.freedesktop.impl.portal.desktop.celestina-shell` and
  asks for the portal's permissions (camera, screenshot, location, wallpaper)
  with the polkit card's look, the app's real id and a name only from a
  root-owned desktop entry. It obeys only the owner of
  `org.freedesktop.portal.Desktop`, answers an error (never a stored "no")
  when the person did not answer, shows nothing while locked and never with the polkit
  or keyring card. Nothing changes until the author installs
  `contrib/xdg-desktop-portal/celestina-shell.portal` and the `portals.conf`
  line (its head comment has the commands and the rollback).
- The NetworkManager secrets duty (`duties.nm_secrets` in
  `~/.config/celestina/shell.json`) is **off** unless the file says `on`, until
  `VAL-CEL-I-072` passes; it fails closed
  ([ADR 0033](docs/decisions/0033-networkmanager-secrets-are-asked-by-the-shells-agent.md)).
  When it is on, the shell is NetworkManager's secret agent: it asks for a
  Wi-Fi, WEP, 802.1X or VPN password, a SIM's PIN or another connection's
  secret with the polkit card's look. It obeys only NetworkManager, stores
  nothing, and asks nothing while the session is locked. A changed Wi-Fi password
  updates the same profile, and the Network sheet no longer replaces it. A VPN
  works when its plugin has an external-UI mode (OpenVPN does); for another,
  use `nmcli --ask`. With `nm-applet` also running, NetworkManager asks
  first the one that started last.
- A window that stops answering the compositor (Melibea's `is_unresponsive`
  flag; a stock niri never sends it, so nothing shows) gets one persistent
  notice for its process, with `"Esperar"` and `"Forzar cierre"`. Forcing sends
  `SIGTERM`, waits 3 s and sends `SIGKILL` through a pidfd, and refuses a pid
  that is not the user's own or is PID 1, the shell, its parent, the
  compositor or the leader of the shell's own session.
- Surfaces take no keyboard at rest
  ([ADR 0007](docs/decisions/0007-focus-policy.md)); well-known bus names are
  claimed only when free, so the shell runs beside Noctalia
  ([ADR 0008](docs/decisions/0008-claim-free-names-only.md)).
- The phone and bubbles duties (`duties.phone` and `duties.bubbles` in
  `~/.config/celestina/shell.json`) are on unless the file says `off`. When
  on, the shell reads the phone from Magnetita and the minimised windows from
  Melibea's
  socket; it never starts either service. Evidence:
  [CEL-2-J](docs/evidence/2026-10-17-phone-and-bubbles.md).
- Every question BlueZ and obexd ask is a step of the Island's Bluetooth
  sheet: pairing codes, a pairing with no code, a service of an unpaired
  device and an incoming file. One that cannot be shown yet waits, and the
  Bluetooth piece pulses. A locked session answers no to all of them and says
  so in a notice at unlock. An accepted file shows its progress in the bar
  and lands in the downloads folder, never over another file. obexd takes one
  agent, so files arrive only while no other program (blueman) holds it.
  Evidence: [BT-1](../docs/evidence/2026-12-25-bt-1.md).
- Minimized windows are kept in the Island
  ([ADR 0034](docs/decisions/0034-kept-windows-live-in-the-island.md)), while
  the bubbles duty is on and Melibea answers: a stack of cards beside the clock
  with how many there are, the same on every output.
  - A click on the stack, or on its row of the `"En vivo"` page, opens them
    under the Island: a still picture of each window's last content and its
    title, the newest first, over a blur with no edge. A window without a
    picture is a box with its icon, or its initial. They wrap into rows and get
    smaller until they fit the output.
  - A click restores a window, from its thumbnail. A middle click or `Delete`
    closes it. `Tab` and the arrows move between them and `Enter` restores.
    `Escape`, a press anywhere else, or another surface taking the keyboard
    closes the thumbnails.
  - `celestina bubbles minimize` minimizes the focused window, which flies to
    the stack (to the clock when nothing is kept yet). Dragging a window to a
    corner no longer minimizes it. `celestina bubbles select` still lists them.
  - The blur, and the flight, need the niri fork and
    [its configuration](#the-kept-windows-in-niris-configuration). Without them
    the thumbnails show over whatever is behind.
- The keymap dot: while a niri binding mode is active, every output shows a
  small glass capsule with a blue pill at its bottom right (a `celestina-keymap` surface in the
  Overlay layer, so a fullscreen window does not hide it, and so it appears in
  screenshots and recordings). With no mode there is no surface. No setting
  turns it off.
  - The pointer in the 56 px square of that corner grows the capsule into a card of
    the mode's shortcuts; 150 ms after the pointer leaves the square and the
    card, it shrinks back. The surface takes no keyboard, a row does nothing
    when clicked, and clicks outside the square and the open card reach what is
    below. The dot and the card leave when the mode ends.
  - The header names the mode, in Spanish for `tools`, `apps`, `bubbles`,
    `monitor`, `size`, `window` and `zoom` (the words are in `src/copy.rs`;
    any other mode shows its own name), and the chord that enters it, as in
    `Mod+H, Z` for a mode entered from another.
  - The rows come from the configuration niri reads, in its order; keys with
    the same description share a row. A bind's `hotkey-overlay-title` is its
    description. Without one the shell says in Spanish what the actions it
    knows do (moving between monitors, sizing and arranging columns and
    windows, magnifying, minimizing, entering another mode), says
    `"Abrir <name>"` for a `spawn`, with the desktop entry's name where one
    matches the program, says only that a command runs for a `spawn-sh`, and
    shows niri's own word for any other action. A script run through `spawn` needs a
    title to read well. `hotkey-overlay-title=null` hides a bind. The
    overview's Shortcuts tab uses the same descriptions.
  - The footer says that Escape leaves the mode, unless the mode binds Escape
    itself. Rows that do not fit the output give way to a last line that counts
    them.
  - An OSD placed bottom right shares the corner: whichever appeared later is
    drawn over the other.
  - It needs the niri fork's binding modes and
    [two changes in its configuration](#the-keymap-dot-in-niris-configuration).
    With niri's own indicator off and the shell not running, nothing shows
    that a mode is active.
- The lock duty (`duties.lock` in `~/.config/celestina/shell.json`) is on
  unless the file says `off`; it fails closed, so a value that is neither `on`
  nor `off` reads as off
  ([ADR 0026](docs/decisions/0026-lock-and-polkit-on-by-default.md)). Install
  the PAM service before the first start, or set `"lock": "off"`: without it
  the shell warns at every start and the lock still covers the screen, but
  nothing typed can unlock it, whether a `lock` verb, the idle chain or a
  suspend (a lid, the power key, `systemctl suspend`) started it. With the
  idle duty also on by default, a session that chose nothing locks and
  suspends after 240 s of idle; `"idle": "off"` or `"lock": "off"` stops
  that. When it is on, `celestina lock` starts
  `celestina-lock`, which holds
  the `ext-session-lock-v1` lock, covers every output at once and asks
  for the password on the output with the keyboard focus; `celestina lock
  suspend` locks and suspends only once the compositor confirms the lock. The
  idle chain's second step (lock, then suspend) works only with the duty on, and
  every other suspend waits for the lock through a logind delay inhibitor. The
  password is checked by PAM through a service the author installs, and nothing
  but the right password unlocks: every failure leaves the session locked. There
  is no `unlock` verb, and `session suspend` is always refused and points to
  `lock suspend`. The lock paints the field, the status words, Caps Lock and a
  fade to black after 30 s without input over each output's own wallpaper,
  dimmed and blurred, with the clock and the date; with `duties.wallpaper` off, such as
  while Noctalia owns the wallpaper, the backdrop is black and the clock and
  the date still show. Its text size, weight, accent, density and roundness are
  the ones set in Cuprita, handed over when the lock starts (the accent shows
  on the field's outline and the Caps Lock line, and only when it is not the
  default one). Install the PAM service and read the recovery
  path first: [Installing the lock's PAM service](#installing-the-locks-pam-service).
  Decisions: [ADR 0022](docs/decisions/0022-session-lock.md); evidence:
  [CEL-2-H-a](docs/evidence/2026-10-22-cel-2-h-a.md).
- The session restore (`session.restore` in `~/.config/celestina/shell.json`,
  on unless the file says `false`) keeps a snapshot of each workspace's
  windows in `$XDG_STATE_HOME/celestina/session.json`, written 2 s after a
  change settles and at once on a confirmed log out, reboot or power off. At
  the shell's first start in a niri session (the marker
  `$XDG_RUNTIME_DIR/celestina/session-restore` holds the value of
  `$NIRI_SOCKET`, so a restarted shell starts nothing again) it starts each
  application of the snapshot once, 200 ms apart and at most 32, and until
  30 s after the last launch moves each new window of that `app_id` to the
  workspace it had, with niri's `MoveWindowToWorkspace`. Left out: an
  `app_id` with no `.desktop` entry (`<app_id>.desktop`, then its lowercase;
  `StartupWMClass` is not read), `Terminal=true`, `Hidden=true` and
  non-application entries, entries that do not show in
  `$XDG_CURRENT_DESKTOP`, what XDG autostart already starts (by id, or by
  program name; for a launcher such as `flatpak`, `sh` or `env`, by the whole
  command), an application already open and the shell's own windows. Columns and widths are not
  restored, and an application that opens its own windows (a browser) keeps
  doing so. With the setting off, or a `shell.json` the shell could not
  read, nothing is written or started and the file stays as it is; the
  first clean read turns it on. `CELESTINA_SESSION_RESTORE=0` (or `false`)
  starts no restore worker at all: the file and the marker are neither read
  nor written. `scripts/dev-session.sh` sets it to `0` in every nest, so a
  nested shell never restores or records the real session.
- niri only; the compositor supplies the blur.

## Architecture

| Area | Responsibility |
|---|---|
| `crates/celestina-wayland` | Outputs, layer surfaces, popups, scale, regions, frame pacing, EGL (design §5.2) |
| `crates/celestina-paint` | The `Painter` contract over femtovg, the Haze material, text and icons (§5.3) |
| `crates/celestina-ui` | The node tree, taffy layout, keyed reconciliation, animation, hit-test, focus, the text field (§5.4) |
| `src/` | The product: Island, launcher, notifications, tray, the bar and its pieces (including sysmon, weather and clock), and the providers on worker threads |
| `src/island/live/` | The live activities of the Island (CEL-D-049): their sources, the card and the segments, the shape the Island grows to, and the capsule lent to a notice |
| `src/shelf/` | The windows kept in the Island (CEL-D-049): their pictures and shadows, and the surface with the thumbnails; `src/app/kept.rs` wires it |
| `src/sheet/` | The capsule sheets (CEL-D-002): the owner of the open sheet, its pure geometry and clocks, and the bodies a bar capsule grows into (the volume's level card first); the Island wires it in `src/island/sheets.rs` |
| `src/lock/` | The shell's side of the lock: the supervisor of `celestina-lock`, the logind delay-inhibitor worker, the header-only backdrop bundle and the notices |
| `crates/celestina-lock` | The lock binary: an `ext-session-lock-v1` client with covers, a CPU painter into `wl_shm`, the password field and the only unlock |
| `crates/celestina-lock-verify` | The PAM verifier, one short-lived process per attempt; `pam.rs` is its one FFI module |
| `../celestina-rs/crates/celestina-lock-proto` | The lock's dependency-free vocabulary: verdicts, exit codes, status lines, the bundle format, the delay schedule |
| `../celestina-rs/crates/celestina-shell` | The pure domain the product consumes |

The design is
[the shell design](../docs/superpowers/specs/2026-10-14-celestina-rust-shell-design.md);
its decisions are [the decision records](docs/decisions/README.md).
The bar on each output and its pieces follow the parity program:
[ADR 0012](docs/decisions/0012-bar-one-surface-per-output.md) and
[ADR 0013](docs/decisions/0013-everything-is-a-piece.md). Since the cutover
(CEL-2-M) the bar is always on: there is no `duties.bar` switch and no
capsule-only layout; its zones are the `bar` table of `shell.json`.

## Build and use

The production entries under `scripts/` build, verify and deploy the release
binary (to `$prefix/bin/celestina`, with the style's font and icons under
`$prefix/share/celestina/`); see
[the production artifact contract](../docs/contracts/production-artifacts.md).
The one binary is the shell, its own client and its check:

```sh
celestina                          # the shell (a second one exits 0)
celestina --exit-after 3 --metrics # stop after 3 s and print the frame report
celestina --check                  # load the theme, the fonts and the appearance; exit
celestina island open activity     # forward a verb to the running shell
```

With a shell running, `celestina <verb>` calls `Command` on
`org.celestina.Shell1` (`/org/celestina/Shell`, name `org.celestina.Shell`)
and exits 0, or 1 when the shell is not running, refuses the verb or does
not answer within 3 s; an unknown verb exits 2 with the usage. The verbs are
`island toggle`,
`island open <live|activity|notifications|tray|sysmon|clock|clipboard|network|bluetooth|power|phone|media>`,
`island close`, `launcher toggle`, `notifications toggle`,
`notifications dismiss-all`, `notifications clear`, `wallpaper set <output|all> <file>`,
`wallpaper next [output]`, `wallpaper prev [output]`, `wallpaper mode <mode>`,
`wallpaper retry`, `clipboard select|remove N [S]`, `clipboard clear|pause|resume`,
`overview toggle|open|close`, `shortcuts toggle|open|close`,
`volume up|down|mute|set <0-100>`, `microphone mute|set <0-100>`,
`brightness up|down|set <0-100> [output]`, `lock`, `lock suspend` and `quit`; `launcher toggle` opens or closes the
launcher, and `notifications toggle` opens or closes the Notifications page and
`notifications dismiss-all` dismisses every live notification, and
`notifications clear` also empties the history. `overview` opens a
panel of the focused output's workspaces, with one preview of the output it
opens on, taken once per opening and discarded on close; `shortcuts` opens the
keybinds of niri's `config.kdl`, read once per opening and described as the
keymap dot's card describes them. A right click on the
workspaces piece opens a menu of the output's windows; each tile shows a still
picture of its window, taken once per opening through niri's per-window capture
(the Melibea fork) and dropped when the menu goes, and keeps its icon where
there is no picture ([ADR 0027](docs/decisions/0027-window-capture.md)). `wallpaper set` and
`wallpaper next`/`prev` choose the picture of one output (or of all, for `set`)
from the folder's sorted image files; `wallpaper retry` checks the outputs
again, for example after another client has released one. A choice is written
to `shell.json` before it is applied. Bind them to keys in
niri with `spawn "celestina" "island" "toggle"`. An open page asks for the
keyboard on demand (`OnDemand`), and niri hands it the keyboard when the page
is clicked: Escape closes a page once it has been clicked, while a click
outside it closes it in any case. Bind `celestina island close` too, for a
page opened from a key.

Diagnostics go to stderr (the journal when the shell is activated) and
follow `RUST_LOG` (default `info`; `RUST_LOG=celestina=debug` for the
shell's own detail). `--no-blur` sends no blur region, to attribute frame
cost.

### Autostart and keys

The shell starts from niri's configuration, and its verbs are bound there; the
shell binds no key itself. The lines the cutover uses:

```kdl
spawn-at-startup "sh" "-c" "exec systemd-cat -t celestina celestina"

binds {
    Mod+Space { spawn "celestina" "launcher" "toggle"; }
    Mod+K repeat=false { spawn "celestina" "bubbles" "select"; }
    Mod+Shift+Escape { spawn "celestina" "lock" "suspend"; }
    XF86MonBrightnessUp allow-when-locked=true { spawn "celestina" "brightness" "up"; }
    XF86MonBrightnessDown allow-when-locked=true { spawn "celestina" "brightness" "down"; }
}
```

`systemd-cat` sends the shell's log to `journalctl --user -t celestina`. The
volume and media keys keep running `wpctl` and `playerctl`: the shell observes
them and draws the OSD. `scripts/cutover-config-probe.sh FILE` checks a copy
of the configuration (never the live file) for a leftover `noctalia` spawn, a
missing `celestina` start and the `swaylock` recovery bind.
[The handover note](docs/handover.md) has the order of the switch-over and the
way back.

<a id="the-corner-in-niris-configuration"></a>

<a id="the-shelf-in-niris-configuration"></a>

### The kept windows in niri's configuration

The surface of the [kept windows](#user-contract) paints no background and
asks for no blur region: this layer rule is its glass. `falloff-from "edges"`
fades the blur out over `falloff-outer` px from the sides and the bottom, and
over less from the top; it needs the niri fork, and a niri without it refuses
the file. `falloff-inner` is ignored but has to be there. `scrim_margin` of
`shell.json` is how far the surface reaches past the thumbnails: keep it at
`falloff-outer` or more.

```kdl
layer-rule {
    match namespace="^celestina-island-scrim$"
    background-effect {
        blur true
        xray false
        passes 3
        offset 3.2
        brightness 0.7
        noise 0.01
        falloff-from "edges"
        falloff-inner 0
        falloff-outer 120
    }
}
```

A bind has to go through the shell for the window to fly to the Island; niri's
own `minimize-window` knows no destination:

```kdl
N { spawn "celestina" "bubbles" "minimize"; }
```

The `celestina-shelf` layer rule, `minimize-shelf` and `minimize-drop-zone` of
the retired shelf are no longer read by the shell: remove them. Without that,
a window dropped in the old corner still minimizes, to the rectangle the file
names.

The order that never leaves a session without a valid configuration: install
the niri fork, start the session again, change `config.kdl`, restart the shell.

<a id="the-keymap-dot-in-niris-configuration"></a>

### The keymap dot in niri's configuration

The [keymap dot](#user-contract) takes the place of the light niri's fork draws
at both sides of the screens while a binding mode is active, so turn that off.
Add `keymap` to the namespaces of the shell's glass rules, every rule that
lists `panel` and `toasts`, so the card blurs what is really behind it:

```kdl
binding-mode-indicator {
    off
}

layer-rule {
    match namespace="^celestina-(panel|panel-menu|panel-child-menu|overlay|toasts|osd|keymap)$"

    background-effect {
        xray false
    }
}
```

A title names a bind whose action says nothing by itself, such as a script:

```kdl
binding-mode "tools" exit-on-action=true {
    C hotkey-overlay-title="Copiar un color de la pantalla" { spawn "sh" "-c" "niri msg pick-color | wl-copy"; }
    R hotkey-overlay-title="Grabar: empezar o detener" { spawn "selenita" "--record"; }
}
```

### The nested session

`scripts/dev-session.sh` runs the shell in a nested niri window with
`scripts/dev-session.kdl`, so it can be looked at without touching the live
session: `--own-bus` gives the nest a session bus of its own (the shell
claims its names there), `--binary PATH` names the binary (default the
release build), `--scale` and `--monitor` set the nested output's factor and
where the window goes, and `dev-session.sh --shell` opens a shell attached
to the running nest. A nest never drives the monitors of the session it is
watched from: the script starts every nest with `CELESTINA_DDC=0`,
`CELESTINA_BACKLIGHT=0`, `CELESTINA_GREETER_BACKDROP=0`,
`CELESTINA_SESSION_RESTORE=0`, `CELESTINA_UPDATES=0` and `CELESTINA_PALETTE=0` unless the caller set that variable, because the nested shell reaches the same I2C buses and the
same backlight and, with the defaults above, would run `ddcutil` at start and
read, and on a wheel step write, the host's panel; the third keeps a nest from
replacing the greeter's backdrop with its own window's, and the fourth keeps
it from restoring the real session's applications inside the nest and writing
its own windows over `session.json`; the fifth starts no updates worker, so no
nest or smoke runs `checkupdates` or `paru`; the sixth keeps a nest from
writing its own tones over the real `palette.toml` and removing it on exit. The interactive
nest otherwise reads the real `shell.json` and state home, and no nest
started by hand gets a system bus of its own: with the lock and the polkit
duties on (the defaults, when the configuration home has no `shell.json`)
the nested shell reaches the host's system bus for both (logind for the
lock's sleep inhibitor, polkitd for the agent's registration), unless the
caller points `DBUS_SYSTEM_BUS_ADDRESS` elsewhere or the file names both
`"off"`.
`scripts/smoke.sh --binary PATH` runs every smoke phase, each in such a nest
(the first, `notify`, runs the shell with `--exit-after 4 --metrics` and checks
the frame report). The driver runs next the phase whose window of the minute
is open (a phase measures frames at rest only where the clock will not
redraw), so the order changes between runs and a run prints the order it
used; `--order ID[,ID...]` repeats one exactly. `--only ID[,ID...]` runs the
named phases; `--list` prints the phase ids. A phase whose rest-frame check is
inconclusive is retried alone, up to three attempts. A session runs the phases
of the area it touched; the landing runs the smoke its tier needs, plus any
`--smoke` phases (see `docs/standards/verification.md`, "Landing tiers").
A measuring run (the smoke, `scripts/lock-rehearsal.sh`,
`scripts/wallpaper-backdrop-probe.sh`) holds the host-wide nest lock
(`$XDG_RUNTIME_DIR/celestina-nest.lock`, taken by `scripts/nest-run.sh`): a
second one waits `CELESTINA_NEST_LOCK_WAIT` seconds (default 1800) and then
fails with status 69, naming the holder, and `TERM` or `INT` ends a smoke
together with its nest. `dev-session.sh` takes no lock; an interactive nest
only says so when a measuring run holds it.

## Installing the lock's PAM service

The session lock is `celestina-lock`, with its PAM verifier
`celestina-lock-verify` beside it (both installed next to `celestina` by the
production entries). It is **on** unless you set `duties.lock` to `off`; with
it on, `celestina lock` covers every output and `celestina lock suspend` locks
and then suspends. The lock never decides the password itself: it asks PAM,
through a service of its own, `celestina-lock`. That service is a file under
`/etc/pam.d`, and only you install it: no script, no production entry and no
agent does. Its text is [`contrib/pam.d/celestina-lock`](contrib/pam.d/celestina-lock):

```text
#%PAM-1.0
# Celestina session lock: the password, through the system stack.
auth      include   system-auth
account   include   system-auth
```

The one command, from the repository root, before the first start:

```sh
sudo install -m 0644 -o root -g root celestina/contrib/pam.d/celestina-lock /etc/pam.d/celestina-lock
```

Without the file the lock still covers the screen (it is never left
uncovered), but it shows that the service is missing and nothing typed can
unlock it; the shell warns once when the duty starts (a log line and a
desktop notice), which with the duty on by default is at every start. There is no
fallback to another service. The text deliberately does not include
`pam_nologin`, which `login` and `swaylock` do: `/run/nologin`, written before
a scheduled shutdown, would otherwise refuse every unlock.

The service shares the system stack, so it shares `pam_faillock`: three wrong
passwords within 15 minutes lock the account for 10 minutes (the defaults, in
`/etc/security/faillock.conf`), and during that time the right password is
refused too, here, at `sudo`, at `swaylock` and at a VT login. The lock adds
its own delay (2, 4, 8, 16, then 30 seconds) after each wrong password.

### If the lock does not let you in

`swaylock`, with its own `/etc/pam.d/swaylock`, stays installed and bound to
`Mod+Shift+A`; nothing here removes it.

1. From a stuck lock (alive but not unlocking), press `Ctrl+Alt+F3` (niri runs
   `ChangeVt` while locked) and log in on that console.
2. `cat "$XDG_RUNTIME_DIR/celestina/lock-wayland-1.state"` prints `pid <n>`
   (`XDG_RUNTIME_DIR` is `/run/user/<uid>`; the display name is the session's,
   see `ls /run/user/<uid>/wayland-*`). Without the file, read the pid of
   `celestina-lock` from `ps -eo pid,args`.
3. `kill -KILL <n>`, by that pid only, never by name. `SIGTERM` is ignored on
   purpose.
4. The session stays locked with a dead client. If the shell is running it
   starts the lock again within a second, and `Ctrl+Alt+F<session>` shows the
   prompt. Otherwise, from the console:
   `WAYLAND_DISPLAY=wayland-1 XDG_RUNTIME_DIR=/run/user/<uid> swaylock -c 000000`
   (check the display name as above): niri accepts it as the replacement of the
   dead lock and `swaylock`'s own PAM service unlocks.

**Last resort: when your own password path is closed.** The console login,
`swaylock` and `sudo` all go through `pam_faillock`, and the first two also
through `pam_nologin`; so during a `faillock` lockout, or while `/run/nologin`
exists, steps 1 and 4 are closed for the same user too. Then the way back is
**root**, on a console (`Ctrl+Alt+F3`) or over `ssh` where you allow it:

- `faillock --user <name> --reset` clears the tally at once (the default
  configuration does not lock root out: no `even_deny_root`); otherwise wait
  the unlock time (10 minutes by default).
- With `/run/nologin`, cancel the scheduled shutdown (`shutdown -c` as root) or
  wait for it.

Keep a root login (a console or an `ssh` key) available for as long as
`swaylock` is your fallback; nothing in this unit can prepare one for you. The
live validation row `VAL-CEL2-LOCK-RECOVERY` checks you know which one you
have.

### What the lock does not protect against

Recorded so nobody assumes otherwise (the author accepted these on
2026-10-22; they are not mitigated here):

- Any process running as your own user can end any lock on this compositor,
  ours or `swaylock`'s: it can `SIGKILL` the lock (the same uid is enough) and
  niri lets any client of your Wayland socket replace a *dead* lock and unlock
  it. The `faillock` tally file is yours (mode 0660), so the same process can
  also reset it, and a virtual keyboard can type guesses into the lock.
- Keys typed on the lock can reach other clients of your session before the
  lock sees them. An input method that grabs the keyboard
  (`zwp_input_method_v2`, for example fcitx5 on niri) keeps its grab across the
  lock and can take a new one while locked, and in a session instance niri
  serves `org.freedesktop.a11y.KeyboardMonitor`, which emits every key to any
  client that watched the keyboard, with no check for the lock. Neither path
  can be closed from the lock: closing them needs a change in niri. If you run
  an input method, treat the password you type at the lock as visible to it.

The lock's rehearsal, `scripts/lock-rehearsal.sh`, runs only in a nested niri
(`dev-session.sh --own-bus`) against a fake logind on a private bus and a PAM
service that does not exist, and refuses to start if the lock of a live session
is running; it never touches your session. See its header for the steps.

`celestina-lock` itself refuses to connect unless the Celestina shell started
it or the compositor at the other end is a nest started by `dev-session.sh`;
`--rehearsal` and the probes never trust the shell's marker: they need that
nest, or a `WAYLAND_SOCKET` that a test harness handed in and whose other end
is the harness itself (their parent) or such a nest. Any other socket is
refused. Run by hand against your
session (for example from a terminal with `WAYLAND_DISPLAY` set) it exits 15
with a message and has sent nothing to the compositor. This is a guard against
accidents, not a security boundary: a process that can run programs as you can
forge what it checks. To rehearse, use `lock-rehearsal.sh`, or a shell attached
to a nest (`dev-session.sh --shell`) and `env -i` with the nest's own
`WAYLAND_DISPLAY`; never export the session's display to a lock client (on
2026-10-22 a rehearsal run that way locked the real session and the author had
to restart).

## The greeter

`celestina-greeter` is the login screen: a program greetd starts on VT 1 inside
a small niri of its own (`contrib/greetd/celestina-greeter.kdl`, started by the
wrapper `contrib/greetd/celestina-greeter-session`). It draws the clock, one
card with the user and a password field, and the suspend, reboot and power-off
capsules. greetd checks the password: it runs PAM, and the greeter only speaks
greetd's protocol on the socket in `GREETD_SOCK`. The greeter links no PAM. It
sends the password once, in one frame, when you press Enter, and wipes the
field after every failed attempt. Power actions
go through logind. The wrapper starts niri only after `niri validate` accepts
the profile, and `agreety` (the text login) otherwise.

Where the parts live: the program, `celestina/crates/celestina-greeter`; the
protocol and the login machine, `celestina-rs/crates/celestina-greetd`; the
profile, the wrapper, `config.toml.example` and `install.sh`,
`celestina/contrib/greetd/`. The unit is `CEL-I-020`
([evidence](docs/evidence/2026-12-01-cel-i-020-greeter.md)); the design is
`docs/superpowers/specs/2026-12-01-celestina-greeter-design.md` (unit
`CEL-TRACKS-DOCS-26`).
The production entries put `celestina-greeter` under `~/.local/bin` beside the
other binaries; you install the system copy yourself.

The shell writes the backdrop, the blurred thumbnails of your wallpaper, to
`/var/lib/celestina-greeter/backdrop/backdrop.clkb` when that directory exists
(install step 5), at start and when the wallpaper changes; without the
directory it logs once and the screen shows a dark gradient. Nothing in the repository holds your monitor layout:
`install.sh` copies the `output` blocks of your niri config into the profile.

### Installing it

`sh celestina/contrib/greetd/install.sh [RELEASE_DIR [NIRI_CONFIG]]` only
prints the commands: it runs nothing and needs no root. Build first
(`cargo build --release --locked -p celestina-greeter` in `celestina/`, or the
production entries), read the output, and run the lines yourself. From the
canonical checkout it prints this (as of 2026-12-04; the lines are the real
output, the checkout path is the canonical one):

```sh
# Celestina greeter: install, switch, way back. Read it, then run it yourself.
# Nothing below has been run. Built files come from: /home/toni/CODIGO/CELESTINA/celestina/target/release

# 1. The files the install needs must exist (each line prints MISSING or stays quiet).
for f in '/home/toni/CODIGO/CELESTINA/celestina/target/release/celestina-greeter' '/home/toni/CODIGO/CELESTINA/celestina/contrib/greetd/celestina-greeter-session' '/home/toni/CODIGO/CELESTINA/celestina/contrib/greetd/celestina-greeter.kdl' '/home/toni/CODIGO/CELESTINA/celestina-style/fonts/Geist-Variable.ttf' '/home/toni/CODIGO/CELESTINA/celestina-style/icons/arrow-right.svg' '/home/toni/CODIGO/CELESTINA/celestina-style/icons/circle-alert.svg' '/home/toni/CODIGO/CELESTINA/celestina-style/icons/moon.svg' '/home/toni/CODIGO/CELESTINA/celestina-style/icons/power.svg' '/home/toni/CODIGO/CELESTINA/celestina-style/icons/rotate-ccw.svg' '/home/toni/.config/niri/config.kdl'; do [ -f "$f" ] || echo "MISSING: $f"; done

# 2. The program and the wrapper.
# The new program needs the font of step 3, by name: run both steps, or the login screen does not start.
sudo install -m 0755 -o root -g root '/home/toni/CODIGO/CELESTINA/celestina/target/release/celestina-greeter' /usr/local/bin/celestina-greeter
sudo install -m 0755 -o root -g root '/home/toni/CODIGO/CELESTINA/celestina/contrib/greetd/celestina-greeter-session' /usr/local/bin/celestina-greeter-session

# 3. The font and the five icons the screen draws.
sudo install -d -m 0755 -o root -g root /usr/local/share/celestina /usr/local/share/celestina/fonts /usr/local/share/celestina/icons
sudo install -m 0644 -o root -g root '/home/toni/CODIGO/CELESTINA/celestina-style/fonts/Geist-Variable.ttf' /usr/local/share/celestina/fonts/Geist-Variable.ttf
sudo install -m 0644 -o root -g root '/home/toni/CODIGO/CELESTINA/celestina-style/icons/arrow-right.svg' /usr/local/share/celestina/icons/arrow-right.svg
sudo install -m 0644 -o root -g root '/home/toni/CODIGO/CELESTINA/celestina-style/icons/circle-alert.svg' /usr/local/share/celestina/icons/circle-alert.svg
sudo install -m 0644 -o root -g root '/home/toni/CODIGO/CELESTINA/celestina-style/icons/moon.svg' /usr/local/share/celestina/icons/moon.svg
sudo install -m 0644 -o root -g root '/home/toni/CODIGO/CELESTINA/celestina-style/icons/power.svg' /usr/local/share/celestina/icons/power.svg
sudo install -m 0644 -o root -g root '/home/toni/CODIGO/CELESTINA/celestina-style/icons/rotate-ccw.svg' /usr/local/share/celestina/icons/rotate-ccw.svg

# 4. The compositor profile, then your output blocks appended to it (the largest output
#    gets focus-at-startup), then a parse check.
sudo install -d -m 0755 -o root -g root /etc/greetd
sudo install -m 0644 -o root -g root '/home/toni/CODIGO/CELESTINA/celestina/contrib/greetd/celestina-greeter.kdl' /etc/greetd/celestina-greeter.kdl
awk 'FNR == 1 { pass++; inb = 0; n = 0; if (pass == 2 && !has) { for (i = 1; i <= blocks; i++) { if (px[i] > 0 && (px[i] > bpx || (px[i] == bpx && nm[i] < bnm))) { best = i; bpx = px[i]; bnm = nm[i] } } } } /^[ \t]*output[ \t]+"/ && !inb { inb = 1; depth = 0; seen = 0; n++; if (pass == 1) { blocks = n; s = $0; sub(/^[ \t]*output[ \t]+"/, "", s); sub(/".*/, "", s); nm[n] = s } } inb { l = $0; sub(/\/\/.*/, "", l); o = gsub(/[{]/, "{", l); c = gsub(/[}]/, "}", l); if (pass == 1) { if (match(l, /(^|[ \t;{])mode[ \t]+(custom=[a-z]+[ \t]+)?"[0-9]+x[0-9]+/)) { m = substr(l, RSTART, RLENGTH); sub(/.*"/, "", m); split(m, wh, "x"); px[n] = wh[1] * wh[2] } if (l ~ /(^|[ \t;{])focus-at-startup/) { has = 1 } } else { if (n == best && o > 0 && !seen) { sub(/[{]/, "{ focus-at-startup;") } print } depth += o - c; if (o > 0) { seen = 1 } if (seen && depth <= 0) { inb = 0 } }' '/home/toni/.config/niri/config.kdl' '/home/toni/.config/niri/config.kdl' | sudo tee -a /etc/greetd/celestina-greeter.kdl >/dev/null
niri validate -c /etc/greetd/celestina-greeter.kdl

# 5. The greeter's state directory and the backdrop directory the shell writes.
sudo install -d -m 0755 -o greeter -g greeter /var/lib/celestina-greeter
sudo install -d -m 2750 -o toni -g greeter /var/lib/celestina-greeter/backdrop
# An install made before CEL-I-021 has the directory at 0750: make it setgid so the shell can write the backdrop.
sudo chmod 2750 /var/lib/celestina-greeter/backdrop

# 6. The switch. WARNING: restarting greetd ends the graphical session.
#    Close your work first. Have step 7 ready: a TTY is Ctrl+Alt+F2.
#    In /etc/greetd/config.toml change the one command line of [default_session] to:
#      command = "/usr/local/bin/celestina-greeter-session"
#    and keep greetd's own text login commented beside it, as the way back:
#      # command = "/usr/bin/agreety --cmd niri-session"
#    A copy of the whole file is at /home/toni/CODIGO/CELESTINA/celestina/contrib/greetd/config.toml.example.
sudoedit /etc/greetd/config.toml
sudo systemctl restart greetd

# 7. The way back, from any TTY (Ctrl+Alt+F2 works: greetd owns VT 1 only).
#    Put greetd's own text login in /etc/greetd/config.toml (comment the Celestina line):
#      command = "/usr/bin/agreety --cmd niri-session"
sudoedit /etc/greetd/config.toml
sudo systemctl restart greetd
# agreety comes with greetd (package greetd-agreety): it asks for a name and a password and starts niri.

# 8. Once: greetd waits for plymouth to let go of the screen. Without it, on a cold boot
#    greetd can start while plymouth still holds the display, and the greeter's niri
#    fails to take it (EBUSY) and shows nothing. Takes effect at the next boot.
sudo install -d -m 0755 -o root -g root /etc/systemd/system/greetd.service.d
printf '[Unit]\nAfter=plymouth-quit.service\n' | sudo tee /etc/systemd/system/greetd.service.d/after-plymouth.conf >/dev/null
sudo systemctl daemon-reload
```

Step 6 is the switch: it restarts greetd, which ends the graphical session, so
close your work first. Step 7 is the way back, to greetd's own text login. Step 8 is needed
once, for cold boots: it makes greetd wait for plymouth to let go of the
screen. The greeter's niri and the greeter log to the journal
(`journalctl -t celestina-greeter`), not to VT 1.

### If the greeter does not let you in

1. **Switch to a TTY first: `Ctrl+Alt+F2`.** greetd owns VT 1 only, so VT 2
   works even when the greeter loops or draws nothing. Log in there.
2. **Stop after one refused password if the dots do not appear as you type.**
   The greeter's niri reads the system keymap, which may not be the one you
   type with in your session, and a wrong layout looks like a wrong password.
   greetd runs PAM, and PAM's `pam_faillock` counts refusals: three within
   fifteen minutes lock the account for a while, at a TTY and at `sudo` too.
   Do not try a fourth time.
3. From the TTY, switch to greetd's own text login (step 7 above): in
   `/etc/greetd/config.toml` comment the Celestina `command` line, add or
   uncomment `command = "/usr/bin/agreety --cmd niri-session"`, then
   `sudo systemctl restart greetd`. `agreety` comes with greetd.
4. If the profile does not parse, the wrapper starts `agreety` (a text login)
   and you can still log in; if the greeter crashes, niri quits and greetd
   starts it again, which is the loop step 1 gets you out of.
5. As root, `faillock --user <name> --reset` clears a lockout at once.

### Rehearsal

`celestina/scripts/greeter-rehearsal.sh` runs the real greeter in a nested niri
against a fake greetd and a fake logind (steps G-1 to G-7, with a capture of
each). It uses no PAM and no real greetd, so it cannot count in faillock. It is
a measuring run: it takes the nest lock and never runs beside a smoke. Build
the binary and its examples first, then run it from the repository root:

```sh
(cd celestina && cargo build -p celestina-greeter --locked)
(cd celestina && cargo build -p celestina-greeter --examples --locked)
timeout -k 60 2700 env -i HOME="$HOME" PATH="$PATH" XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" WAYLAND_DISPLAY="$WAYLAND_DISPLAY" CELESTINA_DDC=0 CELESTINA_BACKLIGHT=0 sh celestina/scripts/greeter-rehearsal.sh
```

The run ends with `seven steps ok`. The real thing (niri under the `greeter`
user, logind's answer for that user, PAM, your keymap and your three monitors)
is for the author: `VAL-CEL-I-020-LIVE`, `-KEYMAP` and `-ROLLBACK` in
[VALIDATION.md](VALIDATION.md).

## If the forked niri does not start

`niri.service` runs `contrib/session/celestina-niri-session`, not the forked
niri itself. The fallback covers these cases:

| Case | What happens |
|---|---|
| The fork cannot load a library, panics or cannot take the GPU: it ends with an error within 20 s | The same login starts `niri.prev`, the last copy that lasted 10 minutes, and a notification says so |
| The previous copy fails too, or there is none | The same login starts `/usr/bin/niri` with `rescate.kdl` and opens the rescue menu |
| Black screen with the process alive | From a TTY, `systemctl --user stop niri.service`, then enter «`Niri (rescate)`» in the greeter |
| An error in `config.kdl` | Nothing to fall back from: niri starts with its default config and says so |
| `pacman` brings a `libdisplay-info` other than `.so.4` | The hook stops the whole upgrade; the fork has to accept the new ABI first |

The rescue has no shell. Its menu takes one key: go back to the previous
copy, rebuild niri, undo one of the last five upgrades of `pacman.log` from the
cache (only if every package is still as that upgrade left it; `sudo` asks for
the password, and Shelly's upgrades are not in that log), read the error, open a terminal or reboot.
`Mod+M` opens the menu again, `Mod+Q` or `Mod+T` kitty, `Mod+D` fuzzel, and
`Mod+Shift+E` leaves.
The previous copy uses the same libraries, so a soname change fails both. `sh celestina/contrib/session/install.sh` prints the
install commands and the way back; it runs nothing.

A fork that hangs before `READY=1` is stopped by systemd after 90 s and ends at
the greeter; «`Niri (rescate)`» is the way in. The supervisor does not see a
failure after 20 s. A fork that reported
`READY=1` and then died inside that window leaves some
`graphical-session.target` units started against a dead socket.

## Project documents

- Current status: [STATUS.md](STATUS.md)
- Implementation roadmap: [ROADMAP.md](ROADMAP.md)
- Author validation: [VALIDATION.md](VALIDATION.md)
- Local agent delta: [AGENTS.md](AGENTS.md)
