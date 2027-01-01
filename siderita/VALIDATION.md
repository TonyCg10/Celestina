# Siderita author validation

This manual lane does not contain implementation and does not block
[ROADMAP.md](ROADMAP.md). Each failed row keeps its result and opens a new
corrective implementation unit.

## VAL-SID-19 — Renaming in place: slow click, F2 and a drag over the name

- **Status:** pending
- **Related implementation:** `SID-H1-S`, recorded in
  [the evidence](docs/evidence/2026-10-11-inline-rename.md)
- **Requires:** a verified Siderita artifact on the real Niri/Wayland session,
  a scratch folder with a file `report.final.pdf`, a file `notes.txt` and a
  folder `Photos.2024`, a physical mouse, and Orca for the last step
- **Procedure:** in the list, click `notes.txt` once, wait a second and click
  its name again; then double-click a selected file; click the icon of the
  selected file once more; press F2 on `report.final.pdf`; right-click
  `Photos.2024` and choose «Renombrar»; in each open field drag the pointer
  slowly across the name, type a name and press Return, or Escape, or click
  another file; rename `notes.txt` to `report.final.pdf`; repeat the slow
  click, F2 and the drag in the grid at the largest text size; with Orca on,
  press F2
- **Pass condition:** the second slow click opens a field over the name after
  the double-click interval with `notes` selected and the extension not; the
  double click opens the file and no field appears; the icon click opens no
  field; F2 selects `report.final` and the menu selects the whole folder
  name; the slow drag selects the text under the pointer and never picks the
  entry up; Return renames and the renamed entry stays selected and visible,
  Escape and the click elsewhere leave the old name; the clash shows the
  existing notice and leaves the field open with the typed name; the grid
  field is legible and sits over the name; Orca reads «Nuevo nombre»
- **Result:** not run by hand
- **Evidence:** a screen recording of the slow click and the drag, and the
  notice text of the clash

## VAL-SID-SEND — Send to the phone from the context menu

- **Status:** pending
- **Related implementation:** `CONV-1-A`, `CONV-1-D`, recorded in
  [the suite evidence](../docs/evidence/2026-10-09-open-with.md)
- **Requires:** the deployed Siderita and Magnetita with one phone paired and
  connected (then two)
- **Procedure:** right-click a file and choose the single-phone send entry under «Abrir en» (the
  `qsTr` text at `qml/menus/EntryContextMenu.qml:135`); select three
  files and send them; with two phones connected, open the menu again
- **Pass condition:** the files arrive on the phone; with two phones the menu
  shows «Enviar a NAME» for each and the file reaches the one chosen; with no
  phone connected no send entry is shown
- **Result:** not run by hand
- **Evidence:** a file that did not arrive, or an entry shown with no phone
  connected

## VAL-SID-18 — Renaming and formatting a spare USB stick

- **Status:** pending
- **Related implementation:** `SID-H1-O`, `SID-H1-P`
- **Requires:** a verified Siderita artifact on the real Niri/Wayland session,
  a spare USB stick whose contents may be lost, and a polkit agent running
- **Procedure:** right-click the stick in DISPOSITIVOS and choose «Cambiar
  nombre», type a new name and press Return; repeat with F2 on the focused row
  and press Escape; on a FAT32 stick type a lowercase name, then a name of
  twelve letters, pressing Return after each; rename an exFAT stick while it
  is mounted; while renaming, plug a second stick whose name sorts first;
  check that the internal disks offer neither «Cambiar nombre» nor
  «Formatear…»; choose «Formatear…» on the stick and check the dialog: its
  title names the stick, the capacity matches `lsblk`, exFAT, the quick-format
  switch on, the whole-disk switch off and the current name are preselected,
  and the warning names the partition (`/dev/sdX1`) and its size; turn the
  whole-disk switch on and off and watch the warning name the drive
  (`/dev/sdX`) and its size; choose FAT32 and type a lowercase name, then a
  twelve-letter one; press Escape; open it again and unplug the stick with
  the dialog up; plug it back, format it as exFAT with a quick format, then as
  FAT32 with the whole-disk switch on
- **Pass condition:** polkit asks in its own window; the row shows the new
  name after the rename, Escape leaves the old one; the lowercase FAT32 name
  is stored in capitals, and the twelve-letter one keeps the field open with
  the reason under it; the mounted exFAT stick is renamed (UDisks2 may
  unmount and mount it again, and the new name may show only after that) or
  the UDisks2 message says why not; the second stick does not take the edit
  and the rename lands on the first; no internal disk offers either entry;
  the FAT32 name turns to capitals as it is typed and the twelve-letter one
  shows the reason under the field with «Formatear» disabled; Escape closes
  the dialog and nothing is formatted; unplugging the stick replaces the
  warning with the not-connected notice and disables «Formatear»; the dialog
  closes when «Formatear» is pressed and the running notice shows until the
  format ends; each format ends with the stick listed under its new name and file system,
  FAT32 reported as `vfat` FAT32 by `lsblk -f`, readable on another machine;
  a refusal or failure shows the UDisks2 message
- **Result:** not run by hand
- **Evidence:** `lsblk -f` of the stick before and after, `udisksctl info -b`
  of its partition, and any failure text

## VAL-SID-17 — Replacing, moving to a stick, and restoring another tool's Trash

- **Status:** pending
- **Related implementation:** `SID-H1-B`
- **Requires:** a verified Siderita artifact on the real Niri/Wayland session,
  a USB stick mounted writable (ideally FAT or exFAT, as it came), a folder
  of several hundred megabytes on the home disk, and Nautilus
- **Procedure:** paste a file over one of the same name and answer
  «Reemplazar», then do the same with a folder and cancel it half-way; cut the
  large folder, paste it on the stick, and while it copies save a new file into
  the source folder from another application; delete a file on the stick with
  Nautilus, then open Papelera in Siderita and restore it
- **Pass condition:** a finished replacement shows the new entry under the
  old name and the old one in Papelera; a cancelled one leaves the old entry
  exactly where it was and no hidden `.siderita-replace-` entry behind; the cut
  ends with a line saying some items stayed, the new file is still in the
  source folder, and the clipboard still holds the cut; the stick's own
  `.Trash-$uid` receives Siderita's deletes too; the Nautilus-deleted file is
  listed and returns to its folder on the stick
- **Result:** not run by hand
- **Evidence:** the stick's filesystem and mount options (`findmnt`), `ls -a`
  of its root, and any failure text

## VAL-SID-U1 — A folder's occupation in the properties dialog and the quick look

- **Status:** pending
- **Related implementation:** `SID-U1-A`, recorded in
  [the evidence](docs/evidence/2026-09-25-folder-usage.md), and `SID-U1-B`,
  recorded in [its corrections](docs/evidence/2026-09-25-folder-usage-fixes.md),
  and `SID-U1-C`, recorded in
  [the rank tones](docs/evidence/2026-09-25-folder-usage-tones.md)
- **Requires:** the deployed Siderita and Hematita on the real session, a
  large folder (the home), a folder holding a hard-linked file, a folder with
  a mount inside it, and a screen reader
- **Procedure:** open the properties of the home and let the scan finish;
  compare the total with `du -sh ~`, `du -sh --apparent-size ~` and Hematita
  on the same folder; open the properties of a large folder and close the
  dialog mid-scan, then confirm with `top -H` that no `siderita-usage` thread
  keeps reading; in the quick look, press ↑ ↓ while a folder is scanning; walk
  the section by keyboard — Tab into the list, the arrows, Enter to drill,
  Backspace up, Tab to the map, Ctrl+Enter, Space and Escape; press Up on
  the first row and Down on the last: the peek does not change entry; press
  «Abrir en Hematita»; open Hematita from a folder while it is still being
  analysed; open the properties of the folder shown in the quick look, close
  them, and see the quick look analyse it again; point a screen reader at a row and at a tile; open a folder with
  a mount inside
- **Pass condition:** the total matches `du -sh` (hard links counted once) and
  Hematita; closing mid-scan leaves no thread reading; stepping entries
  cancels the old scan and shows the new folder; drilling and going up need no
  rescan; Ctrl+Enter goes to the entry in Siderita and closes the modal;
  Space and Escape close the quick look from the list and the map (Space
  closes from the surface, the list and the map; a focused button takes Space
  as its press); Hematita
  opens browsing that folder; the row and the tile are announced with name,
  size, kind and share; the mount is counted as another device and not
  crossed; each row's bar and its tile share one colour, six tones rotate by
  size rank; the list and map corners are concentric with the panel and no
  text touches the edge
- **Result:** not run by hand
- **Evidence:** the totals beside `du`, what the thread list showed, and what
  the screen reader said

## VAL-SID-16 — Delegated 7z and RAR: password on stdin, hostile links, a terminal launch

- **Status:** pending
- **Related implementation:** `SID-H1-A`, recorded in
  [the evidence](docs/evidence/2026-09-26-archive-extraction.md)
- **Requires:** the deployed Siderita, the installed `7z`/`7zz` and `unrar`,
  `setsid` (util-linux), and: one encrypted `.7z` (with encrypted headers), one
  encrypted `.rar`, one `.7z` without a password, one `.7z` made with
  `7z a -snl` from a disposable tree holding `d/up -> ..` and
  `esc -> d/up/..`, and an honest `.7z` (made with `-snl`) and `.rar` (made
  with `rar a -ol`) of a folder holding a file and a symlink to it
- **Procedure:** first, from a terminal, save the raw listings of the honest
  archives with links: `7z l -slt honest.7z > 7z-slt.txt` and
  `unrar lt -c- honest.rar > unrar-lt.txt`. Then, started from the desktop,
  extract each archive from the entry menu; for the encrypted ones first answer a wrong password, then the right
  one. While an encrypted extraction runs, look at
  `ps -o args= -C 7z,7zz,unrar` from a terminal. Then quit Siderita, start it
  from a terminal and extract the two encrypted archives again, then extract
  one and cancel it while the ring still turns
- **Pass condition:** the unencrypted archive extracts without a question; each
  encrypted one asks, reads a wrong password as wrong, and extracts with the
  right one, the ring filling against the listed total; the tool's command line
  never shows the password. The link archive is refused with nothing written
  beside the destination; the honest archives with a link extract, the link
  kept as a link (no false refusal). Launched from a terminal, nothing asks for a
  password on that terminal, the same dialogs appear, and the cancelled run
  stops promptly with no folder left behind
- **Result:** not run by hand
- **Evidence:** the tool versions (`7z i`, `unrar`), the two saved raw
  listings (attach them: they confirm or correct the field names the
  pre-flight check reads), the `ps` line, what the terminal showed, and the
  outcome of each archive

## VAL-SID-15 — The bottom bar, and what a running action says

- **Status:** passed
- **Related implementation:** `SID-B1` (1.6.0), designed in
  [the spec](../docs/superpowers/specs/2026-09-22-siderita-bottom-chrome-design.md)
- **Requires:** the deployed Siderita on the real session, a removable disk,
  a folder large enough for a copy to last several seconds, and a folder the
  user cannot read
- **Procedure:** copy the large folder and watch the bottom of the window;
  unmount the disk from the sidebar; unmount a disk that answers instantly;
  open the unreadable folder; press the middle icon of the bottom capsule and
  change both the view mode and the sort field from it; press the magnifier and
  adjust a size; start four writes at once and press the counted circle; scroll
  a long folder down slowly and back up, with the wheel and with the touchpad
- **Pass condition:** the copy is announced once, by its ring, and nothing
  spans the bottom bar; the unmount shows a notice that changes to its finished
  wording and retires by itself; the instant unmount shows nothing at all; the
  permission failure is a readable pill in the corner that a press dismisses,
  never a band across the rows; the capsule's middle glyph is the current view
  mode and its menu carries both view and sort; the sizes popup opens from the
  left and stays inside the window; four writes collapse to one circle carrying
  the count, which expands upward into a named list; scrolling never needs a
  second gesture to catch up — the heading and the listing move together
  throughout, and a push up at the top grows the metadata block and parks it
- **Result:** the author ran the full procedure on the deployed 1.6.0 and
  confirmed it; the heading's scroll took four corrective rounds against the
  author's own recordings first, each addressed before this pass (2026-09-25)
- **Evidence:** author's report, 2026-09-25, recorded in [the heading corrections](docs/evidence/2026-09-22-heading-corrections.md). Known and accepted there: the rows slide while the heading folds, because the content frame rising during that fold is not compensated

## VAL-SID-13 — One password opens the archives that share it

- **Status:** pending
- **Related implementation:** `FEEDBACK-3-SID` (1.5.7), recorded in
  [the evidence](docs/evidence/2026-09-04-one-password-for-a-batch.md)
- **Requires:** the deployed Siderita, and in one folder: three encrypted
  archives protected with the same password, one encrypted with a different
  password, and one archive with no password at all
- **Procedure:** select all five and extract. Answer the first question with
  the shared password. Let the batch run to the end and answer the second
  question — the one about the odd archive — with its own password. Then repeat
  the whole selection and, at the first question, press Cancelar instead
- **Pass condition:** exactly two password questions for the five archives, not
  five; the second one reads as a wrong password rather than as a first
  request, and names the odd archive;
  all five end up extracted, each in its own folder; the unencrypted one is
  never asked about. On the cancelled run, the archive that asked is reported
  as needing a password and the rest still extract
- **Result:** not run by hand
- **Evidence:** how many modals appeared, which archive each named, and whether
  every extraction landed

## VAL-SID-14 — The path pill edits like a text field

- **Status:** pending
- **Related implementation:** `FEEDBACK-4-SID` (1.5.8), recorded in
  [the suite evidence](../docs/evidence/2026-09-07-two-families-and-a-path-editor.md)
- **Requires:** the deployed Siderita on the real session, a folder three or
  more levels deep, the heading scrolled away so the last crumb is set in caps
- **Procedure:** press on empty pill and release; press on empty pill and
  sweep right, then left; double-click a word of the path while editing;
  click the last crumb and type a sibling folder's name and Enter; click an
  ancestor crumb; press Tab from the list until the pill takes focus; press
  Ctrl+L; press Escape in each state; click elsewhere while editing
- **Pass condition:** the cursor is an I-beam over empty pill and over the last
  crumb, a hand over ancestors; a plain press places the caret where the
  pointer is and selects nothing; a sweep selects the swept range and the
  pill shows it in the accent; a double-click selects a word; the last crumb
  opens the editor with exactly its own name selected so typing replaces it
  and Enter navigates to the sibling; an ancestor navigates and never opens
  the editor; Tab and Ctrl+L select the whole path; Escape and clicking away
  put the crumbs back without navigating; after expanding the search and
  clicking into the content, the crumbs are still there and the pill is not
  in editing mode; a click on the search glass beside the magnifier focuses
  the search; the pointer is an I-beam over the pill and a hand over an
  ancestor crumb *before* any click; with the search open and empty, one
  click on the magnifier closes it and it stays closed; the mouse's side
  buttons navigate Back and Forward over the file view, over the sidebar and
  over the floating chrome, in the main window and in the file chooser
- **Result:** not run by hand
- **Evidence:** any state in which the caret landed away from the pointer, a
  sweep failed to select, the pill went blank, or the pointer stayed an arrow

## VAL-SID-12 — Pills, rows and glyphs answer the pointer

- **Status:** pending
- **Related implementation:** `FEEDBACK-1-SID` (1.5.5), recorded in
  [the suite evidence](../docs/evidence/2026-09-03-apps-feedback-and-icon-first.md)
- **Requires:** the deployed Siderita on the real session at the author's
  scale, a folder with enough rows to scroll, two tabs, the Papelera with
  something in it, a mounted volume
- **Procedure:** repeat the 2026-09-03 recording: hover, press and release
  "Ocultos", the sort direction, the three view glyphs and the size glyph;
  hold a press and drift a few pixels before releasing; open the size popover
  and click its glyph again; in the Papelera press the trash glyph, read the
  warning, then press the check; click each breadcrumb and the gap between
  two; expand search and watch the magnifier; click a bookmark once; hover the
  eject glyph of the volume; drag a tab
- **Pass condition:** every glyph shows one circle on hover and sinks on
  press; open and hovered pills differ; a drifting click acts; the popover
  closes on the second click and stays closed; nothing moves under the
  pointer in the trash header; no breadcrumb click opens the path editor; the
  magnifier does not move; the bookmark opens at once; the row stays lit
  while the eject glyph is hovered; a tab drag never drags the file behind it
- **Result:** not run by hand
- **Evidence:** which control, if any, still misses a click, shows two
  highlights or moves under the pointer

## VAL-SID-11 — Papelera and Recientes with a volume that is not answering

- **Status:** pending
- **Related implementation:** `SID-A4`
- **Requires:** a verified Siderita artifact on the real session, a phone
  mounted through Magnetita and then put to sleep or taken out of range (a
  `sshfs` mount that no longer answers is the reproduction; an unplugged network
  share does as well)
- **Procedure:** with that mount unresponsive, open the Papelera from the
  sidebar and try to scroll, switch tab and press Back while it is reading; do
  the same with Recientes; then wake the phone and open both again; finally
  restore and permanently delete one entry from the Papelera and watch the list
  refresh
- **Pass condition:** the window never stops responding — scrolling, tabs and
  Back all work while the location is still reading — Back leaves at once
  instead of waiting, the listing appears when the mount answers or stays empty
  if it never does, the pill never calls the Trash empty before the count
  exists, and no listing arriving late drags the window back into a location
  already left
- **Result:** not run by hand
- **Evidence:** which mount was made unresponsive, how long the listing took to
  appear, and any failure text

## VAL-SID-10 — A quiet folder, and a heading with three states

- **Status:** pending
- **Related implementation:** `SID-A4`
- **Requires:** a verified Siderita artifact on the real session, a folder with
  something writing into it (a download, a build), a phone mounted, two tabs
- **Procedure:** watch a folder while something writes in it and check the
  window stays still and keeps its scroll position; scroll down from the big
  heading and confirm one gesture folds it without the list jumping; keep
  scrolling until the title retires and the box reaches the sidebar's top edge;
  return to the top; paste with `Ctrl+V` in grid and in list; walk into a phone
  and back out, watching the path bar
- **Pass condition:** a watched folder does not flicker or lose its place, each
  heading transition takes its own gesture and no extra scroll, the path bar
  always names the folder on screen, `Ctrl+V` works in both modes, and the media
  button sits under the search glyph once the heading is gone
- **Result:** not run by hand
- **Evidence:** what was writing, and any failure text

## VAL-SID-09 — Pausing a job, watched from another tab

- **Status:** pending
- **Related implementation:** `SID-A3`
- **Requires:** a verified Siderita artifact on the real Niri/Wayland session, a
  file large enough that copying it takes more than a few seconds, two tabs
- **Procedure:** copy that file, open its callout and press Pausar; watch the
  destination's size in another manager while it is held; switch to a second
  tab and confirm the same job's ring and callout are there; press Reanudar
  from that second tab
- **Pass condition:** the destination's size does not move while held, the job
  is visible and pausable from the second tab, and resuming from there
  finishes the copy exactly as if the first tab had done it
- **Result:** not run by hand
- **Evidence:** the file used, its size held vs finished, and any failure text

## VAL-SID-08 — The volume's Trash, and what a folder shows

- **Status:** pending
- **Related implementation:** `SID-A2`
- **Requires:** a verified Siderita artifact on the real Niri/Wayland session, a
  removable volume mounted and writable, a folder holding source files of
  several languages, a Windows program, a song with cover art and a book
- **Procedure:** delete a large file on the removable volume and check where it
  went, open Papelera, restore it, and check it returned to the volume; unmount
  and remount to confirm the Trash view follows; fold two sidebar sections and
  reopen Siderita; enter Papelera and Recientes with a place selected; edit a
  text file and close it without saving
- **Pass condition:** the delete is instant and lands in the volume's own
  `.Trash-$uid` rather than the home Trash, the restore returns the file to its
  original path, exactly one sidebar row is marked at a time, the folds are
  still folded after a restart, the unsaved-changes question is legible over the
  document, and each file shows the page — or the picture — that belongs to it
- **Result:** not run by hand
- **Evidence:** the volume used, `ls -a` of its root after the delete, and any
  failure text

## VAL-SID-07 — Compressing and extracting on the live session

- **Status:** pending
- **Related implementation:** `SID-A1`
- **Requires:** a verified Siderita artifact on the real Niri/Wayland session, a
  disposable tree and archives made elsewhere (`zip`, `tar czf`, and one whose
  members carry accents and spaces)
- **Procedure:** extract each archive from the entry menu, extract the same one
  twice into the same folder, compress a folder and a multi-selection in both
  containers, and cancel a long run part-way
- **Pass condition:** the extracted tree matches the original byte for byte, the
  second extraction lands beside the first instead of over it, the archives open
  in another manager, and a cancelled run leaves neither a partial archive nor a
  staging folder behind
- **Result:** not run by hand
- **Evidence:** the archives used, the resulting listings and any failure text

## VAL-SID-01 — Drag comfort and live menu glass

- **Status:** pending
- **Related implementation:** completed CP4
- **Requires:** verified Siderita artifact on the real Niri/Wayland session and
  a disposable source/destination tree
- **Procedure:** spring-open a folder during drag, edge-scroll while dragging,
  reorder sidebar rows, then open/scroll several live-capture menus while
  recording frame timing
- **Pass condition:** every drag reaches only its intended target, reorder
  persists, no covered row receives input and menu blur frame-time p95 is at or
  below the recorded 16.7 ms budget
- **Result:** not run against the current surfaces
- **Evidence:** record fixture, output scale, gestures and timing samples

## VAL-SID-02 — File chooser in daily portal use

- **Status:** pending
- **Related implementation:** completed CP5
- **Requires:** explicitly opted-in portal routing plus one GTK application,
  one Qt application and one browser named in the evidence
- **Procedure:** in each of those three clients exercise open, multi-open, save,
  save-multiple, directory, filters, cancellation and application exit; repeat
  one open request with the opt-in route disabled as the control
- **Pass condition:** requests map once, return the selected URIs or cancellation
  correctly, never strand a backend, and the disabled control remains with its
  pre-existing chooser without changing the other two clients' configuration
- **Result:** not run as the author's sustained default chooser
- **Evidence:** dated application/request list and any failure logs

## VAL-SID-03 — Reduced motion, focus and assistive technology

- **Status:** deferred
- **Related implementation:** completed accessibility foundation plus future
  local follow-up after STYLE-M1
- **Requires:** verified Siderita/CelestinaStyle artifacts, real keyboard and
  AT-SPI stack
- **Procedure:** traverse main view, menus, operation dialogs, picker and both
  embedded surfaces with reduced motion off/on; inspect focus containment,
  restoration, roles, selected/progress/error state and actions
- **Pass condition:** every action remains operable and announced, focus never
  escapes a modal and spatial/scale motion disappears in reduced mode
- **Result:** deferred until STYLE-M1 and the required AT-SPI stack are available
- **Evidence:** dated surface matrix and AT observations

## VAL-SID-04 — Portal transient parenting

- **Status:** deferred
- **Related implementation:** SID-M1
- **Requires:** SID-M1 verified artifact, an opted-in portal requester and real
  Wayland compositor support
- **Procedure:** open pickers from two distinct applications, inspect their
  parent/stacking/minimise lifecycle, then cancel one requester while both exist
- **Pass condition:** each picker belongs to the correct requester, never steals
  another request, closes with its parent and still degrades safely when given
  no usable parent handle
- **Result:** deferred until SID-M1 produces its verified artifact
- **Evidence:** window tree plus dated requester outcomes

## VAL-SID-05 — Destructive verbs and portal answers with a real requester

- **Status:** pending
- **Related implementation:** SID-G7-C
- **Requires:** the deployed Siderita binary and portal backend, a real Wayland
  session, one sandboxed or portal-using application that opens and saves files,
  a folder holding a symlink to another directory, and a scratch folder that can
  be safely written into during the test
- **Procedure:** copy a file and paste it into the folder it already lives in;
  start a large copy and, while it runs, try "Enviar a la papelera" from the
  context menu; watch a folder while another process writes into it; activate a
  symlink that points at a directory; permanently delete one entry from the
  trash while the list holds several; drag files from another manager into
  Siderita, including one whose name is not valid UTF-8; then, from the other
  application, open a file read-only and save over an existing name
- **Pass condition:** the paste duplicates instead of removing the original; the
  trash verb is refused while the copy runs and the copy stays cancellable; the
  watched folder never flashes a read error; the symlink opens as a folder; the
  purge removes the entry that was chosen; the drop pastes every file it can
  and reports the ones it cannot; and the requester receives no write access it
  did not ask for and is asked before overwriting
- **Result:** not run
- **Evidence:** none

The unit's automated lane is compilation and unit tests, recorded in the
[destructive-operation guards evidence](docs/evidence/2026-08-05-destructive-operation-guards.md).
It cannot serve a real portal request, and this project has already seen a
picker look broken for a reason that lived entirely in the requester.

## VAL-SID-06 — A file whose name is not valid UTF-8, by hand

- **Status:** pending
- **Related implementation:** `SID-G7-D` and `SID-G7-E`,
  [ADR 0008](../docs/decisions/0008-byte-exact-paths-across-the-qt-seam.md),
  [seam evidence](docs/evidence/2026-08-06-byte-exact-path-seam.md) and
  [thumbnail and clipboard evidence](docs/evidence/2026-08-06-thumbnail-and-clipboard-bytes.md)
- **Requires:** the deployed Siderita binary on the author's real Wayland
  session, a scratch folder, and one file created there whose name is not valid
  UTF-8 — for example
  `python3 -c "open(b'/tmp/scratch/na\xffme.txt','w').write('hola')"` — plus one
  other file manager or portal-using application to drag to and from
- **Procedure:** browse to that folder; read the name the row shows; press
  `Space` on the entry, then `Enter`; rename it; star it and use the sidebar
  star to reveal it; give it a custom icon and an accent; open its properties;
  copy it and paste it into another folder; cut it and paste it back; drag it
  into the other application and drag it back; send it to the Trash and restore
  it from there; restart Siderita and check the star, the icon and the tab; then
  walk the breadcrumbs of a folder whose own name is not valid UTF-8, and use
  the save picker of the other application to write a new file into it
- **Pass condition:** the row shows the name with a replacement character where
  the byte is, and **every** verb above acts on that exact file rather than
  reporting that it no longer exists; the breadcrumbs navigate; the star, the
  icon and the reopened tab survive the restart; the drag out hands the other
  application a URI it can resolve; and the picker writes where it said it would
- **Result:** not run
- **Evidence:** the exact bytes of the name, the compositor, and the other
  application named

The two limits recorded in advance are no longer limits: `SID-G7-E` gave the
thumbnail provider the file's bytes and made the system clipboard exchange
percent-encoded URIs, so both are now part of what this run checks. Add to the
procedure: look at the entry when it is an image — it should show a real
thumbnail, not a glyph — and, in the copy to the other application, paste it
there and copy something back. What remains outside this row is a filename
containing `;`, which Qt and GLib percent-encode differently and which therefore
lands on two different thumbnail cache entries; that interop limit is in the
[evidence](docs/evidence/2026-08-06-thumbnail-and-clipboard-bytes.md)'s `Limits`
and is not a Siderita defect.

## VAL-SID-G7 — Numbered text panes and the shared text size

- **Status:** pending
- **Related implementation:** checkpoint SID-G7,
  [plan](docs/plans/archive/2026-08-04-shared-reading-surface.md)
- **Requires:** the author's own compositor, keyboard layout and display scale,
  and a text file long enough to scroll with at least one line far wider than
  the dialog
- **Procedure:** press `Space` on that file to open the quick look, then open it
  in the embedded editor; scroll both to the end and back; drag each scroll bar
  and click its empty track; press `Ctrl +` and `Ctrl −` in each surface; move
  the caret onto a line containing non-ASCII characters; change the size in
  Grafita's own window, then open a Siderita surface again
- **Pass condition:** every visible line carries exactly one number, level with
  the row it starts on and unchanged by wrapping; the numbers stay pinned when
  the text scrolls sideways; the footer's line and column match the caret,
  including on the non-ASCII line; no encoding label remains; the size shortcuts
  reach both surfaces from the physical layout through the modal and stop at
  their limits; and a size changed in Grafita is the size the next Siderita
  surface opens at, in both directions
- **Result:** pending
- **Evidence:** dated observations naming the file, the output scale and the
  compositor

## VAL-SID-RUST-1 — Rust window: window, views and selection

- **Status:** pending
- **Related implementation:** `SID-RUST-1` (chunks 8, 9, 15, 17), plan
  `docs/superpowers/plans/2026-12-18-siderita-rust-plan.md`
- **Requires:** the installed `siderita` (the Rust build); the real session
  (niri, scale 1 and 1.5); a scratch
  folder with files, folders, hidden entries, images, films and music, and a
  file named in Latin-1
- **Procedure:** start `siderita` on the scratch folder; switch list and grid; sort by each
  column; open, close and reorder tabs; type a path with `Ctrl`+`L`; search with
  `Ctrl`+`F`; toggle hidden entries with `Ctrl`+`H`; select with a click,
  `Ctrl`+click, `Shift`+click and a rubber band over empty space in both views;
  scroll until the heading retires; narrow the window
- **Pass condition:** the window matches the approved design B; each view keeps its sort and
  size per folder; tabs keep their own folder and history; the band selects
  what it crosses and autoscrolls past the edge, `Ctrl` adds; thumbnails appear
  for images and films and the Latin-1 name shows and opens
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the folder, the window size and the
  scale

## VAL-SID-RUST-2 — Rust window: menus and dialogs

- **Status:** pending
- **Related implementation:** `SID-RUST-1` (chunks 10, 11, 15), plan
  `docs/superpowers/plans/2026-12-18-siderita-rust-plan.md`
- **Requires:** as `VAL-SID-RUST-1`
- **Procedure:** right-click an entry, empty space, a place, a bookmark and a volume; open
  every submenu; create a folder; rename with F2; open properties for a file,
  a folder and two entries; batch-rename three files; compress to zip with a
  password; open with another app
- **Pass condition:** each menu lists the Qt rows in the approved M2 look, with swatches in their
  colour and submenus beside their item; each dialog opens at its size, keeps
  focus inside, and `Esc` closes it; texts are Spanish and match Qt
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the folder, the window size and the
  scale

## VAL-SID-RUST-3 — Rust window: clipboard, drag and operations

- **Status:** pending
- **Related implementation:** `SID-RUST-1` (chunks 12, 12b, 16), plan
  `docs/superpowers/plans/2026-12-18-siderita-rust-plan.md`
- **Requires:** as `VAL-SID-RUST-1`
- **Procedure:** copy and cut files in Siderita and paste in another file manager, then the
  reverse; drag files out to another app and in from it,
  with and without `Ctrl` and `Shift`; hover a folder while dragging; drop a
  folder on the side panel; copy a large folder, cancel one, undo a move; extract
  a password archive
- **Pass condition:** a cut pasted elsewhere moves once; a drag out as a move leaves the source in
  the Trash only after the drop finished; hovering opens the folder after 800 ms
  with the outline; the capsule names the target; the side panel adds a
  bookmark; progress shows in the info panel (P2) and undo restores
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the folder, the window size and the
  scale

## VAL-SID-RUST-4 — Rust window: devices, phone, trash and errors

- **Status:** pending
- **Related implementation:** `SID-RUST-1` (chunks 13, 14), plan
  `docs/superpowers/plans/2026-12-18-siderita-rust-plan.md`
- **Requires:** as `VAL-SID-RUST-1`
- **Procedure:** plug a USB drive, mount, rename, format a scratch stick and eject; connect
  the phone paired in Magnetita; trash, restore and purge files; open a folder
  without read permission and a vanished path
- **Pass condition:** volumes appear and leave live; the phone section matches Magnetita; Trash
  restore and purge act on the selection; read errors show the E1 state with
  the Spanish text
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the folder, the window size and the
  scale

## VAL-SID-RUST-5 — Rust window: quick look, editor, usage and media

- **Status:** pending
- **Related implementation:** `SID-RUST-1` (chunks 14, 18), plan
  `docs/superpowers/plans/2026-12-18-siderita-rust-plan.md`
- **Requires:** as `VAL-SID-RUST-1`
- **Procedure:** press `Space` on a text file, a folder, an image, a song and a film; step with
  the arrows; press `Enter` and `Ctrl`+`Enter`; open the streams button on a film
  with two audio tracks; edit and save a text file in the embedded editor; open
  the usage view of a large folder
- **Pass condition:** each kind previews as approved; one player plays across steps and stops on
  close; the first film frame has the film's size; the streams menu lists the
  tracks and only opens when there is a choice; `Space` typed in a field stays
  text; the editor saves and the usage view hands off to Hematita
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the folder, the window size and the
  scale

## VAL-SID-RUST-6 — Rust window: portal picker and FileManager1

- **Status:** pending
- **Related implementation:** `SID-RUST-1` (chunks 13, 19, 21), plan
  `docs/superpowers/plans/2026-12-18-siderita-rust-plan.md`
- **Requires:** `SID-RUST-2` landed and `complete-production.sh` run; the last
  Qt release artifact and the portal files as rollback (see the `SID-RUST-2` evidence)
- **Procedure:** after the switch, open and save files from a GTK app, a Qt app and a
  Flatpak; pick a folder; filter by type; save over an existing name; close the
  app's dialog while the picker is open; run `Mostrar en la carpeta` from
  another app
- **Pass condition:** the picker opens parented to the app, answers as the Qt backend did, asks
  before replacing, withdraws on close and keeps the list/grid choice per app;
  `FileManager1` shows the item in a Rust window
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the folder, the window size and the
  scale

## VAL-SID-RUST-8 — Rust window: slow-click rename, path field and archives with a password

- **Status:** pending
- **Related implementation:** `SID-RUST-6`
- **Requires:** as `VAL-SID-RUST-1`
- **Procedure:** click an entry, wait, click it again; press `Escape`; click the path bar and drag over part of the path; drag a band over several entries in the list and the icons; extract three encrypted zips, two with one password and one with another
- **Pass condition:** the second slow click opens the name written with the extension left out of the selection; a double click still opens; the path bar shows the folder's path selected; the band selects what it crosses; the password is asked once, again only for the zip it does not open
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the folder, the window size and the scale

## VAL-SID-RUST-9 — Rust window: a press outside a name being edited finishes it

- **Status:** pending
- **Related implementation:** `SID-RUST-7`
- **Requires:** as `VAL-SID-RUST-1`
- **Procedure:** open a name with `F2`, type another, click an empty part of the list; again by a slow click, then click another entry; again click the sidebar and the toolbar; again `F2` on a bookmark and click elsewhere; `Escape` still cancels
- **Pass condition:** each outside press closes the field and renames to the typed text (unchanged or empty text only closes it); the press also does its own action (selects the other entry)
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the folder, the window size and the scale

## VAL-SID-LAUNCH-1 — Open with… starts the application from its desktop entry

- **Status:** pending
- **Related implementation:** `LAUNCH-1`
- **Requires:** `LAUNCH-1` landed and Siderita restarted; Grafita and Fluorita installed, and an application whose entry has `Terminal=true`
- **Procedure:** in the real session, «Abrir con…» on a text file with Grafita; on an image with Fluorita; on a file with the `Terminal=true` application; then «Abrir en Hematita» on a folder, with Hematita closed and again with it open
- **Pass condition:** each application opens on that file or folder; the terminal one starts inside the session's terminal; the suite starts no GTK helper
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the application and the file

## Closed historical observations

`VAL-SID-BASE`, `VAL-SID-GRAFITA` and `VAL-SID-FLUORITA` are preserved in the
[migration evidence](../docs/evidence/2026-08-03-migrated-author-observations.md).

## VAL-SID-FIT-1 — Siderita fits the new window sizes

- **Status:** pending
- **Related implementation:** `FIT-1`
- **Requires:** none
- **Procedure:** open Siderita on Home, a folder, search and the trash; the file picker from another app
- **Pass condition:** the bar carries brand, the title the home title or the location and the item count; no centred upper-case heading; the path field's crumbs start at the left; the side panel is 232 px wide with the shared group label and keeps rename with F2, scroll, several current rows, the phone dot and the hidden-devices counter; the picker still opens; type follows the window ladder (body 14, title 20) and nothing is cut at text scale larger
- **Result:** not run by hand
- **Evidence:** a screenshot of anything that looks cramped, cut or off, with the window size

## VAL-SID-FIT-2 — Siderita's icon grid fills the row

- **Status:** pending
- **Related implementation:** `FIT-2`
- **Requires:** none
- **Procedure:** open a folder in the Iconos view at two window sizes
- **Pass condition:** the cells grow with the window up to 144, the tile and glyph grow with the cell, and each row is filled
- **Result:** not run by hand
- **Evidence:** a screenshot of what is off, with the window size

## VAL-SID-AC-1 — The portal's app chooser comes from Siderita

- **Status:** pending
- **Related implementation:** `SID-AC-1`
- **Requires:** `SID-AC-1` landed and deployed; `~/.local/share/xdg-desktop-portal/portals/celestina.portal` declaring `org.freedesktop.impl.portal.AppChooser`; the line `org.freedesktop.impl.portal.AppChooser=celestina` in `~/.config/xdg-desktop-portal/portals.conf`; `systemctl --user restart xdg-desktop-portal`; the probe `/home/toni/CODIGO/spikes/appchooser/ask.py` (OpenURI with `ask=true`, kept on the bus)
- **Procedure:** (1) `python3 ask.py https://example.org t1 60`. (2) Press Down, then Return. (3) Run (1) again and press Escape. (4) From Floorp (Flatpak) open a downloaded `.txt` with its open-with action. (5) While the chooser of (4) is open, install or remove an app that declares `text/plain`. (6) Remove the `portals.conf` line, restart the portal and run (1)
- **Pass condition:** (1) Siderita's window, not GTK's, titled `"Abrir example.org con"`, Berilo marked. (2) the chosen browser opens and takes the focus; the probe prints `response (0, …)`. (3) the probe prints `response (1, {})`. (4) the line `"Lo pide Floorp"` and the file's name. (5) the row enters or leaves without the window jumping, the selection stays. (6) GTK's chooser again
- **Result:** partial, 2026-12-26, by the author on the live session: the window
  was Siderita's, one run ended with `response (0, {})` and another with
  `response (1, {})`. Not recorded as run: Berilo's mark and the focus, (4),
  (5) and (6)
- **Evidence:** a screenshot of what is off, with the step, the window size and the scale

## VAL-SID-PICK-1 — An isolated app can work in the folder it was given

- **Status:** pending
- **Related implementation:** `SID-PICK-1`
- **Requires:** `SID-PICK-1` landed and deployed, the old `siderita --portal` process ended; an isolated app that asks for a folder (the Obsidian AppImage under Calisto 0.10.1)
- **Procedure:** (1) in the app, create a vault inside a new empty folder and write a note. (2) From a Flatpak app, open one file through the picker and try to save over it
- **Pass condition:** (1) the note is a file in that folder. (2) the save is refused or asks for a destination: a file opened alone stays read-only
- **Result:** not run by hand
- **Evidence:** the app's message and `flatpak document-info PATH` for the folder

## VAL-SID-APPIMG-1 — A double click opens an AppImage

- **Status:** pending
- **Related implementation:** `SID-APPIMG-1`
- **Requires:** `SID-APPIMG-1` landed and deployed, `malaquita` installed, Siderita reopened
- **Procedure:** double click an `.AppImage` file; press Enter on it; open `"Abrir con…"` on it
- **Pass condition:** both open Malaquita's install sheet; the chooser lists Malaquita first, marked as the default
- **Result:** run by the author on 2026-12-27 with Calisto 0.12.1
- **Evidence:** passed: a double click opens Malaquita. Not reported: Enter and `"Abrir con…"`

## VAL-SID-CEL-D-051 — Keys after a selection and middle click on the phone

- **Status:** pending
- **Related implementation:** `CEL-D-051`
- **Requires:** `CEL-D-051` landed and deployed, Siderita reopened; a phone mounted by Magnetita
- **Procedure:** click a place in the side panel, drag a selection over some files and press Delete, then F2 on a single one; repeat from the path bar and in a file picker with a click and Enter; middle click the phone row of the side panel
- **Pass condition:** the keys act on the selection at once; the phone opens in a tab behind the current one
- **Result:** pending
- **Evidence:** [CEL-D-051](../docs/evidence/2026-12-28-cel-d-051-motion-and-scroll-edge.md); never seen on screen

## VAL-SID-PIR-18 — Files show their own picture

- **Status:** pending
- **Related implementation:** `PIR-18`
- **Requires:** `PIR-18` landed and deployed, Siderita reopened; a folder with a Windows executable, an AppImage, a desktop entry, a PDF, an EPUB, a comic and an ODT
- **Procedure:** open the folder in grid and in list view, then open the file picker on it from another application
- **Pass condition:** programs show their icon and documents their first page or cover, with a type tag on documents in the grid; a file with nothing inside keeps its glyph
- **Result:** pending
- **Evidence:** [PIR-18](../docs/evidence/2026-12-29-pir-18.md); never seen on screen

## VAL-SID-ZIP-1 — An encrypted zstd zip extracts with a pasted password

- **Status:** passed
- **Related implementation:** `SID-ZIP-1`
- **Requires:** `SID-ZIP-1` landed and deployed, Siderita reopened; an encrypted zip packed with zstd
- **Procedure:** extract it, paste the password with Ctrl+V and press Enter
- **Pass condition:** the password appears as dots and the files are extracted
- **Result:** run by the author on 2026-12-31: the reported archive extracts, its password pasted with Ctrl+V
- **Evidence:** [SID-ZIP-1](../docs/evidence/2026-12-31-sid-zip-1.md); seen by the author

## VAL-SID-PICK-2 — A caller's file filter lists every file it names

- **Status:** pending
- **Related implementation:** `SID-PICK-2`
- **Requires:** `SID-PICK-2` landed and deployed, the old `siderita --portal` process stopped
- **Procedure:** in the browser, choose a file on pages that ask for an image, a video and a document, and leave the filter each selects
- **Pass condition:** the folder's files of the asked kind are listed and one can be chosen
- **Result:** pending
- **Evidence:** [SID-PICK-2](../docs/evidence/2026-12-31-sid-pick-2.md); never seen on screen

## VAL-SID-TYPE-1 — Typing jumps to the name

- **Status:** pending
- **Related implementation:** `SID-TYPE-1`
- **Requires:** `SID-TYPE-1` landed and deployed, Siderita reopened; a folder longer than the window with several names sharing an initial and one with an accent
- **Procedure:** with the keys on the folder, type one letter, then two quickly, then the same letter several times with and without a pause; repeat in grid view and in the file chooser of another application
- **Pass condition:** the selection goes to the first name starting with what was typed (for two or more letters that start no name, the first holding them), accents and case aside, the list keeps every entry and shows no typed text, and the view shows the selected one; a repeated letter goes round the names that start with it; a letter no name starts with leaves the selection
- **Result:** pending
- **Evidence:** [SID-TYPE-1](../docs/evidence/2026-12-31-sid-type-1.md); never seen on screen
