# Selenita status

- **Updated:** 2026-12-15
- **Implementation:** no checkpoint is active. The Rust build (SEL-RUST-1 to
  SEL-RUST-3) is the installed `selenita`; the Qt build, with SEL-1 to SEL-4
  behind it, is deleted. The record of those units, behaviour by behaviour, is
  in [the status history](docs/history/status-through-2026-11-25.md)
- **Author validation:** the author passed `VAL-SEL-RUST-1` to `VAL-SEL-RUST-5`
  on 2026-12-15, on the Rust build beside the Qt one. `VAL-SEL-RUST-3-SWITCH`
  (the installed `selenita` under the bus name `org.celestina.Selenita` running
  the Rust build, the capsule following it) is pending, in
  [VALIDATION.md](VALIDATION.md). The rows of the Qt build (`VAL-SEL-BAR`,
  `VAL-SEL-PREVIEW`, `VAL-SEL-FIXES`, `VAL-SEL-SHOT`, `VAL-SEL-REC`) are
  superseded by the Rust rows; they stay in VALIDATION.md as history. The
  1.0.1 recording that took nothing was the portal backend, which SEL-1-F
  replaced with the suite's build (see the
  [capture portal evidence](docs/evidence/2026-10-10-capture-portal.md))

## Current checkout truth

- Version 1.3.1 in the checkout; the Rust build is the installed one from
  SEL-RUST-3. Selenita takes screenshots (every output
  or one, the focused window or a region, after an optional delay) and
  records one monitor, with the system's sound when asked, through the
  ScreenCast portal; it keeps the last 100 captures and recordings, shows
  a corner preview after each, pauses and resumes a recording from the
  shell's capsule, and answers niri key bindings and the suite's activation.
  [The README](README.md) describes all of it. SEL-7-A adds recording one
  window (cast by niri itself, its transparent margin cut) and a dragged area
  of one monitor; the author ran both from the debug build on 2026-12-28.
  The full account of the
  Qt build's checkout, written when SEL-4 closed, is in
  [the status history](docs/history/status-through-2026-11-25.md).

## Known issues

- Recording depends on the ScreenCast backend. The distribution's
  xdg-desktop-portal-wlr 0.8.4 gives one frame per session under niri, and
  upstream's master loses whole recordings to a frameless buffer stamped
  with time 0 (GStreamer's `pipewiresrc` then waits for ever). The suite's
  build (`scripts/build-portal.sh --install-override`) carries the fix; on
  any other backend a recording that receives nothing fails after
  `SIGNAL_DEADLINE` (8 s) with `"El portal no ha enviado ninguna imagen"`.
  A live failure still wants the child's log:
  `GST_DEBUG=3 GST_DEBUG_FILE=/tmp/selenita-gst.log selenita` from a
  terminal. A wrapper in `SELENITA_TOOLS_DIR` must `exec` the launcher, or
  it hands the child `/dev/null` on fd 0 and loses the portal's remote.
- One frame near the start of a recording can be a partial render (only
  what changed since another buffer's frame): niri's screencopy keeps one
  damage tracker for every client buffer. The portal build already copies
  each buffer whole on its first use; the rest is the compositor's.
- A portal request that times out or is cancelled at quit leaves its
  `selenita-portal` helper thread parked on the signal iterator (zbus's
  blocking iterator has no deadline) together with its connection until the
  process ends; a bounded wait needs the async API and two more
  dependencies, so it stays recorded here.
- Quitting while a recording is being finished can take, in the worst
  case, the muxer's `STOP_DEADLINE` (10 s), the longest join
  (`segments::JOIN_MAX`, 5 min, for 24 GiB of segments) and 15 s for the
  publish: `QUIT_DEADLINE`, 5 min 25 s. A quit past that ends the process
  with the segments still hidden in `Grabaciones`; a join past its own
  deadline is killed and the segments published one by one.
- A child killed after `EOS_GRACE` with an empty file is judged by the
  file alone: with `filesink` unbuffered, an empty file after a second
  of EOS means no encoded frame reached the muxer.
- A pause and a resume each take a child's finish (the muxer's index) and
  start: the capsule keeps the earlier state until the
  segment is finished, and a few
  frames at each join may differ from what was on screen at the click.
  The join copies the streams; segments from one pipeline share their
  codecs, so `ffmpeg` needs no re-encoding (proved on real files in
  `selenita-core`'s tests, not on a real recording).
- A quit that arrives between two of the portal's calls (`CreateSession`,
  `SelectSources`, `Start`) finds no pending request to close; the next call
  goes out and the worker only notices the quit when it returns.
- The recording worker checks the child first on each tick: when the child
  has just exited on its own, a toggle, stop, pause or resume received in
  that same tick is dropped (it asked for what has just happened); a
  discard in that tick wins (nothing is published, SEL-4-B), and a quit
  still ends the worker.
- The history file is written from two places at quit: the recording worker
  loads, appends and saves it directly while the capture worker still holds
  its own copy; whichever saves last wins, so an entry can be lost in that
  window. (The empty history of 2026-10-10 was not this: every file it
  listed had been moved to the trash, and a trash keeps the other lines,
  as `trashing_one_entry_keeps_the_others_lines_in_the_file` shows.)
  SEL-4-B sends every entry published after the quit to the file this
  way too, so the window is the same; its fix (one owner of the file at
  quit) is deferred by the SEL-4-B review (round 2).
- Once the main window has closed, `org.celestina.Selenita` is released
  at once (`activation::release`, before `record::quit` waits up to
  `QUIT_DEADLINE`), so a launch while the old process still finishes a
  recording starts a fresh instance; the old one serves nothing more.
- A `--screenshot` or `--record` launch that races an instance still
  starting finds the name taken, only raises it, and its request is lost.
- `--record-focused` depends on the portal's chooser being
  `selenita --pick-output` (`chooser_cmd`, which the coordinator set to
  `/home/toni/.local/bin/selenita --pick-output` in the author's
  configuration on 2026-10-11); with any other chooser it shows the
  dialog like `--record`, and its request is removed once the portal has
  answered. Without a request, `selenita --pick-output` asks in its own
  window; it has not been seen on screen or run by the portal. A screencast
  another program
  starts within the instant between a focused start's request and the
  portal's question would take the request instead.
- The suite's `scripts/activation_contract.py` describes
  `org.celestina.Selenita1`'s methods in prose and names `RecordFocused`
  since 87067c0a (the allowlisted interface is unchanged).
- The last recording's poster stays in `runtime_dir/selenita` until the
  next preview replaces it or the session ends (the runtime folder is
  cleared at logout); a poster left by an earlier process is not removed
  by the next one.
- The hand-off's `Edit` call waits up to `activation::HAND_OFF_TIMEOUT` for
  Fluorita's reply. A Fluorita that opens the file but answers later than
  that makes the preview say `"No se ha podido abrir Fluorita."` although
  the editor is on screen.
- Fluorita's side of `Adopt` without a running Selenita writes the history
  itself (FLU-P1-A). Since SEL-3-A both folder names are
  `selenita_core::names`'s (`CAPTURES_FOLDER`, `RECORDINGS_FOLDER`) and
  `FolderPaths::inside` applies them; Fluorita adopts that constructor
  since FLU-P2-A (6f5d65af, Fluorita 1.7.1).
- Recordings made before SEL-3-A stay in the videos folder's `Recordings`;
  `Adopt` no longer takes a file from there and the history keeps the rows
  it already had until their files move. Moving them is the coordinator's
  step after landing; the moved files' rows then drop out at the next start
  (a row whose file is gone is pruned) and can come back through `Adopt`.

## Blockers

None recorded.
- `--open-capture <path>` shows a PNG of the captures folder, lists it in the history and previews captures
  too tall for the shared decoder (BER-31, for Berilo's full-page capture). Not seen on screen.
