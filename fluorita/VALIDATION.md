# Fluorita author validation

This manual lane does not contain implementation and does not block
[ROADMAP.md](ROADMAP.md).

## VAL-FLU-TRIM — Trimming a recording on a real session

- **Status:** pending
- **Related implementation:** `FLU-P1-B`, recorded in
  [the evidence](docs/evidence/2026-10-10-video-trim.md)
- **Requires:** the deployed Fluorita, niri with the `Editar — ` window rule
  of [the README](README.md#build-and-use), a Selenita recording of at least
  ten seconds in the videos folder's `Recordings`, and a film from another
  source (a phone's MP4, or an MKV)
- **Procedure:** run `fluorita --edit` on the recording (or click its corner
  preview); drag the start handle a few seconds in and the end handle a few
  seconds before the end, watching the picture follow; reach both handles
  with Tab and move them with the arrows and with Shift and the arrows; press
  play and watch it stop at the end handle; close the window and choose
  «Guardar ambas»; open the copy in a player and step to its first and last
  frames; trim the other film (one with a second audio track or subtitles)
  with «Guardar solo la editada» from the toolbar, reading the notice of what
  it leaves out, and cancel one save half-way; check that `playerctl -l`
  does not list the trim's player; trim once more with `reducedMotion` on;
  drag a saved result into a chat in the browser
- **Pass condition:** the picture shows the frame each handle stands on (a
  handle dragged between two frames may show one and cut from the next —
  note any such case); play
  stays inside the span; the copy beside the recording starts on the frame
  the start handle showed and ends on the one before the end handle's (not
  on a keyframe a second away), plays with its sound in sync, and appears in
  Selenita's history; «Guardar solo la editada» leaves the trimmed film under
  the original's name (as `.mp4`) and the original in the Trash; the
  progress moves while saving, the cancel leaves no file beside the film, and
  the window can be closed after it; the handles' colours change without
  animation under reduced motion; the drag delivers a copy
- **Result:** not run by hand
- **Evidence:** a cut off by more than a frame, a copy without sound or out
  of sync, a hidden `.…trim-….mp4` left beside the film, an original changed
  or deleted rather than trashed, a frozen window while saving, or a
  recording missing from Selenita's history

## VAL-FLU-EDIT-WINDOW — The floating editor on a real session

- **Status:** pending
- **Related implementation:** `FLU-P1-A`, recorded in
  [the evidence](docs/evidence/2026-10-10-floating-editor.md); `FLU-P2-A`
  (the window's size against its toolbar), recorded in
  [its evidence](docs/evidence/2026-10-10-editor-fixes.md)
- **Requires:** the deployed Fluorita (and Selenita with `SEL-2-A` for the
  preview's click), niri with the `Editar — ` window rule of
  [the README](README.md#build-and-use), a picture outside every library
  folder and a capture in the pictures folder's «Capturas»
- **Procedure:** with the library window open, run `fluorita --edit` on the
  outside picture; turn it and close the window; choose «Guardar ambas»; run
  it again, draw on it and choose «Guardar solo la editada» from the toolbar;
  drag the saved result into Siderita, then into a chat in the browser; edit
  the capture, save it with «Guardar ambas» with and without Selenita
  running; close Fluorita's library and run `fluorita --edit` on a picture
  with no Fluorita running, then close that window; open the editor from
  Selenita's corner preview on a capture and on a recording, and try to drag
  each window's edge narrower than its bottom bar
- **Pass condition:** the editor opens floating and centred, titled
  «Editar — name», and the library window does not move or change; opened
  from the preview, the whole bottom toolbar is visible, from the turn
  buttons to «Cerrar», with nothing cut at either end, and so are the
  trim's controls under a recording; neither window can be made narrower
  than its bar; closing
  with changes asks «Guardar ambas», «Guardar solo la editada» or
  «Descartar»; «Guardar ambas» leaves the original and a copy beside it,
  «Guardar solo la editada» leaves the result under the original's name and
  the original in the Trash; the drag delivers a copy and the file stays
  where it is; the edited capture appears in Selenita's history both times;
  with no Fluorita running only the edit window appears, and closing it ends
  the process
- **Result:** partly seen. On 2026-10-10 the author's first live use opened
  the editor from the preview 960 px wide and its bottom toolbar was cut
  off; `FLU-P2-A` is the correction. The rest has not been run by hand
- **Evidence:** a window that tiles, a library window that changed, a close
  that lost changes without asking, a drag that moved the file, or a copy
  missing from Selenita's history

## VAL-FLU-OPEN — A second file from Siderita into a running Fluorita

- **Status:** pending
- **Related implementation:** `CONV-1-A`, `CONV-1-D`, recorded in
  [the suite evidence](../docs/evidence/2026-10-09-open-with.md)
- **Requires:** the deployed Fluorita and Siderita on the real session
- **Procedure:** play a song in Fluorita; in Siderita, right-click a video and
  choose «Abrir en» → Fluorita; then run `fluorita OTHER_SONG` from a terminal
- **Pass condition:** no second Fluorita window appears; the running player
  comes forward and plays each new file in turn
- **Result:** not run by hand
- **Evidence:** a second window, or a file that did not play

## VAL-FLU-DROP — Files and folders dropped from Siderita

- **Status:** pending
- **Related implementation:** `CONV-1-E`, recorded in
  [the suite evidence](../docs/evidence/2026-10-09-drag-and-drop.md)
- **Requires:** the deployed Fluorita and Siderita on the real session, one
  configured library source
- **Procedure:** drag onto Fluorita's window a video, then a video and an
  audio file together, then an image, then the configured source folder,
  then a folder that is not a source
- **Pass condition:** an accent rim shows while dragging; the video plays;
  of two files only the first plays; the image opens in the viewer; the
  source folder becomes the selected source; the other folder opens the
  folder chooser at it, and confirming adds it
- **Result:** not run by hand
- **Evidence:** any drop that did nothing or opened the wrong item

## VAL-FLU-FEEDBACK — Arrows, dock and panel verbs

- **Status:** pending
- **Related implementation:** `FEEDBACK-1-FLU` (1.3.4), recorded in
  [the suite evidence](../docs/evidence/2026-09-03-apps-feedback-and-icon-first.md)
- **Requires:** the deployed Fluorita on the real session, a folder with a
  few videos and a track, an image with metadata
- **Procedure:** while a video plays, click near the left and right edges
  without approaching first; approach an edge and click the arrow; approach
  the bottom and click a frame while the strip is still rising; open the
  metadata panel and read the four glyphs; edit an image, pick a
  swatch, undo and redo
- **Pass condition:** an edge click with no visible arrow does nothing; a
  visible arrow steps; a frame clicked mid-rise opens; no glyph paints a
  hover card; the swatch shows a circle on hover and sinks on press;
  undo/redo sit in one capsule
- **Result:** not run by hand
- **Evidence:** any click that acted with no visible control, or any control
  that did not

## VAL-FLU-BYTES — a file whose name is not UTF-8, in a real window

- **Status:** pending
- **Related implementation:** F6-C
- **Requires:** the deployed Fluorita binary, a real Wayland session, and a
  configured root holding a picture, a video and a track whose names contain a
  byte that is not valid UTF-8 — create them with
  `touch $'foto\xff.jpg' $'clip\xff.mkv' $'pista\xff.flac'` in a mapped folder,
  and one folder named the same way to add through the chooser
- **Procedure:** rescan the library; click each of the three items once;
  right-click each one and open its properties, then close it; right-click the
  track and choose the trash entry; press the add-folder button and choose the
  folder whose name carries the byte; restart Fluorita; finally launch
  `fluorita $'/ruta/al/clip\xff.mkv'` from a terminal
- **Pass condition:** the three items appear with a replacement character in
  their visible names; one click opens or plays each of them rather than
  showing the item-is-gone notice; the properties panel fills in for each; the
  track really leaves the grid and is really in the desktop Trash; the
  chosen folder appears in the sidebar, still holds its content after the
  restart, and its removal takes no file with it; and the command line opens the
  clip in the player
- **Result:** not run
- **Evidence:** none

The agent lane proved the codec, the projection, the round trip and the
catalogue lookup in
[the byte-exact path seam evidence](docs/evidence/2026-08-06-byte-exact-path-seam.md).
It cannot prove what Qt does with these strings once a real QML surface, a real
portal backend and a real filesystem are involved. The image limit this row
originally carried is gone: `F6-D` addresses the probe by key and opens the file
by descriptor, so a picture whose name is not UTF-8 is expected to *display*,
not to be refused. A failure records the observation here and opens a linked
corrective unit.

## VAL-FLU-TEARDOWN — closing video without taking the process with it

- **Status:** pending
- **Related implementation:** F6-B
- **Requires:** the deployed Fluorita binary, a real Wayland session with GPU
  rendering, one file that plays, and one file mpv cannot open (an empty or
  truncated `.mkv` serves)
- **Procedure:** play the good file and close it with Escape; play it again and
  close the window while it is still playing; open the unplayable file, let it
  reach its error state, then press Escape and afterwards open the good file
  from the same window; finally, with a file playing, run
  `playerctl --player=fluorita status` and `metadata`, then seek and watch
  whether both change without polling
- **Pass condition:** no crash and no abort on any close path, no lingering process
  after the window is gone, the unplayable file shows a visible error instead of
  staying on "abriendo", the good file opened right after it plays normally, and
  `playerctl` reflects status, metadata and position changes as they happen
- **Result:** not run
- **Evidence:** none

The corrections behind this row are compiled and unit-tested in the
[render-context lifecycle evidence](docs/evidence/2026-08-05-render-context-lifecycle.md),
which cannot reach any of it: the defect was an ordering between two teardown
paths on real GPU state. A failure records the observation here and opens a
linked corrective unit.

`FLU-H1-B` adds three things to look for on the same pass: switch from one
playing video straight to another several times, and close the window while
a video is playing inside the filmstrip — the render seam now shares a state
object with its renderer instead of a raw item pointer, and the surface's
release arrives queued; open the folder chooser from the sidebar's add button and the
cover chooser, and close the window with each still open — the window must go
within about a second and the desktop's dialog with it; and keep a frame of a
long film, then close the window at once — it must not wait for the
extraction. See the
[catalogue and player evidence](docs/evidence/2026-09-26-catalogue-and-player.md).

One more path to watch, recorded by the `FLU-H1-B` review and not changed by
it: returning to the library from a playing video (`Main.qml`'s
`libraryReached`) closes the player and then tests `renderHandle === 0`,
which is always true right after `close()`, so the frame is dismantled at
once. A hidden item is never synchronised again, and the surface's release
may then never arrive — the player would stay closing and the next item not
open. Return to the library from a playing video, then open another; a
player that no longer opens anything is this, and gets its own corrective
unit.

## VAL-FLU-IMMERSIVE — the item as a movement, and a catalogue that forgets

- **Status:** pending
- **Related implementation:** F6
- **Requires:** the deployed Fluorita binary, a real Wayland session, one
  mapped folder holding several pictures and at least one video and one track,
  and a second mapped folder on a removable drive that can be unplugged
- **Procedure:** click a picture and watch it open, then close it; step through
  the folder with the filmstrip and with the arrow keys, crossing from a
  picture to a video; right-click an item, read its properties, close them,
  then trash another one; delete a file from the folder with the file manager
  and empty the Trash while Fluorita is open; unplug the removable drive and
  rescan; plug it back in; finally repeat the open and close with
  reduced motion enabled in the desktop
- **Pass condition:** the item grows out of the card that was clicked and
  shrinks back into it with no black frame in between, the space around it is
  lit by its own artwork, the filmstrip and the arrows walk the folder in
  projection order without wrapping, properties and trash act on the item the
  pointer named, the deleted file disappears from the library while the
  unplugged drive's items stay, and reduced motion still ends the playback
  session on close
- **Result:** not run
- **Evidence:** none

The agent lane proved the domain rules, the generations and offscreen
construction in the
[immersive content evidence](docs/evidence/2026-08-04-immersive-content.md). It
cannot prove perceived motion, ambient light or what a real removable drive
reports. A failure records the observation here and opens a linked corrective
unit; it does not reopen F6.

Since `FLU-H1-B`, the same session should also: move a whole folder of
pictures into a mapped folder with the file manager and see it appear without
a rescan, move it out again and see its items leave; map a folder that holds
one tree deeper than twelve levels, delete a picture elsewhere in the library,
and see the deleted picture disappear; and click through the sidebar on a
large library, or one mapped over sshfs, without the window freezing.

## VAL-FLU-SOURCES — the source-first library in a real session

- **Status:** pending
- **Related implementation:** F5
- **Requires:** the deployed Fluorita binary, a real Wayland session, a working
  `org.freedesktop.portal.FileChooser` backend, and at least one folder of
  pictures and one of music outside the seeded XDG directories
- **Procedure:** launch Fluorita with no argument; select each folder in the
  sidebar in turn; press "Add folder…" and choose a folder outside the seeded
  ones; restart Fluorita; remove that folder again; then click once on an item,
  double-click another, and repeat both with Tab, the arrow keys and Enter
- **Pass condition:** the sidebar lists the mapped folders; selecting one shows
  exactly its supported media, with the grid for pictures and video, artists
  and albums for music, and both for a folder holding both; the chosen folder
  appears as an entry and is still there after the restart; removing it drops
  it and its items from the library while every file stays on disk; one click
  opens or plays an item; a double click does not restart what it just opened;
  and the keyboard reaches and activates the same things as the pointer
- **Result:** not run
- **Evidence:** none

The agent lane proved compilation, the domain rules, QML construction offscreen
and that the folder configuration reaches disk. It cannot prove appearance,
pointer behaviour or the desktop's own dialog. A failure records the
observation here and opens a linked corrective implementation unit; it does not
reopen F5.

## VAL-FLU-EDIT — editing a real picture, on a real display

- **Status:** pending
- **Related implementation:** F7
- **Requires:** the deployed Fluorita binary, a real Wayland session on the
  author's 4K display at its usual scale, a mapped folder holding a photograph
  larger than the window, a screenshot, and a picture whose name contains a
  byte that is not valid UTF-8
- **Procedure:** open the photograph and rotate it, then crop it and save a
  copy; reopen the copy and check that the crop can still be undone; open the
  screenshot, write a line of text on it, draw an arrow and redact a region,
  then zoom in and out while drawing a freehand stroke; save it as a
  replacement and look for the original in the desktop Trash; open the
  non-UTF-8 picture, annotate it and save a copy; finally reach and operate
  every tool with Tab, the arrow keys and Enter, without the pointer
- **Pass condition:** every stroke, box and text lands where it was drawn at
  any zoom and at the display's real scale, not offset or the wrong thickness;
  a rotation costs no visible quality; the copy reopens with its objects intact
  and the replacement does not; the replaced original is really in the Trash
  and never merely gone; the non-UTF-8 picture writes its copy under a name the
  file manager can see; and the keyboard reaches every tool with its role,
  name and state announced
- **Result:** not run
- **Evidence:** none

The agent lane can prove the stack, the budgets, the format rule and that the
bytes land atomically. It cannot prove pointer precision, perceived quality,
what the desktop's Trash really holds, or how coordinates survive a real
display scale — the one place an annotation editor fails invisibly. A failure
records the observation here and opens a linked corrective unit.

`FLU-H1-B` makes the reopened copy real — until then a copy always reopened
flat — and adds, for the same pass: with the copy reopened, step through its
marks with `]` and `[` and move one with the arrows and delete another, all
without the pointer, and check that Orca speaks each mark as `]` or `[`
selects it — its kind, a text's words, and that it is selected — although
focus stays on the canvas (the surface announces the selection; a mark that
changed state silently would fail this); then save the reopened copy as a
replacement and check that the *copy* is in the Trash and the original it was
drawn from is untouched; and open a picture on a mapped network folder and
check the window stays responsive while it is measured.

## VAL-FLU-METADATA — correcting what a file says, on real files

- **Status:** pending
- **Related implementation:** F8
- **Requires:** the deployed Fluorita binary, a real Wayland session, a mapped
  music folder holding a track with wrong tags and an album with no embedded
  cover, and a photograph taken with a phone that recorded its location
- **Procedure:** correct the track's artist and album from Music and watch
  where it sorts; restart Fluorita and look again; give the coverless album a
  cover from a picture in the library; open the photograph's properties, read
  what it says it carries, remove its location as a copy, then repeat on
  another photograph as a replacement; finally check both results in another
  application that reads tags and EXIF
- **Pass condition:** the track re-sorts under the corrected name and is still
  there after the restart; the audio plays identically to before and another
  application agrees the stream was not re-encoded; the album shows its new
  cover; the properties panel names what each file carries; the copy has no
  location and the original still does; the replacement has none and its
  original is in the desktop Trash; and no file loses anything the edit did not
  name
- **Result:** not run
- **Evidence:** none

The agent lane can prove the container round trip, the byte-identical media
stream and the refusals. It cannot prove what another application reads back,
which is the only test that says whether the write was really lossless. A
failure records the observation here and opens a linked corrective unit.

Since `FLU-H1-B` the track must re-sort under its corrected name *before* the
restart as well — the watch now drops the replaced record and reads the new
tags — and the playback speed a panel shows over MPRIS (`playerctl
--player=fluorita metadata`, or the shell's panel) must follow the speed
menu.

## VAL-FLU-PACING — the two triggers, and what a stutter looks like

- **Status:** pending
- **Related implementation:** `F7-C`, and F9 and F15 in the roadmap
- **Requires:** the deployed binary, a real Wayland session, a film that
  stutters on this machine, and a video whose frame is worth keeping
- **Procedure:** open a film, press the transport's frame button, and look for
  the picture beside the film; open it and check it is the frame that was on
  screen, at the film's own size. Then press `Ctrl+Shift+P` while something is
  playing, watch the read-out for a minute, cause or wait for a stutter, and
  press `Ctrl+Shift+S`; open the file at the path it names
- **Pass condition:** the frame lands beside the film under a name that never
  overwrites an earlier one; the read-out appears, its rates change as the film
  plays, and its verdict says *dropping* or *delayed* when the picture visibly
  falters rather than staying *smooth*; the written report contains the
  readings behind that verdict
- **Result:** not run
- **Evidence:** none

The agent lane can prove the arithmetic, the bounds and the refusals, and it
can prove the surfaces construct. Whether the verdict matches what an eye sees
is the whole question, and only this lane can answer it. A verdict that reads
*smooth* through a visible stutter is a defect in the thresholds, not in the
observation.

## Closed historical observations

`VAL-FLU-PLAYBACK`, `VAL-FLU-INPUT`, `VAL-FLU-PRESENT`,
`VAL-FLU-LIFECYCLE` and `VAL-FLU-MPRIS` are preserved in the
[migration evidence](../docs/evidence/2026-08-03-migrated-author-observations.md).

## Coverage intentionally outside the current plan

## VAL-FLU-RUST-1 — Rust window: library

- **Status:** pending
- **Related implementation:** `FLU-RUST-1` (chunks 8, 9), plan
  `docs/superpowers/plans/2026-12-18-fluorita-rust-plan.md`
- **Requires:** `scripts/complete-production.sh` (installs the Rust `fluorita`), run by the author; the real
  session (niri, scale 1 and 1.5); folders with images, films, music and 600
  HEIC
- **Procedure:** start `fluorita` with no folders, add two folders with
  the add-folder row, pick each folder and the
  all-items row, search a name and press
  `Esc`, narrow the window under 720 and to 420×320, remove a folder with
  `"Dejar de mostrar esta carpeta"`
- **Pass condition:** the side list shows `"Todo"` then each folder with its
  count; the summary pluralises as Qt and warns on a truncated scan; search
  filters after a short pause and `Esc` clears it; under 720 the rail and the
  search button replace the list and the field; removing a folder deletes no
  file
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the window size and scale

## VAL-FLU-RUST-2 — Rust window: gallery

- **Status:** pending
- **Related implementation:** `FLU-RUST-1` (chunks 3, 9, 10), plan
  `docs/superpowers/plans/2026-12-18-fluorita-rust-plan.md`
- **Requires:** as `VAL-FLU-RUST-1`
- **Procedure:** scroll a folder of 600 HEIC and one of films; hover a film for
  a second; select cells with `Ctrl`+click and the checkbox, then click while
  selecting; open the item menu with a right click and the `Menu` key; move the
  cursor with the arrows, `Home`, `End`, `PageUp`, `PageDown`
- **Pass condition:** cells are square with radius 12 in every state, films
  carry the duration pill, missing files are dimmed with their glyph; HEIC cells
  pulse then fill and scrolling stays smooth with at most one `ffmpeg` child;
  the glance plays silently in the cell after 700 ms and stops on leave or
  scroll; selection shows the ring and wash and clicks toggle while anything is
  selected
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the window size and scale

## VAL-FLU-RUST-3 — Rust window: viewer

- **Status:** pending
- **Related implementation:** `FLU-RUST-1` (chunks 4, 10), plan
  `docs/superpowers/plans/2026-12-18-fluorita-rust-plan.md`
- **Requires:** as `VAL-FLU-RUST-1`
- **Procedure:** open a still from its cell, wait 3 s, move the pointer, zoom
  with `Ctrl`+wheel and a double click, drag while zoomed, step with the arrows
  and the filmstrip, press `Esc`
- **Pass condition:** the picture grows from its cell's thumbnail in 240 ms
  and only then does the blurred backdrop fade in; `Esc` fades the backdrop out
  and then shrinks the picture back into its cell; with the cell scrolled out
  of view it fades in place; the arrows and the filmstrip slide the whole
  width in 240 ms with the backdrop cross-fading, also on quick repeated
  presses and at the ends; a video grows the same way; the chrome hides after
  2.5 s and returns on motion; zoom stays anchored under the pointer between
  1× and 8× and re-sharpens after it settles
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the window size and scale

## VAL-FLU-RUST-4 — Rust window: player

- **Status:** pending
- **Related implementation:** `FLU-RUST-1` (chunks 4, 5, 10), plan
  `docs/superpowers/plans/2026-12-18-fluorita-rust-plan.md`
- **Requires:** as `VAL-FLU-RUST-1`
- **Procedure:** play a film and a track; seek on the bar and with the arrows,
  change the volume and press `M`; open the streams
  button and
  pick a speed; save a frame; control playback from the shell's media capsule
  (MPRIS `org.mpris.MediaPlayer2.fluorita`); toggle the pacing overlay with
  `Ctrl+Shift+P`
- **Pass condition:** the transport is a floating capsule at most 680 wide that
  hides while playing; play and seek show only after the engine confirms (the
  pending mark holds on a slow file); speeds read with a decimal comma; a track
  opens on its cover; the shell's capsule follows and drives the Rust player;
  the frame lands beside the film
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the window size and scale

## VAL-FLU-RUST-5 — Rust window: edit

- **Status:** pending
- **Related implementation:** `FLU-RUST-1` (chunks 1, 2, 7, 12), plan
  `docs/superpowers/plans/2026-12-18-fluorita-rust-plan.md`
- **Requires:** as `VAL-FLU-RUST-1`
- **Procedure:** edit a picture from the library and with
  `fluorita --edit PATH`; rotate, crop by dragging, add text, an arrow and
  a redaction, move a mark by drag and arrows, undo and redo; close with changes
  and press `Esc`, then save with each of the three verbs; drag the saved result
  out to Siderita
- **Pass condition:** the `--edit` window is titled `"Editar — NAME"` and
  floats; a second request for the same file raises it; the crop dims outside
  and shows its size; saved pixels match the marks on screen (text, rotation,
  colours); `Esc` on the close dialog saves nothing and keeps the window;
  `"Guardar ambas"` sends the original to the Trash only after the copy exists
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the window size and scale

## VAL-FLU-RUST-6 — Rust window: trim

- **Status:** pending
- **Related implementation:** `FLU-RUST-1` (chunks 5, 13), plan
  `docs/superpowers/plans/2026-12-18-fluorita-rust-plan.md`
- **Requires:** as `VAL-FLU-RUST-1`
- **Procedure:** trim a film from the library and with `--edit FILM`; move both
  handles by drag, by frame and with `Shift`; play the span; save and cancel a
  save; close with changes
- **Pass condition:** the track shows twelve stills with the outside dimmed;
  clocks read `m:ss,mmm`; play stops at the span's end; saving shows progress
  and `"Cancelar"` leaves no file; the container notice appears where Qt showed
  it; the film plays in the trim's own window
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the window size and scale

## VAL-FLU-RUST-7 — Rust window: batch, dialogs, drop, states

- **Status:** pending
- **Related implementation:** `FLU-RUST-1` (chunks 11), plan
  `docs/superpowers/plans/2026-12-18-fluorita-rust-plan.md`
- **Requires:** as `VAL-FLU-RUST-1`
- **Procedure:** select several pictures and rotate, flip, strip personal data
  and trash them, stopping one run; open `"Propiedades"` and
  `"Datos del archivo"` on an image and a track, save a copy of edited tags;
  drop local files and a web link on the window; empty a folder, search for
  nothing, break a folder's permissions
- **Pass condition:** the batch bar counts `"1 elegido"`/`"N elegidos"` and
  shows `"N de M"` with a stop; trash goes through the Trash; read-only formats
  disable the fields with the Qt reason; the drop rim and capsule show and
  non-local drops raise the Qt notice; each state shows its copy and a scan
  error keeps the folders
- **Result:** not run by hand
- **Evidence:** what behaved otherwise, with the window size and scale

An exhaustive codec/hardware matrix, full AT-SPI/reduced-motion review and an
hours-long idle playback soak are not pending version-1 milestones. If the
author requests one, add a bounded `VAL-FLU-*` row here; a failure then opens a
separate corrective implementation unit.

## VAL-FLU-FIT-1 — Fluorita fits the new window sizes

- **Status:** pending
- **Related implementation:** `FIT-1`
- **Requires:** none
- **Procedure:** open a library with several folders; narrow under 720 px
- **Pass condition:** the side list is the shared card with counts and the footer the add-folder button; artist headers are section labels; the bar title and status line sit as in other apps; type follows the window ladder (body 14, title 20) and nothing is cut at text scale larger
- **Result:** not run by hand
- **Evidence:** a screenshot of anything that looks cramped, cut or off, with the window size

## VAL-FLU-FIT-2 — Fluorita's gallery fills the row

- **Status:** pending
- **Related implementation:** `FIT-2`
- **Requires:** none
- **Procedure:** open the gallery at two window sizes and at radius 48
- **Pass condition:** the cells grow with the window up to 240 and fill each row, the grid starts at the title line, and no bar end is cut by the corner
- **Result:** not run by hand
- **Evidence:** a screenshot of what is off, with the window size

## VAL-FLU-PERF-1 — The trim leaves nothing running

- **Status:** pending
- **Related implementation:** `PERF-1`
- **Requires:** no Fluorita window open
- **Procedure:** open a video's trim from Siderita, close it, then run `pgrep -af fluorita`
- **Pass condition:** no process with `--edit` is left
- **Result:** not run by hand
- **Evidence:** —

## VAL-FLU-FILM-1 — A film shows whole

- **Status:** pending
- **Related implementation:** `FLU-RUST-4`
- **Requires:** the installed Fluorita, a landscape and a portrait video
- **Procedure:** open each, in a tall window and in a wide one; open the trim of one
- **Pass condition:** the whole picture shows, centred, with no black band and no cut edge
- **Result:** not run by hand
- **Evidence:** —

## VAL-FLU-FS-1 — A double click fills the screen with a film

- **Status:** pending
- **Related implementation:** `FLU-FS-1`
- **Requires:** the installed Fluorita, a video and a photograph
- **Procedure:** double click the video, double click again; double click, press `Esc` twice; full screen again and press the back button; double click the photograph
- **Pass condition:** the video fills the screen and returns; the first `Esc` leaves full screen and the second closes the video; the library is never left full screen; the photograph zooms
- **Result:** not run by hand
- **Evidence:** —

## VAL-FLU-GLASS-1 — The viewer's controls are liquid glass

- **Status:** pending
- **Related implementation:** `FLU-GLASS-1`
- **Requires:** the installed Fluorita and Siderita, a light photograph, a dark one and a video
- **Procedure:** open each photograph and look at the arrows, the top capsules and the filmstrip; play the video and look at the transport while it moves; open the video in Siderita's quick look
- **Pass condition:** what lies under each control shows slightly blurred, darker on light backgrounds, with a lit edge and a shadow; every glyph and word reads; the video stays smooth
- **Result:** not run by hand
- **Evidence:** —

## VAL-FLU-KEY-1 — 4 and 6 step between items

- **Status:** pending
- **Related implementation:** `FLU-GLASS-1`
- **Requires:** the installed Fluorita, a folder with two videos and twenty photographs
- **Procedure:** open a video and press `6` and `4`, on the number row and on the keypad; press the arrows; open a photograph from the library and press the arrows without clicking it; type a 4 in the search field
- **Pass condition:** 4 and 6 step; a video's arrows still seek and a photograph's step; the search takes the digit; the filmstrip is full from the first item
- **Result:** not run by hand
- **Evidence:** —

## VAL-FLU-PERF-2 — Stepping past videos does not stall

- **Status:** pending
- **Related implementation:** `FLU-PERF-1`
- **Requires:** the installed Fluorita, a folder with photographs and several videos, one of them 4K
- **Procedure:** step quickly through about twenty items with the arrows and `4` and `6`; leave a video with a steady frame rate playing for twenty seconds; open and close a few videos; change the glass brightness in Cuprita and look at the viewer
- **Pass condition:** no visible freeze when a video appears or is left; the video plays smoothly; the sound of a left video stops at once; the viewer's glass follows Cuprita
- **Result:** not run by hand
- **Evidence:** —

## VAL-FLU-OPEN-1 — The backdrop arrives with the picture

- **Status:** pending
- **Related implementation:** `FLU-OPEN-1`
- **Requires:** the installed Fluorita and a folder of photographs
- **Procedure:** open a photograph from the library, then close it with `Esc`; repeat with a video; step between the first and second item, and across a photograph and a video
- **Pass condition:** the backdrop fades in while the picture grows and out while it shrinks; the library never shows sharp around the full-size picture; the end arrow fades and the bottom bar crossfades
- **Result:** not run by hand
- **Evidence:** —
