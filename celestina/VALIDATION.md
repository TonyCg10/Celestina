# Author validation — Celestina

This queue contains no implementation work and never blocks `ROADMAP.md`.

Statuses: `pending`, `passed`, `failed`, `deferred`, `obsolete`. The
`VAL-CEL-*` rows are the live checks of the design's §8 for the CEL-1 release;
each is run on
the binary the landing of its related unit deploys. CEL-1-H checked that all
nine `VAL-CEL-*` rows are queued and pending. The `VAL-CEL2-*` rows are queued
by the CEL-2 units, each unit adding its own (as the CEL-2 ledger states), and
are run the same way; among them CEL-2-E queues VAL-CEL2-WALLPAPER and
CEL-2-B queues VAL-CEL2-IDLE, VAL-CEL2-CAFFEINE, VAL-CEL2-NIGHTLIGHT and
VAL-CEL2-SESSION; CEL-2-K queues VAL-CEL2-SYSMON, VAL-CEL2-WEATHER,
VAL-CEL2-CALENDAR and VAL-CEL2-GLANCE-TABS; CEL-2-G queues VAL-CEL2-CLIPBOARD-LIVE,
VAL-CEL2-CLIPBOARD-SECRET, VAL-CEL2-CLIPBOARD-IMAGE and VAL-CEL2-CLIPBOARD-LOOK;
CEL-2-F queues VAL-CEL2-NETWORK, VAL-CEL2-BLUETOOTH and VAL-CEL2-POWER;
CEL-2-C queues VAL-CEL2-OSD-AUDIO, VAL-CEL2-OSD-BRIGHTNESS and
VAL-CEL2-OSD-PIECES; CEL-2-J queues VAL-CEL2-PHONE, VAL-CEL2-BUBBLES and
VAL-CEL2-BUBBLES-KEYS; CEL-2-D queues VAL-CEL2-MEDIA and VAL-CEL2-MEDIA-COVER;
CEL-2-H-a queues VAL-CEL2-LOCK-PAM, VAL-CEL2-LOCK-LIVE, VAL-CEL2-LOCK-SUSPEND,
VAL-CEL2-LOCK-HOTPLUG, VAL-CEL2-LOCK-RECOVERY, VAL-CEL2-LOCK-NOTICES and
VAL-CEL2-LOCK-COEXIST; CEL-2-H-b queues VAL-CEL2-LOCK-BACKDROP and
VAL-CEL2-LOCK-CLOCK; CEL-2-I queues VAL-CEL2-POLKIT-LIVE; CEL-I-004 queues VAL-CEL-I-004.
None has been run and none is closed by an agent.

## VAL-CEL-GLASS — Haze and blur on the Island, a banner and a popup

- **Status:** deferred
- **Related implementation:** CEL-1-B, CEL-1-F
- **Requires:** the deployed shell started by hand in the author's niri
  session with blur armed
- **Procedure:** look at the Island capsule, an open page, a banner and an
  overflow popup over a busy window and over the wallpaper. For the banner,
  stop Noctalia, then send one normal notification with
  `notify-send "Celestina" "Glass check"` so the shell claims the name, and
  look at that banner over the same windows (the banner's other urgencies are
  in VAL-CEL-BANNERS)
- **Pass condition:** each surface shows the Haze material over the
  compositor's blur of the real windows below, with no outline, no lit edge
  and no opaque plate
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-ISLAND — Capsule to page at 165 Hz without jank

- **Status:** deferred
- **Related implementation:** CEL-1-B (the growth into a page), CEL-1-D (the
  pages and their switching)
- **Requires:** the deployed shell on DP-1 at 3840x2160@165 Hz, scale 1.5,
  started by hand with `celestina --metrics` from a terminal
- **Procedure:** from CEL-1-B: click the capsule and close the page with
  Escape, a click outside and `celestina island close`, ten times each, then
  run `celestina island toggle` ten times from a key binding; stop the shell
  with `celestina quit` and read the `DP-1` line it prints (`late` and
  `comp_late` should stay 0). From CEL-1-D: open each page in turn with
  `celestina island open activity`, `celestina island open notifications` and
  `celestina island open tray`; with one open, switch to each other page by
  clicking its tab and by running `celestina island open <page>` again, and
  switch again before a slide has finished; with several windows and more than
  ten workspaces open, read the Activity page and open it on a long list
- **Pass condition:** the growth takes 350 ms on the One UI curve with no
  visible jump, no stutter and no flash of the old content. Escape closes a page
  only after it has been clicked: niri gives an `OnDemand` layer surface the
  keyboard on a click inside it, not when the page opens; a click outside
  closes it regardless. From CEL-1-D: a switch slides the incoming page
  horizontally in the direction of the tab order (Activity, Notifications,
  Tray), the page resizes to the new page's size without a jump, a switch
  during a slide continues from where the content is, and Activity grows with
  its rows up to the Island surface's height (560 logical px, less the top
  gap and the page margin) and never lists more than 24 rows
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-REST — Zero frames in rest and memory under budget

- **Status:** deferred
- **Related implementation:** CEL-1-B
- **Requires:** the deployed shell with two outputs connected
- **Procedure:** start the shell by hand with `celestina --metrics`, leave the
  session idle for five minutes with no page open, then stop it with
  `celestina quit` and read the report it prints: one line per output
  (`frames=`, `rest_frames=`) and `rss_mib=`
- **Pass condition:** `rest_frames` is at most one per output per minute (the
  clock's), and `rss_mib` stays under 100
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-POPUP — Popup grab semantics

- **Status:** obsolete
- **Related implementation:** CEL-1-D, CEL-1-G
- **Requires:** the deployed shell with a tray item that has a nested DBusMenu
- **Procedure:** from CEL-1-D: open a page and click the overflow (More) button
  in its title row; check where the menu appears; press Escape;
  reopen it and click outside it, on the page and on another window; reopen it
  and choose each row in turn (reopen the page, do-not-disturb, quit); with another program holding the notifications name (Noctalia
  running), open the menu again. From CEL-1-G: open a tray item's menu with
  its submenu (a submenu opens on a click, Enter or Right, not on hover),
  then press Escape, click outside and choose an item; in a submenu press Left
  and Escape; right-click an item, and scroll over an item's icon; on the
  Tray page with the row focused, press Enter (the item activates, as on a
  click) and the Menu key or Shift+F10 (its menu opens); with a submenu open,
  make the item change its menu (toggle a check entry from the application)
  and check that the open levels follow; make it add entries to the open
  level (an application whose menu grows with its state) and check that the
  popup grows with them and the new rows take the pointer and the keyboard;
  open a submenu an application fills
  only on demand (a GTK indicator with a lazy submenu, if one is at hand)
- **Pass condition:** the overflow menu hangs directly under the More
  button, takes the grab, closes on Escape (the page stays open), on a click
  outside (the page closes with it when the click lands outside the whole
  Island) and on a choice. The reopen row makes the page shrink to the
  capsule and grow again. The do-not-disturb row flips its switch and the
  setting survives a restart of the shell. The quit row stops the shell. While
  another program holds the notifications name the do-not-disturb row is
  dimmed, says that another program manages it, and cannot be chosen by pointer
  or keyboard. Tray menus (CEL-1-G): nested submenus close with their parent
  on Escape, on a click outside and on a choice, Left closes only the
  submenu, a grab taken by a submenu opened from a click is accepted by niri,
  a menu taller than the screen is cut (it has no scrolling yet) and a
  checked entry shows its mark; Enter on a row activates and the Menu key
  opens the menu; a republished menu updates the open levels without
  closing them; a lazily filled submenu opens once its entries arrive
- **Result:** obsolete, not run: the author closed it on 2026-12-05 because a later unit changed or removed the behaviour it checks
- **Evidence:** [CEL-I-054](docs/evidence/2026-12-05-cel-i-054-obsolete-validations.md)

## VAL-CEL-KEYBOARD — Keyboard-only operation

- **Status:** deferred
- **Related implementation:** CEL-1-D, CEL-1-E
- **Requires:** the deployed shell and the author's niri key bindings for the
  Shell1 verbs
- **Procedure:** without the pointer, open each Island page and the launcher
  by key binding, move with Tab and the arrows, activate with Enter and Space,
  close with Escape. From CEL-1-D: on an open page, Tab to the page tabs and
  switch pages with Enter or Space, Tab to the More button and open the menu with
  Enter; in the menu press Down and Up (or Tab and Shift+Tab) through the
  rows, choose with Enter and with Space, and close with Escape. The menu
  opened by keyboard starts with its first row focused, so Enter at once
  reopens the page; opened by the pointer it starts with no focused row.
  From CEL-1-E: open the launcher by key binding, type a query, move the
  selection with Down and Up (it wraps), launch with Enter, then reopen it and
  close it with Escape and with the toggle; reopen it and click outside the
  card on another window, on the Island and on an empty part of the output;
  while it is open, try to click a window behind it. Open it, paste with Ctrl+V a clipboard holding
  several lines and one holding more than 64 KiB
- **Pass condition:** every surface is reachable and operable from the
  keyboard with a visible focus ring, and the focus returns to the author's
  window on close. In the launcher the field shows a caret and no ring, the
  selected row shows its ring only after an arrow key, Escape, Enter and the
  toggle close it with the focus back on the previous window, and a click
  anywhere outside the card closes it with the focus back on the previous
  window. While it is open a window behind it cannot be clicked (the click
  only closes the launcher; this is expected), and nothing outside the card
  is dimmed or blurred: the rest of the output looks as it did before.
  A multi-line paste arrives as one line with spaces, an oversized one is cut
  and nothing hangs. In the menu the focus ring is visible on the focused row
  only after keyboard input, never from the pointer alone; the arrows skip the
  dimmed do-not-disturb row while another program holds the name; Escape
  closes the menu and leaves the page open
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-IME — IME in the launcher's field

- **Status:** deferred
- **Related implementation:** CEL-1-E
- **Requires:** the deployed shell and an input method running in the session
- **Procedure:** type a query with composed characters and a dead key in the
  launcher; compose with a candidate window and cancel it with Escape; move
  the caret with the arrows after committing and check that the candidate
  window follows the caret
- **Pass condition:** the preedit shows in place, the committed text is the
  one typed, and the ranking follows it; cancelling a composition leaves no
  text behind, the candidate window sits at the caret, and no character is
  lost while typing fast
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-SCALE — Sharp text at scale 1.5 and 1.0

- **Status:** deferred
- **Related implementation:** CEL-1-B
- **Requires:** the deployed shell on DP-1 (scale 1.5) and HDMI-A-1 (scale 1)
- **Procedure:** compare the Island's clock in the capsule and the open
  Activity page's title, buttons and workspace rows on both outputs at close
  range, at the normal text scale and again with `text_scale = "large"` in
  `~/.config/celestina/appearance.toml` (the shell follows the file live)
- **Pass condition:** text is sharp on both outputs, with tabular figures in
  the clock and no blurred or doubled glyphs
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-NOCTALIA — Beside Noctalia and without it

- **Status:** obsolete
- **Related implementation:** CEL-1-F, CEL-1-G
- **Requires:** the deployed shell; Noctalia running, then stopped
- **Procedure:** start the shell while Noctalia runs and open the
  Notifications and Tray pages; beside Noctalia the Notifications page shows
  the owner line with Noctalia's unique name and its process, and its switch
  is disabled. Stop Noctalia, restart the shell, send a notification and open
  the tray. Tray (CEL-1-G): with Noctalia stopped and
  status icon, and one that publishes only a pixmap), check that its icon is
  listed, left-click it (Activate), right-click it (its menu), scroll over it
  on both axes (an item that reacts to a horizontal scroll, if one is at
  hand: the shell sends it Qt's `angleDelta` sign, positive for a tilt to the
  left, which is unverified against a real item), quit the program and see
  the row leave; also start a libappindicator program whose icon name is
  private to it (Steam, Dropbox) and check that its pixmap is drawn; then
  start Noctalia again first and check that the shell claims nothing and the
  Tray page names the owner in Spanish, with its process name
- **Pass condition:** beside Noctalia the pages say who owns each name and
  nothing is claimed; without it the shell serves notifications and the tray;
  tray items appear, activate, open their menus and disappear with their
  program
- **Result:** obsolete, not run: the author closed it on 2026-12-05 because a later unit changed or removed the behaviour it checks
- **Evidence:** [CEL-I-054](docs/evidence/2026-12-05-cel-i-054-obsolete-validations.md)

## VAL-CEL-BANNERS — Banners, actions, hover and do-not-disturb

- **Status:** obsolete
- **Related implementation:** CEL-1-F (the banners, the history page and the
  do-not-disturb switch)
- **Requires:** the deployed shell started by hand in the author's niri
  session, Noctalia stopped so the shell owns the notifications name
- **Procedure:** send one low, one normal and one critical notification with
  `notify-send -u low`, `-u normal` and `-u critical`, and check that the low
  banner leaves after 5 s, the normal one after 10 s and the critical one
  stays. Send a notification with an action (for example
  `notify-send --action=open=Open "Celestina" "Actions"`), click its button and
  check that the action runs. Click a notice body without a default action:
  the Notifications page opens on that output. Send four notifications and
  check that the Island shows the newest as a notice with two sheets under it.
  Point at the notice and check that the expiry pauses; move the pointer away
  and check that it resumes. Dismiss one notice with its icon button. Turn on do-not-disturb from the overflow
  menu, send a normal notification and check that no banner shows, while the
  Notifications page keeps it in its history
- **Pass condition:** each step does what is described: 5 s, 10 s and a
  staying critical banner; the action button and the body click behave as
  described; four notifications show one notice and two sheets; hover pauses the expiry
  and leaving resumes it; the dismiss button closes the notice; do-not-disturb
  hides banners and keeps history
- **Result:** obsolete, not run: the author closed it on 2026-12-05 because a later unit changed or removed the behaviour it checks
- **Evidence:** [CEL-I-054](docs/evidence/2026-12-05-cel-i-054-obsolete-validations.md)

## VAL-CEL2-BAR-LIVE — The bar beside Noctalia, its blur, its popups, focus and two scales

- **Status:** deferred
- **Related implementation:** CEL-2-A (the bar surface and the piece table;
  the bar duty it shipped with is gone since CEL-2-M)
- **Requires:** the deployed shell started by hand in the author's niri
  session (since the cutover the bar is always drawn; `duties.bar` no longer exists), Noctalia still running
  with its bar hidden by `noctalia msg bar-hide`, and two outputs of different
  scale for check 5
- **Procedure:** (1) with Noctalia's bar hidden, look at the bar beside
  Noctalia's other surfaces: the Island in the centre zone, the Workspaces and
  Notifications pieces at the start, the Tray piece at the end. (2) Check the
  blur over a busy window under each capsule and over the Island while it is
  open. (3) Click each tray icon, right click it and scroll over it, and open
  its DBusMenu popup: it anchors to the icon. Check that nm-applet's and
  Blueman's icons are not on the bar and are listed on the Tray page (the
  default `tray_hidden` assumes the item `Id`s `nm-applet`, `blueman` and
  `blueman-tray`; one that shows on the bar has another `Id`). (4) Open the
  Island page and the overflow popup, click outside them, press keys in the
  launcher and move the pointer across the wide surface: clicks outside must
  close what is open and must reach the windows below, and keyboard focus
  must follow ADR 0007. (5)
  On the two outputs of different scale, check that the bar's text and icons
  are sharp on each and that its zones are placed on each output
- **Pass condition:** (1) the bar shows its three zones on the output with the
  Island centred and nothing of Noctalia's bar visible; (2) the blur region
  follows each capsule and the Island, with no blur outside them; (3) every
  tray popup opens at its icon and closes on click-outside, and nm-applet and
  Blueman are absent from the bar and present on the Tray page; (4) clicks and
  focus behave as ADR 0007 describes on the wider surface, and clicks outside
  reach the windows below; (5) text is sharp on both outputs
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-WALLPAPER — The wallpaper duty beside Noctalia's

- **Status:** deferred
- **Related implementation:** CEL-2-E (the `wallpaper` duty, off by default,
  one `celestina-wallpaper` surface per output on the Background layer)
- **Requires:** the author's niri session with the deployed shell; Noctalia
  running with its wallpaper first disabled through Noctalia's own verb, then
  enabled again for the last step; a folder with one image per output
- **Procedure:** with Noctalia's wallpaper disabled through its own verb, set
  `duties.wallpaper` to `"on"` and `wallpaper.folder` to the folder in
  `~/.config/celestina/shell.json` (the shell follows the file live). Check
  that each output shows its image. On the 4K output at scale 1.5, check the
  image is sharp, with no resample blur. Run `celestina wallpaper next DP-1`
  and check that DP-1 changes picture and the other output keeps its own.
  Change the mode with `celestina wallpaper mode fit`, then `stretch`, then
  `center`, and check each one on both outputs. Unplug and replug an output
  (hotplug) and check that it gets its image back. Restart the shell and check
  that the saved choices are restored. Then turn Noctalia's wallpaper on again
  while the duty stays on and run `celestina wallpaper retry`, and check that
  the shell refuses the output that Noctalia holds: no `celestina-wallpaper`
  surface on it, and the log names the holder. The shell checks the holder
  only when the duty turns on, when an output appears and on `wallpaper
  retry`, so without the retry a holder that arrived later is not noticed
- **Pass condition:** each output shows its own image at the chosen mode, sharp
  at scale 1.5; `next`, `mode`, hotplug and restart behave as described; after
  `celestina wallpaper retry` with Noctalia's wallpaper still on an output, the
  shell draws nothing on that output and names the holder
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-IDLE — The idle chain: screen off, and no suspend without a lock

- **Status:** deferred
- **Related implementation:** CEL-2-B (the idle worker on `ext-idle-notify`
  and the pure chain)
- **Requires:** the deployed shell started by hand in the author's niri
  session; `duties.idle` set to `"on"` in `~/.config/celestina/shell.json`
  before starting it; Noctalia's idle screen-off switched off first in its
  own idle settings, so the two never act at once; caffeine off; **no idle
  inhibitor held by another program**: the shell's idle notifications honour
  inhibitors, as the design asks, so while one is held `idle: armed` never
  fires (observed on 2026-11-23 with Claude Desktop's "Keep computer awake
  while Claude works" switched on, which holds one while a session works)
- **Procedure:** start the shell and leave keyboard and pointer untouched. The
  shell's journal line `idle: armed` appears at start. After the screen-off
  delay (20 s) every output must power off; move the mouse and check that the
  outputs wake at once. Leave the session idle past the suspend delay (240 s)
  and check that nothing suspends and the journal says the step was refused
  for want of a locker. Then set `duties.idle` back to `"off"`, wait for the
  shell to follow the file, and check that idling no longer powers the
  outputs off. Switch Noctalia's idle behaviour back on if you want it
- **Pass condition:** the outputs power off after the screen-off delay and
  wake on input; the session never suspends and the refusal is logged once
  per idle period; with the duty off the shell does nothing on idle; Noctalia
  and the shell were never both enabled
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-CAFFEINE — Caffeine as a logind inhibitor

- **Status:** deferred
- **Related implementation:** CEL-2-B (the logind worker and the caffeine
  verbs)
- **Requires:** the deployed shell started by hand in the author's niri
  session; `duties.caffeine` set to `"on"` in `~/.config/celestina/shell.json`
  before starting it; Noctalia's caffeine switched off first with
  `noctalia msg caffeine-disable`, so the two never hold it at once (the
  niri startup line `caffeine-enable` is the one this replaces)
- **Procedure:** run `celestina caffeine on` and then
  `systemd-inhibit --list`: a `Celestina` lock for `idle` in mode
  `block` must be listed, and no `Celestina` lock for `sleep` in mode
  `block` (with the lock duty on, its own `sleep` lock in mode `delay` is
  listed and is right). Run `celestina caffeine toggle` and check that the
  `idle` lock is
  gone. Turn it on again, set `duties.idle` to `"on"` and wait past the
  screen-off delay: the outputs must stay on while caffeine is held. With
  caffeine still on and the lock duty on, run `systemctl suspend` (or
  `celestina lock suspend`, or the power key) with no unsaved work: the
  machine must suspend,
  locked, because caffeine only stops what inactivity does by itself. Run
  `celestina caffeine off`, stop the shell with `celestina quit` and check
  that no `Celestina` lock remains. Verbs print nothing; the result is read
  in `systemd-inhibit --list` and in the shell's journal
- **Pass condition:** the `idle` lock exists exactly while caffeine is on;
  while it is on the idle chain is held off by the shell's own switch and
  logind's idle action by the lock, and a suspend asked for by hand goes
  through, locked first; the lock is released by the verb,
  by switching the duty off and by
  the shell stopping; `energy.caffeine` in `shell.json` follows the verb;
  with the duty off the verb does nothing to the system and says so in the
  journal
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-NIGHTLIGHT — Forced night light on the three outputs

- **Status:** deferred
- **Related implementation:** CEL-2-B (the gamma worker and the night-light
  verbs); CEL-2-B-GAMMA (the sweep paced by the compositor and the
  connection opened again after a loss)
- **Requires:** the deployed shell started by hand in the author's niri
  session; `duties.nightlight` set to `"on"` and `energy.night_light` to
  `true` in `~/.config/celestina/shell.json` before starting it; Noctalia's
  night light switched off first with `noctalia msg nightlight-disable`
  (and its startup `nightlight-force-toggle` not run), so the two never own
  the gamma at once
- **Procedure:** start the shell and look at all three outputs: each must turn
  warm (2700 K by default) with a short transition, not a jump. Run
  `celestina nightlight toggle` and check that every output returns to
  neutral; toggle again and check the warm return. Unplug or disable one
  output and plug it back, and check that it takes the colour again. Set
  `energy.night_light_kelvin` to a value in 2000..6500 and check that the
  colour follows the file. Stop the shell and check that the outputs return
  to neutral. Run the shell for this row with
  `RUST_LOG=info,celestina::energy::nightlight=debug` and, each time the
  light goes on or off, read the worker's line
  `night light: sweep played N of 18 frames, slowest confirm M ms` in the
  journal; write N and M down in the result
- **Pass condition:** the warm tint appears and goes on every output, survives
  hotplug, follows the kelvin setting, and is gone when the shell stops; if
  an output refuses the gamma control the others still change and the journal
  says `night light: not applied`. A transition the compositor paces slower
  than its 300 ms still ends on the target on every output: the tint stays,
  it does not show for an instant and go, every sweep line reports at least
  one frame played with its slowest confirm well under 1000 ms, and the
  journal does not say `the compositor did not answer a sync`. The return of
  the light after a lost connection is covered by the automated tests only:
  no step here causes a loss (a VT switch does not, niri defers the table).
  If the journal does show one while the light is wanted
  (`night light: not applied: ...`), then `night light: applied` must follow
  by itself within the backoff (1 s, doubling to 30 s), with no verb and no
  restart
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-SESSION — Session verbs through logind

- **Status:** deferred
- **Related implementation:** CEL-2-B (the logind worker and the session
  verbs)
- **Requires:** the deployed shell started by hand in the author's niri
  session; no unsaved work, since two of the verbs below would end the
  session if the lock existed; no duty needs to be on for these verbs
- **Procedure:** run `celestina session suspend` and check that the machine
  does not suspend: until the lock of a later delivery exists the shell
  refuses and the journal says `session Suspend: refused: no locker yet`.
  Do not run `session reboot` or `session power-off` as a check. For a harmless
  look at the same path, run `busctl call org.freedesktop.login1
  /org/freedesktop/login1 org.freedesktop.login1.Manager CanReboot` and
  read the answer (`yes`, `challenge` or `na`) that the shell's probe would
  also see. Run `celestina session log-out` only if you are ready to end the
  session: niri asks its own confirmation before it does
- **Pass condition:** suspend is refused with the stated reason and the
  machine stays awake; the logind probe answers; log out goes to niri's
  confirmation and not to logind; reboot and power off are never exercised
  by this row
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-SYSMON — The system monitor piece and page

- **Status:** deferred
- **Related implementation:** CEL-2-K (the `sysmon` piece and the Sistema
  page)
- **Note:** since CEL-D-021 the bar shows two icons with meters instead of
  `CPU n% · RAM m%`; read the figures in the menu's subtitle, and expect each
  group to take its own colour (see `VAL-CEL-D-021`)
- **Requires:** the author's niri session with the deployed shell; `"sysmon"`
  added to a zone of `bar` in `~/.config/celestina/shell.json`; Hematita or any
  other monitor to compare against; a way to load the CPU (a stress run)
- **Procedure:** place `sysmon`, check that `CPU n% · RAM m%` appears within a
  few seconds and agrees with the monitor to a few points. Run `celestina island
  open sysmon`, and check the CPU and memory rows (used and total), the
  temperature row when the machine has a CPU sensor, the two history graphs, and
  that the row that opens the monitor starts Hematita. Load the CPU above 80 %
  and above 90 % and check the colour changes to the elevated and then the
  critical tone. Remove `sysmon` from the file and check the piece disappears
  and the shell stops sampling (`top -H -p $(pidof celestina)`)
- **Pass condition:** the numbers agree with the monitor; the colour follows the
  thresholds; the page and its monitor row work; with the piece removed there is
  no sysmon thread and no periodic wakeup
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-WEATHER — The weather piece and the network rule

- **Status:** deferred
- **Related implementation:** CEL-2-K (the `weather` piece, the Reloj page's
  reading and ADR 0016)
- **Requires:** the author's niri session with the deployed shell; network
  access; `ss` to watch connections
- **Procedure:** start the shell with `weather` placed and no `weather` key, and
  check with `ss -tnp` and a short capture that the shell makes no connection and
  starts no `curl`; the piece draws nothing. Add `"weather": {"latitude": ...,
  "longitude": ..., "label": "..."}` to `shell.json` and check that the
  temperature and the condition appear within a minute and that the Reloj page
  shows the reading, the place and the update time. Compare the temperature with
  another source. Block the network and check that the reading disappears after
  15 minutes rather than showing a stale value. Remove the `weather` key and
  check that the piece disappears at once and no further connection is opened. Try
  an out-of-range latitude and a label over 64 characters and check that no
  request is made
- **Pass condition:** no request without a valid manual location; with one, a
  correct reading; stale readings are absent; removing the key stops requests
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-CALENDAR — The clock piece and the Reloj page

- **Status:** deferred
- **Related implementation:** CEL-2-K (the `clock` piece, the Reloj page)
- **Requires:** the author's niri session with the deployed shell; `"clock"`
  placed in a zone of `bar`
- **Procedure:** check that the short date in the bar matches today. Run
  `celestina island open clock` and check the title, the seconds clock, the
  month grid (Monday first, today highlighted, six rows), and Previous, Next and
  Today moving between months. Close the page, open it again and check that it
  shows the current month. Leave the shell running across midnight, or change
  the clock, and check that the date and the highlight move to the new day. Check
  the bar still rests at about one frame a minute with `clock` placed
- **Pass condition:** the date, the grid and the highlight are right; navigation
  works and resets on close; the day change is picked up
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-GLANCE-TABS — Five tabs on the Island page

- **Status:** obsolete
- **Related implementation:** CEL-2-K (the Sistema and Reloj tabs beside
  Activity, Notifications and Tray)
- **Requires:** the author's niri session with the deployed shell, at scale 1.5
  on the 4K output and at scale 1 on the other
- **Procedure:** open the Island and look at the tab row with the five pages. Each
  tab is about 71 px wide, so check whether "Notificaciones" is cut off or
  overflows its tab, whether the tabs are readable and hit-testable, and whether
  the overflow popup behaves
- **Pass condition:** every tab label is fully visible and every tab is easy to
  hit; otherwise record the failure and open a corrective unit
- **Result:** obsolete, not run: the author closed it on 2026-12-05 because a later unit changed or removed the behaviour it checks
- **Evidence:** [CEL-I-054](docs/evidence/2026-12-05-cel-i-054-obsolete-validations.md)

## VAL-CEL2-CLIPBOARD-LIVE — The clipboard history with real applications

- **Status:** deferred
- **Related implementation:** CEL-2-G (`duties.clipboard`, the bar piece and
  the Island page)
- **Requires:** the deployed shell started by hand in the author's niri
  session; `duties.clipboard` set to `"on"` in `~/.config/celestina/shell.json`
- **Procedure:** copy text in a browser and in a terminal, and check the
  piece and the page `celestina island open clipboard` list them newest first.
  Copy something from a real password manager and check it is not listed. Pick
  an older entry by click and by Enter, paste it in another application, and
  check the page does not gain a duplicate. Remove one entry with Delete, use
  pause and resume, and clear with its confirmation. Look at the piece (and its
  paused mark) and the page at both scales
- **Pass condition:** entries appear and paste back unchanged; the password
  manager's copy never appears; no duplicate after a re-selection; the piece
  and page look like the rest of the shell and work from the keyboard
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-CLIPBOARD-SECRET — The history file and the journal hold no secret

- **Status:** deferred
- **Related implementation:** CEL-2-G (persistence and logging rules)
- **Requires:** as above
- **Procedure:** with the duty on and a few texts copied, run
  `stat -c '%a' ~/.local/state/celestina/clipboard.json` and the same on the
  directory. Set `duties.clipboard` to `"off"` and check the file is gone. Run
  `journalctl --user -b | grep -F` for a distinctive string you copied
- **Pass condition:** file mode `600`, directory `700`; the file is absent
  with the duty off; the string appears in no journal line
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-CLIPBOARD-IMAGE — A screenshot copy round trip

- **Status:** deferred
- **Related implementation:** CEL-2-G (PNG entries, thumbnails)
- **Requires:** as above
- **Procedure:** copy a screenshot to the clipboard with the screenshot tool,
  check the page shows its thumbnail, copy something else, select the image
  entry again and paste it in an image-aware application
- **Pass condition:** the thumbnail shows; the pasted image is the original;
  no image bytes are written under `~/.local/state/celestina/`
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-CLIPBOARD-LOOK — The page's tabs, rows line and thumbnails

- **Status:** deferred
- **Related implementation:** CEL-2-G round B (tab strip, the "N more" line,
  thumbnail alpha)
- **Requires:** as above; try the text scales Compact, Normal, Large and Larger
  and a light and a dark wallpaper behind the Island
- **Note:** since CEL-D-001 the tabs show icons; their look is checked by
  `VAL-CEL-D-001`, and the tab part of this procedure no longer applies
- **Procedure:** open the Island and look at the six tabs (about 58 px each,
  at the caption size; the Notifications and Clipboard tabs show their short
  forms "Notific." and "Portap.") at each text scale; fill the history past what the page shows and check the last line says how
  many entries are left out; copy a screenshot with transparent corners and
  look at its thumbnail
- **Pass condition:** every tab label is whole at Compact and Normal and
  clipped, never overlapping its neighbour, at Large and Larger; the "N more"
  line is complete and counts right; a transparent thumbnail is acceptable on
  both (it is composited over black, a known limit)
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-NETWORK — The network piece and its page beside nm-applet

- **Status:** deferred
- **Related implementation:** CEL-2-F (the network worker over
  `cuprita-core`'s NetworkManager client, the network piece and the `network`
  page)
- **Note:** since CEL-D-021 a connected Wi-Fi's piece shows the `wifi` icon;
  compare the signal bars on the page's rows only (see `VAL-CEL-D-021`)
- **Requires:** the deployed shell started by hand in the author's niri
  session; `network` placed in `bar.end` of
  `~/.config/celestina/shell.json` (the piece has no duty of its own);
  `nm-applet` running as it does today. Noctalia's network widget may stay on:
  the shell only reads NetworkManager. Have the password of one saved network
  and one protected network that is not saved ready, but type it only into
  `nm-applet`, never into the shell
- **Procedure:** start the shell and compare the piece and the `network` page
  with `nm-applet` and `nmcli device wifi list`: the connected network, its
  signal bars, its saved or unknown state and the Wi-Fi switch must match.
  Join a saved network from the page and check that it becomes connected
  within the page's pending window and that `nm-applet` shows the same
  network. Click an unsaved or protected network and check that nothing
  opens, no password is asked by the shell, and the row says it is configured
  in `nm-applet`. Activate `Editar…` and check that `nm-connection-editor`
  opens and the shell opens nothing else. Switch the Wi-Fi switch off and on
  from the page and check that `nm-applet` follows. Check that the piece and
  the page read correctly at the real text scale and that the icons are
  legible
- **Pass condition:** the state matches `nm-applet` and `nmcli` at all times
  the page is open; a join of a saved network converges to the same state as
  `nm-applet`; an unsaved or protected network never opens a shell dialog and
  is answered with the `nm-applet` sentence; the shell never asks for or shows
  a password; `Editar…` opens `nm-connection-editor` only
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-BLUETOOTH — The Bluetooth piece and its page beside blueman

- **Status:** deferred
- **Related implementation:** CEL-2-F (the Bluetooth worker over
  `cuprita-core`'s BlueZ client, the Bluetooth piece and the `bluetooth` page)
- **Requires:** the deployed shell started by hand in the author's niri
  session; `bluetooth` placed in `bar.end` of
  `~/.config/celestina/shell.json`; a paired device within reach that the
  author is willing to connect and disconnect; `blueman` running as it does
  today. Noctalia's Bluetooth widget may stay on, and a connect from either
  side is fine as long as the two converge
- **Procedure:** start the shell and compare the piece and the `bluetooth`
  page with `bluetoothctl show` and `blueman-manager`: the adapter power, the
  paired and connected devices, their aliases and the battery of a device that
  reports one must match. Turn the adapter off and on from the page and check
  that `blueman-manager` follows. Connect the paired device from the page and
  check it becomes connected within the pending window; disconnect it the same
  way. Activate `Editar…` and check that `blueman-manager` opens. Check that
  the shell never starts a scan, never pairs or removes a device, and never
  asks for a PIN
- **Pass condition:** the state matches `blueman-manager` and `bluetoothctl`
  at all times the page is open; each toggle and connect converges to the same
  state in `blueman`; no scan, pairing, trust or removal is ever started by the
  shell; `Editar…` opens `blueman-manager` only; the icons and the device names
  read correctly at the real scale
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-POWER — The battery and power-profile pieces beside UPower and the profile daemon

- **Status:** deferred
- **Related implementation:** CEL-2-F (the power worker over UPower and
  power-profiles-daemon, the battery and power-profile pieces, the `power`
  page, and the six-tab strip of the Island)
- **Requires:** the deployed shell started by hand in the author's niri
  session; `battery` and `power-profile` placed
  in `bar.end` of `~/.config/celestina/shell.json`; a machine with a battery
  for the battery row (the piece is absent without one); the profile daemon
  running; Noctalia's power profile widget, if any, may stay on since the
  shell changes the profile only from the page or by a middle click that the
  author makes
- **Procedure:** start the shell and compare the battery piece and the
  `power` page with `upower -i` on the display device: the percentage, the
  state, and the time to empty or full must match. Compare the active profile
  and the list of profiles with `powerprofilesctl list`. Change the profile
  from the page and check that `powerprofilesctl get` reports it within the
  pending window; middle-click the power-profile piece and check that the
  profile cycles in the same order. Then open the Island and check the six
  page tabs (Activity, Notifications, Tray, Network, Bluetooth, Power) for
  fit, overlap and icons at the real scale, with the text scale at its default
  and at "Larger"; note any clipped title
- **Pass condition:** the battery and profile values match `upower` and
  `powerprofilesctl` while the page is open; a profile change from the page or
  the piece converges to the same profile; every tab fits the body without
  overlap at the default scale; the icons are legible; no profile is set that
  the daemon does not list
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-OSD-AUDIO — Volume and microphone OSD beside Noctalia's

- **Status:** deferred
- **Related implementation:** CEL-2-C (the `osd` duty, the audio worker on
  `pactl subscribe` and `wpctl`, the `celestina-osd` surface)
- **Requires:** the deployed shell started by hand in the author's niri
  session; Noctalia's OSD switched off first with `noctalia msg osd-disable`
  (or its own setting), so the two never draw at once; `duties.osd` set to
  `"on"` in `~/.config/celestina/shell.json` before starting the shell
- **Procedure:** start the shell and leave audio alone: no OSD may appear at
  start. Press the volume keys (they still run `wpctl` directly): an OSD must
  appear at the bottom centre of the focused output with the level and
  `NN %`, replace itself while the keys repeat, and fade after about 1.5 s.
  Mute with the mute key and check the muted icon with the remembered level.
  Change the volume from another program (a media player slider, `pavucontrol`)
  and check the OSD follows. Use the microphone mute key and check the
  microphone OSD. Run `celestina volume up`, `celestina volume down`,
  `celestina volume set 30`, `celestina volume mute` and `celestina
  microphone set 20`, and check the real volume follows. Set `duties.osd` to
  `"off"`, wait for the shell to follow the file, and check that no OSD
  appears and that `celestina volume up` is rejected in the journal. Check
  with `niri msg layers` that a `celestina-osd` surface exists only while an
  OSD is on screen. Switch Noctalia's OSD back on if you want it
- **Pass condition:** no OSD at start or at rest; the OSD follows keys and
  other programs, shows muted state, replaces in place and is destroyed
  after its exit; the verbs move the real volume with the duty on and are
  rejected with it off; the two OSDs were never on at once
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-OSD-BRIGHTNESS — Brightness OSD over DDC, beside Noctalia's

- **Status:** deferred
- **Related implementation:** CEL-2-C (the brightness worker: sysfs where
  present, DDC through one `ddcutil` thread under a lease)
- **Requires:** the deployed shell started by hand in the author's niri
  session; Noctalia's OSD switched off first with `noctalia msg osd-disable`;
  Noctalia's brightness widget not open, and no other `ddcutil` running, since
  two `ddcutil` processes on one bus lost the GPU twice in the halted shell
  and the shell's lease cannot cover Noctalia's processes; `duties.osd` set to
  `"on"`, the `brightness` piece placed in the bar layout; no
  `CELESTINA_DDC=0` in the shell's environment. With the piece placed, the
  shell has a brightness consumer from the start, so when the duty's workers
  start it runs **one `ddcutil detect --brief`** and then **one `getvcp` per
  monitor whose level is unknown**, one child at a time (a cold read takes
  about ten seconds per monitor on this hardware), plus at most one
  follow-up detection if outputs were announced meanwhile, no sooner than
  5 s after the first and after the last output change, which reads only a
  monitor still unknown; it writes nothing until the first use, and a
  monitor that does not answer is not asked again by itself, except after
  each later detection. Outputs that appear or go later (a resume from
  suspend, the idle duty powering them off and on, a cable) cost one
  detection once they have been still for 5 s, and a monitor it no longer
  finds loses its capsule. A wheel step over the brightness capsule writes
  to the monitor, by design: an accidental scroll over the bar is a
  `setvcp`. Without the piece, DDC stays untouched until the
  first brightness verb or popup, which detects first
- **Procedure:** start the shell and leave the brightness alone: check in the
  journal (`brightness: ddcutil starts`, `operation="detect"`, then
  `operation="read"` once per monitor) and with `pgrep -a ddcutil`
  (read-only, run by you) that only the detection(s) and the reads described
  above run, one after another, and no `setvcp`; no OSD shows for these
  first readings. The brightness keys still
  run `brightnessctl --class=backlight`, which has no device on this machine,
  so they change nothing until CEL-2-M rebinds them: use the verbs. Run
  `celestina brightness up` once and wait for the answer: the first change
  after start must show an OSD (the level read at start is the baseline;
  for a monitor still unread, the level before the write is read first).
  Run it again slowly, then a fast burst, which must
  collapse to few writes. Run `celestina brightness down` and `celestina
  brightness set 40 DP-1`, and check the monitor follows and the OSD shows
  the read-back value. Change the brightness with the monitor's own buttons:
  the shell is not expected to notice it (documented gap). Suspend and
  resume, and let the idle duty power the outputs off and wake them: in the
  journal at most one detection, no sooner than 5 s after the outputs
  settle, then one read per monitor whose level became unknown; none
  overlapping; watch for a black flash. Watch the screen
  for black flashes or a frozen picture during every step, and stop at the
  first one. Check the journal for `brightness: ddcutil starts` lines and that
  none overlaps another
- **Pass condition:** with the piece placed, before the first use only the
  start detection (and at most one follow-up at least 5 s later) and one
  read per monitor whose level is unknown, and no write; after a resume or a
  wake, at most one detection, no sooner than 5 s after the outputs settle,
  and reads only of monitors whose level became unknown; one `ddcutil` child
  at a time; the first change after start
  shows an OSD; the OSD shows the read-back value, never 0 for an unread
  monitor; no GPU loss, flicker or freeze; the monitor's own buttons are not
  followed, as documented
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-OSD-PIECES — The volume and brightness pieces and their popup

- **Status:** obsolete
- **Related implementation:** CEL-2-C (the `volume` and `brightness` pieces,
  the slider popup, the verbs)
- **Requires:** the deployed shell started by hand in the author's niri
  session with `duties.osd` `"on"` (the bar is always drawn); the pieces `volume` and
  `brightness` in the `bar` end zone of `shell.json` (they are absent from a
  layout until a reading exists); Noctalia's OSD and its bar off or hidden;
  Noctalia's brightness widget closed
- **Procedure:** check that the volume capsule shows the level and the muted
  state, and the brightness capsule the read-back brightness. With the
  piece placed and the duty on, the shell reads each monitor once after the
  start detection, so the brightness capsule appears by itself, with no verb,
  once its monitor has answered (a cold read takes about ten seconds per
  monitor, one after another); a monitor that does not answer shows no
  capsule. Take `brightness` out of the layout and put it back while the
  shell runs: the capsule goes and comes back without a restart. Scroll over each
  capsule: the level moves by one step. Middle-click the volume capsule:
  mute toggles. Click each capsule: a popup opens at the capsule with a
  slider; drag it, press the arrow keys, Home and End on it (visible focus
  ring), toggle the mute button, and for volume use the microphone row. The
  OSD must not appear for a change the popup is driving, nor when the popup
  closes and the last level it set is read back; with the volume popup open,
  `celestina brightness up` must still show the brightness OSD. Close the
  popup with Escape and by clicking outside. Check the capsules on both
  outputs at their
  scales, and that the Brightness piece of an output with no DDC reading
  shows no capsule
- **Pass condition:** capsules show the right state; scroll, click and
  middle-click do what is described; the slider works by pointer and
  keyboard with a visible focus; the popup opens and closes cleanly; no OSD
  for the change the popup drives, during it or after it closes; another
  kind's OSD still shows while it is open
- **Result:** obsolete, not run: the author closed it on 2026-12-05 because a later unit changed or removed the behaviour it checks
- **Evidence:** [CEL-I-054](docs/evidence/2026-12-05-cel-i-054-obsolete-validations.md)

## VAL-CEL2-PHONE — The phone piece beside Noctalia's phone widget

- **Status:** deferred
- **Related implementation:** CEL-2-J (the `phone` duty, off by default, the
  Magnetita worker on the session bus, the phone piece, the Phone page of the
  Island and the `phone media` verbs)
- **Requires:** the deployed shell started by hand in the author's niri
  session; the author's phone paired with Magnetita, which runs on the session
  bus and owns `org.celestina.Devices1`; `duties.phone` set to `"on"` in
  `~/.config/celestina/shell.json` before starting the shell. The piece lives
  on the bar, so the same file also sets `"duties": {"phone":
  "on"}` and puts the id `phone` in the bar's end zone, for example
  `"bar": {"end": ["phone", "tray"]}` (the id `phone` belongs to the piece
  table; the zones are `start`, `centre` and `end`). Noctalia's phone widget stays active: this row checks that the two show the phone
  without interfering, and it does not switch Noctalia off
- **Procedure:** start the shell and run `celestina island open phone`. Compare
  the battery percentage and the charging state on the Phone page and on the
  phone itself. Plug the phone in and out and check that the charging state
  follows. Take the phone out of reach until Magnetita reports it disconnected,
  and check that the phone piece leaves the bar (a phone that is not
  connected is simply not listed, and the Phone page says there is no phone)
  and nothing else breaks. With a
  track playing on the phone, check that its title and state appear on the
  Phone page, then run `celestina phone media PlayPause`, `celestina phone
  media Next` and `celestina phone media Previous` and check that the phone's
  player reacts to each. Stop Magnetita and check that the piece is no longer
  drawn, with no error in the journal. Set `duties.phone` back to `"off"`,
  wait for the shell to follow the file, and check that the piece disappears
  without a restart. Switch the duty on again if you want it kept
- **Pass condition:** the battery, the charging state, the connection (a
  disconnected phone leaves no piece) and the
  media match the phone; each `phone media` verb reaches the phone's player;
  when Magnetita is absent or the duty is off the shell draws no phone piece
  and reports nothing as an error; Noctalia's widget and the shell's piece do
  not fight over the phone
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-BUBBLES — Minimised windows as bubbles, on the author's niri

- **Status:** obsolete
- **Related implementation:** CEL-2-J (the `bubbles` duty, off by default, the
  Melibea worker over its socket with the v1 default and the v2 transition
  hint and the `bubbles minimize` verb); CEL-D-019 (the corner of minimized
  windows replaced the bar piece, its `+N` bubble and its bar id, so this row's
  steps now read from the corner)
- **Requires:** the deployed shell started by hand in the author's niri
  session, with the patched niri that accepts the anchored transition (the
  one `~/.local/lib/celestina/niri` the nested smoke also prefers); Melibea
  running as the author's own service; `duties.bubbles` set to `"on"` in
  `~/.config/celestina/shell.json` before starting the shell. The author binds
  a key of their own to `celestina bubbles minimize` (the shell binds no key)
  and, for the last step, uses a Melibea that speaks only v1 if one is at
  hand; if none is, that step stays not run
- **Procedure:** with the duty on, minimise a window with the key bound to
  `celestina bubbles minimize`, open the corner and check that the window is
  there with its icon. Click it and check that the window comes back on its own
  output at the place it left, with the transition anchored to the plate. Watch
  the same minimise and restore again with reduced motion on in the author's
  appearance settings and check that the transition is disabled and the window
  still changes state. Then, with a Melibea that speaks only v1, minimise and
  restore once: the windows must still change state, the anchor is dropped, and
  the journal says once that Melibea speaks v1 only. Stop Melibea and check
  that the corner disappears and that the journal gets one line per change of
  state, not one per reconnection attempt: the worker's
  `melibea: unavailable: ...` (or `melibea: absent: ...` once the socket is
  gone) with the loop's matching `bubbles: Melibea is unavailable` (or `... is
  absent`), and then, when Melibea is back, `melibea: subscribed` with the
  corner drawn again
- **Pass condition:** a minimised window shows in the corner and a click
  restores it; the anchored transition runs with the patched niri and the
  window ends where it should; reduced motion disables the transition; a
  v1-only Melibea is served with no anchor and no error; a missing Melibea
  shows no corner and no error beyond those lines, written once per change of
  state
- **Result:** obsolete, not run: the author closed it on 2026-12-05 because a later unit changed or removed the behaviour it checks
- **Evidence:** [CEL-I-054](docs/evidence/2026-12-05-cel-i-054-obsolete-validations.md)

## VAL-CEL2-BUBBLES-KEYS — The bubbles selector on Mod+K

- **Status:** obsolete
- **Related implementation:** CEL-2-J (the selector: the launcher's overlay
  with a bubbles source, `celestina bubbles select` as a toggle)
- **Requires:** the same session as VAL-CEL2-BUBBLES, with at least three
  minimised windows of different applications; the author binds `Mod+K` to
  `celestina bubbles select` in their own niri configuration (the shell binds
  no key)
- **Procedure:** press `Mod+K` and check that the card opens with the focus in
  its field and the first row selected. Type part of a window's title and
  check that the rows filter by title, then by app id; clear the field and
  check that all windows come back. Press `Down`, `Up`, `Tab` and `Shift+Tab`
  and check that the selection moves and wraps at both ends. Press `Enter` on
  a row and check that the window is restored and the card closes. Press
  `Mod+K` again, select a row and press `Delete`: the window is asked to
  close, and its row leaves only when the window really closes. Press `Mod+K`
  and then `Escape`, then press `Mod+K` and click outside the card, then press
  `Mod+K` and move the focus to another window: each closes without acting.
  Press `Mod+K` while the card is open and check that it closes. Check that
  after every close the keyboard goes back to the window that had it before
  the card opened. With no minimised windows the card shows one note row and
  nothing is selectable
- **Pass condition:** every key does what is described; the card holds the
  keyboard while open and gives it back on close; `Delete` never removes a row
  by itself; an empty selector explains itself in one line and does nothing
  when `Enter` is pressed
- **Result:** obsolete, not run: the author closed it on 2026-12-05 because a later unit changed or removed the behaviour it checks
- **Evidence:** [CEL-I-054](docs/evidence/2026-12-05-cel-i-054-obsolete-validations.md)

## VAL-CEL2-MEDIA — The media duty: the piece, the page, the buttons and the pin

- **Status:** deferred
- **Related implementation:** CEL-2-D (the `media` duty, off by default, the
  MPRIS client, the media piece and the Medios page)
- **Requires:** the deployed shell started by hand in the author's niri session,
  with Noctalia's media off through Noctalia's own control; a browser and mpv
  each able to play a track; two players playing at once for the pin step
- **Procedure:** set `duties.media` to `"on"` in `~/.config/celestina/shell.json`
  (the shell follows the file live). Play something in a browser and something
  in mpv. Place the `media` piece in one of the bar zones through the `bar`
  layout of the same file. Check that the piece shows the glyph and one line of
  the track. Click the piece and check that the page "Medios" opens with the
  shown player's title and artist. Press previous, play/pause and next on the
  page and check that each acts on the shown player. Middle-click the piece and
  check that play/pause acts. With two players, pin the second one from the page
  and check that the page and the piece follow it; press its row again and check
  that the choice goes back to the automatic one. Check that the keys still run
  `playerctl` (for example `playerctl --player=mpv play-pause`), with the shell
  binding no media key of its own
- **Pass condition:** the piece and the page show the shown player; the three
  buttons, the middle click and the pin act on that player; the pin does not
  survive a restart of the shell; the keys run `playerctl` as before
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-MEDIA-COVER — Cover art: a file shows, an https link shows none

- **Status:** deferred
- **Related implementation:** CEL-2-D (the cover pipeline, the cover cache of
  eight entries, the bounded decode to 128 by 128)
- **Requires:** the deployed shell with `duties.media` `"on"` as in
  VAL-CEL2-MEDIA; a player that publishes its cover as a file. A PNG, JPEG or
  WebP image of at most 8 MiB, named with its extension, at an absolute path
  that the player can point at
- **Procedure:** make a player publish that file as its cover (for example a
  local image path in the player's metadata). Check that the page shows the
  cover, and that the cover of a non-square image is cropped to its centre.
  Then make the player publish an `https://` cover for a track. Check that the
  page shows no cover for it and that the title and the buttons still work. Do
  not use a file over 8 MiB, which should also show none
- **Pass condition:** the file cover shows on the page; the `https` cover shows
  none, with the rest of the page working; nothing else is fetched from the
  network
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-LOCK-PAM — The PAM service, installed by hand

- **Status:** deferred
- **Related implementation:** CEL-2-H-a (`celestina/contrib/pam.d/celestina-lock`,
  `celestina-lock-verify`)
- **Requires:** root on the author's machine; the repository checkout. No agent
  installs, edits or checks anything in `/etc`
- **Procedure:** read `celestina/contrib/pam.d/celestina-lock` (four lines: the
  header, a comment and `auth` and `account` including `system-auth`, with no
  `pam_nologin`), then install it with
  `sudo install -m 0644 -o root -g root celestina/contrib/pam.d/celestina-lock /etc/pam.d/celestina-lock`.
  If `pamtester` is installed, run `pamtester celestina-lock <user> authenticate`
  and type the right password. Do not type a wrong password more than once: the
  service shares `pam_faillock`, so three wrong passwords in 15 minutes lock the
  account for 10 minutes everywhere (`faillock --user <user>` shows the tally)
- **Pass condition:** the right password is accepted; a wrong one is refused;
  with the file removed again the shell, with `duties.lock` on, warns once that
  the service is missing, and the lock refuses everything with the
  missing-service message
- **Result:** partial, 2026-10-23: the author installed the service by hand and ran the shell in a nest (own bus, throwaway `XDG_CONFIG_HOME` with `duties.lock` on, the deployed 1.10.0 binaries): a wrong password was refused and the right one accepted through `celestina-lock`, both logged by `pam_unix(celestina-lock:auth)`, with the `faillock` tally empty afterwards. Not run: `pamtester`, and the file removed again (the missing-service notice on the live shell)
  Deferred by the author on 2026-12-05 (`CEL-I-056`) before it was finished.
- **Evidence:** [the nest check of 2026-10-23](docs/evidence/2026-10-23-cel-2-h-b.md#the-nest-check-of-2026-10-23-pam-and-live)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-LOCK-LIVE — The lock on the real session

- **Status:** deferred
- **Related implementation:** CEL-2-H-a (the lock, the covers, the CPU painter,
  the field, the status words, Caps Lock and the fade)
- **Requires:** the deployed shell started by hand in the author's niri session
  with the PAM service installed (VAL-CEL2-LOCK-PAM passed), `duties.lock` set
  to `"on"` in `~/.config/celestina/shell.json`, Noctalia's idle lock switched
  off first so the two never lock at once, `swaylock` left on `Mod+Shift+A`, and
  a root login (a console or an `ssh` key) at hand for a lockout. The lock is
  started by the shell (`celestina lock`), never by hand: a hand-run
  `celestina-lock` outside a nest is refused with exit 15 (ADR 0022 A4)
- **Procedure:** run `celestina lock`. Check the three outputs: each is covered
  in black at once and the password field appears on the output with the
  keyboard focus, then follows the pointer to another output. Type the right
  password and check that it unlocks. Lock again, type a wrong password and
  check the refusal message and the delay (2 s, then 4 s on the second wrong
  password; do not make a third: `faillock` counts them). Press Caps Lock and
  check the message. Type a password with accents and dead keys and check that
  it is accepted (precomposed characters as `passwd` stored them). Check the
  contrast of the field and the words over black, on the scale 1.5 output and on
  the scale 1.0 output. Leave the lock untouched for the fade delay (30 s) and
  check that every output goes black, prompt included, and that a key or the
  pointer brings the prompt back with the typed bullets still there. There is no
  screen-reader support on the lock (a known gap, not tested)
- **Pass condition:** covered at once on every output; the right password
  unlocks and nothing else does; the delay and the messages are as written; the
  accented password works; the field is readable; the fade and its recovery work
- **Result:** partial, 2026-10-23, in a nest with one output and not on the live session: `celestina lock` covered the output and showed the field, a wrong password was refused and the right one unlocked, the lock ended by itself and left no process. Not run: the three real outputs, the field following the pointer, Caps Lock, accented passwords, contrast at scale 1.0 and 1.5, the fade (30 s) and its recovery
  Deferred by the author on 2026-12-05 (`CEL-I-056`) before it was finished.
- **Evidence:** [the nest check of 2026-10-23](docs/evidence/2026-10-23-cel-2-h-b.md#the-nest-check-of-2026-10-23-pam-and-live)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)
- **Rollback:** switch `duties.lock` off and leave `swaylock` on `Mod+Shift+A`.
  A running lock is not touched by switching the duty off; unlock it with the
  password

## VAL-CEL2-LOCK-SUSPEND — Suspend only after the lock covers

- **Status:** deferred
- **Related implementation:** CEL-2-H-a (the idle chain's second step, the
  `lock suspend` verb, the logind delay inhibitor)
- **Requires:** as VAL-CEL2-LOCK-LIVE, plus `duties.idle` set to `"on"`; the
  session otherwise idle
- **Procedure:** leave keyboard and pointer untouched for the idle suspend
  delay (240 s) and check that the session locks and then suspends, and that on
  resume the lock is up and asks for the password. Then, from an unlocked
  session, close the lid, press the power button and run `systemctl suspend`
  one at a time; on resume check each time that the lock was up before the
  machine slept and that no part of the session was visible on wake (time how
  long the screen shows before the prompt). With the lock up, let the outputs
  power off and wake them with the pointer
- **Pass condition:** every suspend is preceded by a confirmed lock; on every
  resume the first thing shown is the lock; the screen-off while locked wakes on
  input. A glimpse of the session on resume is a finding (it is logind's cap on
  delay inhibitors, F24 of the design) and is recorded with its duration
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-LOCK-HOTPLUG — An output plugged and unplugged while locked

- **Status:** deferred
- **Related implementation:** CEL-2-H-a (one cover per output, the prompt
  moving with the focus)
- **Requires:** as VAL-CEL2-LOCK-LIVE; a second or third output that can be
  plugged and unplugged
- **Procedure:** lock the session. Plug an output and check that it shows black
  at once and then a cover; unplug the output that holds the prompt and check
  that the prompt appears on another output; plug it back. Repeat with the
  lock covering all outputs and then with only one output left
- **Pass condition:** at no moment does any part of the session show on any
  output; the prompt is always on an output that exists
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-LOCK-RECOVERY — Getting back in when the lock does not let you

- **Status:** deferred
- **Related implementation:** CEL-2-H-a (the pid file, the relaunch, the
  recovery path of the README and the design's §8)
- **Requires:** as VAL-CEL2-LOCK-LIVE; a console login that works on
  `Ctrl+Alt+F3`
- **Procedure:** lock the session. Press `Ctrl+Alt+F3` and log in on that
  console. Read the pid with
  `cat "$XDG_RUNTIME_DIR/celestina/lock-wayland-1.state"` (the display name is the
  session's; `ls /run/user/<uid>/wayland-*`), then `kill -KILL <pid>` by that
  pid only, never by name. Return to the session's console: the screen shows
  the dark lock colour and the shell starts the lock again within a second.
  Then stop the shell, kill the lock again by its pid, and from the console run
  `WAYLAND_DISPLAY=wayland-1 XDG_RUNTIME_DIR=/run/user/<uid> swaylock -c 000000`
  and unlock it with your password. Finally read the `faillock` lockout
  message once (three wrong passwords on the production service lock the
  account: do this only if you accept 10 minutes of lockout, or skip it) and
  write down which root path you keep for a lockout: a console login as root or
  an `ssh` key to root
- **Pass condition:** the lock is killed by pid and the session stays locked;
  the relaunch and the `swaylock` takeover both work; you know your root path
  to `faillock --user <name> --reset`
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-LOCK-NOTICES — The lock's notices and the fade

- **Status:** deferred
- **Related implementation:** CEL-2-H-a (the notices of explicit refusals, the
  missing-PAM-file notice at duty-on, the fade)
- **Requires:** as VAL-CEL2-LOCK-LIVE, with a notification owner running
  (Noctalia during coexistence)
- **Procedure:** with another client's lock holding the session (start
  `swaylock` with `Mod+Shift+A`), run `celestina lock suspend` and check that a
  notification says the lock was refused and that nothing suspends. Move the PAM
  service away (as root, `mv /etc/pam.d/celestina-lock /etc/pam.d/celestina-lock.off`)
  and switch `duties.lock` off and on: check that a notification says the service
  is missing; put the file back. Leave a lock untouched and check the fade to
  black after its delay
- **Pass condition:** a refused `lock suspend` and a missing PAM file at duty-on
  each reach the notification owner once; an idle refusal produces no
  notification; the fade follows the delay
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-LOCK-COEXIST — Beside Noctalia's lock

- **Status:** deferred
- **Related implementation:** CEL-2-H-a (the protocol's single lock, exit 10
  and its bounded retry)
- **Requires:** Noctalia running with its lock enabled, `duties.lock` `"on"`
- **Procedure:** lock with Noctalia's own lock control (its session menu), then run
  `celestina lock` and check that it is refused and the Noctalia lock is
  unaffected; unlock it with your password. Then lock with `celestina lock`,
  run Noctalia's lock and check that Noctalia is refused and ours is
  unaffected
- **Pass condition:** the second locker is refused in both orders and neither
  lock is displaced; a refused `celestina lock suspend` never suspends
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-OVERVIEW — The workspace overview and its preview

- **Status:** deferred
- **Related implementation:** CEL-2-L (the overview panel, the workspace
  geometry and the one on-demand `wlr-screencopy` preview per opening)
- **Requires:** the author's niri session with the deployed shell, or a
  nested niri started with `scripts/dev-session.sh --own-bus` (the nest's
  own session bus, so the live session is not touched). **Test with a nested
  niri first.** A nested niri is the first run of this row, and the live
  session only after it passes there. Windows the author's config blocks with
  `block-out-from "screen-capture"` must be open on the output, so the check
  can see that they come out black
- **Procedure:** bind `celestina overview toggle` to a key in niri with
  `spawn "celestina" "overview" "toggle"`, or run it from a shell in the nest.
  Open the overview with several workspaces and windows, and check that the
  panel shows the workspaces of the focused output in their arrangement:
  columns left to right, rows down a column, windows at their true relative
  sizes. On the workspace active on the output the panel opens on, check that
  one preview of that output is drawn behind its tiles, dimmed and rounded.
  Check that the preview is taken once: change the view while the panel is
  open and check the preview does not refresh. Check that the blocked windows
  are black in the preview and the other windows are not. Close the panel with
  `celestina overview close`, with Escape, with a click outside it, and by
  moving focus to another window, and check each one closes it and the preview
  is gone (not kept in the next opening). Check that `celestina overview open`
  opens it and that a second `overview toggle` closes it. Check the panel on a
  rotated output, if the author has one, and on a fractional-scale output at
  1.5: the rotated output must show geometry only, and the fractional-scale
  preview must not be blurred or misaligned
- **Pass condition:** the panel opens and closes by each action in the
  procedure; the preview appears only on the workspace active on the output
  the panel opens on and is taken once per opening; blocked windows are black;
  no preview survives a close; a rotated output shows geometry only; the
  panel's own surface never appears in its preview
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-SHORTCUTS — The shortcut sheet beside the author's config

- **Status:** deferred
- **Related implementation:** CEL-2-L (the shortcut sheet, read from niri's
  `config.kdl` once per opening of the Shortcuts mode)
- **Requires:** the same niri session or nest as VAL-CEL2-OVERVIEW; the
  author's `config.kdl` in place (`$NIRI_CONFIG`, else
  `$XDG_CONFIG_HOME/niri/config.kdl`). **Test with a nested niri first.**
- **Procedure:** bind `celestina shortcuts toggle` to a key in niri with
  `spawn "celestina" "shortcuts" "toggle"`, or run it from a shell in the nest.
  Check that the sheet opens and lists the binds of `config.kdl` grouped by
  binding mode, with the normal binds under their own group. Compare the list
  with the file: every bind in the file appears once, with its own title and
  its own action, and no bind appears that the file does not declare. Add a
  bind to the config (in the nest's config only) and run `shortcuts toggle`
  again: the new bind appears, because the file is read once per opening. Close
  the sheet with Escape, a click outside it, and by moving focus, and check the
  same way as the overview. Check that `celestina shortcuts open` opens it and
  `celestina shortcuts close` closes it
- **Pass condition:** the sheet matches `config.kdl` bind for bind and group
  for group; a change to the file shows on the next opening and not before;
  each close action works; nothing is read from any other file
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-LOCK-BACKDROP — The dimmed wallpaper under the lock

- **Status:** deferred
- **Related implementation:** CEL-2-H-b (the wallpaper thumbnail per output,
  the bundle's pixel blocks, the lock's backdrop worker and the scrim)
- **Requires:** as VAL-CEL2-LOCK-LIVE, plus `duties.wallpaper` set to `"on"`
  with `wallpaper.folder` naming a folder of pictures, and one picture with a
  bright area among them. With Noctalia holding the wallpaper (coexistence)
  the shell paints none, so the second half of the procedure is the one that
  applies then
- **Procedure:** with the wallpaper duty on, run `celestina lock` and check
  that each output shows its own picture, dimmed and blurred, with the field
  and the status words on top. Give an output the brightest picture you have
  and check that the field, the bullets and the words stay readable over it.
  Plug or unplug an output while locked and check that the new output is black
  or shows its picture, and never the session. Then switch `duties.wallpaper`
  off, unlock, lock again and check that the backdrop is black; do the same
  with Noctalia owning the wallpaper
- **Pass condition:** each output shows its own dimmed and blurred picture;
  the field is readable over the brightest wallpaper; with the wallpaper duty
  off (coexistence with Noctalia) the backdrop is black, which is the intended
  result there and not a failure, and the prompt is complete in both cases
- **Result:** partial, 2026-10-23, in a nest with one output (R-10 of the rehearsal, [evidence](docs/evidence/2026-10-23-cel-2-h-b.md)): the dimmed and blurred picture showed under the field with the clock and the date, and the clock redrew at the minute. Not run: the live session, three outputs, hotplug, the brightest real picture, resume from suspend, the unreadable-offset case
  Deferred by the author on 2026-12-05 (`CEL-I-056`) before it was finished.
- **Evidence:** [2026-10-23-cel-2-h-b.md](docs/evidence/2026-10-23-cel-2-h-b.md), section R-10
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-LOCK-CLOCK — The lock's clock and date

- **Status:** deferred
- **Related implementation:** CEL-2-H-b (the realtime minute timer, the
  uncached UTC offset read at each spawn)
- **Requires:** as VAL-CEL2-LOCK-LIVE; for the offset case, a way to make
  `date +%z` fail for the shell, such as starting the shell by hand with an
  unusable `PATH` in a nest, never on the live session
- **Procedure:** run `celestina lock` and compare the clock and the date with
  the system's. Leave the lock up across a minute change and check that the
  clock follows it. Suspend with `celestina lock suspend` (after
  VAL-CEL2-LOCK-SUSPEND passed), resume and check that the clock is right at
  once and not up to a minute late. Start a shell whose `date +%z` cannot be
  read (in a nest) and lock: the date and the field show and the clock does
  not. Lock shortly before a daylight-saving change, if one is near, and
  check that the offset the lock shows is the one read when it started
- **Pass condition:** the clock and the date are right at lock time and on
  resume from suspend; the clock is hidden, with the date and the field in
  place, when the offset could not be read; a daylight-saving change during
  one lock keeps the offset read at its spawn
- **Result:** partial, 2026-10-23, in a nest with one output (R-10 of the rehearsal, [evidence](docs/evidence/2026-10-23-cel-2-h-b.md)): the dimmed and blurred picture showed under the field with the clock and the date, and the clock redrew at the minute. Not run: the live session, three outputs, hotplug, the brightest real picture, resume from suspend, the unreadable-offset case
  Deferred by the author on 2026-12-05 (`CEL-I-056`) before it was finished.
- **Evidence:** [2026-10-23-cel-2-h-b.md](docs/evidence/2026-10-23-cel-2-h-b.md), section R-10
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL2-POLKIT-LIVE — The polkit agent in the author's session

- **Status:** deferred
- **Related implementation:** CEL-2-I (the `polkit` duty: the agent, the
  prompt card and the helper conversation)
- **Requires:** the deployed shell started by hand in the author's niri
  session, with Noctalia's polkit agent switched off first and Noctalia's
  notifications understood (see the notes below); `duties.polkit` set to
  `"on"` in `~/.config/celestina/shell.json` (the shell follows the file live);
  a terminal; the shell's log in view (its stderr, or `journalctl --user -b`
  if a unit started it). Do not run this with a work session you cannot
  afford to lose focus in: a prompt takes the keyboard exclusively
- **Procedure:** (1) With the duty on and Noctalia's agent off, run
  `pkexec /usr/bin/true`: the card appears on the focused output with the
  other outputs dimmed, showing polkit's message, the action id and your
  account, and the keyboard is the card's. Type the right password and press
  Enter: the card closes and `pkexec` exits 0. (2) Run it again, type a wrong
  password once and press Enter: the card says the answer was not accepted
  and asks again; type the right one and check it succeeds. Do not fail twice
  in a row more than once in a session (see the faillock note). (3) Run it
  again and press Escape: the card closes and `pkexec` reports that the
  request was dismissed. Then run `pkexec /usr/bin/true` and cancel it with
  Escape (or the Cancel control) three times in a row, without typing
  anything, and after each time, then once more after the third, check with
  `faillock --user <your user>` that the failure counter has not risen and
  that the account is not locked (you run `faillock` yourself; the agent never
  does, and a cancel after typing a password is not part of this check).
  (3b) Run it, type a wrong password and press Enter, then press Escape on the
  card that asks again: `faillock --user` shows one more failure (the wrong
  password) and not two (the Escape adds none). Finish this check with one
  successful `pkexec /usr/bin/true`, which resets the counter.
  (4) Run it, and while the card is up start a second
  overlay client that takes the keyboard (any layer-shell program that asks for
  exclusive keyboard, started from another terminal you opened before): the
  card loses the keyboard, the typed text is wiped, and the request is
  cancelled within about two seconds, with a notice that an authorization
  prompt could not be shown. (5) Run it and, with the card up, run
  `systemctl restart polkit` from a terminal opened before: the request is torn
  down, the card closes, and a new `pkexec` prompts again with no restart of
  the shell. (6) Run it and stop the shell with `celestina quit`, or kill it by
  its own pid (never by name); `pkexec` must fail, never succeed, and a new
  shell must register again. (7) With the duty on, ask Hematita for a service
  action that polkit guards (start or stop a unit), and check that the card
  names Hematita's action and that cancelling it makes Hematita report a
  refusal, not a success. (8) After all of this, read the shell's log and
  `journalctl --user -b`: they must contain no password, no part of one and no
  cookie (search for the password you typed and for the cookie shape
  `3-` followed by hex in the polkit lines). (9) Rollback: set `duties.polkit`
  to `"off"`, check that a pending request, if any, is cancelled and that a new
  `pkexec` gets no card from the shell, then re-enable Noctalia's agent and
  check that `pkexec /usr/bin/true` prompts there. Stopping the shell has the
  same effect, since polkit removes an agent whose connection vanished
- **Pass condition:** every step does what is described: the card on the
  focused output with the exclusive keyboard, ready to take the password as
  soon as it appears; success only after the right
  password; a wrong answer asks again and a second one in the same prompt
  ends it; Escape and focus theft cancel (never grant) and **three cancels
  in a row with nothing typed leave `faillock --user` at no failures**; a
  polkit restart or a
  killed shell ends the request and never grants; Hematita's action shows its
  own id and obeys the answer; the log holds no secret and no cookie; and the
  rollback returns the session to Noctalia's agent
- **Notes for the author, not checks:**
  - **faillock.** This host's `pam_faillock` is `deny = 3`, `unlock_time = 600`.
    A prompt allows two attempts (`MAX_ATTEMPTS = 2`), so one prompt cannot lock
    the account, but two prompts that each fail twice can, for login and `sudo`
    too. Keep the failure count at one per prompt in this row. Before
    CEL-2-I-CANCEL (1.13.2) a cancel also counted, because the agent had the
    helper's socket open while PAM waited for the password: the third cancel
    locked the account. The agent now opens nothing before you submit, so a
    cancel with nothing typed counts for nothing. What can still count: a wrong
    password that was sent, a cancel at a second prompt of the PAM stack (this
    host has none), and the shell exiting in the instant between the
    connection and PAM's first prompt. A cancel after a **correct** password
    was sent ends denied, and `pam_faillock` records a success then.
  - **niri.** The prompt cannot be defended from a compositor that is hostile,
    and has no trusted path on Wayland. Recommended in the niri configuration
    (outside this repository, the author decides): a `layer-rule` for the
    namespace `celestina-polkit-prompt` with a `block-out-from` setting
    (whether niri applies the rule to layer surfaces is unverified, and a
    fixed-length echo is not shown in any case), and withholding the
    virtual-keyboard and input-method protocols from untrusted clients, since a
    virtual keyboard injects into the focused surface, which is the card, with no
    leave event (spec Q7).
  - **Noctalia holds the notifications name.** The notices (the prompt could not
    be shown; the helper could not be used; the prompt cool-down) are posted through the shell's own
    notification server, which does not run while Noctalia owns
    `org.freedesktop.Notifications`: the request is still cancelled, but the
    notice is lost and the shell only writes a log line. Step 4 therefore shows
    its notice only if Noctalia's notifications are off and the shell serves them.
  - **Deadlines and the screen.** The prompt's deadlines (the keyboard proof,
    the focus grace, the idle cap) are evaluated when the compositor sends a
    frame callback for the Island's or the card's surface. With the output
    switched off by the idle chain, or the surface hidden, no callback arrives
    and a prompt ends only when polkitd cancels it or the person acts; nothing
    is granted either way. Check step 4 and the idle cap with the screen on.
  - **The session type.** The agent registers only for a local `wayland` session
    of your user. Before the row, `loginctl show-session
    $(loginctl show-user $USER -p Display --value) -p Id -p Type -p Class -p
    Remote` should say `Type=wayland`, `Class=user`, `Remote=no`; a session
    started from a TTY says `Type=tty` and the duty reports `unavailable`.
  - **The glyph.** The card shows the suite's `key` icon where the design says
    lock: `celestina-style/icons` has no `lock.svg` yet.
  - **Accessibility.** The toolkit has no AT-SPI; the answer field has no
    accessible tree, and nothing is claimed.
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [2026-10-17-cel-2-i.md](docs/evidence/2026-10-17-cel-2-i.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-004 — Devices and per-application volume in the volume popup

- **Status:** deferred
- **Related implementation:** CEL-I-004 (the audio graph in the audio worker,
  the collapsible output, input and application sections of the volume popup)
- **Requires:** the deployed shell started by hand in the author's niri
  session, after the landing of CEL-I-004 and with `duties.osd` set to `"on"`
  in `~/.config/celestina/shell.json`; the `volume` piece in the bar; real
  PipeWire with the SNOWSKY as the default output, a second sink (any other
  one), Firefox or a game playing sound, and a second application that can
  play sound (a browser tab and mpv do)
- **Procedure:** click the `volume` piece to open the popup. Check that it
  opens with the outputs, inputs and applications sections folded: the outputs
  section shows only the current output with its check mark, the inputs section
  only the current input with its check mark, and the applications section only
  the applications that are playing now. Unfold each section by its header
  (also with Tab and Enter) and check that the outputs and inputs sections list
  every device and the applications section lists every application, and that
  the popup grows downward with its top edge fixed under the piece. Fold them
  again. Close and reopen the popup and check that it opens folded again. Then,
  with the sections unfolded: (1) click another output and check that the sound
  moves to it and the mark moves with it; click the SNOWSKY and check that the
  sound and the mark come back. Then click another input and check that the
  mark moves; click the first one again. (2) With sound playing in Firefox or a
  game and in a second application, drag the slider of the first one down and
  check that only that application gets quieter and the main volume slider does
  not move. (3) Press the speaker button of one application and check that only
  that one goes silent, then press it again. (4) Do steps 1 to 3 once with the
  popup open and watch the screen edge where the OSD appears: no OSD may flash
  while you do it. Close the popup with Escape or a click outside, and check
  that no OSD appears either on closing
- **Pass condition:** the popup opens folded with the current output, the
  current input and only the playing applications; each header unfolds its full
  list and the popup grows downward with its top edge fixed; the output and the
  input each switch to the chosen device and back, and the mark follows;
  lowering or muting one application leaves the others and the main volume
  alone; no OSD flashes during the steps or on closing the popup
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [2026-11-25-cel-i-004-audio.md](docs/evidence/2026-11-25-cel-i-004-audio.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-006 — The session menu

- **Status:** deferred
- **Related implementation:** CEL-I-006 (the `session` piece and its menu)
- **Requires:** the deployed shell started by hand in the author's niri
  session, after the landing of CEL-I-006, with `"session"` added last to
  `bar.end` in `~/.config/celestina/shell.json` (the file sets `bar.end`
  explicitly, so the new default does not reach it); the lock duty on; all
  your work saved first, because the last step reboots the machine
- **Procedure:** click the power glyph at the end of the bar and check that a
  menu opens under it with five rows (lock, suspend, then after a divider log
  out, reboot and power off). Move through the rows with the arrow keys (the
  divider is skipped) and close the menu with Escape, then again with a click
  outside. (1) Choose the lock row and check that the session locks and that
  your password returns you. (2) Choose the suspend row and check that the
  session locks, the machine suspends and, after waking it, the lock is still
  up. (3) For each of the log-out, reboot and power-off rows: choose it and
  check that it turns into a red card with a question and two buttons (cancel
  and the row's own action), that the menu grows downward with its top edge
  fixed and that the keyboard is on the cancel button. Press the cancel button
  and check that the list comes back; open the card again and press Escape and
  check the same. Do not confirm log out or power off. (4) Last, with your
  work saved, choose the reboot row and confirm it
- **Pass condition:** the menu opens under the glyph with the five rows; the
  arrows skip the divider; Escape on the list and a click outside close it;
  the lock row locks; the suspend row locks and suspends; each dangerous row
  asks first in the red card, grows the menu downward, and the cancel button
  and Escape go back to the list; confirming the reboot row reboots the
  machine. (After log out niri shows its own confirmation: that is known and
  not a failure.)
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [2026-11-25-cel-i-006-session-menu.md](docs/evidence/2026-11-25-cel-i-006-session-menu.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-003 — The brightness of every monitor

- **Status:** deferred
- **Related implementation:** CEL-I-003 (the brightness popup's monitor list
  and the DDC worker's round-robin of writes)
- **Requires:** the deployed shell after the landing of CEL-I-003, started by
  hand in the author's niri session with the `osd` duty on, the `brightness`
  piece placed, DDC allowed (`CELESTINA_DDC` unset) and at least two monitors
  on DDC (the author's three); `ddcutil` installed
- **Procedure:** open the brightness popup from the bar of each output in turn
  (a click on the piece). (1) Check that the card shows the All heading with
  a percent, a slider, a divider and one row for each monitor: its model (or
  its connector when it has none), a slider and a percent, the name of this
  bar's own monitor first and in bold. (2) Drag one row's slider and check
  that only that monitor changes and the All heading's mean follows. (3) Drag
  the All slider slowly from one end to the other and check that all three
  monitors follow during the drag, one after another, and end level at the
  same value after the release. (4) If one monitor has no DDC, check that its
  row is grey with no percent and takes no input. (5) Close the popup and
  check that no brightness OSD appears while it is open or for six seconds
  after it closes. (6) While dragging All, run `pgrep -c ddcutil` in a
  terminal now and then and check that it never reads more than 1
- **Pass condition:** the list and the order are as described on each bar;
  one row changes one monitor; All moves every monitor with a reading and
  they end level; a monitor without DDC is greyed and inert; no OSD appears
  during the popup or its six-second settle; `ddcutil` never runs twice at
  once
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [2026-11-25-cel-i-003-brightness.md](docs/evidence/2026-11-25-cel-i-003-brightness.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-001 — Icons in the Island's tab row

- **Status:** deferred
- **Related implementation:** CEL-D-001 (the Island's tab row)
- **Requires:** the deployed shell after the landing of CEL-D-001
- **Procedure:** open the Island (`celestina island open clock`). Check that
  the row at its foot shows nine equal pills with an icon each and no text.
  Open each tab from the row and check that its icon names its page, that the
  page title above matches, and that the open tab is plainly the selected one
- **Pass condition:** nine icon pills of equal width, none cut or overlapping;
  every icon says its page; the open tab stands out in the accent fill
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-001](docs/evidence/2026-11-25-cel-d-001-tab-icons.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-006 — The speaker button that mutes one application

- **Status:** deferred
- **Related implementation:** CEL-D-006 (the applications section of the
  volume popup)
- **Requires:** the deployed shell after the landing of CEL-D-006, the
  `volume` piece in the bar, and an application playing sound
- **Procedure:** open the volume popup and unfold Aplicaciones. Press the
  speaker button at the right of the playing application, then press it again.
  Repeat with Tab to reach the button and Enter to press it
- **Pass condition:** the button shows a speaker while the application sounds
  and a struck-through speaker while it is muted; muting silences only that
  application and dims its name; the button lines up with the mute switches
  above it
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-006](docs/evidence/2026-11-25-cel-d-006-app-mute-button.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-007 — Brightness rows stay where they are released

- **Status:** deferred
- **Related implementation:** CEL-I-007 (the brightness popup's monitor rows)
- **Requires:** the deployed shell after the landing of CEL-I-007 and at
  least two DDC monitors
- **Procedure:** open the brightness popup, drag the All slider quickly from
  one end to a middle value and release; then drag one monitor's row and
  release. Watch each row for the next ten seconds
- **Pass condition:** every row stays at the released value and never jumps
  to an earlier value of the drag; each monitor ends at that value
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-007](docs/evidence/2026-11-25-cel-i-007-brightness-hold.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-008 — The wheel on the popups' sliders

- **Status:** deferred
- **Related implementation:** CEL-I-008 (the volume and brightness popups)
- **Requires:** the deployed shell after the landing of CEL-I-008
- **Procedure:** open the volume popup and turn the wheel one notch at a time
  over the output slider, the microphone slider and one application's slider;
  then open the brightness popup and do the same over All and over one
  monitor's row
- **Pass condition:** each notch moves the slider under the pointer by one
  percent (up raises, down lowers), the sound or the monitor follows, All
  moves every monitor together, and the wheel over the bar's own pieces still
  steps as before
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-008](docs/evidence/2026-11-25-cel-i-008-slider-wheel.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-009 — Brightness gaps after CEL-I-007 and CEL-I-008

- **Status:** deferred
- **Related implementation:** CEL-I-009 (the brightness popup)
- **Requires:** the deployed shell after the landing of CEL-I-009; a session
  with one DDC monitor for the first check (or one output's monitor alone),
  two monitors for the second
- **Procedure:** (1) with the single-slider popup, drag the slider quickly and
  release; watch it for ten seconds. (2) Set two monitors to 100 % and 99 %,
  then turn the wheel one notch up over All
- **Pass condition:** (1) the slider stays where it was released; (2) both
  monitors end at 100 %
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-009](docs/evidence/2026-11-25-cel-i-009-brightness-gaps.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-010 — Removing notifications and clearing the list

- **Status:** deferred
- **Related implementation:** CEL-I-010 (the Notifications page: a close
  button on every row, the clear-all bar, the history marked read when the page
  is seen)
- **Requires:** the deployed shell after the landing of CEL-I-010, with a few
  notifications live and a few ended (for example posted with `notify-send`)
- **Procedure:** (1) post a notification while the page is closed, so the bell
  shows its dot, then open the page. (2) Press the x of a finished row and of
  a live one (its banner, if on screen, goes too). (3) Move over and Tab to an
  x. (4) Press "Borrar todo" with a banner on screen. (5) With reduced motion
  on, remove a row
- **Pass condition:** (1) the dot is gone as the window opens and does not
  flash on again; (2) each row folds away and the rows below rise; (3) the x
  shows its hover plate and its focus ring; (4) every row and the banner go and
  the window narrows to its smallest width on a short spring, showing "Sin
  notificaciones"; (5) the row goes without sliding
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-010](docs/evidence/2026-11-26-cel-i-010-notifications.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-002 — The volume menu grows out of the bar's end capsule

- **Status:** obsolete
- **Related implementation:** CEL-D-002 (the capsule sheet and the volume menu
  as its first content;
  [design](../docs/superpowers/specs/2026-11-25-celestina-capsule-sheets-design.md),
  [plan](../docs/superpowers/plans/2026-11-25-celestina-capsule-sheets-plan.md))
- **Requires:** the deployed shell after the landing of CEL-D-002, the
  `volume` piece in the bar, an application playing sound, and a second
  output for the last step
- **Procedure:** press the volume piece. Look at the opening and at the bar's
  icons cut by the menu's edge. Press a cut icon. Unfold every section of the
  menu and scroll it. Turn the wheel over a slider. Drag a slider. Press
  Escape, then open the menu again and press outside it. Open the menu on one
  output, then on the second
- **Pass condition:** the end capsule grows into the menu with a small bounce
  and the row of icons stays where it was; icons cut by the menu's edge blur
  and fade toward the edge, and a cut icon still opens its menu; the
  spotlight CEL-D-002 first drew under the volume piece was replaced by the
  focus indicator in CEL-D-003 (see VAL-CEL-D-003); with every section
  unfolded the menu scrolls; the wheel over a slider moves the slider and does not scroll the
  menu; Escape and a press outside close it; dragging a slider shows no
  on-screen display; opening the menu on the second output closes the first
- **Result:** obsolete, not run: the author closed it on 2026-12-05 because a later unit changed or removed the behaviour it checks
- **Evidence:** [CEL-I-054](docs/evidence/2026-12-05-cel-i-054-obsolete-validations.md)

## VAL-CEL-D-003 — Every piece's menu grows out of its capsule

- **Status:** deferred
- **Related implementation:** CEL-D-003 (the brightness, session and page
  menus of the bar's pieces as capsule sheets, the level and session
  `xdg_popup` paths removed;
  [design](../docs/superpowers/specs/2026-11-25-celestina-capsule-sheets-design.md),
  [plan](../docs/superpowers/plans/2026-11-25-celestina-capsule-sheets-plan.md))
- **Requires:** the deployed shell after the landing of CEL-D-003, the
  default bar (workspaces, notifications, sysmon, volume, brightness,
  clipboard, session), a monitor that answers DDC for the brightness piece,
  and a second output for the last step
- **Procedure:** press each piece in turn: brightness, session, sysmon,
  clipboard, the network and bluetooth pieces, the clock, the notifications
  bell. While one sheet is open, press another piece of the same capsule.
  Open the session list and press Lock, then press Restart and read the
  confirm card. Press the overflow button of a page sheet. With a sheet open
  on one capsule, press a piece of the other capsule. With a menu open, look
  at the other pieces of its capsule and at the open piece, then close the
  menu
- **Pass condition:** each piece opens its own sheet out of its capsule and
  the Island pill does not open; switching between two pieces of one capsule
  is one motion of the same panel; Lock locks the session at once and a
  dangerous row (Log out, Restart, Shut down) still asks first; the overflow
  button opens its menu over the sheet, under the button; with a menu open,
  the other pieces of its capsule dim, the open one keeps its grey pill and
  there is no light under it, and the pieces return to full opacity when the
  menu closes; a press on another capsule closes
  the open sheet, then opens that capsule's sheet; tray item menus and the
  Island's own menu still open as popups
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-003](docs/evidence/2026-11-25-cel-d-003-menus-as-sheets.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-004 — One centre capsule with time, date and weather

- **Status:** deferred
- **Related implementation:** CEL-D-004 (the Island capsule shows the time,
  the date and the weather; a click on it opens the clock page; the clock
  and weather pieces leave the default centre;
  [design](../docs/superpowers/specs/2026-11-25-celestina-capsule-sheets-design.md),
  [plan](../docs/superpowers/plans/2026-11-25-celestina-capsule-sheets-plan.md))
- **Requires:** the deployed shell after the landing of CEL-D-004, the
  author's `~/.config/celestina/shell.json` with `"centre": []` (today
  `["weather","clock"]`), no `weather` or `clock` piece placed in any zone,
  and a location for the weather (the weather is read whenever a location is
  set)
- **Procedure:** set `"centre": []` in the shell's config and restart the
  shell. Read the centre capsule. Press the capsule once
- **Pass condition:** the centre reads `HH:MM`, the date and the weather (an
  icon and the temperature); a click opens the calendar (the clock page)
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-004](docs/evidence/2026-11-25-cel-d-004-centre-capsule.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-005 — The workspaces list

- **Status:** deferred
- **Related implementation:** CEL-D-005 (a press on the workspaces piece
  opens a list sheet with one row per workspace of the output, its windows'
  icons and the current one marked; a click focuses a workspace and closes
  the list; the wheel over the piece steps workspaces, open or not;
  [design](../docs/superpowers/specs/2026-11-25-celestina-capsule-sheets-design.md),
  [plan](../docs/superpowers/plans/2026-11-25-celestina-capsule-sheets-plan.md))
- **Note:** since CEL-D-022 a right click on the piece opens mission control
  (see `VAL-CEL-D-022`); the list's left click is unchanged
- **Note:** since CEL-D-027 a right click on a row of the list unfolds it (see
  `VAL-CEL-D-027`); the left click is unchanged
- **Requires:** the deployed shell after the landing of CEL-D-005, the
  `workspaces` piece in the bar, and windows on at least two workspaces
- **Procedure:** press the workspaces piece at the start of the bar. Read the
  list against the workspaces and windows of that output. Click another row.
  Open the list again and turn the wheel over the piece; close it and turn
  the wheel once more
- **Pass condition:** the list matches the output's workspaces and windows
  (one row each, the icons of its windows, the empty-workspace label on an
  empty one, the current row in the soft accent with its border); a click
  on a row focuses that workspace and closes the list; the wheel moves the active
  workspace one step per notch, clamped at the first and last, with the list
  open or closed, and never closes the list
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-005](docs/evidence/2026-11-25-cel-d-005-workspaces-list.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-007 — The open piece keeps one pill and the others stay at full opacity

- **Status:** deferred
- **Related implementation:** CEL-D-007 (with a capsule sheet open, the other
  pieces of its row are painted at their normal opacity, not dimmed; the open
  piece shows only the sliding indicator pill and never its own hover or
  press plate)
- **Requires:** the deployed shell after the landing of CEL-D-007 and a bar
  capsule with at least two pieces that open a sheet (the volume and
  brightness pieces)
- **Procedure:** press the volume piece. Read the other pieces of its row.
  Move the pointer over a neighbouring piece that opens a sheet and press it,
  then watch the switch. Leave the pointer on the open piece, then press it
  to close the sheet
- **Pass condition:** with a sheet open, the other pieces are at full opacity
  (the blurred edge where the sheet's window cuts the row is unchanged);
  switching to a hovered piece shows one pill travelling, never a fixed hover
  pill under it as well; hovering the open piece adds nothing; after the
  close the piece under the pointer shows its hover again
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-007](docs/evidence/2026-11-26-cel-d-007-focus-tweaks.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-008 — The capsule keeps its row and the open piece becomes the menu's subtitle

- **Status:** obsolete
- **Related implementation:** CEL-D-008 (a sheet is never narrower than its
  capsule, so every other piece of the row stays visible and clickable; the
  piece a sheet opens on leaves its capsule and the others close over its
  slot; its icon and text fly down into the menu's subtitle and fly back up
  to the slot when the sheet closes or switches)
- **Requires:** the deployed shell after the landing of CEL-D-008 and a bar
  capsule with at least three pieces, two of which open a sheet (the volume
  and the session pieces)
- **Note:** since CEL-D-014 the piece stays in its slot; the slot, subtitle-gesture
  and crossfade parts of this procedure no longer apply
- **Procedure:** press the volume piece and watch it. Read the row and the
  top of the sheet. Press the session piece in the same capsule, then press
  outside the sheet. Press the volume piece again, move the volume with the
  wheel while the sheet opens, and close it with Escape. With a sheet open,
  turn the wheel and right-click over its subtitle row (the workspaces sheet
  and the volume sheet), then click the subtitle. Open a sheet on the system
  load or the clock and watch the text. Open a sheet on the only piece of a
  capsule if the layout has one
- **Pass condition:** the volume icon and its percentage fly from the bar to
  the top of the sheet, growing and turning bolder, while the row closes over
  its slot with no gap; the sheet is never narrower than the row, and every
  other piece stays visible and answers a press; the subtitle shows the same
  icon and percentage and follows the wheel; the switch flies the old piece
  back up while the new one flies down, never painting a piece twice or
  leaving a gap; on close the slot reopens at once and the piece flies back
  and lands on it without a jump; a piece with no text shows the menu's name
  in the subtitle and flies only its icon; a sheet on the only piece of a
  capsule keeps a 40 px row; with reduced motion nothing flies and nothing
  slides; over the open sheet's subtitle the wheel steps the workspaces or the
  volume as it did over the piece, a right click mutes, and a click closes the
  sheet; the system load and the clock fly their text to the subtitle
- **Result:** obsolete, not run: the author closed it on 2026-12-05 because a later unit changed or removed the behaviour it checks
- **Evidence:** [CEL-I-054](docs/evidence/2026-12-05-cel-i-054-obsolete-validations.md)

## VAL-CEL-D-009 — Each capsule menu is its own window, lined up with its capsule

- **Status:** deferred
- **Related implementation:** CEL-D-009 (a capsule's menu is a window of its
  own under the bar, sized to its content and lined up with the capsule's
  outer edge: the right edge for the end capsule, the left edge for the start
  capsule; it grows out of the open piece's pill and folds back into it; on a
  switch the old window folds while the new one grows)
- **Requires:** the deployed shell after the landing of CEL-D-009 and a layout
  whose end capsule holds the energy (power profile), Bluetooth, brightness
  and system load pieces, and whose start capsule holds the notifications piece
- **Note:** since CEL-D-015 a switch inside one capsule is one window that travels
  to the new menu's shape; the "exactly two windows" step is superseded by
  `VAL-CEL-D-015`; since CEL-D-017 a window opens next to its piece instead of
  on its capsule's outer edge (see `VAL-CEL-D-017`)
- **Procedure:** open the energy menu, then the Bluetooth, brightness and
  system load menus one by one, and read each window's edges and the space
  under its last row. Open a menu on the start capsule (notifications). Open
  a menu and watch it grow out of its piece. Switch to another piece of the
  same capsule while a menu is open. Close the menu by pressing outside it
- **Pass condition:** every window sits under the bar with its right edge on
  the end capsule's right edge (the left edge on the left edge for the start
  capsule), is as wide and as tall as its content needs (the energy window
  clearly narrower than the system load one, with no empty area under its
  rows), grows out of the open piece's pill on the spring and folds back into
  the piece's slot on close; during a switch exactly two windows show for
  about 150 ms (the old one folding, the new one growing) and one afterwards
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-009](docs/evidence/2026-11-26-cel-d-009-menu-windows.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-011 — Tray icons resolve and tray menus open

- **Status:** deferred
- **Related implementation:** CEL-I-011 (the tray's icons and menus: the
  item's own icon directory, a fallback glyph, `ContextMenu` for an item
  with no dbusmenu or a failed layout, `ItemIsMenu` on the left click, a menu
  that fills late)
- **Requires:** the deployed shell after the landing of CEL-I-011, with Steam,
  Discord, nm-applet, blueman, solaar and shelly running, and none of them
  listed in `bar.tray_hidden`
- **Procedure:** (1) look at the six icons in the bar; none may be blank, and
  an app whose icon the shell cannot find shows the grey window glyph.
  (2) Right click each one. (3) Left click the ones that are only a menu
  (nm-applet and blueman usually are). (4) Open the menu of one, close it
  with Escape, open it again. (5) Install a new icon theme, restart nothing,
  and note whether an app that changes its icon picks it up
- **Pass condition:** (1) every item shows an icon or the grey glyph, never
  an empty slot. (2) each right click shows a menu under the pointer: the
  shell's own for apps with a dbusmenu, the app's for Steam and Discord. (3)
  the left click shows the menu and does not raise a window. (4) the menu
  opens and closes each time, as a window or a card and never as a second
  menu beside it (see `VAL-CEL-D-016`). (5) a theme
  installed after the shell started is not seen until the shell restarts: that
  is the known limit (the `freedesktop-icons` cache), not a failure
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-011](docs/evidence/2026-11-26-cel-i-011-tray-fixes.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-017 — The launcher scrolls

- **Status:** deferred
- **Related implementation:** CEL-I-017 (the launcher lists every answer;
  the wheel scrolls the list; a keyboard move keeps the selected row in view;
  a thin bar shows while it moves)
- **Requires:** the deployed shell after the landing of CEL-I-017
- **Procedure:** open the launcher with an empty field; turn the wheel over
  the list; hold Down for two seconds; type one letter
- **Pass condition:** the list scrolls smoothly past the first eight
  applications and a thin bar shows at its right edge, then fades; the
  selected row and its focus ring stay inside the card while Down repeats;
  typing brings the list back to its top
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-017](docs/evidence/2026-11-27-cel-i-017-scrolling.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-016 — The launcher's calculator

- **Status:** deferred
- **Related implementation:** CEL-I-016 (a typed expression shows its result
  as the launcher's first row; Enter copies it as shown, marks it copied and
  closes the launcher 350 ms later)
- **Requires:** the deployed shell after the landing of CEL-I-016, with the
  clipboard duty on
- **Procedure:** open the launcher; type `(3+4)^2`; press Enter; paste into
  any text field; open the launcher again and type `sqrt(2)/2`, then `2+`
- **Pass condition:** the first row reads `= 49` and Enter shows the copied
  mark before the launcher closes; the paste is `49`; `sqrt(2)/2` shows
  `0,707106781187`; `2+` shows no calculator row
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-016](docs/evidence/2026-11-27-cel-i-016-calculator.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-015 — The launcher's search

- **Status:** deferred
- **Related implementation:** CEL-I-015 (the launcher reads the Spanish
  names and keywords of the desktop files, matches words in any order, one
  typo and Spanish category words, and orders the list by how often and how
  recently each application was opened)
- **Requires:** the deployed shell after the landing of CEL-I-015, with the
  author's Flatpak applications installed
- **Procedure:** open the launcher; type the Spanish word for browser, then
  a word of an application's name with two letters swapped, then two words
  of an application's generic name in reverse order; open an application a
  few times and reopen the launcher with an empty field
- **Pass condition:** the browser word lists every installed browser (Zen,
  Floorp, LibreWolf); the typo still finds the application; the reversed
  words find it; the application opened most moves to the top of the empty
  list
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-015](docs/evidence/2026-11-27-cel-i-015-search.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-014 — The launcher's quick clear

- **Status:** obsolete
- **Related implementation:** CEL-I-014 (holding Backspace for 600 ms sweeps
  the launcher's query and empties it; a clear button sits in the field while
  it holds text; Ctrl+Backspace and Ctrl+Delete delete a word in every field)
- **Requires:** the deployed shell after the landing of CEL-I-014
- **Note:** since CEL-I-019 a held Backspace deletes one letter on each key
  repeat and nothing sweeps (see `VAL-CEL-I-019`); the related implementation
  above describes CEL-I-014 as it landed
- **Procedure:** open the launcher; type a word and press the clear button;
  type two words and press Ctrl+Backspace
- **Pass condition:** the button shows only with text and empties the field;
  Ctrl+Backspace removes the last word
- **Result:** obsolete, not run: the author closed it on 2026-12-05 because a later unit changed or removed the behaviour it checks
- **Evidence:** [CEL-I-054](docs/evidence/2026-12-05-cel-i-054-obsolete-validations.md)

## VAL-CEL-I-013 — The chevron's plate and its window's place

- **Status:** deferred
- **Related implementation:** CEL-I-013 (the chevron's glyph sits and turns
  in the middle of its 32 px plate; the hidden-apps window opens centred
  under the chevron, 8 px under the bar, 16 px from the screen's sides)
- **Requires:** the deployed shell after the landing of CEL-I-013, with at
  least one tray app hidden and pieces after the tray in its capsule
- **Procedure:** hover the chevron; press it and watch the glyph turn; look
  where the window opens; close it; repeat on the output's right end if a
  layout puts the tray there
- **Pass condition:** the glyph sits in the middle of the hover and open
  plate, which matches a tray icon's; it turns about its own centre; the
  window opens under the chevron, centred on it, and stays 16 px inside the
  screen
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-013](docs/evidence/2026-11-27-cel-i-013-chevron-fixes.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-012 — The collapsible tray

- **Status:** deferred
- **Related implementation:** CEL-I-012 (a chevron at the tray's left end opens
  a 240 px window of the hidden apps (280 px since
  CEL-D-016), lined up with the right capsule's right
  edge; every app's menu ends with an entry that hides it from the bar or shows
  it again; the 7 px attention dot on the chevron)
- **Requires:** the deployed shell after the landing of CEL-I-012, with Steam,
  Discord, nm-applet, blueman and solaar running, a bar whose end zone keeps
  the `tray` piece, and two outputs for step (7)
- **Procedure:** (1) with the default layout, look at the bar: nm-applet and
  blueman are hidden, so the chevron shows. (2) Press the chevron: the window
  grows under it, the glyph turns and the chevron stays lit; press it again or
  press Escape. (3) Right click a bar icon (Steam): its menu ends with a line
  and "Ocultar de la barra"; choose it. (4) Open the window: Steam is there.
  Right click its row: the menu ends with "Mostrar en la barra"; choose it.
  (5) Make an app that is hidden ask for attention (a Discord message, or
  nm-applet with a pending connection): the 7 px dot shows on the chevron and
  the row carries the attention label. (6) Open the menu of a row and press
  Escape: the card folds first, the window stays (since CEL-D-016 an app's
  menu is a card under its row; see `VAL-CEL-D-016`); press Escape again. (7) On
  two outputs press the chevron of one: the window opens on that output only;
  hide an app there and look at the other bar. (8) Show every hidden app: the
  window and the chevron go. (9) Repeat steps (2) and (3) with reduced motion
  on
- **Pass condition:** (1) the chevron shows while an app is hidden and goes
  when none is. (2) the window's right edge matches the capsule's
  right edge, its top sits 8 px under the bar, the glyph turns on a spring and
  the box stays lit while it is open. (3) the icon leaves its slot on the
  slot spring and the neighbours close up; the menu of an app with no dbusmenu
  is a card holding only that entry. (4) the row leaves the window and the
  icon enters the bar. (5) the dot shows only while a hidden app asks for
  attention, and the row's attention label shows whole (a long title ends
  in an ellipsis). (6) Escape folds the card
  first. (7) the window lives on the pressed output, and the other bar follows
  the new list. (8) the last show closes the window and folds the chevron out.
  (9) with reduced motion the glyph flips and nothing springs
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-012](docs/evidence/2026-11-26-cel-i-012-collapsible-tray.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-010 — A menu window blurs out towards its piece and the piece crossfades

- **Status:** obsolete
- **Related implementation:** CEL-D-010 (a closing menu window blurs, fades and
  shrinks towards its piece in 260 ms; the open piece no longer flies: it fades
  out of the bar, blurred and sinking, when its menu opens, and fades back in
  from the bar's bottom edge from the first frame of the close; the subtitle is
  never hidden)
- **Requires:** the deployed shell after the landing of CEL-D-010 and a layout
  whose end capsule holds the energy (power profile) and system load pieces
- **Note:** since CEL-D-014 the piece stays in its slot; the slot, subtitle-gesture
  and crossfade parts of this procedure no longer apply
- **Note:** since CEL-D-015 a switch inside one capsule is one window that travels,
  not an old window blurring out while a new one grows; that switch step is
  superseded by `VAL-CEL-D-015`
- **Note:** since CEL-D-013 a menu window closes by gathering into a drop that
  rises into its capsule, not by blurring and shrinking towards its piece; the
  close step is superseded by `VAL-CEL-D-013`
- **Procedure:** open the energy menu and close it by pressing outside it;
  open the system load menu and close it with Escape; with one of them open,
  press another piece of the same capsule (a switch); open and close a menu
  again quickly; repeat once with reduced motion on
- **Pass condition:** on close the window blurs out and shrinks towards its
  piece while the piece fades in at its place from the bar's bottom edge, with
  no step out of order (the piece is not back after the window has gone, and
  nothing flies between the window and the bar); on open the piece fades out
  of the bar blurred and sinking while its slot closes; on a switch the old
  window blurs out while the new one grows and the old piece fades back in;
  Escape closes the same way; with reduced motion nothing blurs or moves and
  the opacities still fade; at rest nothing moves
- **Result:** obsolete, not run: the author closed it on 2026-12-05 because a later unit changed or removed the behaviour it checks
- **Evidence:** [CEL-I-054](docs/evidence/2026-12-05-cel-i-054-obsolete-validations.md)

## VAL-CEL-D-011 — Notifications and the level display come out of the Island

- **Status:** deferred
- **Related implementation:** CEL-D-011 (a notification is the Island growing
  into a notice; older live ones wait as sheets under it and fan out under the
  pointer; right click or wheel up closes a notice, middle click closes all;
  `osd.position: "island"` shows the level inside the Island; an open Island
  page shows the newest notice as a card at its top)
- **Requires:** the deployed shell after the landing of CEL-D-011 on the
  author's session with three monitors; a copy of `shell.json` to restore
- **Procedure:** (1) In `~/.config/celestina/shell.json` set the OSD block to
  `"osd": { "position": "island", "timeout_ms": 1500, ... }`, keeping its
  other keys (`kinds` and the rest) as they are. (2) With the Island at rest, send `notify-send -A reply=Reply -A
  archive=Archive "Title" "A body long enough to take two lines"` and look at
  the Island grow into the notice; leave it to expire and look at it shrink back
  into the clock. (3) Send three notifications in a row: the newest is the
  notice with two thin sheets under it; move the pointer over it and the
  sheets fan out as full notices; move away and wait: they fold back. (4)
  With the fan open, right click one notice, then wheel up over another, then
  middle click: each closes what it points at, the last closes every one.
  (5) Turn the volume up three steps with the keys: the Island shows the level
  (icon, track, percentage) and goes back to the clock after the timeout; send a
  notification during it and check that the notice waits until the level has
  gone. (6) Click the Island to open the Clock page and send a notification: it
  shows as a card at the top of the page, the page grows by its height, and its
  button and close button work; close the page with the notification still
  live: the Island grows into the notice. (7) Move the focus to another
  monitor and send a notification: it grows on the focused monitor's Island and
  the other monitors keep their clock. (8) Open a fullscreen window (a video),
  send a notification and check that it shows over it. (9) Repeat (2) and (3)
  with reduced motion on. (10) Set `"position": "bottom"` again and check that
  the level display is back at the bottom of the screen
- **Pass condition:** the Island grows from its own place and the notice
  settles at the top (y 8) with no second capsule behind it; the clock is back
  at its place after the shrink with no jump; sheets, fan, right click, wheel
  up and middle click behave as described; the level shows in the Island and a
  notice waits for it; the card sits at the top of the page without overflow;
  the notice follows the focused monitor only; it shows over a fullscreen
  window; with reduced motion nothing blurs or moves and the faces still fade;
  at rest nothing moves and no frame is drawn
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-011](docs/evidence/2026-11-26-cel-d-011-island-notices.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-018 — A held key repeats

- **Status:** deferred
- **Related implementation:** CEL-I-018 (a held key repeats at the
  compositor's delay and rate in text fields, sliders, the launcher's rows
  and the menus' Up and Down; keys that act on their press act once; polkit's
  and the session lock's password fields do not repeat)
- **Requires:** the deployed shell after the landing of CEL-I-018
- **Procedure:** (1) open the launcher and hold a letter, then tap and hold
  Backspace. (2) Hold Down, then Up, over the launcher's rows. (3) Focus a
  slider in a menu window (volume or brightness) with Tab and hold an arrow.
  (4) In a bar menu, hold Down. (5) Hold Return on a launcher row; hold
  Escape with a menu open over a menu window; in the overview hold Tab
- **Pass condition:** (1) after the usual delay the letter keeps typing at
  the rate of the other applications; a tap deletes one letter and a hold
  keeps deleting at that rate (since CEL-I-019). (2) the selection keeps
  walking and wraps at the ends. (3) the slider keeps stepping. (4) the focus
  keeps moving down the entries. (5) Return launches the application once; Escape closes one
  level only; the overview switches once
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-018](docs/evidence/2026-11-27-cel-i-018-key-repeat.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-012 — The launcher's tabs and grid

- **Status:** deferred
- **Related implementation:** CEL-D-012 (the launcher opens on Recents,
  offers All and a tab per group of applications, and shows any tab or
  search as a list or a six-column grid whose choice it remembers)
- **Requires:** the deployed shell after the landing of CEL-D-012
- **Procedure:** (1) open the launcher; (2) click All, then press Ctrl+Tab
  twice and Ctrl+Shift+Tab once, then Alt+5; (3) type a word while a group is
  open, then click that group's tab; (4) press Ctrl+G, move with the four
  arrows with the field empty, then type a letter and press Left; (5) close
  and reopen the launcher; (6) click the view button
- **Pass condition:** (1) it opens on Recents with the applications used
  most first, and the open tab shows its label; (2) each switch shows its
  tab's applications from the top, the label moving to the open tab, and
  Alt+5 opens the fifth tab; (3) the tab row dims while the word is typed and
  the click empties the field and shows the group; (4) a six-column grid
  shows, the arrows move the selection by a cell and by a line, and with text
  Left moves the caret; (5) it reopens on Recents in the grid; (6) it is back
  to the list, and the card never changes size
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-012](docs/evidence/2026-11-27-cel-d-012-tabs-grid.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-014 — The open piece stays in its slot

- **Status:** deferred
- **Related implementation:** CEL-D-014 (the open piece stays in its slot with
  the grey pill and its content at 80 %; the pill slides on a switch and fades
  on the close; no hover fill on the open piece; its gestures are its own; the
  window's header row is a title)
- **Requires:** the deployed shell after the landing of CEL-D-014 and a layout
  whose end capsule holds volume, brightness and the tray
- **Note:** since `CEL-D-020` the pill is 32 px tall and shows anywhere in the
  piece's cell (see `VAL-CEL-D-020`)
- **Procedure:** (1) open the volume menu, hover and press the open piece, and
  turn the wheel on it; (2) switch to brightness; (3) right-click the volume
  piece; (4) open the chevron's window; (5) close with Escape and by pressing
  outside; (6) repeat once with reduced motion
- **Pass condition:** the bar never shows a gap; the pill sits behind the open
  piece and slides to the new one; no darker plate appears on hover; a click
  on the open piece closes the menu; the pill fades and the piece is at full
  opacity once the window has gone; with reduced motion everything changes at
  once; at rest nothing moves
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-014](docs/evidence/2026-11-27-cel-d-014-piece-in-slot.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-015 — A menu switch is one window that travels

- **Status:** deferred
- **Related implementation:** CEL-D-015 (a switch between two menus of one
  capsule is one window that travels to the new menu's shape in 300 ms while
  the old content blurs out and the new one sharpens in; the pill slides to the
  new piece; a menu opened on another capsule opens at once while the old
  window closes; a request on the capsule of a closing window travels from the
  shape shown instead of opening a second window)
- **Requires:** the deployed shell after the landing of CEL-D-015 and a layout
  whose end capsule holds network, Bluetooth, volume and brightness, and whose
  start capsule holds the notifications bell
- **Procedure:** (1) open the network menu and switch to Bluetooth, volume and
  brightness one by one, fast and slowly; (2) with a menu open in the end
  capsule, press the bell, then press the end capsule's piece again; (3) press
  outside to close a menu and press its piece again before the close ends;
  (4) press volume, the bell and volume again within a quarter of a second;
  (5) repeat (1) once with reduced motion on
- **Pass condition:** during a switch there is one box on the capsule, which
  moves and resizes to the new menu while the old content blurs out and the new
  one sharpens in, and the pill is on the new piece; a menu on the other
  capsule opens while the old one closes, and no window is left on the first
  capsule; a press during a close brings the same window back from the shape it
  had, with no second window; a quick back and forth ends with the last menu
  alone; with reduced motion the window takes the new menu's size and
  content at once and nothing fades; at rest nothing moves
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-015](docs/evidence/2026-11-27-cel-d-015-travelling-switch.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-013 — A menu opens and closes as a drop

- **Status:** deferred
- **Related implementation:** CEL-D-013 (a menu window swells out of its piece
  as a round drop that hangs from the capsule on a thinning thread; the thread
  breaks, the drop falls a little, rounds off and opens into the window in 460
  ms, the content sharpening in from a blur; a close gathers the window into a
  round drop in 400 ms, the drop rises, meets a cone the capsule reaches down,
  merges and is absorbed, the open pill returning at 320 ms; the capsule, the
  thread and the window are one glass shape and the blur follows it; with
  reduced motion there is no drop and the window and its content fade in or out
  in 150 ms)
- **Requires:** the deployed shell after the landing of CEL-D-013 and a layout
  whose end capsule holds network, Bluetooth, volume, brightness, power profile
  and system load, whose start capsule holds the notifications bell, and which
  has a tray chevron; niri's blur on; a busy window or wallpaper behind the
  bar. The shell has one theme (dark), so there is no theme step
- **Procedure:** (1) open and close the menu of every piece of the end
  capsule, slowly and at your own pace, and the bell's menu and the tray
  chevron's window; watch the capsule's edge while a drop hangs from it and
  after; (2) with a menu open, press another piece of the same capsule during
  the swell, during the fall and after the window has opened; (3) with a menu
  open in the end capsule, press the bell; press the end capsule's piece
  again; (4) press outside to close a menu and press its piece again before
  the close ends; (5) press a piece and press it again at once, ten times;
  (6) repeat (1) once with reduced motion on; (7) repeat (1) on each of the
  three monitors, whatever their scales; (8) leave the shell alone for ten
  seconds after the last close
- **Pass condition:** the drop is one round shape that hangs from the capsule,
  with no seam, no darker band and no doubled tint where it meets the capsule
  or the thread; the capsule's straight edges keep their thickness with a menu
  open and with none; the thread breaks, the drop rounds off and opens into the window
  with the content sharpening in; a close gathers into a drop that rises and
  is absorbed, leaving the capsule bare; the blur behind the drop, the thread
  and the window follows their outline, with no blurred rectangle or dark halo
  around them; a switch during any phase travels from the shape shown, with no
  thread, tip or drop left behind; a menu on another capsule opens at once
  while the first one closes, each with its own drop; with reduced motion
  there is no drop and no neck and the window and its content fade together;
  the result is the same on every monitor; at rest nothing moves
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-013](docs/evidence/2026-11-27-cel-d-013-drop.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-017 — A menu opens next to its piece

- **Status:** deferred
- **Related implementation:** CEL-D-017 (a menu window opens next to its piece
  instead of on its capsule's outer edge: an end capsule's window starts 16 px
  before the piece and moves inward only as far as it must to stay inside the
  capsule's span; a start capsule's window ends 16 px after the piece by the
  same rule; a piece at the capsule's outer end keeps the old place)
- **Note:** since CEL-D-021 the system load piece has no digits; open the
  first piece's menu as written, and for the width change use a battery or
  level digit
- **Requires:** the deployed shell after the landing of CEL-D-017 and a layout
  whose end capsule holds the system load (CPU, RAM) first, then network,
  Bluetooth, volume and the session (power) piece last, and whose start capsule
  holds the notifications bell
- **Procedure:** open the CPU, RAM menu, a middle piece (Bluetooth) and the
  last piece of the end capsule (session), one by one, and open the bell's menu
  on the start capsule; read where each window sits against its piece
- **Pass condition:** each menu sits next to its piece and inside its capsule's
  span; the window of the first end piece starts 16 px before its piece,
  which is the capsule's left edge (the capsule's padding is 16 px), and ends
  short of the capsule's right edge; the last end piece's menu sits where it
  did (on the capsule's right edge); an open window keeps its x while a text
  in the bar changes width (a CPU or battery digit), and at rest nothing moves
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-017](docs/evidence/2026-11-27-cel-d-017-menu-from-icon.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-018 — The wallpaper is brightest behind the bar

- **Status:** deferred
- **Related implementation:** CEL-D-018 (the wallpaper surface draws a spotlight
  after the picture: one black fill from 52 px to the bottom of the picture,
  clear at 52 px and growing to 30 % by 200 px, then 30 % to the bottom; the lock screen's
  picture does not use this draw)
- **Requires:** the deployed shell after the landing of CEL-D-018 with the
  wallpaper duty on and a picture whose top edge is bright
- **Procedure:** look at the desktop with no window, then with a window under
  the bar, on each output, and at the lock screen
- **Pass condition:** the wallpaper is at full brightness behind the bar and
  visibly dimmer below it; no line where the dimming ends (about 200 px from
  the top), also on an output at a fractional scale such as 1.33; the lock screen's picture is unchanged
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-018](docs/evidence/2026-11-28-cel-d-018-wallpaper-spotlight.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-016 — An app's menu is a window or a card

- **Status:** deferred
- **Related implementation:** CEL-D-016 (a tray icon's menu on the bar opens as
  a capsule menu window next to its icon, 300 px wide, with the drop of
  `VAL-CEL-D-013`; in the hidden-apps window (now 280 px) an app's menu is a
  card that unfolds under its row while the other rows blur by distance, and
  on the Tray page it is a card under its row; submenus slide in with a back
  row; a long menu scrolls with the wheel and a thin bar, and the keyboard
  keeps the focused row in view; the shell entry "Ocultar de la barra" or
  "Mostrar en la barra" ends the first level; a menu that is slow to answer
  holds the drop, and one that never fills gives the shell entry alone after
  500 ms; no tray menu uses `xdg_popup` any more)
- **Requires:** the deployed shell after the landing of CEL-D-016, with Steam
  running and at least two more tray apps, one of them listed in
  `bar.tray_hidden` (nm-applet or blueman) and one app that has a submenu;
  a copy of `shell.json` to restore
- **Procedure:** (1) right click Steam's icon on the bar: read the window; open
  a submenu, go back with Left and with the back row, press Escape at the
  root. (2) open the menu again and press its icon: it closes, and the same
  press does not reopen it. (3) open a menu and press another icon of the same
  capsule. (4) choose an entry: the app acts and the window closes. (5) open
  the chevron's window and right click a hidden app's row: a card unfolds under
  it and the other rows blur more the further they are; open a submenu in the
  card, press Escape three times (back, fold, close). (6) with a card open,
  right click another row; choose "Mostrar en la barra" from a card: the app
  goes to the bar. (7) open and close menus from the bar and from the window
  twenty times each, and use the shell for a day with the journal open
  (`journalctl --user -f | grep -i dismissed`). (8) `celestina island open
  tray` and right click a row: a card unfolds in the page under the row;
  Escape folds it and the page stays. With ten or more tray apps, right click
  the last row. (9) repeat (1) and (5) with reduced motion on
- **Pass condition:** (1) the window is 300 px wide with 40 px rows, a check
  column, chevrons on submenus and the shell entry last after a divider; a
  submenu slides in and its first row is the back row; Left and Escape go back
  one level and Escape at the root closes. (2) a press on the icon closes the
  menu and does not reopen it. (3) the first window travels to the second
  icon's menu; where the second menu is slow to answer, the window keeps
  its size, empty, until the menu comes, and never folds away. (4)
  the entry reaches the app once, then the window closes. (5) the card is 264
  px wide under its row with a small gap, unfolds with a blur that sharpens,
  the rows stay sharp while the app answers and then blur at three levels, a long card scrolls with a thin bar, and the
  Escapes act in that order. (6) the first card goes at once; the app moves
  from the window to the bar. (7) no line "tray menu: dismissed by the
  compositor" appears (the Tray page's overflow menu may still log "menu:
  dismissed by the compositor"), and nothing animates at rest afterwards. (8)
  the page never shrinks while the card unfolds, the rows past the card leave
  as it reaches them, and it all comes back when it folds; on the last row of
  a full page the app's own menu opens instead of a card. (9) with reduced
  motion there is no drop, no slide, and the card appears and goes at once
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-016](docs/evidence/2026-11-27-cel-d-016-app-menus.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-019 — Minimized windows live in the corner

- **Status:** obsolete
- **Note:** since CEL-D-031 the shelf of minimized windows replaces the corner; this procedure is superseded by `VAL-CEL-D-031`.
- **Related implementation:** CEL-D-019 (a `celestina-corner` surface in the
  bottom-left corner of every output replaces the bar's bubbles: a concave
  scale at rest, a blur-only radial with every window on one arc, restore by
  click, the wheel turns the arc, and a dragged window shows where it will
  land)
- **Requires:** the fork with M13 installed and running (a new login after the
  install); the `celestina-corner` layer rule and the `minimize-drop-zone`
  block of the [README](README.md#the-corner-in-niris-configuration) in the
  live niri configuration (the author's edits); the deployed shell after the
  landing of CEL-D-019; Melibea running and `duties.bubbles` on; at least
  seven windows of different applications to minimize, a mouse with a wheel and
  a touchpad
- **Procedure:** the numbered steps below
  1. Rest: minimize one window and look at the three outputs; restore it.
  2. Open: put the pointer in the corner, over a busy window and over the
     wallpaper, then move it away slowly.
  3. Arc: minimize five windows and open the corner; minimize two more and
     turn the wheel both ways.
  4. Restore: on each output, click the main plate; open again and click a
     side plate.
  5. Drag: on each output, drag a window by its title bar into the corner and
     release it there; drag another, move it into the zone and out again, and
     release it outside.
  6. Fullscreen: make a window fullscreen and move the pointer into the corner.
  7. Look: open the corner and leave it at rest over light and over dark
     windows.
  8. Bar: look at the bar; start the shell with a `shell.json` whose `bar`
     zones still name `"bubbles"`.
  9. Duty: set `duties.bubbles` to `"off"`, then back to `"on"`, with the shell
     running.
  10. Reduced motion: switch it on and open, close, turn and drag again.
  11. Idle cost: start the shell with `celestina --metrics`, leave the radial
      closed for a while, then open and still, quit and read the report.
  12. After a drop: release a window in the zone and keep the pointer still,
      then move it out of the corner; release another one near the zone's
      edge, past the radial (180 to 200 px from the corner), and wait.
  13. Opening edge: open and close the radial several times over a light and
      over a dark window, watching the edge of the blur while it grows and
      shrinks.
  14. Wheel hardware: turn the arc with the real mouse wheel, notch by notch
      and fast, and with a two-finger scroll on the touchpad.
- **Pass condition:** each step meets the condition with its number
  1. With one minimized window the scale shows in the bottom-left corner of each
     of the three outputs and follows the monitor's corner; with none there is
     nothing.
  2. The pointer in the corner opens the radial; the blur fades to nothing by
     156 px with no line; no tint, no border; leaving by more than 20 px closes
     it.
  3. Five windows sit at the approved places; with seven, the wheel brings the
     hidden ones in; the order never changes; no "+N".
  4. A click on a main and on a side plate restores that window, travelling from
     that plate, on each output.
  5. Starting to drag a window opens the radial on the output under the pointer
     with the window's icon dimmed in the middle; it brightens inside the zone;
     dropping there minimizes and the window becomes the main one; dropping
     outside does nothing new.
  6. Over a fullscreen window the corner neither shows nor takes the pointer.
  7. The look is acceptable over light and over dark windows (the author
     accepted the nearly invisible plates over light on 2026-11-28).
  8. The bar no longer shows bubbles; a `shell.json` that still names
     `"bubbles"` starts cleanly.
  9. With the duty off there is no corner; back on, it returns without a
     restart.
  10. Nothing slides.
  11. With the radial closed, and with it open and still, the shell draws no
      frame.
  12. With the pointer in the corner the radial stays open after the drop, with
      the new window as the main one; it closes when the pointer leaves.
      Released past the radial, the radial stays open while the window lands
      as the main one, then closes after about a second.
  13. No hard edge of the blur is bothersome while the radial grows or shrinks.
  14. One notch moves every window one slot, a fast turn stays followable and
      the touchpad turns the arc under control, without spinning it.
- **Result:** obsolete, not run: the author closed it on 2026-12-05 because a later unit changed or removed the behaviour it checks
- **Evidence:** [CEL-I-054](docs/evidence/2026-12-05-cel-i-054-obsolete-validations.md)

## VAL-CEL-D-031 — Minimized windows live on the shelf

- **Status:** obsolete
- **Note:** since CEL-D-049 minimized windows live in the Island and there is
  no shelf
  ([ADR 0034](docs/decisions/0034-kept-windows-live-in-the-island.md));
  superseded by `VAL-CEL-D-049-9`.
- **Pass condition:** each numbered step below holds as written.
- **Related implementation:** CEL-D-031 (a `celestina-shelf` surface on the
  left edge of every output shows the minimized windows as still pictures in
  a column, centred below the bar, the newest on top; a peek over a covering
  window, click restores, the wheel, the drop gap and the bind's landing)
- **Requires:** the fork with `U06` installed and running (a new login after
  the install); the `celestina-shelf` layer rule, the `minimize-shelf` block
  and the `minimize-drop-zone` block of the
  [README](README.md#the-shelf-in-niris-configuration) in the live niri
  configuration (the author's edits); the deployed shell after the landing;
  Melibea running and `duties.bubbles` on; three outputs; nine windows, among
  them a browser and a game; a mouse with a wheel
- **Procedure:** the numbered steps below
  1. Three outputs: with windows minimized, each output shows the same column
     on its left edge, centred below the bar, the newest on top; an output
     whose strip a window covers shows the scale instead.
  2. Drop on each output: dragging a window shows the shelf there with a gap on
     top; released in the corner it travels to the gap and its picture turns
     into place; released outside nothing new happens.
  3. Restore on each output: a click on a thumbnail brings its window back,
     travelling from the thumbnail.
  4. The bind with a hidden shelf: the shelf comes out, the window lands in the
     gap, the shelf hides again after about a second.
  5. Peek: over a tiled window that covers the strip, the pointer in the corner
     brings the column out over the window on its band; it stays while the
     pointer is within the strip and hides when it leaves; a click beside a
     thumbnail does not reach the window.
  6. The look over light and over dark windows: the band has no edge, no tint;
     the thumbnails separate from the text behind them (the author accepted on
     2026-11-29 that the two farthest are hard to see over white).
  7. A browser and a game minimized: each shows its last picture; a window
     blocked by `block-out-from` shows a box with its icon.
  8. Nine windows: five full, two smaller and two faint; the wheel brings the
     others to the centre; the order never changes.
  9. Lock and unlock with minimized windows: after the unlock the pictures come
     back; nothing of a window shows on the lock screen.
  10. Hover and press: the thumbnail straightens and grows, then shrinks under
      the press.
  11. Fullscreen: over a fullscreen window the shelf neither shows nor takes the
      pointer.
  12. `duties.bubbles` off and on again; reduced motion on: nothing slides or
      turns, fades stay.
  13. Idle cost: with the shelf shown and still, hidden, and peeked and still,
      `celestina --metrics` reports no frame.
  14. The bar over a shown or peeked shelf: the band starts under the bar and
      the left capsule takes clicks. With any menu of the bar open (the
      workspaces list unfolded included) nothing of that output's shelf shows
      or takes a click; it returns when the menu closes; other outputs keep
      theirs.
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [ADR 0034](docs/decisions/0034-kept-windows-live-in-the-island.md);
  the unit's nest captures are in
  [the evidence record](docs/evidence/2026-11-30-cel-d-031-window-shelf.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-019 — A held Backspace deletes like any text box

- **Status:** deferred
- **Related implementation:** CEL-I-019 (a held Backspace in the launcher
  deletes one character on the press and one on each key repeat; the sweep of
  CEL-I-014 is gone)
- **Requires:** the deployed shell after the landing of CEL-I-019
- **Procedure:** open the launcher, type a sentence and hold Backspace to the
  end; type again, hold it and let go midway; do the same in a text box of
  another application and compare; type two words and press Ctrl+Backspace;
  type again and press the clear button; open the `Mod+K` selector, type, and
  hold Backspace
- **Pass condition:** one letter goes on the press, then, after the usual
  delay, one per repeat at the other application's pace; no blue band appears;
  letting go stops at once; the empty field keeps the launcher open;
  Ctrl+Backspace, the clear button and the selector work as before
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated and nested evidence is
  [CEL-I-019](docs/evidence/2026-11-28-cel-i-019-plain-backspace.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-020 — Every pixel of a capsule answers

- **Status:** deferred
- **Related implementation:** CEL-D-020 (each bar piece answers over the
  capsule's whole height and half of the gap on each side, the end pieces over
  the end padding too; the hover and open pill is 32 px tall; the session piece
  is 2 px wider, the tray's chevron 4 px narrower and shown tray icons 2 px
  further apart)
- **Requires:** the deployed shell after the landing of CEL-D-020 and the
  author's layout; for step 5, an unread notification and a paused clipboard
- **Procedure:** (1) hover along each capsule from end to end, at its top,
  middle and bottom; (2) open a menu, then click in the space between two
  icons, at a capsule's end and at its top edge; (3) open a menu and click
  between two capsules; (4) open the menus of the first, a middle and the last
  piece of the end capsule; (5) hover the notifications bell with a
  notification unread and the clipboard with recording paused
- **Pass condition:** a pill 32 px tall shows under the pointer everywhere in
  a capsule; a click in a former gap acts on the nearest piece and never closes
  the menu as a click outside (the open piece's own cell still closes its
  menu); a click between capsules closes it; the session and chevron pills are
  28 px wide and every other pill as wide as before; the pieces between the
  chevron and the session sit 2 px to the left of where they did, the system
  load 2 px to the right and the session glyph 1 px to the left, and each menu
  opens with its piece; the unread dot and the pause mark sit where they did
  and, with the pill showing, stick out a little above it, which the author
  accepts or asks to change. A pill under a resting pointer may stay on the old
  piece until the pointer moves, if the pieces move under it
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated and nested evidence is
  [CEL-D-020](docs/evidence/2026-11-28-cel-d-020-hit-cells.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-021 — The system load meters and the Wi-Fi icon

- **Status:** deferred
- **Related implementation:** CEL-D-021 (the system load piece draws the CPU
  and memory icons, each with a vertical meter in the colour of its own value,
  instead of text; a connected Wi-Fi's piece draws the `wifi` icon instead of
  signal bars)
- **Requires:** the deployed shell after the landing of CEL-D-021, `sysmon`
  and `network` in a zone of `bar`, a Wi-Fi connection and a way to load the
  CPU (a stress run)
- **Procedure:** read the two groups of the system load piece at rest. Load the
  CPU above 80 % and then above 90 %, and let it fall. Open the system menu and
  compare the figures in its subtitle with the meters. Look at the network
  piece with Wi-Fi connected, with Wi-Fi disconnected and with Wi-Fi off. With
  Wi-Fi connected again, open the network menu. Press both pieces and their
  neighbours. Look closely at the workspace dots and pill, the slider handles
  and the switch knobs: since the fill fix they draw about half a device px
  slimmer at the edge, without the points they had at top, bottom and sides
- **Pass condition:** the bar shows two icons with meters and no figure; only
  the loaded group turns blue from 80 % and red from 90 %; a meter moves in one
  step about every 10 s, without sliding; the menu's subtitle has both figures;
  a connected Wi-Fi shows the same arcs in the bar as in its menu's subtitle,
  disconnected shows them faint and off shows the unplugged icon; the page's
  rows keep their signal bars; the 4 px meters read sharp on each monitor's
  scale; both pieces are as easy to hit as their neighbours; dots, pills and
  handles read round and even, not thinner than wanted
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated and nested evidence is
  [CEL-D-021](docs/evidence/2026-11-28-cel-d-021-meters-wifi.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-024 — The capsule keeps its size under its menu

- **Status:** deferred
- **Related implementation:** CEL-D-024 (the glass of a capsule with a menu,
  of the drop and of the menu window is painted with its edge on the geometry,
  as the bar's own capsules are)
- **Requires:** the deployed shell after the landing of CEL-D-024, each of the
  author's monitor scales
- **Procedure:** open and close a menu from a piece of each capsule several
  times, watching the capsule's outline. Open a menu and switch to another
  piece of the same capsule. Watch the drop's thread and bulb as the window
  opens and closes, and look at the open window's edge
- **Pass condition:** no capsule grows or shrinks when its menu opens or
  closes; the drop shows no points, gaps or dark seam; the window, now half a
  device px slimmer at its edge than before (one when it fades on its own, as
  with reduced motion), reads sharp
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated and nested evidence is
  [CEL-D-024](docs/evidence/2026-11-29-cel-d-024-capsule-growth.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-022 — A right click on the workspaces piece shows its windows

- **Status:** deferred
- **Related implementation:** CEL-D-022 (a right click on the workspaces piece
  opens a menu window with this output's windows as icon and title tiles, one
  row per workspace; a click on a tile focuses its window)
- **Requires:** the deployed shell after the landing of CEL-D-022, the
  `workspaces` piece in the bar and windows on two or more workspaces of one
  output, one of them floating; a second output for step 8
- **Procedure:** (1) right-click the piece and read the rows against the
  output's workspaces and windows. (2) Hover a tile, then click one on another
  workspace. (3) Open the list with a left click, then right-click,
  left-click, and right-click twice. (4) With mission control open, open and
  close a window, tiled and floating, move the focus with the keyboard, then
  close every window of the output. (5) Right-click with no window on the
  output. Then, with the pointer resting on the piece, open a floating window
  from the keyboard and right-click without moving; close the menu, close that
  window from the keyboard and right-click again. (6) Open it with so many
  windows that it scrolls. (7) Tab to a tile and press Enter; open it again,
  use Shift+Tab and Escape. (8) Open it on the output that does not have the
  focus
- **Pass condition:** one row per workspace with windows, in niri's order,
  tiles in column order with the floating ones last, the active row marked and
  the focused window outlined; only the picture lightens on hover; a click
  focuses that window, switching workspace, and closes the menu; the list and
  mission control travel into each other on one window and a second right click
  closes it; the window updates in place and closes when the last window goes;
  with no window the right click does nothing; a right click with the pointer
  resting acts on the windows there are at that moment; a tall one scrolls; the
  keyboard reaches a tile; the menu of the output without the focus outlines no
  window
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated and nested evidence is
  [CEL-D-022](docs/evidence/2026-11-28-cel-d-022-mission-control.md), which
  lists the defects open at its landing: a moved window's tile stays lit until
  the next pointer event, and the keyboard focus ring crosses a tile's caption
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)
- **Note:** since `CEL-D-025` the keyboard focus ring goes around the whole
  tile ([evidence](docs/evidence/2026-11-29-cel-d-025-tile-focus-ring.md)). In
  step 7, check that it cuts neither the picture nor the caption. Since
  `CEL-D-026` a menu that scrolls follows the keyboard focus
  ([evidence](docs/evidence/2026-11-29-cel-d-026-menu-focus-scroll.md)): with
  the menu of step 6, Tab to the last tile and once more

## VAL-CEL-D-023 — The tiles of the mini mission control show their window

- **Status:** deferred
- **Related implementation:** CEL-D-023 (each tile of the mini mission control
  shows a still picture of its window, taken once per opening from niri's
  per-window capture; a tile without a picture keeps its icon)
- **Requires:** the deployed shell after the landing of CEL-D-023, the
  Melibea niri with `U05` installed and running (the next login after
  `scripts/install.sh`), real windows on two or more workspaces of one
  output; a 4K output and a second output for steps 4 and 5; a window whose
  process you can freeze (`kill -STOP`) for step 6
- **Procedure:** (1) right-click the workspaces piece and look at the tiles of
  the active and of a hidden workspace. (2) Close the menu and open it again
  after changing what a window shows. (3) Open a window with the menu up, and
  resize one. (4) On the 4K output, open the menu with several large windows
  and watch the opening for a hitch in the menu, the bar and a playing video.
  (5) With two outputs, open the menu on each. (6) Freeze a window's process,
  or suspend it (M12), and open the menu. (7) Lock the session with the menu
  open, then unlock. (8) Run a window under a `block-out-from` rule
- **Pass condition:** each tile shows its window, hidden workspaces included,
  with the focus outline and the hover above the picture; a new opening shows
  fresh pictures; a new or resized window gets or keeps a picture; the
  opening shows no hitch on 4K; each output shows its own pictures; a frozen
  window gives its last frame or keeps the icon and the menu stays usable; the
  lock hides the pictures at once and leaves none after the unlock; a blocked
  window keeps its icon
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated and nested evidence is
  [CEL-D-023](docs/evidence/2026-11-29-cel-d-023-window-thumbnails.md). The
  nest showed stand-in colour windows on one output at scales 1.5 and 1.0 and
  a stock niri without the protocol. It did not show real windows, 4K, two
  outputs, a frozen window, a lock with the menu open, Chromium or Electron,
  translucent or fullscreen windows, the opening's time cost, or the approved
  preview side by side
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-028 — The hidden-apps window blurs by distance and scrolls first

- **Status:** deferred
- **Related implementation:** CEL-D-028 (with an app's menu open as a card, the
  nearest row stays almost sharp and each further one blurs and fades more; in
  the hidden-apps window the card takes up to the window's height less its row,
  the wheel scrolls the window first and then the app's menu, and the window
  scrolls by itself to show the card it opens; it shows a thin scroll bar
  while it moves)
- **Requires:** the deployed shell after the landing of CEL-D-028 and six or
  more tray apps in `bar.tray_hidden`, one of them with a menu longer than the
  window (Steam)
- **Procedure:** (1) open the chevron's window and right click the first app:
  look at the rows below it; repeat on a middle row and on the last one.
  (2) Open the long menu on a row low in the list. (3) Turn the wheel down to
  the end, then up to the top, over the card and over a row. (4) Open the card
  from the keyboard (Menu key) and go down with the arrows past the window's
  end. (5) Open a submenu with many entries and go back. (6) Close the card and
  turn the wheel over a row. (7) Open a card on the Tray page. (8) Repeat (2)
  with reduced motion on
- **Pass condition:** the blur grows with the distance and the nearest row
  reads without effort; the window never grows past its height and shows the
  card it opens; going down the window moves until it cannot and only then the
  menu, and going up follows the same order (part of a tall card may leave the
  view while its menu scrolls up); the thin bar appears while the window moves
  and goes away; the keyboard keeps the focused entry in view; with
  no card the wheel over a row reaches that app; the Tray page card blurs by
  distance and scrolls as before
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated and nested evidence is
  [CEL-D-028](docs/evidence/2026-11-29-cel-d-028-tray-blur-wheel.md). It
  replaces the three blur levels of step 5 of `VAL-CEL-D-016`
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-029 — The hidden-apps window draws a card's fold at once

- **Status:** deferred
- **Related implementation:** CEL-D-029 (a second right click, or the Menu key,
  on the row whose card is open folds the card without waiting for the pointer
  to move)
- **Requires:** the deployed shell after the landing of CEL-D-029 and two or
  more tray apps in `bar.tray_hidden` that serve a menu
- **Procedure:** (1) open the chevron's window, right click an app and, without
  moving the pointer, right click its row again. (2) Focus a row with Tab,
  press the Menu key and press it again
- **Pass condition:** each second press folds the card on screen while the
  pointer and the keyboard stay still
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated and nested evidence is
  [CEL-D-029](docs/evidence/2026-11-29-cel-d-029-tray-fold-repaint.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-027 — A workspace unfolds in the workspaces list

- **Status:** deferred
- **Related implementation:** CEL-D-027 (a right click, or the Menu key or
  Shift+F10, on a row of the workspaces list widens the list from 240 to 780
  px and unfolds that row into a 330 px card with its windows' pictures, laid
  out as macOS does; the other rows blur by distance; the bar's layer surface
  grows, up to 70 % of the output, while the list needs the room;
  [design](../docs/superpowers/specs/2026-11-29-celestina-workspace-unfold-design.md))
- **Requires:** the deployed shell after the landing of CEL-D-027, the
  `workspaces` piece in the bar, and windows on two or more workspaces of one
  output
- **Procedure:** (1) open the list and right click a row with windows. (2)
  Right click it again, then press Escape, then right click another row. (3)
  Right click the row of an empty workspace. (4) Tab to a row, press Menu,
  then Shift+F10; Tab to a picture and press Enter. (5) With a row open, open
  and close windows on it until none is left. (6) Open the row on the 4K with
  enough workspaces for the list to scroll. (7) Click outside the list
- **Pass condition:** the list widens to 780 and the row's card shows its
  windows' pictures, sized as on screen and arranged the same way each time;
  the near row is almost sharp and the far ones blurred, never hidden while
  there is room; the count is the real total; a click on a picture focuses
  that window and closes the list; an empty row does nothing; the row folds
  when its last window goes; the list grows up to 70 % of the screen and keeps
  the open row in view; the bar never jumps and windows never move when the
  list grows or shrinks
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated and nested evidence is
  [CEL-D-027](docs/evidence/2026-11-29-cel-d-027-workspace-unfold.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-032 — Tray menus use the screen's height

- **Status:** deferred
- **Related implementation:** CEL-D-032 (a tray app's menu and the hidden-apps
  window are as tall as their content, up to 8 px from the bottom of the
  output, and scroll only past that)
- **Requires:** the deployed shell after the landing of CEL-D-032, an app with
  a long menu (Steam) in the bar and one in `bar.tray_hidden`
- **Procedure:** (1) right click the Steam icon in the bar. (2) Open the
  hidden-apps window and the menu of an app with a long menu. (3) Open a menu
  longer than the screen, or use a smaller output; turn the wheel and use the
  arrow keys. (4) Click below an open menu, outside it, then click a window at
  that point. (5) With a tall menu open, open the menu of another capsule. (6)
  Open the volume, notifications and network menus
- **Pass condition:** a menu that fits shows whole with no scroll; the
  hidden-apps window grows down and nothing scrolls while it fits; a longer one
  stops just above the bottom edge and scrolls; the click closes the menu and
  windows under that point take clicks again; nothing is cut half way down the
  screen while one menu leaves and the other arrives; the other menus look as
  before
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated and nested evidence is
  [CEL-D-032](docs/evidence/2026-11-30-cel-d-032-tall-tray-menus.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-034 — The chevron shows the app that arrived

- **Status:** deferred
- **Related implementation:** CEL-D-034 (when an app listed in
  `bar.tray_hidden` registers its icon, the tray's chevron shows that icon for
  2.8 s and goes back; no mark stays)
- **Requires:** the deployed shell after the landing of CEL-D-034 and apps in
  `bar.tray_hidden` that are not running (Steam, ZapZap)
- **Procedure:** (1) a minute after the shell starts, open Steam and look at the
  bar. (2) Open two hidden apps at once. (3) Open the hidden-apps window, then
  open another hidden app. (4) Restart the shell with the apps running
- **Pass condition:** the chevron turns into the app's icon and back, no other
  piece moves and nothing stays marked; two apps show one after the other; with
  the window open nothing peeks; a restart of the shell peeks nothing
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated and nested evidence is
  [CEL-D-034](docs/evidence/2026-11-30-cel-d-034-chevron-peek.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-033 — The keymap dot

- **Status:** obsolete
- **Related implementation:** CEL-D-033 (while a niri binding mode is active,
  a blue dot at the bottom right of every output grows under the pointer into
  a card of that mode's shortcuts; [README](README.md#user-contract))
- **Requires:** the deployed shell after the landing of CEL-D-033, the three
  outputs, and the
  [two changes in niri's configuration](README.md#the-keymap-dot-in-niris-configuration)
  plus the `hotkey-overlay-title` lines of `tools`, `bubbles` and `apps`
- **Procedure:** (1) press Mod+H: look at the three outputs and the screen
  edges, then press Escape. (2) Enter `apps`, `bubbles`, `monitor`, `size`,
  `window` and `tools`, and from `tools` the zoom with Z; on each, rest the
  pointer in the bottom right corner and read the card. (3) With a mode active,
  move the pointer into the corner, over the card, out and back quickly, then
  away. (4) Start a mode with the pointer already in the corner. (5) With a
  video or a game fullscreen on one output, enter a mode and open the card
  there. (6) Open the card over a white page, over a dark window and over the
  wallpaper. (7) Click and scroll just outside the corner square and beside the
  open card. (8) Change the volume with the card open. (9) Turn one monitor
  off and on during `size`. (10) Take a screenshot with a mode active. (11)
  Repeat (3) with reduced motion on
- **Pass condition:** no side light; a dot on each output only while a mode is
  active; every map shows its Spanish name, its chord and a row for each key
  that reads right; the card opens and closes without flicker or lag and the
  glass blurs what is behind it, with no sharp or blurred box left while it
  fades; the text reads on a white page; the dot and the card show over
  fullscreen; clicks outside the corner and the card reach the window; the
  keyboard shortcuts of the mode work as before; a monitor that returns has its
  dot again
- **Result:** obsolete, not run: the author closed it on 2026-12-05 because a later unit changed or removed the behaviour it checks
- **Evidence:** [CEL-I-054](docs/evidence/2026-12-05-cel-i-054-obsolete-validations.md)

## VAL-CEL-D-037 — The keymap capsule

- **Status:** deferred
- **Related implementation:** CEL-D-037 (the dot of an active binding mode is a
  small glass capsule holding a blue pill)
- **Requires:** the deployed shell after the landing of CEL-D-037 and a restart
- **Procedure:** (1) press Mod+H and look at the corner of each output, over
  the wallpaper, a dark window and a white page. (2) Rest the pointer on the
  capsule, then move it away. (3) Leave the mode with Escape
- **Pass condition:** the capsule reads as a piece of the bar, with no ring and
  no glow; its glass has no box around it as it appears or leaves; it grows into
  the card and back without a jump
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-037](docs/evidence/2026-11-30-cel-d-037-keymap-capsule.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-035 — The media capsule

- **Status:** deferred
- **Related implementation:** CEL-D-035 (the media piece is a capsule after the
  start capsule, with waves and a running title)
- **Requires:** the deployed shell after the landing of CEL-D-035 and a restart,
  and a player (a browser tab or a music app) with a long title and a cover
- **Procedure:** (1) play and look at the capsule on each output. (2) Pause for
  a minute and play again. (3) Click the title, then the button; middle click
  both. (4) Open the Island and a notification while the title runs. (5) Cover
  the output with a fullscreen window and come back. (6) Close the player.
  (7) Repeat (1) with reduced motion on
- **Pass condition:** the capsule matches the approved preview and sits after the
  start capsule with nothing overlapping; the waves are smooth, with no spike or
  flicker, and rest low in pause; the title runs, keeps its place when other
  capsules move and returns to its start in pause; the clicks do what they say;
  with no player there is no capsule; the machine does not run warmer or louder
  while music plays
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated and nested evidence is
  [CEL-D-035](docs/evidence/2026-11-30-cel-d-035-now-bar.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-036 — The media menu card

- **Status:** deferred
- **Related implementation:** CEL-D-036 (the media menu is a card that the
  cover fills, with waves as its progress)
- **Requires:** the deployed shell after the landing of CEL-D-036 and a restart,
  and two players (a browser tab and a music app), one with a long title and a
  cover and one without a cover
- **Procedure:** (1) play and open the menu from the capsule on each output.
  (2) Compare a cover, a very light cover and no cover. (3) Use previous,
  play/pause, next, the overflow button and a player row, by pointer and by
  keyboard. (4) Pause for a minute with the menu open and play again. (5) Let
  a track reach its end. (6) Open the Island's media page
  (`island open media`). (7) Close the shown player with the menu open.
  (8) Repeat (1) with reduced motion on, switching it also while the menu is
  open
- **Pass condition:** the menu matches the approved preview: the cover fills a
  window under the capsule with rounded top corners and no subtitle row, every
  text reads over any cover, nothing reaches under the overflow button, the
  waves are smooth up to the position, with the mark whole at both ends, and
  rest low in pause, the title runs only while playing and a position update
  does not restart it; the controls do what they say; the Island's page shows
  the same card with rounded corners and its cover well framed; nothing moves
  with reduced motion; the machine does not run warmer or louder while music
  plays
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-D-036](docs/evidence/2026-11-30-cel-d-036-now-bar-menu.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-022 — The weather's states and the three-day forecast

- **Status:** deferred
- **Related implementation:** CEL-I-022 (the Reloj page says when no place is
  set or the place has no fresh reading, shows the next three days, and a clear
  night has the moon)
- **Requires:** the deployed shell after the landing of CEL-I-022 and a
  restart; network access; a `weather` place in `shell.json` for steps 2 to 4
- **Procedure:** (1) with no `weather` key, open the Reloj page. (2) Add the
  place and look at the capsule and the page within a minute. (3) Compare the
  three days with another source. (4) Block the network for more than 15
  minutes and open the page again
- **Pass condition:** (1) the page says no place is set and where to add it;
  (2) the capsule shows the icon and the degrees, with the moon on a clear
  night, and the page shows the reading with its icon and three days with
  their highest and lowest temperature; (3) the days and figures are right;
  (4) the page says the place has no recent reading and the capsule shows no
  weather
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-022](docs/evidence/2026-12-01-cel-i-022-weather-forecast.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-032 — The capture menu

- **Status:** deferred
- **Related implementation:** CEL-I-032 (the capture piece and its menu)
- **Requires:** the deployed shell after the landing of CEL-I-032 and of
  STYLE-ICONS-4, `"screenshot"` before `"session"` in `bar.end` of
  `~/.config/celestina/shell.json`, a restart, and Selenita, `grim`, `slurp`,
  `tesseract`, `wl-copy` and `melibea-ruler` installed
- **Procedure:** (1) click the camera and compare the menu with the approved
  preview. (2) Choose each row, by pointer and by keyboard (arrows, Enter,
  Escape). (3) For the window and the screen, look at the picture taken.
  (4) Start a recording from the menu, look at the piece, open the menu with
  a click, then stop with its stop row. (5) Repeat (4) with
  «Grabar esta pantalla» on each output
- **Pass condition:** the menu matches the preview (240 px wide, three groups,
  the key letters at the right, no label cut); each row does what its key in
  the tools mode does; no picture shows the menu; the window row takes the
  window that had the focus before the click; while Selenita records the
  piece stays a camera (since SEL-RUST-3; the capsule shows the recording),
  and the menu then has the stop row alone in its group; nothing happens, and the shell goes on,
  when a tool is missing
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-032](docs/evidence/2026-12-01-cel-i-032-capture-menu.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-023 — The weather's place, picked on the Island

- **Status:** deferred
- **Related implementation:** CEL-I-023 (the Reloj page's `Elegir lugar` and
  `Cambiar` buttons, the place picker and ADR 0016's second amendment)
- **Requires:** the deployed shell after the landing of CEL-I-023 and a
  restart; network access; the approved preview of 2026-12-01
- **Procedure:** (1) open the Reloj page from the capsule and press "Elegir
  lugar" (or `Cambiar` with a place set). (2) Type a city, press Enter, choose
  with the arrows and Enter, and again with a click. (3) Look at `shell.json`
  and at the capsule and the page within a minute. (4) Try a name that does
  not exist, a name with an accent, and the network off. (5) Press Escape and
  the back button in the picker, and `Quitar lugar` with a place set
- **Pass condition:** typing and accents reach the field; Enter searches once
  and lists up to five places with region and country; picking one writes
  `shell.json` and the weather shows without a restart; no name says so, no
  network says so; Escape and the back button return to the calendar, and
  `Quitar lugar` removes the key and the weather
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-023](docs/evidence/2026-12-01-cel-i-023-weather-place-picker.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-029 — The launcher's search modes

- **Status:** deferred
- **Related implementation:** CEL-I-029 (the default search answers open
  windows and the switches by name; a command enters a search mode; the web
  and clipboard modes)
- **Requires:** the deployed shell after the landing of CEL-I-029 and a restart,
  two open windows on different workspaces, one minimised window, the clipboard
  duty on with a few text entries and one copied image, and a default browser
- **Procedure:** (1) open the launcher, type part of an open window's title
  and press Enter; repeat with the minimised window. (2) Type `no molestar`
  and press Enter. (3) Type `/` and read the list; type `/b` and read it
  again. (4) Type `/n`, a space and a few words, and press Enter. (5) Type
  `/p` and a space, look at the rows and the image, filter with a word, and
  press Enter on an entry; paste it somewhere. (6) In a mode, press Ctrl+Tab,
  Alt+1 to Alt+4 and click a pill; press Backspace in the empty field, and
  the clear button. (7) Enter `/b` and `/e` with a space. (8) Open the
  selector (`Mod+K`) and type `/b` and a space. (9) Repeat (1) in the grid
  view
- **Pass condition:** the launcher matches the approved preview (variant B):
  window rows show their icon, title and workspace or minimised state, and
  Enter jumps to the window or restores it; the switch runs; `/` lists four
  modes and then six switches, and `/b` the files mode and one switch; the
  browser opens the search with the words typed; the clipboard rows follow
  the history, the image shows its thumbnail with rounded corners, the chosen
  entry says copied, the launcher closes and the entry pastes; the mode chip,
  the mode row and the placeholder name the mode, the query survives a change
  of mode, Backspace puts the command back and the clear button leaves the
  mode; the files and emoji modes show one line and no rows; the selector
  never enters a mode; in the grid the window and switch rows sit above the
  cells; typing an application's name does not feel noisier or slower than
  before
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-029](docs/evidence/2026-12-01-cel-i-029-launcher-modes.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-031 — The launcher's files and emoji modes

- **Status:** deferred
- **Related implementation:** CEL-I-031 (the files mode asks the file search
  worker and opens the chosen file; the emoji mode lists the table and copies
  the chosen emoji; a turning loader shows while a file search is pending)
- **Requires:** the deployed shell after the landing of CEL-I-031 and a
  restart, a home directory with files of several kinds (a folder, an image, a
  video, a text file), the clipboard duty on, and, for the loader, a cold disk
  cache (just after a boot, or after dropping the page cache)
- **Procedure:** (1) open the launcher, type `/b` and a space, and read the
  line; type part of a file's name and read the rows; press Enter on one.
  (2) Create a new file in the home directory, close the launcher, open it
  again, enter `/b` and type part of the new name. (3) Move the selection
  down with the arrow keys while the rows still arrive. (4) Type `/e`, a
  space, look at the list, type `corazon`, and press Enter on the red heart;
  paste it somewhere. (5) On a cold disk, open the launcher and enter `/b`
  with a word, and watch the search glyph and the list for the first second.
  (6) Press Ctrl+Tab and Alt+1 to Alt+4 between the files, web, clipboard and
  emoji modes with a query typed
- **Pass condition:** the files mode matches the approved preview (variant B):
  with nothing typed it says to type to search the personal folder; a file row
  shows the glyph of its kind, its name and its parent directory with the home
  written `~`, and Enter opens the file with its default application; a file
  created since the launcher last opened is found; the selection stays on its
  row while rows arrive; on a cold disk the magnifier turns into a loader that
  turns about once in 900 ms and the list says it is searching, after a short
  moment and not at once, and both go when the rows arrive; the emoji mode
  lists the table at once, an emoji row shows the glyph, its name and the word
  to copy, Enter copies it, the row says copied and the launcher closes, and
  the emoji pastes; a query survives a change of mode
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-031](docs/evidence/2026-12-01-cel-i-031-files-and-emoji-modes.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-034 — A new application reaches the launcher at once

- **Status:** deferred
- **Related implementation:** CEL-I-034 (the desktop index watches the
  application directories)
- **Requires:** the deployed shell after the landing of CEL-I-034 and a restart
- **Procedure:** (1) with the shell running, install an application with the
  package manager; some seconds later open the launcher and type its name.
  (2) Remove it, wait the same, and type its name again.
- **Expected:** the installed application is listed without waiting minutes,
  and the removed one is gone.
- **Pass condition:** both steps show the change within about ten seconds,
  without restarting the shell.
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-034](docs/evidence/2026-12-02-cel-i-034-desktop-index-watch.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-020-LIVE — The greeter at a real login

- **Status:** deferred
- **Related implementation:** CEL-I-020 (the greeter, `celestina-greeter` under
  greetd on VT 1; README, "The greeter")
- **Requires:** the greeter installed and greetd switched to it with the
  commands `contrib/greetd/install.sh` prints; the approved preview of
  2026-12-01 (variant B); a TTY at hand (`Ctrl+Alt+F2`) and the README's way
  back ready
- **Procedure:** (1) restart greetd from a TTY and look at VT 1 on all three
  monitors. (2) Type a wrong password once and press Enter; then stop. (3)
  Type the right one and log in. (4) From a later greeter screen, use suspend,
  reboot and power off, pressing the power-off capsule twice as it asks.
  (5) Look at where the card sits: on DP-1
- **Pass condition:** every monitor shows the greeter; the card is on DP-1;
  the wrong password shows the refused line and clears the field; the right
  one starts the niri session; suspend, reboot and power off act (the last two
  after the second press); no crash loop
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-020](docs/evidence/2026-12-01-cel-i-020-greeter.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-020-KEYMAP — The layout at the greeter is the session's

- **Status:** deferred
- **Related implementation:** CEL-I-020 (the greeter's niri reads the system
  keymap)
- **Requires:** as VAL-CEL-I-020-LIVE
- **Procedure:** (1) at a TTY, type your password in a visible field (a shell
  `read` without `-s`, then clear it from the screen and the history), using
  a symbol that differs between your layouts. (2) At the greeter, type the
  same password and look at the dots, then press Enter. Stop after one
  refusal
- **Pass condition:** the same keys give the same characters at the TTY and at
  the greeter, and the password is accepted; otherwise the system keymap is
  not the session's and the row fails
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-020-ROLLBACK — The text login line is the way back

- **Status:** deferred
- **Related implementation:** CEL-I-020 (README, "If the greeter does not let
  you in"; `install.sh` step 7)
- **Requires:** as VAL-CEL-I-020-LIVE
- **Procedure:** from a TTY (`Ctrl+Alt+F2`), restore
  `command = "/usr/bin/agreety --cmd niri-session"` in
  `/etc/greetd/config.toml`, comment the Celestina line, and
  `sudo systemctl restart greetd` (Noctalia's greeter left on 2026-12-20,
  `CEL-I-069`)
- **Pass condition:** the text login shows on VT 1 and you can log in with
  it; switching back to the Celestina line works the same way
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-021 — The greeter shows the wallpaper behind its card

- **Status:** deferred
- **Related implementation:** CEL-I-021 (the shell's export,
  `src/wallpaper/greeter_backdrop.rs`; README, "The greeter")
- **Requires:** the greeter installed as in VAL-CEL-I-020-LIVE, with the
  install's step 5 run (`/var/lib/celestina-greeter/backdrop`, mode 2750,
  yours, group `greeter`), the wallpaper duty on, and the shell restarted
- **Procedure:** (1) after the restart, wait two seconds and check
  `ls -l /var/lib/celestina-greeter/backdrop` shows `backdrop.clkb` with mode
  `-rw-r-----` and group `greeter`. (2) Change the wallpaper
  (`celestina wallpaper next`), wait two seconds, restart greetd from a TTY and
  look at VT 1 on each monitor. (3) Remove the directory with
  `sudo rmdir`, after removing the file, restart the shell and read its log
  for the backdrop line; restart greetd again
- **Pass condition:** the greeter shows each monitor's wallpaper, blurred,
  behind the card; with the directory gone the shell logs one info line about
  the missing directory, writes nothing, and the greeter shows the dark
  gradient
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** none; the unit's automated evidence is
  [CEL-I-021](docs/evidence/2026-12-02-cel-i-021-greeter-backdrop.md)
  Deferral: [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-025 — The network assembly on the real session

- **Status:** deferred
- **Related implementation:** CEL-I-025 (the network assembly: join, forget,
  hidden networks, VPN, captive portal, airplane mode and the piece's plane
  and globe glyphs)
- **Requires:** the deployed shell at the version that lands CEL-I-025 and a
  restart, on the real session; an unsaved WPA network with its password, a
  saved network, a hidden network, a VPN profile, a captive portal (a cafe, or
  a hotspot that redirects) and a browser
- **Procedure:** (1) join an unsaved WPA network with its real password from
  its card and step. (2) Repeat with a wrong password. (3) Join a hidden
  network by name. (4) Forget a saved network from its card. (5) Click a
  connected row. (6) Raise and lower a VPN from its card. (7) Join a captive
  portal and look at the notice, its button and the bar piece. (8) Turn
  airplane mode on and off. (9) After all this, remove `nm-applet` from the
  tray autostart
- **Pass condition:** the right password joins; a wrong one shows the refusal
  and the step reopens with its reason; the hidden network joins by name; the
  saved network is forgotten from its card; a click on a connected row opens
  its card and does not disconnect, and Disconnect is a button on the card;
  the VPN goes up and down from its card; on the portal the notice appears,
  its button opens the login page in the browser and the piece shows the
  globe; airplane mode turns Wi-Fi and Bluetooth off and the piece shows the
  plane, and turning it off restores both; no network task needs `nm-applet`
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-027 — The Bluetooth assembly on the real session

- **Status:** deferred
- **Related implementation:** CEL-I-027 (the Bluetooth assembly: device cards,
  pairing steps, the shell's pairing agent and the removal of the `Editar…`
  row from the Bluetooth page)
- **Requires:** the deployed shell at the version that lands CEL-I-027 and a
  restart, on the real session; a phone, a keyboard that asks for a passkey or
  a PIN, a paired device that reports a battery level, and a paired device to
  connect, disconnect and forget
- **Procedure:** (1) open the Bluetooth sheet. (2) Click a device row. (3)
  Pair the phone and confirm the passkey. (4) Pair the keyboard and type the
  passkey or the PIN. (5) Connect, disconnect and forget a paired device from
  its card. (6) Look for the battery of a paired device that reports one. (7)
  Close the sheet and start a pairing from the phone. (8) Start another
  pairing and leave its step with Escape. (9) After all this, remove `blueman`
  from the tray autostart
- **Pass condition:** the sheet searches and nearby devices appear under
  "Cerca"; a click on a device row opens its card and does not connect or
  disconnect; the phone pairs after the passkey is confirmed; the keyboard
  pairs after the passkey or PIN is typed; connect, disconnect and forget work
  from the card; the battery shows for a paired device that reports one; with
  the sheet closed, the pairing from the phone opens the Bluetooth page by
  itself on its step; leaving a step with Escape makes the device show the
  pairing as refused and leaves no failure note on its row; no Bluetooth task
  needs `blueman`
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-037 — The tray comes back after the bus drops it, and long labels read whole

- **Status:** deferred
- **Related implementation:** CEL-I-037 (the tray host connects again when
  the session bus drops its connection)
- **Requires:** the deployed shell after the landing of CEL-I-037 and a
  restart of it, with several applications in the tray
- **Procedure:** (1) log in through the greeter with the usual applications
  starting at once. (2) Right-click two applications in the tray. (3) If the
  journal shows `tray: the bus dropped the tray's connection; connecting
  again` (`journalctl --user -t celestina -g "dropped the tray"`), right-click
  the same applications again a few seconds later
  (4) Open the menu of an application with a long entry, from the bar and
  from the hidden-apps window
- **Pass condition:** each application's own menu opens; after a drop the
  tray's icons are gone for at most a few seconds and come back, and their
  menus open again without restarting the shell; a long entry makes the menu
  wider, and one still too long scrolls sideways until it has been read
  whole
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-040 — Password fields show one dot per typed character

- **Status:** deferred
- **Related implementation:** CEL-I-040 (the polkit prompt, the greeter and
  the Island's Wi-Fi password fields, the hidden network's included, draw one
  dot per character)
- **Requires:** the deployed shell after the landing of CEL-I-040 and a
  restart of it; for the greeter, the author's reinstall with
  `celestina/contrib/greetd/install.sh` and a logout
- **Procedure:** (1) start an action that asks polkit for the password, type
  three characters, then Backspace once. (2) In the Island's network sheet,
  choose a secured network and type into its password field. (3) At the
  greeter, type the password slowly before pressing Enter. (4) Type more
  than twenty characters into any of them
- **Pass condition:** each key adds one dot and Backspace takes one away, as
  on the lock screen; past twenty characters the row stops
  growing; no typed letter is ever shown
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-038 — The network page's advanced settings open Cuprita

- **Status:** deferred
- **Related implementation:** CEL-I-038 (the advanced settings row starts
  Cuprita instead of `nm-connection-editor`)
- **Requires:** the deployed shell after the landing of CEL-I-038 and a
  restart of it, with Cuprita installed
- **Procedure:** (1) with Cuprita closed, open the Island's network page and
  choose the advanced settings row. (2) Switch Cuprita to another section,
  leave it open, and choose the row again
- **Pass condition:** (1) Cuprita opens on its Red section and no other
  settings program opens. (2) The running Cuprita window comes forward; no
  second window opens
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-039 — The Island opens while a capsule's menu closes

- **Status:** deferred
- **Related implementation:** CEL-D-039 (the Island no longer waits for a
  capsule's menu to close)
- **Requires:** the deployed shell after the landing of CEL-D-039 and a
  restart of it
- **Procedure:** (1) open the menu of a capsule at one end of the bar, then
  click the Island. (2) Repeat from the other end. (3) Repeat with the
  Island's keybinding instead of the click
- **Pass condition:** the Island starts to grow on the click itself while
  the menu drops back to its capsule; nothing waits, and the two never
  leave a stray piece on screen
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-038 — Notches stand for a hidden shelf

- **Status:** obsolete
- **Note:** since CEL-D-049 minimized windows live in the Island and there is
  no shelf
  ([ADR 0034](docs/decisions/0034-kept-windows-live-in-the-island.md));
  superseded by `VAL-CEL-D-049-9`.
- **Related implementation:** CEL-D-038 (the concave scale of a hidden
  window shelf becomes notches on the left edge)
- **Requires:** the deployed shell after the landing of CEL-D-038 and a
  restart of it, with two or three windows minimized and a window over the
  left edge
- **Procedure:** (1) look at the left edge where the shelf shows. (2) Bring
  the pointer close to the notches, then onto them. (3) Move the pointer
  away to the right. (4) Minimize more windows until there are six
- **Pass condition:** (1) one notch per minimized window, centred on the
  shelf's place, and nothing left in the bottom-left corner. (2) The
  notches widen as the pointer comes near and the shelf peeks when it
  reaches them. (3) The shelf hides and the notches come back. (4) No more
  than five notches
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-039 — Window pictures are there when a menu opens

- **Status:** deferred
- **Related implementation:** CEL-I-039 (the last picture of each window is
  kept and shown at once; ADR 0030)
- **Requires:** the deployed shell after the landing of CEL-I-039 and a
  restart of it, with several windows on two workspaces
- **Procedure:** (1) open the mini mission control, wait for the pictures
  and close it. (2) Open it again. (3) Open the workspaces list and unfold a
  row whose windows were in the mini mission control. (4) Close a window and
  open the menu again. (5) Lock and unlock, then open the menu
- **Pass condition:** (2) and (3) the pictures are there from the first
  frame, with no icon first, and change to current ones a moment later. (4)
  the closed window is gone. (5) the first opening after the unlock shows
  icons first, as on the first opening after a start
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-042 — The greeter fades in together and out to black

- **Status:** deferred
- **Related implementation:** CEL-D-042 (the greeter stays black until every
  output has shown a frame, then fades in on all of them at once; a login
  fades the card, then the screen, before the session starts)
- **Requires:** the author's reinstall of the greeter with
  `celestina/contrib/greetd/install.sh` after the landing of CEL-D-042, and a
  logout or a reboot, with the three monitors on
- **Procedure:** (1) reboot, or log out, and watch the three monitors as the
  greeter appears. (2) Log in with the right password and watch the card and
  the screens until the session appears. (3) Optional: the same with
  `CELESTINA_REDUCED_MOTION=1` in the greeter's environment
- **Pass condition:** (1) no monitor shows the greeter before the others: all
  stay black, then the greeter fades in on the three together, within 6 s of
  its start at most. (2) The card fades out, then every monitor fades to
  black, and only then does the session start; nothing of the greeter shows
  again before the session. (3) Both changes are cuts, and the wait for the
  three monitors stays
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-041 — The lock's prompt rises and fades in

- **Status:** deferred
- **Related implementation:** CEL-D-041 (the first time the lock shows its
  prompt it rises 6 px and fades in over 350 ms; the black cover, the fade to
  black when idle and the unlock stay cuts)
- **Requires:** the deployed shell after the landing of CEL-D-041 and a
  restart of it, with Melibea's U08 installed to see the whole set (the
  compositor's crossfade at the lock and at the unlock)
- **Procedure:** (1) lock the session (the session menu or the lock key) and
  watch the prompt as it appears on the monitor that holds it, and press a
  key in the first instant. (2) Leave the lock idle until the screen goes
  black, then press a key. (3) Unlock with the right password. (4) Optional:
  the same with reduced motion on in the appearance file
- **Pass condition:** (1) the prompt is not seen while the compositor's
  crossfade runs (about a third of a second), then rises a few pixels and fades
  in within about a third of a second more; a key pressed at once shows as a
  dot when it appears. (2) The prompt comes back at once, with no
  rise. (3) Nothing animates in the lock itself: the session opens at once
  and the compositor's fade carries the exit. (4) The prompt shows at once,
  with no wait and no rise. The other monitors show only their backdrop
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-040 — The screen fades to black before sleep, power off and log out

- **Status:** deferred
- **Related implementation:** CEL-D-040 (the shell asks Melibea's veil
  before a sleep, a power off, a reboot and a log out, and tells it when
  the bar is up)
- **Requires:** Melibea U07 installed (the author's word; it counts from
  the next login), the deployed shell after the landing of CEL-D-040 and a
  new login
- **Procedure:** (1) suspend from the session menu, then wake the machine.
  (2) Close the lid or run `systemctl suspend`, then wake it. (3) Log out
  from the session menu. (4) Log in again. (5) Power off from the session
  menu
- **Pass condition:** (1) and (2) the screen fades to black, the lock is
  never seen before the black, and the wake brings the lock back with no
  cut. (3) and (5) the screen fades to black before the session ends or
  the machine powers off, with no frame of the desktop after the black.
  (4) the desktop appears with the bar already on every output, with no
  bar popping in afterwards
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-041 — The greeter takes the keyboard at once, NumLock on

- **Status:** deferred
- **Related implementation:** CEL-I-041 (`focus-at-startup` on the greeter's
  output, NumLock in the greeter's profile, niri's output to the journal,
  the greetd drop-in after plymouth)
- **Requires:** the author's reinstall of the profile (with the new `awk`
  line) and of the wrapper from `celestina/contrib/greetd/install.sh`, steps
  2 and 4, and step 8 if the drop-in is not there yet
- **Procedure:** (1) Reboot from the shell's session menu (a cold start of
  greetd). (2) At the greeter, without touching the mouse, type the password
  with some digits on the keypad, then Enter. (3) Lock the session and
  unlock it typing the digits on the keypad. (4) `journalctl -b -t
  celestina-greeter` shows niri's log of the boot
- **Pass condition:** (1) the greeter shows after a cold boot, the pointer on
  the monitor with the card. (2) the dots appear as you type, with no click
  first, keypad digits included, and the session starts. (3) the lock takes
  the keypad's digits. (4) the log is there and VT 1 showed no text
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-048 — Solaar in the tray costs no processor

- **Status:** deferred
- **Related implementation:** CEL-I-048 (a repeated tray registration is not
  announced again)
- **Requires:** the shell restarted on the landed build, Solaar running with
  its tray icon
- **Procedure:** (1) With Solaar open for a minute, look at `top`. (2) Click
  Solaar's tray icon
- **Pass condition:** (1) `solaar`, `celestina` and `dbus-broker` each stay
  under 5 % of a core at rest. (2) the icon is in the tray and its menu opens
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-046 — The applications of the last session come back on their workspaces

- **Status:** deferred
- **Related implementation:** CEL-I-046 (the shell keeps a snapshot of the
  session's windows and restores them at the first start in a session)
- **Requires:** the deployed shell after the landing of CEL-I-046 and a new
  login; `session.restore` not set to false
- **Procedure:** (1) With three or four applications open on two workspaces
  (include Firefox with two windows and one terminal-only program), wait
  3 s, then log out from the session menu and log in again. (2) Wait 30 s.
  (3) Restart the shell by hand (`celestina` started the usual way) and
  look again. (4) Set `session.restore` to false, repeat (1)
- **Pass condition:** (1) and (2) each desktop application starts once and
  its window ends on its workspace, in about the recorded order; the
  terminal-only program and any autostarted application are not started
  twice; Firefox opens its own windows and they land one by one. (3)
  nothing starts again. (4) nothing starts and no `session.json` change is
  written
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-047 — The keyring asks with the shell's card

- **Status:** deferred
- **Related implementation:** CEL-I-047 (the shell serves gcr's prompter protocol)
- **Requires:** the deployed shell after the landing of CEL-I-047, `"keyring": "on"` under
  `duties` in `shell.json` (read live), `seahorse` for steps 3 and 4
- **Procedure:** (1) `secret-tool lock
  --collection=/org/freedesktop/secrets/collection/login`, then `secret-tool lookup` any
  attribute (or open an application that reads a stored password). (2) At the card, type a wrong
  password, Enter; then the right one. (3) In Seahorse create a new keyring: type two different
  passwords, then the same one twice, then Create. (4) Lock that keyring, start unlocking it, and
  before typing lock the session (`Mod+L` or the session menu); unlock the session. (5) Switch the
  duty off and repeat (1)
- **Pass condition:** (1) the shell's card appears (not GTK's), dimming every monitor, and takes
  the keyboard without a click. (2) one dot per character; the wrong one empties the field and
  shows the red line; the right one closes the card and the lookup answers. (3) two fields; the
  red mismatch line and Create off while they differ; the keyring is created. (4) the card goes
  away under the lock and comes back after unlocking, empty; the keyring unlocks. (5) GTK's
  `gcr-prompter` dialog appears, as before
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-042 — The shell's own notices: danger button, spinner, update in place

- **Status:** deferred
- **Related implementation:** CEL-I-042 (shell notices with a producer and a
  slot, a danger action, a busy spinner, their action, close and expiry
  reported to the loop)
- **Requires:** CEL-I-044 or CEL-I-045 landed and installed (the first shell
  producers); until then no notice of the shell's own can be raised
- **Procedure:** (1) Plug in a USB stick (CEL-I-044) or hang a window
  (CEL-I-045). (2) Press `"Expulsar"` or `"Forzar cierre"` on its notice.
  (3) Wait for the work to end, then dismiss the notice
- **Pass condition:** (1) the notice shows and stays until dismissed. (2) the
  button is red; pressing it turns the notice into a spinner that turns while
  the work runs, in the same place. (3) the notice changes in place to its
  result and stays until dismissed
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-043 — Pending updates in the session menu

- **Status:** deferred
- **Related implementation:** CEL-I-043 (a bounded worker counts repository
  and AUR updates; the session piece's dot, the menu's row, the 420 px list
  and the button that opens the terminal)
- **Requires:** the deployed shell after the landing and a restart of the
  shell by the author
- **Procedure:** (1) Wait two minutes after the shell starts. (2) Look at
  the session piece and the menu. (3) Open the row and scroll the list, with
  the wheel and with the arrow keys. (4) Press `"Actualizar en terminal"`.
  (5) Run the update in the terminal, then reopen the menu. (6) With the network off,
  press `"Reintentar"`
- **Pass condition:** (1) and (2) a dot while updates exist, and the row shows
  the count. (3) the sheet widens to 420 px with the packages, `"AUR"` marked,
  and no AUR `-git` packages. (4) a kitty window runs `paru`. (5) the dot and the
  row go away within about 20 s of the pacman run ending. (6) the
  error panel says the check failed offline, and the old list stays
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-044 — A USB stick is mounted, announced and ejected from the shell

- **Status:** deferred
- **Related implementation:** CEL-I-044 (UDisks2 worker, the `storage` piece
  and sheet, the notices with `"Abrir"` and `"Expulsar"`)
- **Requires:** the deployed shell after the landing of CEL-I-044, a new
  login, `"storage"` added to `bar.end` in the author's `shell.json`, a spare
  USB stick (not one of the `fstab` disks)
- **Procedure:** (1) With the shell running, plug the stick in. (2) Click
  `"Abrir"` in the notice. (3) Open the piece's sheet: check the name, size
  and free space. (4) Open a file from the stick in a terminal's directory
  (`cd` into it) and press `"Expulsar"`. (5) Leave the directory, press
  `"Reintentar"`. (6) Plug in a stick with an unknown format. (7) Look at the
  bar with only the `fstab` disks mounted. (8) Lock the session, plug the
  stick in, unlock. (9) Set `duties.storage` to `"off"`, plug the stick
- **Pass condition:** (1) a notice `"USB de ..."` and the stick mounted under
  `/run/media/<user>`, the piece appears. (2) Siderita opens that directory.
  (3) a row with the usb glyph, the used bar and an eject button. (4) a notice
  that says files are open on the stick, the stick still mounted. (5) a
  spinner, then `"Ya puedes quitarlo"`, the piece gone, the stick's light off.
  (6) `"Formato no reconocido"`. (7) no `storage` piece. (8) nothing while
  locked; after the unlock the stick mounts and its notice shows. (9) nothing
  is mounted or announced
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-045 — An unresponsive window is announced and can be forced closed

- **Status:** deferred
- **Related implementation:** CEL-I-045 (the niri provider keeps each
  window's pid and Melibea's `is_unresponsive` flag; a persistent notice
  with wait and force close; force close through a pidfd after the guards)
- **Requires:** Melibea U11 installed (the author's word; from the next
  login) and the deployed shell after the landing
- **Procedure:** (1) Open a `kitty`; from another terminal run
  `kill -STOP <its pid>`, focus it and wait about 8 s. (2) Press
  `"Esperar"`, then `kill -CONT` and `kill -STOP` again. (3) Press
  `"Forzar cierre"`. (4) Repeat with a window whose process answers again
  (`kill -CONT` while the notice is up)
- **Pass condition:** (1) the notice appears with the look of the approved
  preview (hourglass, red force button). (2) it goes, and comes back only
  after the second stop. (3) the spinner shows and the window closes within
  about 4 s (a stopped process ignores `SIGTERM` until `SIGKILL`). (4) the
  notice goes away by itself
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-049 — The updates button is whole

- **Status:** deferred
- **Related implementation:** CEL-I-049 (the updates list leaves room for
  the footer)
- **Requires:** the shell restarted on the landed build, pending updates
- **Procedure:** open the session menu, then its updates row
- **Pass condition:** the "Actualizar en terminal" button is whole, with its
  margin under it, and the list scrolls above it
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-050 — The card's edge is smooth and its ring follows the press

- **Status:** deferred
- **Related implementation:** CEL-I-050 (the card's blur inside its curve,
  the ring scaled with its field)
- **Requires:** the shell restarted on the landed build
- **Procedure:** lock the login keyring (`secret-tool lock
  --collection=/org/freedesktop/secrets/collection/login`), open
  `seahorse` so the shell asks for it; click and hold on the password field
- **Pass condition:** the card's rounded corners show no steps against the
  dim; while the field shrinks under the press, the ring shrinks with it
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-051 — The fstab disks are in the storage piece

- **Status:** deferred
- **Related implementation:** CEL-I-051 (USB disks with an `fstab` entry
  count, the shell never mounts them)
- **Requires:** the shell restarted on the landed build, the Samsung T7 and
  the WD 4T plugged in and mounted from `fstab`
- **Procedure:** open the storage piece; eject the WD 4T and answer the
  password card; plug it in again
- **Pass condition:** both disks are listed with their free space; the
  eject asks for the password, then the row goes and the notice says it can
  be unplugged; plugged in again, the system mounts it and it is listed again
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-052 — A recording leaves the shell's niri link alone

- **Status:** deferred
- **Related implementation:** CEL-I-052 (casts of a kind niri-ipc cannot
  read, bounded power calls, polkit told of the lock)
- **Requires:** the shell restarted on the landed build, Selenita and the
  suite's portal
- **Procedure:** record ten seconds of a monitor with Selenita and stop;
  then `journalctl --user -b | grep "niri connection lost"`. Lock the
  session while a polkit card is up (`pkexec true`), then unlock
- **Pass condition:** no "niri connection lost" line from the recording and
  the bar never blinks to its fallback; the polkit card ends when the
  session locks and none appears until the unlock
- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-I-053 — Flatpak updates and the filtered updates step

- **Status:** deferred
- **Related implementation:** CEL-I-053 (Flatpak counted by the updates
  worker; the step's origin chips, ellipsis, check-again button and two
  update buttons)
- **Requires:** the deployed shell after the landing, a restart of the shell
  by the author, and at least one pending Flatpak update beside a system one
  (or the check is done when they come)
- **Procedure:** (1) Open the session menu; the row counts system and
  Flatpak updates together. (2) Open the step: chips `"Todas"`, `"Oficial"`,
  `"AUR"`, `"Flatpak"` for the origins with updates; press each, by click and
  by Tab and Enter. (3) Find a long name or version (or a Flatpak runtime id)
  and look at its row. (4) Press the check-again button beside the age.
  (5) Press `"Actualizar Flatpak"`, then reopen and press
  `"Actualizar sistema"`
- **Pass condition:** the chips list only their origin and the origin caption
  goes under one origin; a long name ends in `…` and a long versions line keeps
  its new version after a middle `…`; a Flatpak whose version did not change
  shows that version with the new-revision note; the button turns while the
  check runs and the age
  resets after it; `"Actualizar Flatpak"` opens kitty running
  `flatpak update` and `"Actualizar sistema"` opens kitty running `paru`,
  both closing the menu; the shell never starts an update by itself

- **Result:** deferred, not run: the author deferred every pending row on 2026-12-05 (`CEL-I-056`)
- **Evidence:** [CEL-I-056](docs/evidence/2026-12-05-cel-i-056-deferred-validations.md)

## VAL-CEL-D-044 — The shell's material: levels, hairlines and shadows

- **Status:** pending
- **Related implementation:** CEL-D-044 (bar pieces and rows take their own
  hover and press fills; a 1 px hairline by level on glass, cards and
  controls; no grain; shadows under the capsules, the notices and the
  launcher)
- **Requires:** the landing of `IDN-2` and CEL-D-044, and a restart of the
  shell
- **Procedure:** (1) over the current wallpaper and the whitest one, look at
  the bar at rest, the Island open, a notice and the launcher. (2) Hover and
  press a bar piece, a menu row and a button. (3) Open a capsule's sheet and
  look at the capsule while it is joined to it
- **Pass condition:** (1) every capsule, menu and card shows a thin edge
  inside its shape and no grain; the capsules, notices and launcher cast a
  soft shadow below, and nothing inside the glass darkens. (2) A piece and a
  row read stronger pressed than hovered; a button reads below rest when
  pressed. (3) Known gap: the joined glass shows no edge
- **Result:** pending
- **Evidence:** [CEL-D-044](docs/evidence/2026-12-10-cel-d-044-shell-material.md)

## VAL-CEL-I-064 — The Island's glyph switches and check capsules

- **Status:** pending
- **Related implementation:** CEL-I-064 (Wi-Fi, Bluetooth and Do-Not-Disturb
  rows with a moving glyph and no switch; airplane mode with the check
  capsule; the Island menu's bell)
- **Requires:** the deployed shell after the landing and a restart of the
  shell by the author
- **Procedure:** (1) Open the Network page; turn Wi-Fi off and on by clicking
  its row. (2) Turn airplane mode on and off by clicking its row. (3) Open the
  Bluetooth page and turn Bluetooth off and on. (4) Open the Notifications
  page and turn Do-Not-Disturb on and off; open the Island menu and do the
  same. (5) Move the pointer over each row and press it. (6) Switch with
  reduced motion on
- **Pass condition:** the glyph of Wi-Fi, Bluetooth and the bell moves as in
  the approved preview and no switch is drawn at the end of those rows; the
  airplane row ends with the 44 by 28 capsule that fills and draws its check;
  the row's wash follows the pointer and the capsule takes the hover with it;
  a row that is applying keeps its glyph at full strength; under reduced
  motion every change is instant; the menu's three labels line up and its
  held Do-Not-Disturb row fits

- **Result:** pending
- **Evidence:** [CEL-I-064](docs/evidence/2026-12-11-cel-i-064-island-switches.md)

## VAL-CEL-I-065 — The level panel's capsule sliders

- **Status:** pending
- **Related implementation:** CEL-I-065 (the volume and brightness sheets with
  the suite's capsule sliders; the glyph is the mute button; no "Mute" rows and
  no round mute buttons in the applications list)
- **Requires:** the deployed shell after the landing and a restart of the
  shell by the author
- **Procedure:** (1) Open the volume sheet; drag the output slider across and
  past both ends. (2) Click the speaker glyph and the microphone glyph. (3)
  Fold out the applications and mute one by its glyph. (4) Open the brightness
  sheet and drag its slider. (5) Press the arrow keys on a focused slider and
  turn the wheel over one, glyph included. (6) Switch with reduced motion on
- **Pass condition:** each slider is 28 px high and grows to 34 px with a white
  knob under the pointer, without moving the rows below; the glyph sits inside
  the fill and mutes by a click, the fill turns grey and the level stays;
  brightness has no glyph; the fill is never narrower than the glyph; the
  sheet has no "Mute" row and the applications have no round button; under
  reduced motion every change is instant

- **Result:** pending
- **Evidence:** [CEL-I-065](docs/evidence/2026-12-11-cel-i-065-level-sliders.md)

## VAL-CEL-I-066 — The shell's capsule and icon buttons

- **Status:** pending
- **Related implementation:** CEL-I-066 (text buttons of the Island's steps,
  clipboard, notifications, place and clock pages, of the notification banners
  and of the polkit card are 32 px capsules; back, rescan and eject are 32 px
  circles)
- **Requires:** the deployed shell after the landing and a restart of the
  shell by the author
- **Procedure:** (1) Open the Wi-Fi password step: Cancel is text only, Connect
  is the one accent button and looks off until a password is typed. (2) Hover
  and press each button. (3) Open a saved device and press "Forget": it is the
  danger button. (4) Receive a notification with a normal and a dangerous
  action. (5) Open the storage page, eject a drive: the eject circle dims and a
  spinner shows. (6) Press rescan on the network page. (7) Trigger a polkit
  prompt. (8) Repeat the steps at text scale 1.3.
- **Pass condition:** every button is 32 px high (circles 32 px wide), no label
  or focus ring is cut, hover shows a plate only under the pointer, and each
  button does what it did before

- **Result:** pending
- **Evidence:** [CEL-I-066](docs/evidence/2026-12-11-cel-i-066-shell-buttons.md)

## VAL-CEL-I-068 — The shell's password and name fields

- **Status:** pending
- **Related implementation:** CEL-I-068 (the connection step's password and
  name fields, the polkit answer field and the keyring password fields with the
  suite's 34 px box, its dots and its focus line)
- **Requires:** the deployed shell after the landing and a restart of the
  shell by the author; a Wi-Fi network that asks a password, a hidden-network
  step, a polkit prompt (`pkexec true`) and a keyring prompt
- **Procedure:** (1) Join a Wi-Fi network that asks a password; type, delete,
  press Tab to the buttons and back. (2) Type a wrong password and press
  Enter. (3) Open the hidden-network step and type a name and a password. (4)
  Run `pkexec true`; type a wrong answer; type the right one. (5) Open a
  keyring prompt (new password: type two that differ). (6) Try Ctrl+V, Ctrl+C
  and Ctrl+A in each password field. (7) Switch with reduced motion on
- **Pass condition:** each field is a 34 px box; the 2 px line grows along its
  lower edge while it has the keyboard and goes when a button takes it; typing
  shows one dot per character and never a letter; a wrong answer keeps the line
  in the danger tone with its message under the box; in a password field paste, copy, cut and
  select-all do nothing and a field that loses the keyboard is empty when it
  comes back; while a prompt checks, its fields are dim and take nothing; under
  reduced motion every change is instant

- **Result:** pending
- **Evidence:** [CEL-I-068](docs/evidence/2026-12-12-cel-i-068-shell-fields.md)

## VAL-PHONE-BAR-1 — The phone capsule in the bar

- **Status:** pending
- **Related implementation:** PHONE-BAR-1 to PHONE-BAR-4 (the phone piece as its own capsule
  after the Now Bar, with the phone's player, `"Pantalla completa"` and the
  `"Una app"` menu; `magnetita --pick-app`)
- **Requires:** the deployed shell and `magnetita` after the landing, a restart
  of the shell by the author, the phone duty on, `magnetitad` running and the
  S25U connected with wireless debugging
- **Procedure:** (1) With music playing on the phone, look at the bar: the
  capsule sits after the Now Bar (or after the start capsule without one) and
  shows the disc, the title, play-pause and the two mirror buttons. (2) Pause
  and play from the capsule, and with a middle click on it. (3) Hover each
  button and read its label. (4) Press the screen button: the whole screen
  mirrors and the button turns accent; press it again: the mirror stops. (5)
  Open the app menu and pick each row: the PC row opens Magnetita on its app
  list, the phone row makes Android ask which app to share. (6) Turn wireless
  debugging off: the PC row is off and the note says why. (7) Click the disc
  with Magnetita closed, then with it open behind other windows. (8) Stop the
  music, then narrow the bar (a 1440 px wide output or a wide Island page)
- **Pass condition:** every button does what its label says; the screen button
  is accent while the mirror runs or connects; the disc starts Magnetita or
  brings its window forward; without a player, or without room, the capsule is
  compact (disc, charge and mirror buttons) and never covers another capsule;
  the charge follows the disc in both forms, and while the phone charges the
  disc shows the charging battery in the accent; with a player the capsule
  shows the play button with the Now Bar's waves behind it, never the title; without
  a phone or with the duty off there is no capsule; `island open phone` still
  opens the Phone page
- **Result:** pending
- **Evidence:** [PHONE-BAR-1](../docs/evidence/2026-12-17-phone-bar-1.md), [PHONE-BAR-2](../docs/evidence/2026-12-18-phone-bar-2.md), [PHONE-BAR-3](../docs/evidence/2026-12-18-phone-bar-3.md), [PHONE-BAR-4](../docs/evidence/2026-12-18-phone-bar-4.md)

## VAL-CEL-I-070 — Applications run in their own scope

- **Status:** pending
- **Related implementation:** CEL-I-070 (`src/launcher/spawn.rs`: an
  application starts as `app-<id>-<n>.scope` under `app.slice`)
- **Requires:** the deployed shell after the landing and a restart of the
  shell by the author; Calisto's session service running
- **Procedure:** (1) Start an application from the launcher (and, with
  session restore on, let one restore). (2) Run `systemd-cgls --user` and
  find it. (3) Run `calisto listeners`. (4) Start an application whose
  desktop file id holds a dash
- **Pass condition:** the application sits in `app-<id>-<n>.scope` under
  `app.slice`, `calisto listeners` names it by its id, a dashed id shows the
  dash, and the window still opens as before; an unresponsive-application
  notice for it still offers to close it
- **Result:** pending
- **Evidence:** [CEL-I-070](docs/evidence/2026-12-24-cel-i-070-application-scopes.md)

## VAL-CEL-I-071 — Portal permissions ask with the shell's card

- **Status:** pending
- **Related implementation:** CEL-I-071
- **Requires:** the deployed shell after CEL-I-071, `"access": "on"` under `duties`; the `.portal`
  from `celestina/contrib/xdg-desktop-portal/` copied to `~/.local/share/xdg-desktop-portal/portals/`,
  `org.freedesktop.impl.portal.Access=celestina-shell` in `~/.config/xdg-desktop-portal/portals.conf`,
  `systemctl --user restart xdg-desktop-portal`; `CODIGO/spikes/calisto-f5/run.sh`
- **Procedure:** (1) `run.sh org.calisto.Spike camera`; type on another window
  as the card comes, stop, then press Enter; delete the row as in (3), or the portal does not ask
  again. (2) Run it again; wait a second, Tab, Enter. (3) Read the store row (`gdbus call --session -d
  org.freedesktop.impl.portal.PermissionStore -o /org/freedesktop/impl/portal/PermissionStore -m
  org.freedesktop.impl.portal.PermissionStore.Lookup devices camera`), then delete the probe's
  entry alone (`… .DeletePermission devices camera org.calisto.Spike`). (4) Run (1) and leave the card 2 minutes. (5) Run (1) and lock the session before
  answering. (6) Take the duty off and run (1). (7) Turn the duty on and run (1) with the pointer still
  at the centre of the screen, over the card; click without moving the mouse, then move it over the
  card without leaving it and click "No permitir"; delete the row
- **Pass condition:** (1) the shell's card (not GTK's), Spanish, "Nombre sin verificar" and
  `org.calisto.Spike`, dims every monitor, takes the keyboard; the typing answers nothing and the
  later Enter denies (focus on "No permitir"). (2) grants; the probe prints `AccessCamera code 0`. (3) the row says `yes` for (2) and
  is gone after the delete. (4) the card closes; no row is stored. (5) the card goes under the lock;
  no row is stored. (6) the camera request fails and nothing is stored (the shell holds no name);
  the way back to gtk is removing the `portals.conf` line. (7) the still
  click does nothing, the buttons light under the pointer, and the click after the movement denies
- **Result:** not run
- **Evidence:** none

## VAL-CEL-I-072 — NetworkManager asks its secrets with the shell's card

- **Status:** passed
- **Related implementation:** CEL-I-072
- **Requires:** the deployed shell after CEL-I-072, `"nm_secrets": "on"` under `duties`, the shell
  restarted; `nm-applet` stopped for the test with
  `systemctl --user stop 'app-nm\x2dapplet@autostart.service'` (it comes back at the next login)
- **Procedure:** (1) `nmcli connection clone "Tonys 1" "Tonys prueba"`, then
  `nmcli connection modify "Tonys prueba" connection.autoconnect no 802-11-wireless-security.psk
  wrong-password`, then `nmcli connection up "Tonys prueba"` (`nmcli` warns that it
  cannot ask without `--ask`; it then leaves the question to the shell). (2) At the card type the real
  password and press Enter. (3) `nmcli connection up "Tonys prueba"` again with the modify of (1)
  repeated; at the card press Esc. (4) Repeat (1) and lock the session (`loginctl lock-session`)
  before answering; unlock. (5) Optional VPN: `nmcli connection add type vpn vpn-type openvpn con-name
  test-vpn vpn.data "remote=192.0.2.1, connection-type=password, username=antonio,
  password-flags=2"`, then `nmcli connection up test-vpn`; press Esc. (6) Clean up:
  `nmcli connection delete "Tonys prueba"` and `nmcli connection delete test-vpn`
- **Pass condition:** (1) the shell's card (not nm-applet's), Spanish, `Red` over `Tonys prueba`,
  `WPA2 Personal`, the red line that says the saved password
  did not work, every monitor dimmed, the keyboard taken. (2) `Conectando…`, then the card closes and the profile
  is active; `nmcli -t -f connection.uuid connection show "Tonys prueba"` gives the same UUID as
  before (same profile). (3) the card closes, no notice, the connection fails. (4) the card goes
  before the lock shows; after unlock the notice that `Tonys prueba` did not connect. (5) the VPN card
  with `Tipo` over `OpenVPN` and `Usuario` over `antonio` and one password field. Then the author
  hides nm-applet: `~/.config/autostart/nm-applet.desktop` with `[Desktop Entry]` and `Hidden=true`
- **Result:** passed, 2026-12-26, by the author on the live session with
  `nm-applet` stopped. (1) and (2): the card came up, the real password
  connected and the active profile kept the clone's UUID. (3) Esc: `nmcli` ended
  with its missing-secrets error. (4) The session was locked with the card up.
  The author's words after (3) and (4): `"funciono como debia"`. The journal
  shows one `celestina-nm-secret` surface per monitor. Not run: the optional VPN
  of (5)
- **Evidence:** [CEL-I-072](../docs/evidence/2026-12-25-cel-i-072-nm-secrets.md)

## VAL-CEL-D-046 — The dragged window docks into the shelf

- **Status:** obsolete
- **Note:** since CEL-D-049 minimized windows live in the Island and there is
  no shelf
  ([ADR 0034](docs/decisions/0034-kept-windows-live-in-the-island.md));
  superseded by `VAL-CEL-D-049-9`.
- **Related implementation:** CEL-D-046 (no blur band beside the column; the
  column hides only when something covers it; the dragged window docks into
  its thumbnail)
- **Requires:** the deployed shell after the landing and a restart of the
  shell; the niri fork installed with `scripts/install.sh` and a new login;
  at least one minimized window
- **Procedure:** (1) Drag a window into the bottom-left corner, then out
  again, twice. (2) Drag it in and release once it sits in the shelf; drag
  another and release while it is still on its way. (3) Widen a window
  towards the column until it reaches a thumbnail. (4) With the column shown,
  open the volume menu and then the notifications; open a menu that lies over
  the column, if one does. (5) Look beside the column over a window
- **Pass condition:** (1) the window shrinks into the gap as the gap shows its
  picture, and comes back to the pointer on the way out. (2) Releasing leaves
  one picture in the shelf, with no second window flying and no full-size
  flash. (3) A window that stops short of the thumbnails leaves the column
  shown; one that reaches them hides it. (4) Menus away from the column leave
  it shown; a menu over it hides it. (5) No blurred band
- **Result:** partial, 2026-12-26: the author ran it on the live session with
  the new niri fork and shell and reported it working, without a result per
  step. The row stays pending for (1) to (5) one by one
- **Evidence:** [CEL-D-046](docs/evidence/2026-12-26-cel-d-046-minimize-dock.md)

## VAL-CEL-I-IDLEHINT — The session tells logind it is idle

- **Status:** passed
- **Related implementation:** BAR-4 (the idle duty sets logind's `IdleHint`; Calisto's daily scan reads it)
- **Requires:** the deployed shell after BAR-4 and a restart of the shell by the author; the idle duty on
- **Procedure:** (1) With caffeine off and the machine in use run `loginctl show-session auto -p IdleHint`.
  (2) Run `sleep 60; loginctl show-session auto -p IdleHint` and leave the machine alone: the screen goes off at
  20 s, and the shell suspends at 240 s, so no longer wait. (3) Move the pointer and run (1) again. (4) Turn
  caffeine on and repeat (2)
- **Pass condition:** (1) `no`; (2) `yes`; (3) `no`; (4) `no`
- **Result:** passed, 2026-12-26, by the author on the deployed shell: `no` with
  caffeine off and the machine in use, `yes` after a minute alone, `no` after a
  minute alone with caffeine on; the shell's journal holds the hint going back to
  false at the first input
- **Evidence:** [BAR-4](../docs/evidence/2026-12-25-bar-4.md)

## VAL-CEL-D-047 — Sheet headers, no overflow menu, Wi-Fi motion and the notice stack

- **Status:** pending
- **Related implementation:** CEL-D-047
- **Requires:** the deployed shell after the landing and a restart of the
  shell; one output at scale 1
- **Procedure:** (1) Open the sheets of the network, Bluetooth,
  notifications, clipboard, system and volume pieces. (2) Look at the Wi-Fi
  glyph on the scale-1 output, then join a network and connect a Bluetooth
  device. (3) Send five notices with `notify-send`, hover the card, close the
  second one from the list, then leave. (4) Copy a text; open the clipboard
  sheet, remove one row with its cross, press the trash button and cancel,
  then confirm. (5) Pause the clipboard and copy again.
- **Pass condition:** (1) no sheet shows the overflow button; each header has its round
  buttons and the old action is reachable from them; groups are divided by a
  line; the output and brightness sliders show their percent. (2) The glyph has
  its dot, and the pieces move while connecting and rest afterwards. (3) At
  rest the card shows up to three edges behind it; hovering lists the notices
  and counts the ones that do not fit; closing one leaves no blank card.
  (4) The bar icon swells into a check once; the sheet scrolls through the
  history; the cross removes one entry and clearing takes two steps. (5) The
  icon does not move while paused.

- **Result:** pending
- **Evidence:** [CEL-D-047](../docs/evidence/2026-12-27-cel-d-047-shell-sheets.md)

## VAL-CEL-D-048 — Notice pictures, no close button, storage header button

- **Status:** pending
- **Related implementation:** CEL-D-048
- **Requires:** the deployed shell after the landing and a restart of the
  shell; a removable drive
- **Procedure:** (1) Run `notify-send -i firefox one`, then
  `notify-send -a Firefox two`, then `notify-send -i /path/to/a.png three`,
  then `notify-send four`, then a screenshot taken with niri
  (its notice names a `file://` path); look at the banners and the history page. Receive a
  message from an application that sends an avatar, and a phone notice.
  (2) Open the Island's page, then press Escape; open it again and click
  outside. (3) Plug in a drive, open the storage sheet and press the round
  folder button.
- **Pass condition:** (1) one, two and three draw Firefox's icon, Firefox's
  icon and the picture; four draws the bell; the screenshot's notice draws the screenshot; the avatar shows in its 32 px
  slot; the phone notice draws an icon or the bell; nothing flickers when a
  notice leaves. (2) There is no close button and both gestures close the
  page. (3) The sheet has no text row at the bottom; the button opens the
  media directory in Siderita.
- **Result:** pending
- **Evidence:** [CEL-D-048](docs/evidence/2026-12-27-cel-d-048-notice-pictures.md)

## VAL-CEL-D-049-1 — The Island at rest and its settings

- **Status:** pending
- **Related implementation:** CEL-D-049
- **Requires:** the deployed shell after the landing and a restart of the
  shell; one and then two activities running, on both outputs
- **Procedure:** (1) Start music and look at the Island for ten seconds; put
  the pointer over the segment and take it away. (2) Record the screen too,
  then start a third activity. (3) In `~/.config/celestina/shell.json` set
  `island.trace` to `dot`, then `none`, and `island.card_w` to 600, without
  restarting. (4) Lock and unlock with everything running. (5) Turn reduced
  motion on and repeat (1).
- **Pass condition:** (1) The card opens under the clock, collapses by itself,
  and opens again under the pointer; the time, date and weather stay whole and
  in the middle. (2) One goes on each side, the recording first, and the third
  is counted. (3) Each change shows at once. (4) The locked screen shows no
  activity. (5) Nothing slides.
- **Result:** pending
- **Evidence:** none yet; never seen on screen

## VAL-CEL-D-049-2 — Music

- **Status:** pending
- **Related implementation:** CEL-D-049
- **Requires:** the deployed shell after the landing and a restart of the
  shell; a player that answers to MPRIS, with a very long title
- **Procedure:** (1) Play, pause and skip from the card. (2) Move it to the
  bar, then back. (3) Hide it, open the `"En vivo"` page and return it.
- **Pass condition:** (1) The player obeys and the waves stop while paused; the
  long title is cut. (2) The bar's capsule shows only while the activity is in
  the bar. (3) The music never stops, and its row says where it is.
- **Result:** pending
- **Evidence:** none yet; never seen on screen

## VAL-CEL-D-049-3 — Recording

- **Status:** pending
- **Related implementation:** CEL-D-049
- **Requires:** the deployed shell after the landing and a restart of the
  shell; Selenita installed
- **Procedure:** (1) Start a recording; pause, resume and stop it from the
  segment. (2) Start another and press discard once, wait, then twice. (3) Kill
  Selenita during a recording.
- **Pass condition:** (1) The dot pulses while it records and the time runs.
  (2) One press only arms; the second discards. (3) The activity leaves by
  itself.
- **Result:** pending
- **Evidence:** none yet; never seen on screen

## VAL-CEL-D-049-4 — Incoming Bluetooth file

- **Status:** pending
- **Related implementation:** CEL-D-049
- **Requires:** the deployed shell after the landing and a restart of the
  shell; a phone paired by Bluetooth
- **Procedure:** (1) Send a large file and accept it. (2) Send another and
  cancel it from the card.
- **Pass condition:** (1) The ring and the percentage advance, and the final
  notice comes as before. (2) The transfer ends and nothing stays on the
  Island.
- **Result:** pending
- **Evidence:** none yet; never seen on screen

## VAL-CEL-D-049-5 — Disk eject

- **Status:** pending
- **Related implementation:** CEL-D-049
- **Requires:** the deployed shell after the landing and a restart of the
  shell; a USB stick with a copy not yet written
- **Procedure:** Eject it from the storage sheet.
- **Pass condition:** The Island shows the eject, with no percentage, until the
  disk can be unplugged, and then the notice.
- **Result:** pending
- **Evidence:** none yet; never seen on screen

## VAL-CEL-D-049-6 — Phone call

- **Status:** pending
- **Related implementation:** CEL-D-049
- **Requires:** the deployed shell after the landing and a restart of the
  shell; a phone linked with Magnetita
- **Procedure:** (1) Receive a call from a known number and answer from the
  card, then hang up. (2) Receive another and silence it. (3) Receive one with
  the session locked.
- **Pass condition:** (1) The card shows who calls and stays while it rings;
  both buttons act on the phone. (2) The phone goes quiet. (3) The locked
  screen shows no name.
- **Result:** pending
- **Evidence:** none yet; never seen on screen

## VAL-CEL-D-049-7 — Microphone and shared screen

- **Status:** pending
- **Related implementation:** CEL-D-049
- **Requires:** the deployed shell after the landing and a restart of the
  shell; a browser with a call page
- **Procedure:** (1) Use the microphone in the page; mute and unmute it from
  its dot. (2) Share the screen, then stop it from the page.
- **Pass condition:** (1) The dot shows while the microphone is in use, names
  the program, and muting silences the page. (2) The dot shows while the screen
  is shared and goes with it. A share through `xdg-desktop-portal-wlr`, the
  suite's portal, has no stop button: niri can only stop its own PipeWire casts.
- **Result:** pending
- **Evidence:** none yet; never seen on screen

## VAL-CEL-D-049-8 — Generic progress

- **Status:** pending
- **Related implementation:** CEL-D-049
- **Requires:** the deployed shell after the landing and a restart of the
  shell; `notify-send`
- **Procedure:** Run `notify-send -h int:value:30 -r 4242 Copy`, then the same
  with 70 and 100, then close the notice.
- **Pass condition:** One activity follows the value and leaves with its
  notice.
- **Result:** pending
- **Evidence:** none yet; never seen on screen

## VAL-CEL-D-049-9 — Saved windows

- **Status:** pending
- **Related implementation:** CEL-D-049
- **Requires:** as `VAL-CEL-D-056-4`; both outputs
- **Procedure:** (1) Minimize three windows with the bind, from each output.
  (2) Click the stack; look at them over a busy window. (3) Restore one
  with a click, close one with a middle click. (4) Open them again and use only
  `Tab`, the arrows, `Enter`, `Delete` and `Escape`; then press beside the
  thumbnails, and on the Island. (5) Minimize more than one row of windows and
  open them. (6) Leave the thumbnails open and lock; then open them on one
  output and unplug it. (7) Drag a window to the old corner.
- **Pass condition:** (1) Each window flies to the Island of its output and the
  stack counts it. (2) As `VAL-CEL-D-056-4`. (3) The window grows out of its
  thumbnail; the closed one leaves the list. (4) The focused thumbnail is
  ringed and every way of closing works. (5) Every row is inside the output.
  (6) Nothing shows on the locked screen, and no surface is left behind. (7)
  Nothing happens, and nothing is on the left edge.
- **Result:** pending
- **Evidence:** none yet; never seen on screen

## VAL-CEL-D-049-10 — Notices and levels under the clock

- **Status:** pending
- **Related implementation:** CEL-D-049
- **Requires:** the deployed shell after the landing and a restart of the
  shell; `notify-send`
- **Procedure:** (1) Send three notices while music plays. (2) Change the
  volume with a key. (3) Send one while a card is open.
- **Pass condition:** (1) They show below the time, which stays whole, with the
  earlier ones behind. (2) The level shows below too. (3) The notice takes the
  card's place and gives it back.
- **Result:** pending
- **Evidence:** none yet; never seen on screen

## VAL-CEL-D-049-11 — The `"En vivo"` page

- **Status:** pending
- **Related implementation:** CEL-D-049
- **Requires:** the deployed shell after the landing and a restart of the
  shell; three activities running
- **Procedure:** (1) Open the Island with something running and then with
  nothing. (2) On the page, use every button of each row with the keyboard.
- **Pass condition:** (1) It opens on `"En vivo"` first, and on the usual page
  after. (2) Every row says where its activity shows, and each button does what
  its name says.
- **Result:** pending
- **Evidence:** none yet; never seen on screen

## VAL-CEL-I-073 — A hung X11 window is announced and only it is closed

- **Status:** pending
- **Related implementation:** CEL-I-073
- **Requires:** the deployed shell after the landing; the
  `xwayland-satellite` of `XWAYLAND-SATELLITE` (branch `melibea`) installed
  as `~/.local/lib/melibea/xwayland-satellite` (the file name must not
  change: `niri-force-close` matches it), set as niri's `xwayland-satellite`
  `path`, and a new login
- **Procedure:** (1) Open two X11 applications. `kill -STOP <pid of one>`,
  focus it and wait about 8 s. (2) Press `"Forzar cierre"`. (3) Suspend a
  game with Melibea, then close it from the minimize shelf
- **Pass condition:** (1) the notice names only that application. (2) it
  closes within about 3 s; the other stays and a new X11 application still
  opens. (3) the game closes by its own request, not cut off
- **Result:** pending
- **Evidence:** [CEL-I-073](docs/evidence/2026-12-27-cel-i-073-x11-unresponsive.md)

## VAL-CEL-D-050-1 — Drop a window on the Island

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; the fork with `U16` installed and a new login
- **Procedure:** (1) Drag a window near the Island and drop it on the slot. (2) Drag another and drop it outside
- **Pass condition:** (1) The slot opens when near, lights when over, and the window flies to the kept icons. (2) It is placed as usual
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-2 — Minimize bind flies to the kept icons

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; windows on each monitor
- **Procedure:** `Mod+B`, `N` with a focused window on each monitor
- **Pass condition:** The window flies to that monitor's Island
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-3 — Kept windows icon

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; five windows to minimize
- **Procedure:** Minimize five windows
- **Pass condition:** Three overlapping app icons, the last one in front, and `+2`
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-4 — Siderita jobs

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; Siderita restarted
- **Procedure:** Copy for more than 3 s; pause, resume, cancel. Then a very short copy
- **Pass condition:** One activity and no banner; the short one never shows
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-5 — Berilo downloads

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; Berilo restarted
- **Procedure:** Two downloads, one without a size; cancel one; close the tab of the other
- **Pass condition:** Two rows, the second without a bar; both leave when cancelled or closed
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-6 — Phone transfers

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; magnetitad restarted and the phone linked
- **Procedure:** Receive and send a video; cancel one
- **Pass condition:** Progress both ways; the cancelled send stops and the phone says so
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-7 — Malaquita progress

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; Malaquita restarted
- **Procedure:** Update packages
- **Pass condition:** Progress without buttons
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-8 — Restart pending

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; a kernel update
- **Procedure:** Update the kernel, also with `pacman` in a terminal; restart the shell; press the restart button
- **Pass condition:** `"Reinicia"` appears when pacman ends, survives the shell restart, and the button reboots
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-9 — Antivirus scan

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; Calisto running
- **Procedure:** Quick scan from Barita; stop it on the Island
- **Pass condition:** Count, bar and folder name; it stops
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-10 — Camera dot

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; Calisto running
- **Procedure:** Open the camera in the browser
- **Pass condition:** A green dot within 10 s and a card naming the app
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-11 — Attention and screen cast

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; the fork with `U16`
- **Procedure:** An app on another workspace asks for attention; press `"Ir"`. Share the screen through the portal and stop it
- **Pass condition:** The window is focused; the cast ends
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-12 — Long terminal commands

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; the line in `.zshrc` from the README of the evidence and a new terminal
- **Procedure:** `sleep 15`, `cargo build --release`, `nvim`, a command with a leading space
- **Pass condition:** Only the first two show, from 10 s, without their arguments; `"Ir"` focuses their terminal
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-13 — File tray

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; a phone linked and Calisto running
- **Procedure:** Drop three files on the Island, drag them out to another window, send to the phone, scan, empty
- **Pass condition:** The originals never move and each button does what it says
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-14 — Activities in the bar and the live page

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; a download and many activities
- **Procedure:** Drag an activity to the bar and back; restart the shell; scroll `"En vivo"`
- **Pass condition:** It stays where it was dropped; every row is reachable
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-15 — Notification history scrolls

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; more than 20 notifications
- **Procedure:** Open the notifications page from the Island and from the bar; scroll; dismiss a row at the bottom; clear all
- **Pass condition:** All kept notices (50 at most) are reachable and the buttons work after scrolling
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-D-050-16 — Calendar buttons

- **Status:** pending
- **Related implementation:** CEL-D-050
- **Requires:** the deployed shell after the landing and a restart of it; none
- **Procedure:** Open the calendar and use its three header buttons with pointer and keyboard
- **Pass condition:** Three icon buttons: previous month, today, next month
- **Result:** pending
- **Evidence:** [CEL-D-050](../docs/evidence/2026-12-27-cel-d-050-island-live-v2.md); never seen on screen

## VAL-CEL-I-074 — The kept-window thumbnails answer the pointer

- **Status:** pending
- **Related implementation:** CEL-I-074
- **Requires:** the deployed shell after the landing and a restart of it
- **Procedure:** Minimize two windows, press the stack in the Island, click one thumbnail; open it again and press outside
- **Pass condition:** they come out of the stack; a click brings the window back from its thumbnail; a press outside only closes them
- **Result:** pending
- **Evidence:** [CEL-I-074](docs/evidence/2026-12-28-cel-i-074-kept-thumbnails.md); never seen on screen

## VAL-CEL-D-051 — Short motion, travelling marks and soft scroll edges

- **Status:** pending
- **Related implementation:** CEL-D-051
- **Requires:** the deployed shell and applications after the landing, a
  restart of the shell, one output at scale 1
- **Procedure:** (1) In Siderita, change folders, click places of the side
  panel one after another and switch tabs. (2) Open and close a capsule menu,
  an application menu and a dialog. (3) Scroll a long folder, a capsule menu,
  the launcher and a settings page to the middle and to each end. (4) In
  Cuprita, Apariencia: try the four speeds, «Al instante», the four edges,
  the height and the shade. (5) Turn on «Reducir el movimiento».
- **Pass condition:** (1) the content changes at once with a short fade and no
  blur, and one mark travels to the row or tab chosen. (2) Menus keep their
  animation, shorter. (3) Content fades only on the side with more to scroll,
  over the glass, with no hard line; the scroll bar stays whole. (4) Every
  choice applies without restarting anything. (5) Nothing slides or grows.
- **Result:** pending
- **Evidence:** [CEL-D-051](../docs/evidence/2026-12-28-cel-d-051-motion-and-scroll-edge.md); never seen on screen

## VAL-CEL-D-052 — Loose activities: capsules, wide menu, copy percent

- **Status:** pending
- **Related implementation:** CEL-D-052
- **Requires:** the deployed shell after the landing and a restart of it; Siderita installed; a copy of a few large files to a USB disk; at least two activities dragged out of the Island (a copy and a scan, say)
- **Procedure:** (1) Drag two activities to the bar. (2) Look at their capsules. (3) Press one. (4) Open the «En vivo» tab on the Island. (5) Copy one large file with Siderita and watch its percent
- **Pass condition:** (1) Each is its own capsule left of the clock-side end zone, a gap apart, none inside the end zone. (2) A ring and a percent (a time for a command), never the title; the capsule keeps its width as the figures change; a 3 px line shows under it with a percent. (3) A 520 px menu with only that activity, titled by its kind, title and detail whole, the line, the percent, the buttons below at the right; time left stays in the detail. (4) Every activity, same rows. (5) A single file shows a percent that follows the bytes
- **Result:** pending
- **Evidence:** [CEL-D-052](../docs/evidence/2026-12-28-cel-d-052-island-loose-activities.md); never seen on screen

## VAL-CEL-D-053 — Press and bounce choices, Berilo's bar, vault window

- **Status:** pending
- **Related implementation:** CEL-D-053
- **Requires:** the deployed shell and applications after the landing, a
  restart of the shell, Berilo restarted
- **Procedure:** (1) In Cuprita, Apariencia, set «Hundimiento al pulsar» and
  «Rebote» to each value and press buttons and rows. (2) Open a new Berilo
  tab. (3) In Berilo's settings, open the vault page; unlock the vault, pasting
  the password with Ctrl+V.
- **Pass condition:** (1) the change applies at once, «Ninguno» moves nothing.
  (2) The top bar's field stands centred over the page's field. (3) The note
  shows whole, the password window has one surface with no inner box, and
  the pasted password shows as dots.
- **Result:** pending
- **Evidence:** [CEL-D-053](../docs/evidence/2026-12-28-cel-d-053-press-feel-and-berilo-fixes.md); never seen on screen

## VAL-CEL-PERF-1 — The shell answers as before with its threads asleep

- **Status:** pending
- **Related implementation:** `PERF-1`
- **Requires:** the shell restarted after the landing
- **Procedure:** turn the volume wheel fast and press mute; copy and paste from the clipboard history; switch night light on and off; change a setting in Cuprita; plug or change the default audio output
- **Pass condition:** each change shows at once, as before
- **Result:** not run by hand
- **Evidence:** —

## VAL-CEL-D-054 — Input boxes do not sink

- **Status:** pending
- **Related implementation:** `CEL-D-054`
- **Requires:** the landed and deployed shell and applications, restarted
- **Procedure:** press a password box (an administrator prompt, a Wi-Fi
  password, the keyring) and Berilo's address bar and home search box.
- **Pass condition:** none of them shrinks under the press; buttons still do.
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-CEL-D-055 — One quiet field everywhere

- **Status:** pending
- **Related implementation:** `CEL-D-055`
- **Requires:** the landed and deployed shell, Siderita and Berilo, restarted
- **Procedure:** point at, press and type in Siderita's path and search pills,
  Berilo's address bar and home search box, a password prompt and the weather
  place search.
- **Pass condition:** no box shrinks or flashes on a press; the pointer fades
  in a light wash and typing fades in a blue edge, with no growing line.
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-CEL-D-056-1 — Menus and island without a box

- **Status:** pending
- **Related implementation:** `CEL-D-056`
- **Requires:** the fork's niri from branch `halo` running, then the deployed
  shell and Cuprita, restarted
- **Procedure:** over a light window, a dark window and the bare wallpaper, open
  every menu of the bar, a long tray menu with a submenu, and each page of the
  island. Scroll the long ones.
- **Pass condition:** the pieces lie over an oval with no visible box or edge,
  every piece inside it; subtitles and section labels read on all three; a row
  at a scroll edge is cut, not dropped at once; nothing flickers.
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-CEL-D-056-2 — The menus from the keyboard

- **Status:** pending
- **Related implementation:** `CEL-D-056`
- **Requires:** as `VAL-CEL-D-056-1`
- **Procedure:** in the volume menu press Tab through every stop and the arrows
  on a level; in the capture menu press Tab, then a letter shown on a tile.
- **Pass condition:** the ring is seen on every stop, headings and levels
  included; a focused bubble shows its name; the letter runs its action.
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-CEL-D-056-3 — Halo, wallpaper brightness and screen corners

- **Status:** pending
- **Related implementation:** `CEL-D-056`
- **Requires:** as `VAL-CEL-D-056-1`
- **Procedure:** in Cuprita, `Material`, move the three sliders of the
  menus' background. In `Apariencia`, lower the wallpaper's brightness on one
  output and raise the curve of the corners. Take a screenshot, open a
  fullscreen video, lock the session, and set both back.
- **Pass condition:** each change shows at once; only that output's picture
  darkens; the corners curve on every output and on the lock, not in the
  screenshot nor over the video; 0 px leaves them straight.
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-CEL-D-056-4 — The minimized windows as a menu

- **Status:** pending
- **Related implementation:** `CEL-D-056`
- **Requires:** as `VAL-CEL-D-056-1`; `bubbles` on
- **Procedure:** minimize one window, then four, then more than a row, one of
  them tall and narrow. Over a light window, a dark window and the bare
  wallpaper, click the stack. Hover, press and use the keyboard. Restore one
  with a click, close one with a middle click, press beside them. Open them
  with an application's menu open, and from the other output. In Cuprita set
  the reach of the menus' background to its least and look again.
- **Pass condition:** they come out of the stack and go back to it; no glass
  shows around a picture; icons and titles read on all three; the oval holds
  every title, at the least reach too; the restored window grows out of its
  picture, which is not left behind; the others close up after one is closed.
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-CEL-I-076 — The session survives a niri that does not start

- **Status:** pending
- **Related implementation:** `CEL-I-076`
- **Requires:** the landed unit, the lines of
  `contrib/session/install.sh` run by the author, one session of the forked
  niri longer than 10 minutes, and work saved
- **Procedure:** log out and enter `Niri`; log out and enter `Niri (rescate)`;
  from that terminal or a TTY rename `~/.local/lib/celestina/niri` to
  `niri.off`, log out, enter `Niri`; rename `niri.prev` to `niri.prev.off`
  too, log out, enter `Niri`; then rename both back.
- **Pass condition:** the first login is the usual session; the second opens a
  menu that says the rescue was asked for; the third is the usual desktop with
  the previous-version notification; the fourth opens the menu with code 127
  without returning to the greeter; `Mod+Shift+E` leaves each time.
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed
