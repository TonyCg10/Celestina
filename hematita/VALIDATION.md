# Author validation — Hematita

This queue contains no implementation work and never blocks `ROADMAP.md`.

## VAL-H1 — Live CPU and memory on the real session

- **Status:** passed
- **Related implementation:** H1
- **Requires:** the deployed Hematita on the real session
- **Procedure:** launch `hematita`; watch the CPU graph for a minute while
  compiling something; switch to Memory with the pointer and with the arrow
  keys from the strip; read the strip with the screen reader; check the
  monitor's own CPU in another tool while idle
- **Pass condition:** the graph advances once per second without stutter;
  values match another monitor within a few percent; the strip is reachable by
  Tab and walkable by arrows; the screen reader names each section and its
  checked state; Hematita idles under 1 % CPU
- **Result:** passed — the remediation VIS-2 was validated through VAL-VIS-2
- **Evidence:** author's screenshots, 2026-09-23, recorded in [visual feedback](docs/evidence/2026-09-23-visual-feedback.md)
- **Remediation:** `VIS-1` in [plan](docs/plans/archive/2026-09-23-visual-feedback.md)
- **Remediation validated:** VAL-VIS-2

## VAL-H2 — Every resource, live, on the real session

- **Status:** pending
- **Related implementation:** H2
- **Requires:** the deployed Hematita 0.3.0 on the real session; a USB disk to
  plug in; the Wi-Fi interface up
- **Procedure:** launch `hematita`; read the side list; copy a large file
  between two disks and watch both rows; download something and watch the
  interface; run a GPU load and watch the GPU row; open the processor and
  toggle the per-core grid; plug a USB disk in and out; make `/proc/diskstats`
  unreadable is not possible, so instead unplug the Wi-Fi and confirm its row
  says it is down rather than vanishing; watch Hematita's own CPU while idle;
  walk the resource list by Tab and by screen reader from the strip down to
  the last interface; read a disk's Capacidad and a Wi-Fi row's Velocidad
  and Estado and confirm they are plausible numbers, not "NaN" or blanks
- **Pass condition:** every whole disk and interface appears with its model or
  name; rates match another tool within a few percent; the selected row stays
  selected across a hot-plug; the grid shows one graph per core; an unreadable
  or absent source is a Spanish sentence in its own row, not a frozen number;
  Hematita idles under 1 % CPU; every row is reachable by keyboard and named
  by the screen reader; no fact reads NaN
- **Result:** not run
- **Evidence:** none

## VAL-H3 — Processes and applications on the real session

- **Status:** failed
- **Related implementation:** H3
- **Requires:** the deployed Hematita 0.4.1 on the real session; a process of
  the author's to end (for example `sleep 600` in a terminal); one root
  process visible
- **Procedure:** open Procesos; type part of a name in the search and watch
  the table narrow; click each column title and confirm the order flips;
  select the `sleep` row and press Terminar; select another own process and
  press Matar, then cancel in the dialog with Escape, then confirm; select a
  root process and read the bar; walk the table by Tab and arrows and by
  screen reader; tab into the table once, arrow down, wait ten seconds, arrow
  down again and confirm the selection moved one row; open Aplicaciones,
  confirm the running desktop applications appear with their icons and names,
  expand one and read its processes, then fold and unfold one from the
  keyboard with Left and Right; leave the table open for a minute and confirm
  the selection and scroll position do not jump; check Hematita's own CPU
  while idle on Procesos
- **Pass condition:** the search narrows live; every column sorts both ways;
  Terminar ends `sleep` within a second; the dialog contains focus, Escape
  cancels, the confirm kills; a root process shows the not-actionable words
  and no dialog opens; every row and control is reachable by keyboard and
  named by the screen reader; every running desktop application has an icon
  (a missing icon is a `VAL` failure to record, not a crash); the table keeps
  its place across ticks; Hematita idles under 2 % CPU on Procesos
- **Result:** failed on 2026-09-23 — the search field, the action capsule and the table read as one flat surface; the rows ran into the card's rounded corners; path-named processes (`Z:\mnt\...\x.exe`, `/usr/lib/...`) were unreadable; the capsule's glyphs sat too close together; every one of the author's own processes read "—" for its disk rates; two `hematita` processes were running. The rest of the procedure was not reported
- **Evidence:** author's screenshots, 2026-09-23, recorded in [visual feedback](docs/evidence/2026-09-23-visual-feedback.md)
- **Remediation:** `VIS-1` in [plan](docs/plans/archive/2026-09-23-visual-feedback.md)
- **Remediation validated:** VAL-VIS-2

## VAL-H4 — Sensors on the real session

- **Status:** failed
- **Related implementation:** H4
- **Requires:** the deployed Hematita 0.5.1 on the real session; a GPU load
  and a compile to heat things up
- **Procedure:** open Sensores; count the chip cards against
  `ls /sys/class/hwmon/*/name`; read the processor's Tctl, the GPU's edge and
  junction, the NVMe composites, the six board fans and the three labelled
  board voltages; run a GPU load for a minute and watch the GPU temperature,
  fan and power rows move and their session maximum rise; hover nothing (no
  tooltips exist); walk the cards by keyboard and screen reader; on Procesos,
  terminate a `sleep` and confirm the confirmation sentence stays until you
  select another row; type a name quickly and confirm the table does not
  stutter; check Hematita's idle CPU on Sensores; Tab into Sensores once and
  arrow through the cards; unplug nothing, but confirm that the page, not its
  rows, is the single Tab stop
- **Pass condition:** every chip in `/sys/class/hwmon` has a card and every
  `_input` channel a row with a plausible value and unit; labelled channels
  show the kernel's label, unlabelled ones a numbered word; limits appear
  where the kernel has them; session minimum and maximum move; the GPU rows
  change under load; every row is reachable and named; the terminate
  sentence persists; typing is smooth; idle CPU under 2 %
- **Result:** failed on 2026-09-23 — channels read as the kernel's abbreviations (`Tctl`, `vddgfx`, `PPT`); every value was the same colour whatever its kind; the NVMe rows showed a maximum of 65 261.8 °C, the kernel's sentinel, and a fan's line showed two maxima side by side and a thousands separator that reads as a decimal mark. The rest of the procedure was not reported
- **Evidence:** author's screenshots, 2026-09-23, recorded in [visual feedback](docs/evidence/2026-09-23-visual-feedback.md)
- **Remediation:** `VIS-1` in [plan](docs/plans/archive/2026-09-23-visual-feedback.md)
- **Remediation validated:** VAL-VIS-2

## VAL-H5 — Services and foreign processes on the real session

- **Status:** pending
- **Related implementation:** H5
- **Requires:** the deployed Hematita 0.6.1; a session with or without an
  authentication agent (state which)
- **Procedure:** open Servicios; compare the count of user services with
  `systemctl --user list-units --type=service`; stop and start a harmless
  user service (`at-spi-dbus-bus.service` restarts on demand) and watch its
  state change; filter by name; toggle Sistema and Usuario; try to restart a
  system service and read the outcome sentence (with no agent it must name
  the missing agent, not fail silently); on Procesos, select a root process
  and press Terminar, then read the sentence; walk the list by keyboard and
  screen reader; confirm Escape cancels the confirming dialog
- **Pass condition:** counts match; the user service's state follows the
  action within a second; the filter and toggles narrow live; a system
  action without an agent says so in Spanish; with an agent, the polkit
  dialog actually appears — for a system unit and for a foreign process —
  and the action follows the answer;
  every row and control reachable and named; idle CPU under 2 % on Servicios
- **Result:** not run
- **Evidence:** none

## VAL-VIS-1 — The corrected screens on the real session

- **Status:** failed
- **Related implementation:** VIS-1
- **Requires:** the deployed Hematita 0.6.2 on the real session; one Windows
  executable or `/usr/lib` binary running as the author
- **Procedure:** launch `hematita`; look at the strip; look at the
  Performance list and each detail (processor, memory, GPU, a disk, an
  interface) and the per-core grid; open Procesos and read the bar, the
  card, the column titles and a path-named process; copy a large file and
  watch a process of the author's own gain a read or write rate; read a
  foreign process's rates; open Servicios and read a unit's two lines; open
  Sensores and read the processor, GPU, NVMe and board rows; launch
  `hematita` a second time from a terminal
- **Pass condition:** each strip item's glyph and word sit centred in its
  pill; no sparkline or core graph reaches its rounded corners; the
  processor, memory, GPU, disk and network each have their own colour and a
  high load still turns amber or red; the bar sits on the canvas with a
  spaced capsule, and the table is one card whose titles, hairline and rows
  stay inside its corners; a path-named process reads its file name and the
  screen reader still reads its full path; an own idle process reads
  "0 B/s" and a busy one a rate, a foreign one "—"; a unit leads with its
  description; known sensor labels read as words, each kind has its dot and
  colour, no limit is absurd, and no reading has a thousands separator; the
  second launch raises the first window, or says on stderr why it could not
- **Result:** failed on 2026-09-23 — every data refresh scrolled the process table back to its top, and the Aplicaciones page opened with every application unfolded. The rest of the procedure was not reported
- **Evidence:** author's report, 2026-09-23, recorded in [scroll and folds](docs/evidence/2026-09-23-scroll-and-folds.md)
- **Remediation:** `VIS-2` in [plan](docs/plans/archive/2026-09-23-scroll-and-folds.md)

## VAL-VIS-2 — The lists keep their place and applications open folded

- **Status:** passed
- **Related implementation:** VIS-2
- **Requires:** the deployed Hematita 0.6.3 on the real session
- **Procedure:** launch `hematita`; open Procesos, scroll the table well
  down and wait ten seconds without touching it; open Aplicaciones and look
  at every group; move the cursor with the arrows past the bottom and top of
  the view; on an application row press Right, then Left; repeat the scroll
  and wait on Servicios and Sensores
- **Pass condition:** the scrolled table stays where it was across every
  refresh; every application is folded when the page opens; the arrows
  still bring the cursor into view; Right unfolds the application under the
  cursor and Left folds it; Servicios and Sensores also keep their place
- **Result:** the author scrolled the process table, waited, and it stayed;
  applications opened folded; no flicker on refresh (2026-09-23)
- **Evidence:** author's report, 2026-09-23, recorded in [release evidence](docs/evidence/2026-09-23-release-1.md)

## VAL-S1 — The storage analyzer on the real session

- **Status:** pending
- **Related implementation:** S1
- **Requires:** the deployed Hematita 1.1.0; a USB disk with something disposable on it
- **Procedure:** open the storage section; read the locations and their occupation against `df -h`; enter the home location, browse two levels, scan there and watch the progress; cancel a scan of the whole home halfway, then scan it fully; compare the biggest folder's size with `du -sh`; enter a `/mnt` disk and scan it; enable the duplicates filter, verify one group, select all but one and trash them, then find them in Siderita's trash; enable the empty-folders filter and trash three of them; on the USB disk delete one file permanently through the dialog; walk lists and treemap by keyboard; watch Hematita's CPU a minute after a scan; on the USB disk, start a large permanent deletion and cancel it halfway, and confirm the sentence names the count actually removed; try to trash a bind mount and then the disk's own root, and confirm both are refused; after the scan, replace a file with a new one of the same name and try to delete it, expecting a refusal; delete a symbolic link that points at a folder and confirm only the link goes, not the folder's contents; trash a single entry and confirm it asks no question, by design
- **Pass condition:** occupation matches `df` within rounding; the scan advances visibly and cancels within a second; the folder size matches `du` within 1 %; verified duplicates are byte-identical (`cmp` on one pair); trashed entries appear in the trash and the tree updates without a rescan; the permanent deletion asks, names the count and size, and removes only what was selected; every list and the treemap reachable by keyboard; idle CPU under 2 % after a scan; a cancelled permanent deletion's sentence names exactly what it removed before stopping; a bind mount and a disk's own root are both refused for trash and for permanent deletion; a file replaced after the scan is refused rather than removed; deleting a symbolic link to a folder removes only the link; trashing one entry alone asks no confirmation
- **Result:** not run
- **Evidence:** none

## VAL-S2 — Hardened deletion on the real session

- **Status:** pending
- **Related implementation:** S2
- **Requires:** the deployed Hematita 1.1.1; a USB disk with disposable folders
- **Procedure:** on the USB disk, scan, select a large folder and delete it, cancel halfway: the row shows the new size within a second and matches `du`; make a folder unreadable inside a selected tree (`chmod 000`), delete the selection: the whole deletion is refused with nothing removed, because the read-only pass cannot check that folder for a mount; make a folder read-only inside another selected tree (`chmod 555` on a folder holding files), delete the selection: the outcome is partial, names the count, and once the graft lands the row shows the true remaining size (matching `du`); this pair of steps closes the S2-A2 re-review note; replace a selected folder by a symbolic link to another folder after the scan and delete: refused, the link's target untouched; select a folder and its child and read the dialog's count (one); with two entries selected, open the deletion dialog, untick one selected entry and tick another while the dialog is open, confirm: refused, nothing removed, and the sentence names the live count; cancel a deletion of a single large folder halfway: the outcome is cancelled, not partial, and the row still shows the true remaining size; keyboard as in VAL-S1
- **Pass condition:** no size on screen disagrees with `du` after any stopped deletion; the symbolic-link case is refused; the dialog count equals what is acted on; a selection changed while the dialog is open is refused; the section still idles under 2 % CPU
- **Result:** not run
- **Evidence:** none

## VAL-S3 — Shared usage controls and the folder argument

- **Status:** pending
- **Related implementation:** S3, S3-B, S3-C
- **Requires:** the deployed Hematita carrying `S3-A`; `~/Descargas`
- **Procedure:** with no Hematita running, launch `hematita ~/Descargas`: the window opens on Almacenamiento browsing that folder; with it running, launch `hematita ~/Documentos`: no second window, the running one raises and browses the new folder; launch `hematita <relative path>` from a terminal in another folder: the section browses the folder relative to that terminal; launch `hematita /etc/hostname`: the window opens as usual and stderr says the path is not a folder; an `Open` that arrives during a scan drops the analysis, as crumb navigation does; scan a folder and repeat the storage steps of `VAL-S1` with the shared list and map: the arrows walk both, Enter enters, Backspace goes up, Space in the list or the map marks the entry under the cursor, Delete asks to trash the selection; with a filter on, tiles outside it and the remainder are dimmed and an empty list reads "Nada coincide con el filtro"; on 1.2.1 (`S3-B`) look at the colours and the corners; on 1.2.2 (`S3-C`) scan a folder, enable a filter and the details, go to Rendimiento and back: everything is as left; from the locations zone, a disk plugged in meanwhile appears
- **Pass condition:** both launches land on the folder; Space toggles and Delete asks from either control; the list and map look and read as in `VAL-S1`; neighbouring tiles and their rows share one colour each, six tones rotate by size rank; duplicate/empty/unreadable keep their own colour; the list and map corners are concentric with the panel and no text touches the edge; the details card is shown on first visit; after the section round trip the folder, analysis, filter, details, selection and cursor are unchanged, and the locations zone lists the newly plugged disk; Orca announces each list row as it gets the cursor
- **Result:** not run
- **Evidence:** none


## VAL-HEM-H1 — Mounts, resolved paths and duplicates after the hardening

- **Status:** pending
- **Related implementation:** HEM-H1-A
- **Requires:** the deployed Hematita and Siderita carrying `HEM-H1-A`; a
  folder reached through a symbolic link (for example `ln -s ~/data
  ~/link`); a bind mount on the same disk (`sudo mount --bind ~/music
  ~/data/bound`, undone afterwards with `sudo umount`); two copies of
  one file
- **Procedure:** in Hematita, open `~/link` and scan it: the crumbs keep
  the path as opened, the analysis matches a scan of `~/data`, and
  `bound` is listed as another mount with no size; select `bound`, and
  then its holding folder, and delete permanently: both are refused and
  nothing under `~/music` changes; trash `bound`: refused. In Siderita,
  open `~/link` and show its folder usage: the current path and the first
  crumb name `~/data`, `bound` is not descended into, and moving up
  and down the crumbs still works. Back in Hematita, check that the
  duplicate rows show each file's size and list the groups that free the
  most first, and that confirming them marks the two copies identical
- **Pass condition:** a folder reached through a link is analysed as its
  real folder in both applications, Siderita shows it under its real path,
  and nothing reads as broken because of it; the
  bind mount is a leaf and every deletion or trash that would cross it is
  refused with nothing removed; duplicate sizes match `ls -l`
- **Result:** not run
- **Evidence:** none

## VAL-HEM-H1-B — A bounded storage page and honest services after the hardening

- **Status:** pending
- **Related implementation:** HEM-H1-B
- **Requires:** the deployed Hematita carrying `HEM-H1-B`; a folder with
  a few thousand entries (for example `node_modules` or a photo dump) and
  a folder with many duplicate files; the polkit authentication agent of
  the real session
- **Procedure:** scan the big folder: the list shows forty rows, the last
  being the merged row, in the neutral colour, which names its count and
  that Enter lists more, and the map as many tiles; before moving the cursor the details card shows nothing;
  move to the last row by keyboard, read the details (no path) and hear
  Orca name the row; Space on it selects nothing; press Enter (and, once,
  double-click it): forty more entries are listed each time, the cursor
  stays where it was, the map does not change, and at the end the list
  holds every entry with no merged row; select one of the smallest entries
  and trash it; turn the duplicate filter on: the list keeps small
  matching entries that were inside "otros" before, and the map dims what
  does not match. Scan the duplicates folder and press "confirm": the page
  fills in steps a few times per second, the window stays responsive, and
  the duplicate filter then keeps only folders with a proven copy. On
  Servicios, stop a system unit and leave the polkit prompt open for five
  minutes: at 300 s the page reads the action as failed; then
  `ps -T -p $(pidof hematita)` lists no `hematita-systemd` or
  `hematita-systemd-call` thread (one left means closing the connection
  did not release the call: record it); run the action again and answer
  it: it works.
  In Procesos, run `sudo -s` in a terminal and watch the new shell's owner
  become root within two seconds; create a user (`sudo useradd -m probe`)
  and start a process as it (`sudo -u probe sleep 300`): its user column
  reads `probe` within a minute; the application names and icons of the
  Aplicaciones page are the same as before. Close the window while the
  Servicios page is loading: it closes at once. Read a few sizes on
  Rendimiento (the memory row included, now in adaptive units), Procesos
  and Almacenamiento: all use the same units, and a small amount reads
  "N B" everywhere
- **Pass condition:** no folder lists more than forty rows until asked
  for more, every entry is reachable a page at a time, and nothing freezes
  the window; no details show while nothing is chosen; verdicts arrive
  without stalls; an unanswered unit action ends as failed at 300 s,
  leaves no action thread behind, and a later one works; the owner column
  follows `sudo` and names a new user within a minute; closing never
  hangs; byte amounts read alike on every page
- **Result:** not run
- **Evidence:** none

## The Rust build of Hematita

These rows check `hematita-rust`, the build that replaces the Qt one
(plan `docs/superpowers/plans/2026-12-13-hematita-rust-plan.md`). Each is
run on the real session with `hematita-rust` installed beside the Qt
`hematita`, which stays the default until the switch. **One failed row
blocks the switch (unit S).** Steps that need Orca are not checkable until
the `A11Y` unit lands: mark them "not checkable until A11Y" and they do not
block. Close the Qt Hematita before each row: both own their own window but
share nothing else.

Since unit S (2026-12-13) the Rust build is installed as `hematita` and the Qt
one is no longer installed: to repeat a row, run `hematita` where it says
`hematita-rust` and skip closing the Qt window.

## VAL-HR-1 — CPU, memory and graphs

- **Status:** passed
- **Related implementation:** HEM-RUST-APP (H2), AREA
- **Requires:** `hematita-rust` from main `d4b9d5d5` or later
- **Procedure:** run in order:
  1. Launch `hematita-rust`; it opens on Rendimiento.
  2. Compile something for a minute and watch the CPU graph; switch to
     Memory with the pointer and with the arrow keys from the resource list.
  3. Open the processor and toggle the per-core grid.
  4. Copy a large file between two disks and download something; watch the
     disk and interface rows.
  5. Plug a USB disk in and out; turn the Wi-Fi off and on.
  6. Leave the window on Rendimiento, untouched, for a minute and read its
     CPU in another monitor.
  7. Collapse and expand the sidebar.
- **Pass condition:** each graph advances once per second along a smooth
  curve without stutter; values match another monitor within a few percent
  and match the Qt build; the grid shows one graph per core; the selected
  row stays selected across a hot-plug; an absent source reads as a Spanish
  sentence in its row, never NaN or a frozen number; idle CPU under 1 %
  (measured in a nest: 0.18 %); the sidebar collapses to its icons and back
- **Result:** passed by the author in his real session on 2026-12-13: he reported `VAL-HR-1` to `VAL-HR-7` passed and asked for unit S (his words are quoted in the evidence); steps he could not run are not separately recorded
- **Evidence:** author's report in chat, 2026-12-13, recorded in the [HEM-RUST-S evidence](../docs/evidence/2026-12-13-hem-rust-s.md)

## VAL-HR-2 — Processes

- **Status:** passed
- **Related implementation:** HEM-RUST-APP (H3), hematita-engine
- **Requires:** `sleep 600` running in a terminal; one root process
  visible; the polkit authentication agent of the real session
- **Procedure:** run in order:
  1. Open Procesos; type part of a name in the search and watch the list
     narrow; click each column title and confirm the order flips.
  2. Select the `sleep` row and press Terminar; confirm.
  3. Start another `sleep 600`, select it, press Matar, cancel with Escape,
     then press Matar again and confirm.
  4. Start a third `sleep 600`, select it, press Terminar, and before
     confirming end it from the terminal and start a new `sleep 600`; then
     confirm in the dialog.
  5. Select a root process and press Terminar; answer the polkit prompt
     once with cancel and once with your password.
  6. Tab into the list once, arrow down, wait ten seconds, arrow down
     again; hold the down arrow for two seconds.
- **Pass condition:** the list narrows and sorts live; own processes end
  within a second of confirming; Escape cancels without acting; in step 4
  the new process is not touched and the page says the process changed;
  the root process asks through polkit and follows the answer, a cancel
  reading as a Spanish sentence; the selection moves exactly one row per
  press and keeps its row across refreshes; holding the arrow scrolls
  smoothly
- **Result:** passed by the author in his real session on 2026-12-13: he reported `VAL-HR-1` to `VAL-HR-7` passed and asked for unit S (his words are quoted in the evidence); steps he could not run are not separately recorded
- **Evidence:** author's report in chat, 2026-12-13, recorded in the [HEM-RUST-S evidence](../docs/evidence/2026-12-13-hem-rust-s.md)

## VAL-HR-3 — Applications

- **Status:** passed
- **Related implementation:** HEM-RUST-APP (H3)
- **Requires:** two or three graphical applications open, one of them with
  several windows or processes (a browser)
- **Procedure:** run in order:
  1. Open Aplicaciones; read each row's name, icon and usage.
  2. Unfold the browser and read its processes.
  3. Close one application from the page and confirm.
  4. Walk the list by keyboard.
- **Pass condition:** every open application appears once with its name
  and icon (the icons were not seen in a nest: check them here); its
  processes are listed under it; closing asks first and the application
  goes within a second; every row is reachable by keyboard
- **Result:** passed by the author in his real session on 2026-12-13: he reported `VAL-HR-1` to `VAL-HR-7` passed and asked for unit S (his words are quoted in the evidence); steps he could not run are not separately recorded
- **Evidence:** author's report in chat, 2026-12-13, recorded in the [HEM-RUST-S evidence](../docs/evidence/2026-12-13-hem-rust-s.md)

## VAL-HR-4 — Sensors

- **Status:** passed
- **Related implementation:** HEM-RUST-APP (H4)
- **Requires:** a CPU load to run (a compile)
- **Procedure:** run in order:
  1. Open Sensores; compare each chip's temperatures and fans with
     `sensors`.
  2. Run the load for a minute and watch the values, their lowest and
     highest, and any limit.
  3. Walk the cards by the arrow keys.
- **Pass condition:** one card per chip, two chips of one driver numbered;
  values match `sensors` within a degree; lowest and highest follow the
  load; no value or label is cut at the window's default size; the arrows
  cross the list card by card
- **Result:** passed by the author in his real session on 2026-12-13: he reported `VAL-HR-1` to `VAL-HR-7` passed and asked for unit S (his words are quoted in the evidence); steps he could not run are not separately recorded
- **Evidence:** author's report in chat, 2026-12-13, recorded in the [HEM-RUST-S evidence](../docs/evidence/2026-12-13-hem-rust-s.md)

## VAL-HR-5 — Services on both buses

- **Status:** passed
- **Related implementation:** HEM-RUST-APP (H4)
- **Requires:** the polkit authentication agent; a harmless user service
  (`at-spi-dbus-bus.service`) and a harmless system service
- **Procedure:** run in order:
  1. Open Servicios; compare the counts with
     `systemctl --user list-units --type=service` and
     `systemctl list-units --type=service`.
  2. Toggle the three scope buttons; search by name and by description.
  3. Stop, start and restart the user service; each asks first.
  4. Restart the system service; answer polkit once with cancel and once
     with your password.
  5. Leave a polkit prompt open for five minutes.
- **Pass condition:** counts match; filters narrow live; every action asks
  for confirmation (Iniciar too, unlike the Qt build) and the state follows
  within a second; the system action goes through polkit and a cancel reads
  as a Spanish sentence; at 300 s an unanswered action reads as failed and
  a later one works; the scope badge is not cut
- **Result:** passed by the author in his real session on 2026-12-13: he reported `VAL-HR-1` to `VAL-HR-7` passed and asked for unit S (his words are quoted in the evidence); steps he could not run are not separately recorded
- **Evidence:** author's report in chat, 2026-12-13, recorded in the [HEM-RUST-S evidence](../docs/evidence/2026-12-13-hem-rust-s.md)

## VAL-HR-6 — Storage, trash and permanent deletion

- **Status:** passed
- **Related implementation:** HEM-RUST-APP (H5), USAGE
- **Requires:** a temporary folder made for this row
  (`mkdir -p /tmp/hr6 && cp -r ~/Descargas/<something> /tmp/hr6/` plus a
  few duplicated files); a folder with a few thousand entries
- **Procedure:** run in order:
  1. With no Hematita running, `hematita-rust /tmp/hr6`: the window opens
     on Almacenamiento browsing it. With it running,
     `hematita-rust ~/Documentos`: no second window; the running one raises
     and browses that folder.
  2. Scan `/tmp/hr6`; read the list, the map and the details card.
  3. Walk list and map by arrows; Right enters a folder, Backspace goes up,
     Space marks (Enter and Space are one key in the toolkit for now: Enter
     also marks).
  4. Mark one entry and press Supr: the trash dialog; confirm and find the
     entry in the trash.
  5. Mark another entry and press Shift+Supr: the permanent deletion
     dialog with "Borrar definitivamente"; cancel with Escape, then
     confirm.
  6. Turn the duplicate filter on; scan the big folder and read the
     merged row and its "list more".
  7. Close the window during a scan.
- **Pass condition:** the folder argument lands on the folder both ways;
  the scan stays responsive; nothing is deleted or trashed without a mark
  and a confirmed dialog; Supr trashes, Shift+Supr deletes, Escape cancels;
  the trashed entry is restorable; the usage text of a row is not cut;
  the filter dims what does not match; closing never hangs. Record
  whether the usage bars look short next to their text (an open question
  from the nest captures)
- **Result:** passed by the author in his real session on 2026-12-13: he reported `VAL-HR-1` to `VAL-HR-7` passed and asked for unit S (his words are quoted in the evidence); steps he could not run are not separately recorded
- **Evidence:** author's report in chat, 2026-12-13, recorded in the [HEM-RUST-S evidence](../docs/evidence/2026-12-13-hem-rust-s.md)

## VAL-HR-7 — Single instance, keyboard and focus

- **Status:** passed
- **Related implementation:** HEM-RUST-APP, H1, LIST
- **Requires:** none beyond `hematita-rust`
- **Procedure:** run in order:
  1. Launch `hematita-rust` twice: one window, raised.
  2. With a confirmation dialog open on Procesos, launch it again with a
     folder argument.
  3. Walk the whole window by Tab only: sidebar, top bar, page; each list
     is one Tab stop walked by arrows.
  4. Switch sections with their shortcuts and by the sidebar; scale the
     window to 640×420 and to full screen; try fractional scale 1.5.
  5. Read the sidebar and a list row with Orca (not checkable until A11Y).
- **Pass condition:** one instance; in step 2, record what happens (known
  open finding: the window changes section under the open dialog); focus
  is always visible and never lost; every control is reachable; nothing is
  cut or overlaps at 640×420 or at 1.5
- **Result:** passed by the author in his real session on 2026-12-13: he reported `VAL-HR-1` to `VAL-HR-7` passed and asked for unit S (his words are quoted in the evidence); steps he could not run are not separately recorded
- **Evidence:** author's report in chat, 2026-12-13, recorded in the [HEM-RUST-S evidence](../docs/evidence/2026-12-13-hem-rust-s.md)

## VAL-HEM-FIT-1 — Hematita fits the new window sizes

- **Status:** pending
- **Related implementation:** `FIT-1`
- **Requires:** none
- **Procedure:** open Performance on a maximized window and on a small one
- **Pass condition:** the graph is between 200 and 360 px high at any width; Use, Frequency and Cores are rows of one card in two columns; type follows the window ladder (body 14, title 20) and nothing is cut at text scale larger
- **Result:** not run by hand
- **Evidence:** a screenshot of anything that looks cramped, cut or off, with the window size

## VAL-HEM-PERF-1 — The curves at about 30 frames a second

- **Status:** pending
- **Related implementation:** `PERF-1`
- **Requires:** none
- **Procedure:** open Performance and watch the large graph and the small ones for a minute, on the fastest monitor
- **Pass condition:** the curves run left without visible steps
- **Result:** not run by hand
- **Evidence:** —
