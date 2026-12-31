# Celestina status

- **Updated:** 2026-12-27
- **Version:** the one `celestina/Cargo.toml` carries, set by each landing
- **Implementation:** CEL-1 (1.0.0) and every unit of the parity program
  CEL-2 are landed on `main`; CEL-2-M (the cutover) closed the program after
  the author switched the session over on 2026-11-24 (Noctalia is no longer
  started), and its plan was archived on 2026-11-25. One process draws a full-width bar per output with the Island
  in its centre zone and the pieces of the `bar` table; it serves the
  launcher, notifications and the tray, and performs the duties of
  `shell.json`: idle, caffeine, night light, wallpaper, OSD, media, clipboard
  history, phone, bubbles, the session lock and the polkit agent, plus the
  desktop overview and the shortcut sheet. The halted Qt/QML shell was
  removed from the tree on 2026-10-24
  ([ADR 0023](docs/decisions/0023-qt-shell-retired.md)).
- **Landed units (version each landing set):** CEL-2-E 1.1.0 (wallpaper),
  CEL-2-B 1.2.0 (energy), CEL-2-A 1.3.0 (bar and pieces), CEL-2-K 1.4.0
  (glance), CEL-2-G 1.5.0 and CEL-2-G-SYNC 1.5.1 (clipboard), CEL-2-F 1.6.0
  (connectivity), CEL-2-C 1.7.0 (OSD), CEL-2-J 1.8.0 (phone and bubbles),
  CEL-2-D 1.9.0 (media), CEL-2-H-a 1.10.0 (lock core), CEL-2-L 1.11.0 and
  CEL-2-L-CLIPPY 1.11.1 (overview and shortcuts), CEL-2-H-b 1.12.0 (lock
  backdrop and clock), CEL-2-I 1.13.0 (polkit agent), CEL-2-C-DDC 1.13.1 (the
  placed brightness piece asks the DDC worker for its detection and reads),
  CEL-2-B-GAMMA 1.13.2 (the night light paced by the compositor, and back
  after a lost connection), CEL-2-C-KEYS 1.13.3 (the Volume and Brightness
  pieces key their nodes from their own ids), CEL-2-B-CAFFEINE 1.13.4
  (caffeine inhibits idling only: its logind lock is `idle`, a suspend asked
  for by hand goes through, and switching it on withdraws an idle suspend in
  flight;
  [ADR 0025](docs/decisions/0025-caffeine-inhibits-idle-only.md)) and
  CEL-2-I-CANCEL 1.13.5 (the polkit agent's helper conversation is lazy:
  nothing connects until the password is submitted, so a cancelled prompt
  never reaches PAM and cannot count as a failed login in `pam_faillock`;
  the amendment of
  [ADR 0021](docs/decisions/0021-polkit-agent.md)). Each
  unit's evidence is linked from
  [the plan's ledger](docs/plans/archive/2026-10-16-cel-2-parity.md).
- **Application scopes (CEL-I-070):** the launcher starts an application as
  `setsid -f systemd-run --user --scope --collect --quiet --slice=app.slice
  --unit=app-<id>-<n>.scope -- <program>`, so Calisto names it by the scope;
  without `systemd-run` it starts as before. The shell's own tools, the
  connectivity editors and `xdg-open` keep plain `setsid -f`. Not seen in a
  session yet (VAL-CEL-I-070).
- **CEL-2-M (landed as 1.14.0):** the cutover's code:
  every shipped duty defaults to on, with `lock` and `polkit` off
  (CEL-2-M-LOCK-POLKIT, below, turns those two on); the clipboard reads an
  unknown value as off; a `shell.json`
  that cannot be read starts the shell with every duty off; the `bar` duty and
  the capsule-only surface are gone, the bar is always drawn
  ([ADR 0024](docs/decisions/0024-cutover-defaults.md)); the smoke runs the
  cutover configuration in a nest and every script that writes a `shell.json`
  names every duty; `scripts/cutover-config-probe.sh` checks a copy of the
  niri configuration. Reviewed twice by a model other than the implementer.
  With these defaults and CEL-2-C-DDC, a
  start that chooses nothing has the OSD duty on and the `brightness` piece
  placed, so it runs one `ddcutil` detection and one read per monitor;
  `scripts/dev-session.sh` therefore starts every nest with
  `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0` (the second keeps the nested
  shell off the host's backlight) and `CELESTINA_GREETER_BACKDROP=0` (the
  third keeps it from writing the real greeter backdrop) unless the caller
  set that variable. The
  night-light duty is on by default and holds no gamma until
  `energy.night_light` is switched on.
  [The handover note](docs/handover.md) holds the switch-over and the way
  back.
- **CEL-2-M-LOCK-POLKIT (landed as 1.15.0):** `lock` and
  `polkit` default to on, both in one unit, after the author reported
  `VAL-CEL2-LOCK-PAM`, `-LIVE`, `-RECOVERY`, `-SUSPEND` and
  `VAL-CEL2-POLKIT-LIVE` as passed on 1.13.5 on 2026-11-24. Both fail closed:
  a value that is neither `"on"` nor `"off"` reads as off. An explicit `"off"`
  and a protected start are unchanged. The lock's behaviour is unchanged, so
  the PAM service must be installed before the first start
  ([ADR 0026](docs/decisions/0026-lock-and-polkit-on-by-default.md)). The five
  other lock rows stay pending and do not gate the default.
- **Focus:** the session runs Celestina since the author's switch-over of
  2026-11-24 ([evidence](docs/evidence/2026-11-23-cutover.md), "The author's
  switch-over"); both default flips above have landed, and what is left is
  the rows the author has not run. The shell is at 1.15.4.
- **In progress:** the capsule sheets series, `CEL-D-002` to `CEL-D-005`,
  entries of the standing
  [CEL-TRACKS](docs/plans/active/2026-11-25-cel-tracks.md) plan, has its last
  unit, `CEL-D-005`, ready to land: a
  bar capsule grows into the menu of the piece pressed (volume, brightness,
  session, workspaces), and the centre capsule shows the time, the date and
  the weather. Landed as 1.20.0, 1.21.0 and 1.22.0; `CEL-D-005` lands next
  ([design](../docs/superpowers/specs/2026-11-25-celestina-capsule-sheets-design.md),
  [plan](../docs/superpowers/plans/2026-11-25-celestina-capsule-sheets-plan.md)).
- **Author validation:** the author ran most rows live on 1.13.0 to 1.13.5
  between 2026-11-23 and 2026-11-24 and reported them through the
  coordinating session; the cutover's evidence lists what was reported to
  pass and what was not run. No row of [VALIDATION.md](VALIDATION.md) has
  been closed in the file: its statuses are the author's to write, and no
  agent writes them. No agent has run anything in the author's session. The
  author's live use produced the five defect reports that CEL-2-C-DDC,
  CEL-2-B-GAMMA, CEL-2-C-KEYS, CEL-2-B-CAFFEINE and CEL-2-I-CANCEL fixed.
  Not run: `VAL-CEL2-CLIPBOARD-SECRET` with a password manager.
- **CEL-D-023:** the tiles of the mini mission control show a still picture of
  each window, taken once per opening and kept only while the menu is on
  screen; a tile without one keeps its icon. It needs the compositor's `U05`
  window capture and lands after `CEL-D-022`
  ([ADR 0027](docs/decisions/0027-window-capture.md),
  [evidence](docs/evidence/2026-11-29-cel-d-023-window-thumbnails.md)).
- **CEL-D-030:** the seams the window shelf is built on are in the code and
  nothing on screen changed: a tilted picture in the painter, an anchoring to
  the whole left edge, the bake of a window picture, a capture worker with two
  askers, and niri's shelf event, drop-anchor actions and tile-size memory. The
  shelf itself is `CEL-D-031`
  ([design](../docs/superpowers/specs/2026-11-29-celestina-window-shelf-design.md),
  [plan](../docs/superpowers/plans/2026-11-29-celestina-cel-d-030-plan.md),
  [evidence](docs/evidence/2026-11-29-cel-d-030-shelf-seams.md)).
- **After CEL-2-M-LOCK-POLKIT:** the lock's residual
  (a pre-exec window of microseconds before the signal mask, accepted by the
  author on 2026-10-23, ADR 0022 A5) is a unit of its own.
- **CEL-D-031:** the shelf of minimized windows replaced the corner of
  CEL-D-019; `CEL-D-049` retired it
  ([evidence](docs/evidence/2026-11-30-cel-d-031-window-shelf.md)).
- **CEL-D-032:** a tray app's menu and the hidden-apps window are as tall as
  their content, up to 8 px from the bottom of the output, and scroll only past
  that; the bar's surface takes the output's height while one of them is open.
  Validation `VAL-CEL-D-032`;
  [evidence](docs/evidence/2026-11-30-cel-d-032-tall-tray-menus.md).
- **CEL-D-034:** when an app hidden from the bar registers its tray icon, the
  chevron shows that icon for 2.8 s and goes back. Landed without a nest check
  or a review round, at the author's request. Validation `VAL-CEL-D-034`;
  [evidence](docs/evidence/2026-11-30-cel-d-034-chevron-peek.md).
- **CEL-D-035:** the media piece is a capsule of its own after the start
  capsule, with the round cover, a running title, play or pause and waves that
  move at 30 frames a second while the player plays. Validation
  `VAL-CEL-D-035`;
  [evidence](docs/evidence/2026-11-30-cel-d-035-now-bar.md).
- **CEL-D-036:** the media menu is a card that the shown player's cover fills,
  with the player's name, a running title, the transport and waves as the
  read-only progress; the Island's media page shows the same card. Not checked
  in a nest or on screen, at the author's request. Validation `VAL-CEL-D-036`;
  [evidence](docs/evidence/2026-11-30-cel-d-036-now-bar-menu.md).
- **CEL-I-032:** the capture piece `screenshot`, a camera whose menu runs the
  commands of the compositor's tools mode; since SEL-RUST-3 it stays a camera
  while Selenita records (the recording capsule shows it). It shows once
  `bar.end` names it. Not checked in a nest or on screen. Validation `VAL-CEL-I-032`;
  [evidence](docs/evidence/2026-12-01-cel-i-032-capture-menu.md).
- **CEL-I-020:** the greeter, `celestina-greeter`, a login screen for greetd
  that draws the clock, one card with a password field and the power capsules
  and sends the password only to greetd. Rehearsed in a nest against a fake
  greetd; not installed or seen on a real login. Validation
  `VAL-CEL-I-020-LIVE`, `-KEYMAP` and `-ROLLBACK`;
  [evidence](docs/evidence/2026-12-01-cel-i-020-greeter.md).
- **CEL-I-076:** `niri.service` can start the forked niri under a supervisor
  that opens the distribution's niri with a rescue profile when the fork fails
  at start, with a greeter entry and a `pacman` hook. Checked with stubs and
  transient units; not installed, and the rescue has not been seen on a TTY.
  Validation `VAL-CEL-I-076`;
  [evidence](../docs/evidence/2026-12-31-cel-i-076-session-fallback.md).
- **CEL-I-046:** the session restore keeps a snapshot of each workspace's
  windows and, at the first start in a niri session, starts the last
  session's applications again and moves their windows to their workspaces
  until 30 s after the last launch; `session.restore` turns it off, and
  nests set `CELESTINA_SESSION_RESTORE=0`. Tested with a fake IO only.
  Validation `VAL-CEL-I-046`;
  [evidence](docs/evidence/2026-12-04-cel-i-046-session-restore.md).
- **CEL-I-047:** the keyring prompt: behind the `keyring` duty, off by
  default and fail-closed, the shell owns `org.gnome.keyring.SystemPrompter`
  and draws the keyring daemon's password prompts with the polkit card's look
  ([ADR 0031](docs/decisions/0031-keyring-prompter.md); `VAL-CEL-I-047`
  pending).
- **CEL-I-071:** the portal's access dialog: behind the `access` duty, off by
  default and fail-closed, the shell owns
  `org.freedesktop.impl.portal.desktop.celestina-shell` and asks for portal
  permissions with the polkit card's look and Spanish copy of its own
  ([ADR 0032](docs/decisions/0032-portal-access-dialog.md); `VAL-CEL-I-071`
  pending; the author installs the `.portal`).
- **BT-1:** the shell answers BlueZ's and obexd's questions in the Island's
  Bluetooth sheet, receives files into the downloads folder and refuses every
  ask while locked. Tested on a private bus with a fake obexd, never with a
  phone; `VAL-BT-1` pending; [evidence](../docs/evidence/2026-12-25-bt-1.md).
- **CEL-I-072:** NetworkManager's secret agent: behind the `nm_secrets` duty,
  off by default and fail-closed, the shell asks for network, VPN and SIM
  secrets with the polkit card's look and stores none
  ([ADR 0033](docs/decisions/0033-networkmanager-secrets-are-asked-by-the-shells-agent.md);
  `VAL-CEL-I-072` pending; the author hides `nm-applet` after it).
- **CEL-D-049:** the Island shows what runs beside and below its clock (music,
  recording, incoming file, eject, call, microphone, screen share,
  notifications with progress), with the `"En vivo"` page and the `island`
  section of `shell.json`, and keeps the minimized windows as a numbered stack
  ([ADR 0034](docs/decisions/0034-kept-windows-live-in-the-island.md)). The
  left shelf and the corner's drop zone are gone. Its blur needs the fork's
  `falloff-from "edges"` and
  [a change in niri's configuration](README.md#the-kept-windows-in-niris-configuration).
  Never seen on screen; `VAL-CEL-D-049-1` to `-11` pending;
  [plan](../docs/superpowers/plans/2026-12-27-island-live-v1.md).
- **Blockers:** none.
