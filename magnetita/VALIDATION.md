# Magnetita author validation

This manual lane requires the real phone, LAN, mounts or Wayland session. It
does not contain implementation and does not block [ROADMAP.md](ROADMAP.md).

## VAL-MAG-RUST-7 — Messages split into people and automated senders

- **Status:** passed
- **Related implementation:** `MAG-RUST-3`, recorded in
  [the MAG-RUST-3 evidence](../docs/evidence/2026-12-17-mag-rust-3.md)
- **Requires:** the landed `magnetita` and daemon deployed, the S25U
  connected with SMS allowed
- **Procedure:** open Mensajes; switch between the people tab and the
  automated tab; open a thread from each; leave the page and come back
- **Pass condition:** a bank, a code sender and a short number are in the
  automated tab, every phone number and group in the people tab; each tab
  counts its unread; the side list's Mensajes count is the people's; the
  times and the `"HOY"` / `"ESTA SEMANA"` / `"ANTES"` separators match the
  phone; the page reopens on the last tab
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-8 — The whole phone from the PC, with no tap on the phone

- **Status:** passed
- **Related implementation:** `MAG-RUST-3`, recorded in
  [the MAG-RUST-3 evidence](../docs/evidence/2026-12-17-mag-rust-3.md)
- **Requires:** the deployed daemon and `magnetita`, the S25U with wireless
  debugging on and paired with this PC (`adb devices` lists it), scrcpy 5.1
  installed
- **Procedure:** press `"Pantalla completa"` on the device card; touch, drag
  and type in the mirror window; press Back, Home and Recents; close the
  window. Then turn wireless debugging off mid-mirror, and on again, and
  press `"Pantalla completa"` once more
- **Pass condition:** the window shows the phone with nothing to accept on
  the phone; touches, drags, keys and the three buttons act on the phone;
  closing the window ends the capture; with adb lost the window says the
  stream ended, and the next press mirrors again
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)
  grep 'adb:'`

## VAL-MAG-RUST-9 — One app from the PC on a separate display

- **Status:** passed
- **Related implementation:** `MAG-RUST-3`, recorded in
  [the MAG-RUST-3 evidence](../docs/evidence/2026-12-17-mag-rust-3.md)
- **Requires:** as `VAL-MAG-RUST-8`
- **Procedure:** `"Una app"` → `"Elegir en el PC"`; search an app, pick it
  and press `"Reflejar"`; use it with the mouse and keyboard; use the phone
  itself meanwhile. Also press `"Cancelar"` while the list is loading
- **Pass condition:** the list shows the phone's launchable apps; the app
  opens in the window, not on the phone's screen, which stays free; input
  reaches the app; an app that refuses a second display shows the error
  line; Cancel closes the dialog at once
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-10 — One app chosen on the phone

- **Status:** passed
- **Related implementation:** `MAG-RUST-3`, recorded in
  [the MAG-RUST-3 evidence](../docs/evidence/2026-12-17-mag-rust-3.md)
- **Requires:** the deployed daemon and `magnetita`, the S25U connected with
  Magnetita's accessibility service on
- **Procedure:** `"Una app"`, then its second entry (choose on the phone); on the phone choose
  `"Una app"` in Android's prompt and pick an app; touch it from the window
- **Pass condition:** the window shows only that app; touches reach it
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-11 — The window says when the phone refuses touches

- **Status:** passed
- **Related implementation:** `MAG-RUST-3`, recorded in
  [the MAG-RUST-3 evidence](../docs/evidence/2026-12-17-mag-rust-3.md)
- **Requires:** the landed APK installed by the author, the deployed daemon
  and `magnetita`, Magnetita's accessibility service off on the S25U,
  wireless debugging off
- **Procedure:** press `"Pantalla completa"`, accept on the phone, and touch
  the mirror window
- **Pass condition:** the window shows the input-off line
  (`copy::mirror::INPUT_OFF` in `magnetita/src/copy.rs`) after the first touch; turning the
  service on and starting again clears it
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-6 — The daemon's `--mirror` launch opens the Rust mirror

- **Status:** passed
- **Related implementation:** `MAG-RUST-2`, recorded in
  [the MAG-RUST-2 evidence](../docs/evidence/2026-12-17-mag-rust-2.md)
- **Requires:** the landed `magnetita` deployed, the deployed daemon, the
  S25U with the link mirror allowed, no Magnetita window open
- **Procedure:** start the mirror from the shell's phone piece; read
  `readlink /proc/$(pgrep -nx magnetita)/exe` and
  `journalctl --user -u magnetitad | grep 'mirror'`; close the mirror window.
  Then open Magnetita and press `"Reflejar la pantalla"`; close the main
  window while the mirror streams, then close the mirror
- **Pass condition:** one window titled `"Espejo · NAME"` in the Rust look
  shows the phone in both runs; closing it stops the capture; in the second
  run the mirror stays after the main window closes, and the process ends
  with the mirror
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-1 — Devices, call, media and pairing in the Rust window

- **Status:** passed
- **Related implementation:** `MAG-RUST-1`, recorded in
  [the MAG-RUST-1 evidence](../docs/evidence/2026-12-17-mag-rust-1.md)
- **Requires:** the landed `magnetita` deployed, the deployed daemon, the S25U connected
- **Procedure:** open Dispositivos; ring the phone from it, answer and hang
  up a call, pause and skip the media, open the phone's files; forget the
  phone and pair it again with the QR and the code
- **Pass condition:** the card shows the phone's name, battery ring and
  `"Conectado"`; every button acts on the phone; the call banner and the
  media row follow the phone within a second; pairing ends with the card
  back
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)
  did nothing

## VAL-MAG-RUST-2 — Messages in the Rust window

- **Status:** passed
- **Related implementation:** `MAG-RUST-1`, recorded in
  [the MAG-RUST-1 evidence](../docs/evidence/2026-12-17-mag-rust-1.md)
- **Requires:** the landed `magnetita` deployed, the deployed daemon, the S25U connected with
  conversations
- **Procedure:** open Mensajes; read a conversation; send a reply; receive
  one while the window is open
- **Pass condition:** the conversations match the phone's, the reply arrives
  on the phone, a new message appears without reopening
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-3 — Settings in the Rust window

- **Status:** passed
- **Related implementation:** `MAG-RUST-1`, recorded in
  [the MAG-RUST-1 evidence](../docs/evidence/2026-12-17-mag-rust-1.md)
- **Requires:** the landed `magnetita` deployed, the deployed daemon
- **Procedure:** open Ajustes; switch a plugin off and on; add a command
  with a name, a program and arguments, then remove it
- **Pass condition:** each switch holds after closing and reopening the
  window; the command lists with its program line and is gone after removal
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-4 — Send and drop from the Rust window

- **Status:** passed
- **Related implementation:** `MAG-RUST-1`, recorded in
  [the MAG-RUST-1 evidence](../docs/evidence/2026-12-17-mag-rust-1.md)
- **Requires:** the landed `magnetita` deployed, the deployed daemon, the S25U connected, Siderita
- **Procedure:** run `magnetita --send FILE` with two files, one with a
  non-ASCII name; drop files from Siderita on the card; drop again while the
  first send is running
- **Pass condition:** the chooser names the phone, the files arrive
  byte-exact, a URI that names no local file is counted in the notice, the
  second drop is refused with the send-in-progress notice
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-5 — The Rust mirror and `--mirror` for 30 minutes

- **Status:** passed
- **Related implementation:** `MAG-RUST-1`, recorded in
  [the MAG-RUST-1 evidence](../docs/evidence/2026-12-17-mag-rust-1.md)
- **Requires:** the landed `magnetita` deployed, the deployed daemon, the S25U with the link
  mirror allowed
- **Procedure:** start the mirror from the Rust window's `"Reflejar la
  pantalla"`, then run `magnetita --mirror`; tap, drag, scroll, press
  the right and middle buttons and F1–F3; turn the phone; leave it 30
  minutes; close the window
- **Pass condition:** one window titled `"Espejo · NAME"` shows the phone at
  its shape and follows a turn; input lands as in `VAL-MAG-14`; after 30
  minutes the process's RSS stays within 8 MiB of its first minute's; closing the window stops the mirror and ends the process
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-DROP — Files dropped from Siderita onto a phone

- **Status:** pending
- **Related implementation:** `CONV-1-E`, recorded in
  [the suite evidence](../docs/evidence/2026-10-09-drag-and-drop.md)
- **Requires:** the deployed Magnetita and Siderita on the real session, one
  phone connected
- **Procedure:** drag a file from Siderita onto the phone's card; then two
  files onto the page below the card; then a folder
- **Pass condition:** the card (or the window) shows an accent rim while
  dragging; «Enviando…» shows and the files arrive on the phone; the folder
  is refused with «No se pudo enviar: …» and nothing is sent
- **Result:** not run by hand
- **Evidence:** any file that did not arrive, or arrived under another name

## VAL-MAG-17 — Liveness, released input and the accessible conversation row

- **Status:** pending
- **Related implementation:** `MAG-D1-E` (P-12), recorded in
  [the runtime hardening evidence](docs/evidence/2026-09-26-runtime-hardening.md)
- **Requires:** the landed daemon and application deployed, the S25U with
  the own application, Siderita, Orca or another AT-SPI reader, a terminal
- **Procedure:** hold Ctrl on the phone's keyboard screen and a drag on its
  trackpad, then turn the phone's Wi-Fi off; start the mirror with the
  Magnetita window closed and leave it streaming a minute, then open the
  window; drag quickly across the mirror window; with the phone connected,
  press Forget in the application and, while it runs, use Siderita's phone
  entry; with the phone's folder mounted, run `systemctl --user stop
  magnetitad` and list `$XDG_RUNTIME_DIR/magnetita`; on the Messages page,
  reach a conversation with Tab and open it with Enter, and listen to what
  the reader says for a row with unread messages; watch the phone's battery
  over a day linked and idle
- **Pass condition:** no key or button stays pressed on the desktop after
  the phone drops; the daemon's memory stays flat while nobody reads the
  mirror, and the window shows the phone within a key frame of opening; the
  mirrored phone follows the drag without lag building up; Siderita answers
  during the Forget, which completes within two seconds; the stop leaves no
  mountpoint behind; Tab reaches the row, Enter opens it, and the reader
  names the contact, the last message and the unread count; the idle
  phone's battery drain is no worse than before
- **Result:** not run
- **Evidence:** none yet

## VAL-MAG-16 — Wire admission, private state and bounds on the real session

- **Status:** pending
- **Related implementation:** `MAG-D1-D` (P-11), recorded in
  [the wire admission evidence](docs/evidence/2026-09-26-wire-admission.md)
- **Requires:** the landed daemon and application deployed, the S25U with
  the own application (and `AND-6-D` for the delete check), a second device
  on the LAN, a notification server that announces `body-markup` (any other
  than the suite's own), Siderita
- **Procedure:** arm pairing in the application; while the QR shows, let a
  second device connect to UDP 1760 and leave (or send a wrong proof), then
  scan the QR with the phone; after pairing, run `stat -c '%a %n'` on
  `~/.config/magnetita` and every file in it; list
  `$XDG_RUNTIME_DIR/magnetita` while the phone shares its folder and while
  the mirror streams; in Siderita, delete a phone folder that holds files,
  and `rmdir` it from a terminal; under the markup server, receive an SMS or
  notification whose text contains `<b>` and `&`; restart `magnetitad` while
  the phone is connected and time the reconnection
- **Pass condition:** the phone pairs on the first scan despite the other
  device; the directory is `700` and every file in it `600`; the mount and
  the `mirror-*.video` FIFOs are under `$XDG_RUNTIME_DIR/magnetita` (`700`)
  and nothing Magnetita's is under `/tmp`; the folder and its files survive
  and `rmdir` answers "Directory not empty"; the notification shows the
  literal `<b>` and `&`; the phone reconnects within seconds
- **Result:** not run
- **Evidence:** none yet

## VAL-MAG-15 — The phone's files in Siderita over the own wire

- **Status:** passed
- **Related implementation:** `MAG-P7` / `AND-5`
- **Requires:** the deployed daemon, the release build on the S25U, a
  folder chosen in the application's "Archivos" row, the phone connected
- **Procedure:** open Siderita; open the phone in the sidebar; browse into
  a folder with photos; copy one to the desktop; copy a file from the
  desktop into the phone's folder; rename it; delete it
- **Pass condition:** the phone appears without `sshfs` or KDE Connect,
  the folders and files are the shared tree's, both copies arrive whole,
  and the rename and the deletion show on the phone
- **Result:** the author browses the phone from Siderita daily since
  2026-09-10 through the FUSE mount, whole-phone root; recorded on
  2026-09-13 when the author closed the program
- **Evidence:** [the closing record](docs/evidence/2026-09-13-program-closed.md); the daemon's `storage` log lines and the files themselves

## VAL-MAG-14 — The mirror over the link after a phone reboot

- **Status:** passed
- **Note:** the window controls the phone since 2026-09-10 (pointer,
  wheel, keys, right button Back, middle button Home, F1/F2/F3)
- **Related implementation:** `MAG-P6` / `AND-4`
- **Requires:** the deployed daemon, the release build on the S25U with
  "Control de pantalla" allowed in the accessibility settings, the phone
  connected over the own wire, no `adb`
- **Procedure:** reboot the phone and wait for the link; press Mirror on
  the desktop app; allow the capture on the phone (the notification when
  the application is not in front); tap and drag on the desktop's window;
  press Back on the window; press Stop
- **Pass condition:** the phone's screen appears in the daemon's window
  within a few seconds with no `adb` and no developer setting, the taps and
  drags land on the phone, Back navigates, and Stop closes the window and
  ends the capture on the phone
- **Result:** the author uses the link mirror since 2026-09-12: the
  window opens from the shell's plugin with no `adb`, follows the phone's
  turns, controls it and turns its screen off; declared working on
  2026-09-13 ("listo ya funciona"), the reboot observed through the days
  of use
- **Evidence:** [the closing record](docs/evidence/2026-09-13-program-closed.md); the daemon's `mirror` log lines, the window, the phone's
  capture notification

## VAL-MAG-13 — The phone as trackpad, keyboard and command deck

- **Status:** deferred
- **Related implementation:** `MAG-P5` / `AND-3`
- **Requires:** the deployed daemon, the release build on the S25U, the
  phone connected, a command registered in the desktop app's settings
- **Procedure:** open the control screen on the phone; drag,
  tap, drag with two fingers, hold; type a sentence in the field and
  press the key row; run the registered command
- **Pass condition:** the desktop's pointer follows the finger, clicks
  and scrolls land, the sentence appears where the desktop's focus is,
  and the command runs
- **Result:** not exercised by the author; the program closed on
  2026-09-13 with the mirror window as the control the author uses
- **Evidence:** the daemon's log lines and the desktop itself

## VAL-MAG-12 — The daily set on the own wire

- **Status:** passed
- **Related implementation:** `MAG-P4` / `AND-2`
- **Requires:** the deployed daemon, the release build of
  `magnetita-android` on the S25U, the phone paired over the own wire
- **Procedure:** copy a line on the desktop and paste on the phone; open
  the phone application, copy a line there and paste on the desktop; with
  the application closed, copy a line and tap the "Enviar portapapeles"
  quick-settings tile; share a text from another application to Magnetita
- **Pass condition:** each text arrives on the other side once, the tile
  and the share work without opening the application, and nothing is
  sent back and forth by itself
- **Result:** the author's daily use since 2026-09-10 over the own wire:
  clipboard, notifications, files, media, contacts, SMS and calls, with
  the KDE Connect wire removed on the same day; recorded on 2026-09-13
- **Evidence:** [the closing record](docs/evidence/2026-09-13-program-closed.md); the daemon's UI log lines and the phone's clipboard row

## VAL-MAG-11 — The own application pairs the S25U and holds a session

- **Status:** passed
- **Related implementation:** `MAG-P3` / `AND-1`
- **Requires:** the deployed daemon with the own wire, the `magnetita-android`
  debug build installed on the S25U by hand
- **Procedure:** open the desktop app, start a pairing, scan the QR with the
  phone application; then switch the screen off, switch apps, and toggle the
  phone's Wi-Fi off and on
- **Pass condition:** the phone appears in the desktop app as paired with its
  battery; the session survives screen off and the app switch, and returns
  after the Wi-Fi toggle without touching the phone
- **Result:** the S25U paired by scanning the desktop's QR on 2026-09-09
  and has held its session since, reconnecting on its own; recorded on
  2026-09-13
- **Evidence:** [the closing record](docs/evidence/2026-09-13-program-closed.md); the desktop app's device card and the daemon's log lines

## VAL-MAG-10 — One highlight per row, glyphs for forget and pair

- **Status:** pending
- **Related implementation:** `FEEDBACK-1-MAG` (1.2.2), recorded in
  [the suite evidence](../docs/evidence/2026-09-03-apps-feedback-and-icon-first.md)
- **Requires:** the deployed Magnetita and daemon, the paired phone
- **Procedure:** on the settings page move the pointer along a plugin row
  onto its switch and back; press the switch; on the device card hover the
  forget glyph and read its name; type five and then six digits into the pair
  field and watch the link glyph; toggle the mirror settings
- **Pass condition:** only one fill lights at a time on the row; the switch
  shows the daemon's state and nothing optimistic; the forget glyph reads as
  destructive; the link glyph enables only at six digits; the settings glyph
  reads Selected while open
- **Result:** not run by hand
- **Evidence:** any row that lights twice, or any glyph whose meaning was not
  clear

## VAL-MAG-01 — Hardened pairing from both initiators

- **Status:** pending
- **Related implementation:** post-1.0 pairing-v8 hardening
- **Requires:** verified app/daemon artifacts, a disposable forgotten pairing
  and the stock KDE Connect Android client
- **Procedure:** pair once from the phone and once from the desktop; compare the
  temporary code, accept/reject, restart both sides and reconnect as trusted
- **Pass condition:** both sides show the same code only during the exchange,
  it clears on resolution, rejection leaves no trust and reconnect uses the
  stable pin without inventing a new code
- **Result:** not run after the hardening
- **Evidence:** dates, initiator, displayed codes redacted to equality only and
  relevant connection-log events

## VAL-MAG-02 — Revocation during file and artwork payloads

- **Status:** pending
- **Related implementation:** durable `Forget` publication barrier
- **Requires:** paired phone and payloads long enough to overlap revocation
- **Procedure:** start one incoming file transfer and one artwork transfer, use
  `Forget` before each completes and inspect destination/runtime state
- **Pass condition:** neither completed result publishes after revocation,
  partial data is removed and reconnect requires a fresh pairing
- **Result:** not run on real payloads after the hardening
- **Evidence:** payload sizes, timing, resulting paths and log events

## VAL-MAG-03 — Ping in both directions

- **Status:** pending
- **Related implementation:** CP0 trusted channel
- **Requires:** connected trusted phone
- **Procedure:** send a ping from Magnetita and then from the phone
- **Pass condition:** the phone presents the desktop ping and Magnetita records
  the phone-originated ping exactly once
- **Result:** only the send path was previously observed
- **Evidence:** dated phone/app observations and event log

## VAL-MAG-04 — Corrected media and responsive app UI

- **Status:** pending
- **Related implementation:** MPRIS/action/progress/artwork hardening
- **Requires:** real phone media session, Magnetita window and a desktop player
- **Procedure:** for 60 seconds exercise live/finite progress, capability
  buttons, artwork failure/retry, transport both directions and ten burst
  device/settings refreshes while recording Qt event-loop gaps
- **Pass condition:** controls match capabilities, progress is truthful, retry
  recovers, actions stay ordered and no recorded Qt event-loop gap exceeds
  100 ms
- **Result:** not run after the corrected paths
- **Evidence:** media source, visible states, response timing and logs

## VAL-MAG-05 — Always-on mount resource cost

- **Status:** deferred
- **Related implementation:** CP2 mount lifecycle
- **Requires:** connected/mounted phone, stable idle session and accepted
  numeric ceilings for daemon/app PSS, descriptors and wakeups
- **Procedure:** record daemon/app PSS, descriptors, wakeups and mount activity
  over a declared idle interval, then disconnect/reconnect once
- **Pass condition:** every sample stays at or below its predeclared ceiling,
  no metric grows monotonically across the interval, disconnect unmounts,
  reconnect remounts once and no stale device path remains
- **Result:** deferred until numeric resource ceilings are accepted
- **Evidence:** commands, interval, samples and mount paths

## VAL-MAG-06 — The hardened boundaries against the real phone

- **Status:** pending
- **Related implementation:** `MAG-S1-A`, `MAG-S1-C`, `MAG-S1-E`
- **Requires:** the corrected daemon deployed, the author's real phone with the
  stock KDE Connect Android client, and the usual LAN
- **Procedure:** connect from both initiators; confirm the phone still pairs,
  reconnects as trusted, mounts its storage and shows its volumes; raise,
  update and cancel a phone notification; set a phone device name containing
  `<b>bold</b>` and a media title containing markup and read every Magnetita
  surface that shows them; then inspect `privateKey.pem`'s mode on disk
- **Pass condition:** pairing, reconnection and the mount all still work with
  no visible change; notifications still replace and withdraw correctly; the
  markup is drawn literally on every surface rather than rendered; the key is
  `0600` and its directory `0700`
- **Result:** not run — the corrections were made without a production build,
  so the installed daemon is still the uncorrected one
- **Evidence:** dates, the phone's announced protocol version, the log lines
  around the handshake, a screenshot of each surface showing the literal
  markup, and the `stat` output for the key

## VAL-MAG-07 — Bounded clipboard and mount under a real compositor

- **Status:** pending
- **Related implementation:** `MAG-S1-D`
- **Requires:** the corrected daemon deployed, a live Wayland session with
  `wl-copy`/`wl-paste`, and a paired phone with storage permission granted
- **Procedure:** copy text on the phone and confirm it lands on the desktop
  selection and survives — the desktop clipboard must still hold it a minute
  later, with the backgrounded `wl-copy` alive; mount and unmount the phone's
  storage several times; then disconnect the phone mid-mount
- **Pass condition:** the clipboard value persists (the process-group teardown
  must not kill `wl-copy`'s background child), the mount appears and is
  browsable, unmount leaves no stale path, and no operation freezes the link
- **Result:** not run — this is the correction most exposed to a difference
  between `sh` in a unit test and the real tools, and it has not been observed
- **Evidence:** `pgrep -a wl-copy` after a copy, `findmnt` around each mount,
  and the daemon log for the interval

## VAL-MAG-08 — One-button mirror against the real S25U

- **Status:** pending
- **Related implementation:** `MAG-R1`
- **Requires:** the mirror-capable daemon deployed, the phone and desktop on the
  same LAN, and Wireless debugging enabled on the phone
- **Procedure:** with the phone never before paired for wireless debugging on
  this host, press Mirror and complete the one pairing step the app offers;
  confirm scrcpy opens. Then turn Wireless debugging off and on, which gives the
  phone a new random port, and press Mirror again without touching anything
  else. Suspend and resume the desktop and repeat. Finally, start an unrelated
  `scrcpy` by hand, stop the mirror from the app, and confirm the unrelated
  window survives
- **Pass condition:** the first mirror needs no terminal, no address and no
  port; every later mirror needs no input at all; the app explains rather than
  hangs when Wireless debugging is off; and stopping the mirror never kills a
  scrcpy this daemon did not start
- **Result:** partially observed on 2026-08-19, by hand rather than through the
  app. With Wireless debugging on, the S25U advertised at `10.0.0.190:39799`;
  `adb connect` failed on trust alone while the port accepted TCP, so the phone
  was paired from its discovered pairing port `41059` with only the six digits
  read off the screen, after which connect reached `device` state and scrcpy
  came up on the daemon's exact argument vector. The phone's address was not
  the one `~/Scripts/cpy.sh` hardcodes, so the old script would have declared it
  unreachable. Recorded in
  [mirror discovery evidence](docs/evidence/2026-08-19-mirror-discovery.md).
  The daemon was then deployed and driven over the bus: it discovered the phone
  unprompted and reached `mirroring` with a scrcpy of its own. Toggling Wireless
  debugging **failed** the reconnection clause — the port moved to `45461` and
  `adb` followed, but the mirror stayed dark, because scrcpy exits before the
  mDNS record lapses and that exit was being read as the author closing the
  window. Corrected and unit-covered; the corrected daemon is not yet deployed,
  so the toggle has not been re-run. The control has still not been pressed in
  the app itself
- **Evidence:** `avahi-browse -rtp _adb-tls-connect._tcp` before and after the
  toggle to record that the port changed, `adb devices -l`, and the daemon log

## VAL-MAG-09 — The mirror with nothing advertised

- **Status:** pending
- **Related implementation:** `MAG-R2`
- **Requires:** the corrected daemon deployed (it is not yet — see the
  [evidence limits](docs/evidence/2026-08-19-mirror-without-discovery.md)), and
  a phone that has mirrored at least once so the fixed port is pinned
- **Procedure:** mirror once so the port is pinned and
  `~/.config/magnetita/mirror-endpoint` is written. Then turn Wireless
  debugging off on the phone, wait two minutes so any cached mDNS record has
  expired, and press Mirror. Then reboot the *phone*, and press Mirror again
- **Pass condition:** with debugging off and the cache expired the mirror
  opens with no input at all. After a phone reboot it does **not** — the fixed
  port does not survive that, and the app must say so plainly rather than hang,
  leaving one manual enable
- **Result:** not run. The stale-advertisement fallback was observed failing and
  then corrected in tests, but the corrected daemon is not deployed, and the
  post-reboot case has never been exercised
- **Evidence:** `avahi-browse -rpt _adb-tls-connect._tcp` to confirm the cache
  really expired before pressing, `cat ~/.config/magnetita/mirror-endpoint`, and
  `journalctl --user -u magnetitad | grep mirror`

## VAL-MAG-RUST-12 — Devices page and media card on the real phone

- **Status:** passed
- **Related implementation:** `MAG-RUST-4`, recorded in
  [the MAG-RUST-4 evidence](../docs/evidence/2026-12-17-mag-rust-4.md)
- **Requires:** the deployed daemon and `magnetita`, the landed APK installed by the author, the S25U connected and playing music
- **Procedure:** open Dispositivos; look at the side list's foot, the device card and the media card; press play/pause, next and previous; open the mirror options
- **Pass condition:** the card shows the phone's own name and `"Wi-Fi · <ip>"`, never a path; the foot sits inside the window with the phone's name; the cover fills the media card, the title slides after 2 s, the equalizer moves while playing and stops on pause; the buttons drive the phone; the options panel shows the sound segment, the screen-off switch and the wireless mirror row with its pair button, no text cut
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-13 — QR pairing from the app, then the whole phone with no tap

- **Status:** passed
- **Related implementation:** `MAG-RUST-4`, recorded in
  [the MAG-RUST-4 evidence](../docs/evidence/2026-12-17-mag-rust-4.md)
- **Requires:** the deployed daemon and `magnetita`, the S25U on the same Wi-Fi with wireless debugging on and never paired with this PC
- **Procedure:** Dispositivos, the adb row's pair button, the QR tab; on the phone, Wireless debugging, pair with a QR code, and scan; wait for done; press the whole-phone mirror button and touch the mirror
- **Pass condition:** the dialog goes waiting, found, done; the adb row no longer says unpaired; the mirror starts with no tap on the phone and touches reach it; a dialog closed mid-wait and opened again shows a new QR
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-14 — Code pairing

- **Status:** passed
- **Related implementation:** `MAG-RUST-4`, recorded in
  [the MAG-RUST-4 evidence](../docs/evidence/2026-12-17-mag-rust-4.md)
- **Requires:** as VAL-MAG-RUST-13, the phone unpaired again
- **Procedure:** the code tab; on the phone, Wireless debugging, pair with a pairing code; type the six digits
- **Pass condition:** the dialog reaches done and the adb row shows the phone paired; a wrong code shows the error state
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-15 — Mensajes tabs with real SMS

- **Status:** passed
- **Related implementation:** `MAG-RUST-4`, recorded in
  [the MAG-RUST-4 evidence](../docs/evidence/2026-12-17-mag-rust-4.md)
- **Requires:** the deployed daemon and `magnetita`, the landed APK, the S25U with contacts and recent verification texts
- **Procedure:** open Mensajes; look at the contacts, codes and others tabs; press the copy button on a code and paste it elsewhere; search a name
- **Pass condition:** contacts show their name and photo; business texts from 10-digit numbers are not under contacts; codes show large with a copy button that pastes the digits only; no row has an empty title; numbers read formatted
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-16 — Call history and dialling from the PC

- **Status:** passed
- **Related implementation:** `MAG-RUST-4`, recorded in
  [the MAG-RUST-4 evidence](../docs/evidence/2026-12-17-mag-rust-4.md)
- **Requires:** the deployed daemon and `magnetita`, the landed APK with `CALL_PHONE` granted, the S25U with a recent missed call
- **Procedure:** open Llamadas; call a contact from a row's call button and a typed number from the dial button; hang up from the dialling card
- **Pass condition:** the history matches the phone's, missed calls in red, the side count clears when the page opens; the phone dials and the audio stays on the phone; a refused dial shows its reason and keeps the number
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-17 — Scroll inertia and hover in Magnetita and one other app

- **Status:** passed
- **Related implementation:** `MAG-RUST-4`, recorded in
  [the MAG-RUST-4 evidence](../docs/evidence/2026-12-17-mag-rust-4.md)
- **Requires:** the deployed `magnetita` and another Rust app (Hematita or Cuprita)
- **Procedure:** scroll a long list with the wheel notch by notch and fast; flick the touchpad and lift; leave the pointer still while a list scrolls under it; turn reduced motion on and repeat
- **Pass condition:** notches glide and add up; a flick coasts and slows to a stop at the ends; the hover follows the row under the still pointer; with reduced motion lists jump with no glide
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## VAL-MAG-RUST-18 — The adb mirror's picture, app icons, accelerated scroll and dialogs that close outside

- **Status:** passed
- **Related implementation:** `MAG-RUST-5`, recorded in
  [the MAG-RUST-5 evidence](../docs/evidence/2026-12-17-mag-rust-5.md), and
  `MAG-RUST-6`, in [its evidence](../docs/evidence/2026-12-17-mag-rust-6.md)
- **Requires:** the deployed daemon and `magnetita`, the landed APK, the S25U with adb authorized, `scrcpy` installed
- **Procedure:** mirror the whole screen and then one app over adb and use touches and keys; open the app picker at the default and the minimum window width and let the icons arrive; scroll a long list with the wheel notch by notch and in bursts, and flick the touchpad; open Mensajes, open a thread, search, and scroll; open a dialog in Magnetita and in Hematita and click outside its card; with the `screenOff` option on, mirror the whole screen and then one app over adb, and toggle the option while each mirror runs
- **Pass condition:** the adb mirror shows the phone's picture and takes input; the picker grid fills the dialog with no gap on the right, long names end in an ellipsis, and the phone's icons replace the initials; a burst of notches goes further each notch up to four steps and a pause starts over; the title, tabs and search stay fixed while only the list scrolls; a click that begins and ends outside the card closes the dialog and one that ends inside does not; with the option on the phone's panel goes dark when either adb mirror starts while the picture keeps streaming, turning the option off lights it at once, turning it on darkens it, and stopping the mirror leaves the panel lit
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](docs/evidence/2026-12-17-rust-validated.md)

## Closed historical observations

`VAL-MAG-1.0` is preserved in the
[migration evidence](../docs/evidence/2026-08-03-migrated-author-observations.md).

## VAL-MAG-FIT-1 — Magnetita fits the new window sizes

- **Status:** pending
- **Related implementation:** `FIT-1`
- **Requires:** none
- **Procedure:** open Magnetita with the service stopped, then running; resize from 900 to 2560 px; open Devices and Settings
- **Pass condition:** the side list is a full-height card; the bar's status line says the service-unavailable text when it is down and no pill sits at the bottom left; the unavailable page is the centred welcome block; Devices and Settings use one or two columns; type follows the window ladder (body 14, title 20) and nothing is cut at text scale larger
- **Result:** not run by hand
- **Evidence:** a screenshot of anything that looks cramped, cut or off, with the window size

## VAL-MAG-FAST-1 — Large copies with the phone

- **Status:** pending
- **Related implementation:** `MAG-FAST-1`, [evidence](../docs/evidence/2026-12-28-mag-fast-1.md)
- **Requires:** the deployed daemon, the landed APK, whole-phone sharing, PC and phone on the same access point
- **Procedure:** copy a 200 MiB file from the phone's mount to the PC and then a 200 MiB file from the PC to the phone, timing both; compare each copy with `cmp`
- **Pass condition:** each direction runs at 5 MB/s or more and both copies are identical
- **Result:** not run by hand
- **Evidence:** the two times and the `cmp` results

## VAL-MAG-FAST-2 — A copy with the phone's screen off

- **Status:** pending
- **Related implementation:** `MAG-FAST-1`, [evidence](../docs/evidence/2026-12-28-mag-fast-1.md)
- **Requires:** `VAL-MAG-FAST-1`'s setup
- **Procedure:** start a 200 MiB copy each way, turn the phone's screen off and wait for the end
- **Pass condition:** the copy ends whole (`cmp` agrees) or fails with an error; never a short file reported as done
- **Result:** not run by hand
- **Evidence:** what each copy reported and the `cmp` results

## VAL-MAG-FAST-3 — Cancel a large copy

- **Status:** pending
- **Related implementation:** `MAG-FAST-1`, [evidence](../docs/evidence/2026-12-28-mag-fast-1.md)
- **Requires:** `VAL-MAG-FAST-1`'s setup, Siderita
- **Procedure:** cancel a copy from the phone halfway in Siderita, then start another
- **Pass condition:** network use drops within two seconds of the cancel, and the next copy runs at full speed
- **Result:** not run by hand
- **Evidence:** what was seen
