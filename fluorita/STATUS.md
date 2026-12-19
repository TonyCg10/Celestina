# Fluorita status

- **Updated:** 2026-12-19
- **Implementation:** `FLU-P2`, Fluorita's part of the suite's preview
  fixes `PRV-2`, is closed and delivered; no checkpoint is active.
  `FLU-P2-A` fixes what the author's first live use of the floating editor
  found (a toolbar cut off by a window too narrow for it, and a second copy
  of Selenita's adoption rule) and landed as `1.7.1`, the checkout's version
  ([archived plan](docs/plans/archive/2026-10-10-flu-p2-preview-fixes.md)).
  `FLU-P1`, Fluorita's part of the suite's capture
  preview `PRV-1`, is closed and delivered.
  `FLU-P1-A` (the floating editor on any path) landed as `1.6.0`, and
  `FLU-P1-B` (the frame-accurate video trim through an `ffmpeg` child) as
  `1.7.0`
  ([archived plan](docs/plans/archive/2026-10-10-flu-p1-preview.md)).
  Checkpoints F0-F15 and `FLU-H1`, the hardening that followed the 2026-09-26
  monorepo audit, are closed and delivered. `FLU-H1-A` (a Replace that trashes its original,
  bounded file claims), `FLU-H1-B` (a true library off the GUI thread,
  reopenable copies, one owner for the playback handshake, threads that end)
  and the author's requests `FLU-H1-C` to `FLU-H1-F` landed
  ([archived plan](docs/plans/archive/2026-09-26-hardening.md))
- **Author validation:** the version-1 playback and interaction pass is closed;
  `VAL-FLU-SOURCES`, `VAL-FLU-IMMERSIVE`, `VAL-FLU-TEARDOWN`, `VAL-FLU-BYTES`,
  `VAL-FLU-EDIT`, `VAL-FLU-METADATA`, `VAL-FLU-EDIT-WINDOW` and `VAL-FLU-TRIM` are open, and the surfaces F11-F15
  added have never been seen on a display — see [VALIDATION.md](VALIDATION.md)

## Current checkout truth

- `FLU-RUST-2` (suite, 2026-12-19, the author's word «haz ya el cambio y
  entonces lo pruebo, quita qt»): the Rust build is the installed `fluorita`
  (app id `org.celestina.Fluorita`, MPRIS `org.mpris.MediaPlayer2.fluorita`,
  binary `celestina/target/release/fluorita`). The Qt window (`qml/`, `cpp/`,
  the CXX-Qt adapters, `build.rs`, the QML tests and the Qt smoke) is deleted,
  and the freeze of 2026-12-18 ends. `VAL-FLU-RUST-1` to `-7` are still the
  author's, now on the installed binary. `celestina-rs/crates/fluorita-qt`
  stays for Siderita's Qt build until its own switch. Last Qt release artifact
  for a rollback: `fluorita/target/release/fluorita` of the checkout that
  landed `1b0fef47`, if it still exists; otherwise `git revert` of the switch.
- `FLU-RUST-1` (suite): Fluorita in Rust (`fluorita` and `fluorita-edit` in
  `fluorita/` and `fluorita/edit/`) runs on `celestina-app` and
  `celestina-media`, plays through `celestina-video` on a client of the
  engine's libmpv core, and saves edits through a rasteriser over
  `celestina-paint`; media rules stay in `fluorita-core` and `fluorita-engine`.

- `FLU-P2-A` (preview fixes, landed as `1.7.1`,
  [evidence](docs/evidence/2026-10-10-editor-fixes.md)): the edit window
  opens at its bottom bar's whole width plus a gutter each side — the
  picture's toolbar, or the controls under a film — never less than
  1280 × 800 and never more than nine tenths of the screen, and that width
  is its minimum. On a screen whose nine tenths fall short of the toolbar,
  the minimum is those nine tenths and the toolbar scrolls inside its pill
  (drag, wheel, and Tab bringing a tool into sight) instead of clipping;
  the library's own editor gains the same scroll in a narrow window. With
  no Selenita on the bus, an edited copy is appended to Selenita's history
  by `selenita_core::history::adopted` over the folders
  `selenita_core::history::FolderPaths::inside` names, so the rule and both
  folder names («Capturas», «Grabaciones») have one owner; the copy's time is now the moment it is adopted, as
  Selenita's own `Adopt` writes it.
- `FLU-P1-B` (capture preview, [evidence](docs/evidence/2026-10-10-video-trim.md)):
  a video handed to the floating editor is trimmed. The editor's opener
  decides it is a video off the Qt thread and the window shows a player over
  `TrimBar` (two handles, keyboard-reachable, the start never past the end);
  moving a handle seeks to that frame and play keeps to the span. Saving runs
  `ffmpeg` as a child (ADR 0009, amended for this one operation): VA-API
  H.264 when a render node and `h264_vaapi` exist, else x264 CRF 21, AAC
  160 kbit/s, into `.<name>.trim-<pid>.mp4` beside the original, landed by
  `fluorita_engine::land_file` after exit 0 with the two outcomes of a
  picture; progress and cancel show while it runs. The fixture's [1 s, 2 s)
  measures 1.000000 s with both encoders; a VA-API run that fails is tried
  once with x264. The result is always MP4 with the main video and one audio
  track, and a film that loses its container or tracks says so first; the
  handles step one frame of the film's own rate (`ffprobe`). The trim's
  player is not announced on MPRIS. `fluorita --edit` now retries an
  owner that does not serve `Fluorita1` yet, and stops at once on a hung
  one. `VAL-FLU-TRIM` is the author's check.
- `FLU-P1-A` (capture preview, [evidence](docs/evidence/2026-10-10-floating-editor.md)):
  `org.celestina.Fluorita1.Edit(s key)` is served beside the shared
  activation and `fluorita --edit PATH` reaches it, or starts Fluorita with
  that window alone; each file gets its own top-level `EditWindow`
  («Editar — nombre») and the library window is left as it is. The save
  outcomes are named «Guardar ambas» and «Guardar solo la editada», leaving
  with unsaved changes asks those two and «Descartar», a copy joins
  Selenita's history (`Selenita1.Adopt`, or `selenita_core::History` when no
  Selenita runs), and the saved result drags out as a `text/uri-list` copy.
  `VAL-FLU-EDIT-WINDOW` is the author's check.
- Suite conventions ([ADR 0012](../docs/decisions/0012-suite-conventions.md),
  `CONV-1`): Fluorita serves `org.celestina.Fluorita` through
  `celestina_core::activation`: a second launch or Siderita's «Abrir en» plays
  the first media file in the running player, and a `text/uri-list` drop is
  decided by the same rule. The window follows the suite's appearance file
  (reduced motion, the text scale on the font tokens). `VAL-FLU-OPEN` and
  `VAL-FLU-DROP` are the author's checks.
- `CONV-1-E` (suite): a drop on the window is decided like `Open`: the first
  media file plays (an image opens in the viewer), a source folder is
  selected, another folder opens the source chooser at it; a URI that names
  no local file is ignored with a short notice ([evidence](../docs/evidence/2026-10-09-drag-and-drop.md)).
- `CONV-1-A` (suite): Fluorita keeps to one player. A launch claims
  `org.celestina.Fluorita` through `celestina_core::activation`, on a bus
  connection of its own beside MPRIS; a second `fluorita ARCHIVO` plays its
  file in the running window (only the first: there is no queue), a folder
  that is a library source becomes the selected source, and a bare launch
  raises the window ([evidence](../docs/evidence/2026-10-09-shared-activation.md)).
- Delivered as `1.3.5`: `FEEDBACK-4-FLU`. Gallery cards, music rows and the
  filmstrip frames paint the shared plate in its Content family — the accent
  at 7 % under the pointer, 26 % and a sink under the finger — replacing two
  hand-rolled grey plates. See
  [the record](../docs/evidence/2026-09-07-two-families-and-a-path-editor.md).

- Delivered as `1.3.4`: `FEEDBACK-1-FLU`. The edge arrows were clickable at
  zero opacity and the filmstrip's frames lost their pointer while the strip
  was still sliding in; both now act only once at least half visible. The
  metadata panel's four verbs, the detail panel's close and the text tool's
  "Colocar" are the same glyphs the edit toolbar already used (`image`,
  `copy`, `check`, `x`); undo and redo share one capsule with the `undo`/`redo`
  glyphs; the tool and zoom toggles are `checkable` instead of swapping roles;
  the colour swatches gained the suite's hover circle and press sink; the
  frames paint the shared `CelestinaRowHighlight`. The artwork button keeps
  its words because the count is the information. Hand check:
  `VAL-FLU-FEEDBACK`.
- `F7` is delivered at version `1.3.0`, committed as `F7-A`, verified and
  installed in `~/.local`. That single commit carried the whole of `F8-F15`
  with it, which is why the roadmap describes nine sections against one ledger
  unit: the inventory's 61 files are what actually landed.
- Two of those capabilities shipped with no way to reach them — a frame could
  be extracted and a pacing capture could be taken, and nothing in the
  interface called either. Both have had a trigger since `2ff8738`: a button
  in the transport for the frame, `Ctrl+Shift+P` and `Ctrl+Shift+S` for the
  capture.
- The engine no longer carries the unused H.264 encode path that produced
  trailers into a file; the hover preview F14 delivered is a live, silent,
  looping session, and ADR 0009's "no encoder in the closure" is now true of
  the code as well as of the product.

## Active work

No checkpoint is active. `FLU-P2` closed on 2026-10-10
([archived plan](docs/plans/archive/2026-10-10-flu-p2-preview-fixes.md)):
`FLU-P2-A`, the edit window's size and the adoption rule taken from
Selenita, landed as `1.7.1`. `FLU-P1` closed on 2026-10-10
([archived plan](docs/plans/archive/2026-10-10-flu-p1-preview.md)):
`FLU-P1-A` landed as `1.6.0` and `FLU-P1-B`, the trim, as `1.7.0`. `FLU-H1`, the post-audit
hardening, closed on 2026-10-10 with its six units landed
([archived plan](docs/plans/archive/2026-09-26-hardening.md)).

What the products now do beyond playing and browsing is in the
[user contract](README.md); why editing stops where it does is
[ADR 0009](../docs/decisions/0009-editing-without-an-encoder.md); and what each
checkpoint set out to fix is in the [roadmap](ROADMAP.md).

Three things wait on the author rather than on work:

- **The encoder decision.** A video's duration trim is decided (ADR 0009's
  amendment of 2026-10-10: re-encoded by an `ffmpeg` child, never linked).
  Dropping a track, converting a format and exporting a clip still need their
  own decision; each is refused today rather than approximated.
- **A captured judder.** F15 is the instrument; a report from a real session is
  what would open the pacing repair the roadmap has kept shut.
- **Seeing any of it.** The whole of F11-F15 has been exercised by tests and by
  an offscreen smoke, never by a person watching a film.

## Known issues

- **A copy appended while Selenita starts can be lost** (`FLU-P1-A`,
  deferred at review). With no Selenita on the bus, Fluorita appends an
  edited capture to Selenita's history file itself; a Selenita that starts
  at that instant may load the file just before the append and later write
  back its own list without the row. The file stays valid and the picture is
  on disk; only the history row is missing. A fix needs one writer for the
  history file across both processes.
- **An `--edit` that loses the name to a concurrent launch raises that
  launch's library** (`FLU-P1-A`). Between `fluorita --edit` asking whether
  Fluorita runs and claiming the name, another launch may claim it; the
  shared claim then hands this launch's empty argument list on as
  `Activate`, which shows the winner's library window, before the edit is
  offered to it (up to five times). Avoiding the `Activate` needs a claim
  without a hand-off in `celestina_core::activation`.

- **A crash during a trim leaves `ffmpeg` and its hidden file behind**
  (`FLU-P1-B`). A cancel, a close and an orderly exit kill the child and
  remove `.<name>.trim-<pid>-<n>.mp4`; a Fluorita that crashes or is killed
  does not, because tying the child to the parent's death
  (`PR_SET_PDEATHSIG`) needs `unsafe` in a `pre_exec` hook, which Fluorita
  has no justified exception for. The child then runs to its end and its
  hidden file stays beside the original; the original is untouched.
- **The frame shown under a handle and the first frame cut may differ by
  one** (`FLU-P1-B`). The player shows the frame at the handle's time; the
  cut keeps the first frame at or after it (to the millisecond, truncated).
  A handle that falls between two frames can show one and cut from the
  next. `VAL-FLU-TRIM` checks it on real recordings.

## Conditional work, not active debt

- The hover preview (F14), stream selection and playback speed (F11) and
  end-of-item continuation (F12) are delivered, not conditional; what remains
  conditional is a queue or playlist beyond the folder, and a shell MPRIS
  surface, each of which needs its own accepted checkpoint and real product
  need.
- A frame-presentation change requires measured judder; the previously tested
  premature swap report made pacing worse and remains rejected.

## Evidence boundary

The detailed F0-F4 record, backend measurements and earlier fixes are in the
[archived roadmap](docs/history/roadmap-through-2026-08-03.md). On 2026-08-03
the exact canonical release passed app/core/engine/Qt format, Clippy and tests,
including the real-media suite, plus QML lint and an eight-second isolated
smoke. See the suite
[evidence](../docs/evidence/2026-08-03-repository-governance.md). No installed
binary, MIME association or live playback surface was changed.

## Records

- [Implementation roadmap](ROADMAP.md)
- [Author validation](VALIDATION.md)
- [Content activation contract](../docs/contracts/content-activation.md)
- [Registry entry](../docs/projects.toml)
