# Selenita

Celestina's screen capture and recording tool: one window with the capture,
the recording and the history, in the suite's glass grammar instead of a
terminal command.

## User contract

- Captures the screen, the focused window or a region, after an optional
  delay, to the clipboard and to the pictures folder.
- Records the screen to MP4, with the system sound when asked; from a key
  binding it can record the monitor in focus without asking which.
- While it records, a capsule in the shell, left of the Island, shows the
  time, pauses and resumes the recording (one file in the end), and stops
  it, keeping it or throwing it away.
- Keeps a history of the last captures and recordings, with open, show in
  Siderita and delete, and copy for a capture.
- Shows each new capture and recording in a small preview in the corner of
  the screen, which can be dragged into any program that takes files or
  clicked to edit the file in Fluorita.
- Opens no files: launching it with a path only brings the window forward.

- The keyboard: `1`, `2`, `3` choose the target, Enter captures (or presses
  the focused button), `R`
  starts or stops the recording, Tab walks the controls, Escape returns the
  focus to the window; on a history row, Up/Down, Home/End, Enter (open in
  Fluorita), Delete (move to the trash, after asking) and Menu or Shift+F10
  (the row's context menu, as a right click).
- Every control has a Spanish accessible name for a screen reader.

Selenita is a Rust application on `celestina-app`, installed as `selenita`
since SEL-RUST-3 (the Qt build is deleted). See the
[Rust design](../docs/superpowers/specs/2026-12-14-selenita-rust-design.md),
the
[design](../docs/superpowers/specs/2026-10-09-reading-and-capture-design.md)
and the
[capture preview design](../docs/superpowers/specs/2026-10-10-capture-preview-design.md).

## Key bindings

niri runs the flags; the running Selenita takes the capture, or a new one
starts and takes it without showing its window (the corner preview shows
the result; a failure shows the window with its notice) and ends once the
preview has gone and nothing records. The window's app id and the bus name
are `org.celestina.Selenita`:

```kdl
binds {
    Print { spawn "selenita" "--screenshot" "screen"; }
    Alt+Print { spawn "selenita" "--screenshot" "window"; }
    Ctrl+Print { spawn "selenita" "--screenshot" "region"; }
    Shift+Print { spawn "selenita" "--record"; }
    Ctrl+Shift+Print { spawn "selenita" "--stop"; }
}
```

In the author's `tools` mode, beside `S` (`--screenshot screen`) and `R`
(`--record`), `V` records the focused monitor without the portal's dialog
(SEL-4-A; see "Recording the focused monitor" below):

```kdl
V { spawn "selenita" "--record-focused"; }
```

The screen binding (`--screenshot screen`, here Print; any key the
configuration binds to it, such as `S`) takes only the monitor niri has
focused (`FocusedOutput` over `$NIRI_SOCKET`, then `grim -o <name>`), not
every output. When niri cannot say, it takes the window's own choice
(`"Todas"` or one output) and says so on stderr. Inside the window,
`"Pantalla"` keeps its output chips, `"Todas"` and each output.

`--record-window` asks niri for a click on a window and records it alone:
the other windows never enter the file, a move changes nothing, a resize is
scaled into the first size, and closing or minimizing the window ends the
recording. The
transparent margin an app draws around itself is cut. `--record-region` lets
slurp select an area of one monitor and records that crop of it; an area that
crosses monitors, lies on a rotated one or is under 128 px a side is refused.
Escape cancels either, and any record key stops a recording under way. In the
`tools` mode, `N` and `A`:

```kdl
N { spawn "selenita" "--record-window"; }
A { spawn "selenita" "--record-region"; }
```

On the bus they are `RecordWindow()` and `RecordRegion()`.

`--record` starts a recording (the portal's dialog asks which output) or
stops the one under way; `--stop` only stops, and when no instance answers
on the bus it touches `$XDG_RUNTIME_DIR/selenita/stop`, which the recording
worker watches. The same requests are `Capture(s)`, `ToggleRecording()` and
`StopRecording()` on `org.celestina.Selenita1` (and `RecordFocused()` for
`--record-focused`, which starts or stops like `ToggleRecording()`; `Pause()`,
`Resume()` and `Discard()` drive a recording; the properties `State` and
`Elapsed`, in whole seconds with the pauses left out, say it), served at
`/org/celestina/Selenita` beside the shared activation interface. The same
interface has `Adopt(s key)` (ADR 0012, PRV-1): Fluorita hands back an
edited copy by its `pathkey` key, and a regular `.png` or `.mp4` directly in
the pictures folder's `"Capturas"` or the videos folder's `Grabaciones` joins
the history; anything else is ignored. The rule is
`selenita_core::history::adopted`, the one Fluorita applies too when no
Selenita answers, and both folder names are `selenita_core::names`'s.

## The corner preview

After every capture saved to a file and every finished recording, however
it was started, the result shows in a small glass layer surface at the bottom
right of the focused output, 240 px wide (`spacing.xxl` from the edges):
the picture, or the recording's first frame with its length and the film
glyph. It stays 5 s (the pointer or a drag on it holds it; the five seconds
start again when the pointer leaves) and fades and slides in and out; a new
result replaces it and the × closes it.

- **Drag** it into any program that takes files (a chat, a mail, Siderita):
  it offers the file as `text/uri-list`, as a copy only.
- **Click** it to edit the file in Fluorita's floating editor:
  `org.celestina.Fluorita1.Edit(key)` when Fluorita runs, else
  `fluorita --edit <path>`. `"No se ha podido abrir Fluorita."` says when
  that failed.

It is the app's own layer surface, so it needs no niri window rule, and it
never keeps Selenita running: closing the main window ends Selenita and takes
the preview with it.

A recording's first frame is taken by a `gst-launch-1.0` child (`filesrc !
qtdemux ! decodebin ! videoconvert ! pngenc snapshot=true`, 3 s at most)
into `$XDG_RUNTIME_DIR/selenita/poster-<n>.png` (a private folder; with no
runtime folder there is no poster); its length is read from the MP4's own
movie header.

## The recording capsule

While a recording is under way or paused, however it started (the
window's record button, `R`, `--record`, `--record-focused`, the bus), the
shell draws a capsule in its bar, left of the Island
(`celestina/src/recording/`). Selenita draws nothing of its own for it. The
capsule reads `State` and `Elapsed` from `org.celestina.Selenita1` and sends
`Pause()`, `Resume()`, `StopRecording()` and `Discard()` back; it knows a
recording by nothing else.

- The pulsing dot and the recorded time, which stands still while paused.
  A click on the time raises Selenita.
- Pause, which becomes resume (on the same monitor, without asking again;
  see "Pausing" below).
- Stop and save: the corner preview shows the result.
- Discard: stops and deletes every file (the child is killed rather than
  finished, the hidden segments removed, nothing joins the history and no
  preview shows). It asks two presses within 3 s; the first arms it and the
  bin takes the danger fill.
- While `State` is `stopping` the capsule is only a spinner.

After a key-binding launch the capsule is the only sign while it records; a
discard ends that launch as the preview's end would. While paused the
window's recording line says so beside the held time. The shell's smoke runs
the capsule over a fake Selenita; the window's own phase is `selenita`
(`celestina/scripts/smoke/selenita.sh`).

## Recording the focused monitor

`selenita --record-focused` (`V` above) records the monitor niri has
focused without the portal's output dialog. xdg-desktop-portal-wlr asks
its configured chooser which output to cast (it runs `chooser_cmd`
through `/bin/sh -c` and reads one line, `Monitor: <name>` or the bare
name), so Selenita is that chooser:

```ini
[screencast]
chooser_cmd=/home/toni/.local/bin/selenita --pick-output
```

(the line goes in the backend's configuration,
`~/.config/xdg-desktop-portal-wlr/config`, beside the `chooser_type`
already there; the backend reads it when it starts:
`systemctl --user restart xdg-desktop-portal-wlr.service`).

- A focused start asks niri for the focused output (`FocusedOutput`, as
  the screen key binding does) and writes a one-shot request,
  `$XDG_RUNTIME_DIR/selenita/pick-output` (a private `0700` folder, the
  file `0600`, written atomically: `output=<name>` and `written=<ms since
  the epoch>`), then asks the portal as before.
- `selenita --pick-output` claims no bus name. A request at most 30 s old is
  consumed (renamed away, then removed) and answered with `Monitor: <name>`,
  status 0, with no window. With no request, or a stale or broken one
  (removed), it opens the chooser window below.
- A plain start (`R`, the record button, `--record`) writes no request and removes
  any left over before and after the portal is asked, so it always shows
  the dialog. When niri cannot name the focused output, a focused start
  goes on without a request (the dialog asks) and says so on stderr.

With another command as `chooser_cmd`, `--record-focused` shows that
chooser's dialog like `--record`.

## Sharing a screen

Any other ScreenCast request (a browser sharing the screen, a plain
recording) opens Selenita's chooser: a floating window that asks which
monitor to share, with the monitors laid out as they sit on the desk, each
with a picture of it, its model and its connector. Arrows choose a monitor by
position, `Esc` cancels, and the focus starts on `Cancelar`.

- Nothing is preselected, and it asks with a single monitor too.
- It prints `Monitor: <name>` only after the person chose a monitor, pressed
  `Compartir` and niri still lists that monitor. Cancel, `Esc`, a closed
  window, a niri or window error or no outputs print nothing and exit 1,
  which the backend answers as cancelled. The backend sets the chooser no
  time limit and, with `chooser_type=simple`, tries no other chooser.
- The pictures are taken with `grim` before the window maps, into
  `$XDG_RUNTIME_DIR/selenita/choose-<pid>/` (`0700`), removed before the
  process ends. A monitor whose picture fails shows a glyph and can still be
  chosen.

## Recording

The recording goes through the ScreenCast portal
(`org.freedesktop.portal.ScreenCast`, one monitor, the pointer embedded), so
the person consents and chooses the output in the portal's own dialog each
time, and through `gst-launch-1.0 -e` as a child: `pipewiresrc` on the
portal's node, `vah264enc` when a render node and the element exist (else
`x264enc`), both at a constant quality (CQP 20/22, CRF 21; a screen is
text, and a bitrate budget smears it) with a keyframe a second, `mp4mux`,
and with `"Con sonido del sistema"` a second `pipewiresrc` on the default
sink's monitor, mixed over a silent live `audiotestsrc` in an `audiomixer`
(so the branch always flows and the stop finishes even when the monitor is
silent or absent) and encoded with `avenc_aac`. The stop sends SIGINT,
which `-e` turns into an EOS so the muxer writes its index; the file is
then published as `<stem> 2026-10-09 14.32.05.mp4` (the stem is the
recording card's product copy) in the videos folder's `Grabaciones`
(`XDG_VIDEOS_DIR` or `user-dirs.dirs`, then `Grabaciones` inside it, made
when needed; `selenita_core::names::RECORDINGS_FOLDER`), numbered on a collision, and joins the history. The window
stays on screen for a capture and a recording alike: Selenita may be what
is being captured. The muxer is probed at start with
`gst-inspect-1.0 --exists mp4mux`; when it is missing the card says so, the
button is disabled and the notice names the package.

### Pausing (SEL-4-B)

`gst-launch-1.0` cannot be paused, so a recording is written in segments:
pausing stops the child as a stop does (SIGINT, EOS, the muxer's index)
and keeps its hidden segment (`.selenita-<pid>-<n>-part1.mp4`, then
`-part2`… beside the hidden file) while the portal's session stays open;
resuming asks that session for a fresh PipeWire remote
(`OpenPipeWireRemote`; no `SelectSources`, no `Start`, no chooser) and
starts a new child on the same node, with the same sound choice, into the
next segment. Each segment is written unbuffered (`filesink
buffer-mode=2`), and a pause or a stop always asks the child to finish
first; a child that has not reached its EOS within a second with its file
still empty never received a buffer (a pause or a stop right after a
resume): it is killed and its segment dropped, and the recording pauses
(or stops) with what it had; a segment
whose child fails at the pause is dropped too and the recording stays
paused with the earlier ones, with a notice. The stop says `stopping` at
once (the capsule shows its spinner, the window's line reads `"Terminando el archivo…"` and its
clock stops) while it finishes the last segment and joins: it publishes a
single segment as before and joins two or more losslessly with an
`ffmpeg` child, `ffmpeg -hide_banner -nostdin -y -f concat -safe 0 -i
<list> -c copy <hidden file>` (no `+faststart`: the published file is
played and sent whole, as the single-segment file `mp4mux` writes, and
moving the index would rewrite the file a second time), within 60 s and
10 s more per GiB of segments, 5 min at most
(`selenita_core::segments::join_deadline`), the concat list written privately in
`$XDG_RUNTIME_DIR/selenita/join-<tag>.txt` (each path single-quoted, a
quote as `'\''`) and removed after: one file, one history row, one
preview (`selenita_core::segments` owns the names, the list and the
argv). The time shown is the recorded time; the pauses are not in the
file. When the join, or the joined file's publish, fails (or there is no
runtime folder for the list) nothing recorded is lost: each segment is
published on its own as `<name> (1).mp4`, `(2)`… and the notice says so;
a file that cannot be published at all is never removed, it stays in
`Grabaciones` under its hidden name and the notice names it. A
A discard asked while the stop finishes or joins is honoured as soon
as that step returns (nothing is published), and a second press of the
stop (`R`, a toggle) asked while it ran never starts another recording. When a resume cannot
reopen the session, or the segment after a resume fails (its child dies,
its node sends nothing), what was recorded before is published and the
notice says that too. `selenita --stop`, `StopRecording()` and the
window's close act on a paused recording as on a running one; once the
window has quit, every entry published (the quit's own, a child that
ended in that turn, a join that finished after the close) is written to
the history file directly. The bus name is released as soon as the window
has closed, so a new `selenita` meanwhile starts a fresh instance.
Quitting waits up to `QUIT_DEADLINE`: the
last segment's finish (10 s), the longest join (5 min) and 15 s for the
publish and the history, 5 min 25 s at most, only as long as the work
takes.

## Runtime dependencies

| Dependency | Used for | From |
|---|---|---|
| niri | the focused window and the outputs over `$NIRI_SOCKET`; a tiled window's picture through `niri msg action screenshot-window` (niri also copies it to the clipboard) | SEL-1-A |
| `grim` | taking the screen or a region | SEL-1-A |
| `slurp` | choosing a region, in the theme's accent | SEL-1-A |
| `wl-clipboard` (`wl-copy`) | copying the capture | SEL-1-A |
| Fluorita, Siderita | `"Abrir en Fluorita"` and `"Mostrar en Siderita"` (`org.freedesktop.FileManager1`) | SEL-1-A |
| `xdg-desktop-portal` with a ScreenCast backend (`wlr` under niri, the suite's build: see below) | the recording's monitor and PipeWire node | SEL-1-B, SEL-1-F |
| GStreamer (`gst-launch-1.0`, `gst-inspect-1.0`) with `gst-plugin-pipewire` (`pipewiresrc`) | running the recording pipeline | SEL-1-B |
| GStreamer's `qtdemux` and `pngenc` (`gst-plugins-good`) and an H.264 decoder (`gst-libav` or `gst-plugin-va`) | a recording's first frame for the preview; without them the preview shows the film glyph | SEL-2-A |
| Fluorita with `org.celestina.Fluorita1` (FLU-P1-A) | the preview's click: the floating editor | SEL-2-A |
| `gst-plugins-good` (`mp4mux`) | muxing the recording; probed at start, said in the card and the notice when missing | SEL-1-B |
| `gst-plugins-ugly` (`x264enc`), `gst-plugin-va` (`vah264enc`, optional), `gst-libav` (`avenc_aac`) | encoding the picture and the sound | SEL-1-B |
| `ffmpeg` (installed with libmpv) | joining a paused recording's segments (`-f concat -c copy`); without it the segments are published one by one | SEL-4-B |

A missing tool is said in the window's notice. None is used under
`SELENITA_FAKE=1`; `SELENITA_TOOLS_DIR` makes the real backend run stubs
named `grim`, `slurp`, `wl-copy`, `niri`, `gst-launch-1.0` and
`gst-inspect-1.0` from that folder instead (the test seam). `XDG_PICTURES_DIR`
and `XDG_VIDEOS_DIR` in the environment override the folders
`user-dirs.dirs` names.

## The capture portal

Under niri the ScreenCast portal's backend is xdg-desktop-portal-wlr. No
release records reliably there, so the suite builds its own: upstream at a
pinned commit plus the patches in
[`packaging/xdg-desktop-portal-wlr/`](packaging/xdg-desktop-portal-wlr/README.md).

```sh
sh selenita/scripts/build-portal.sh --install-override
```

It installs `~/.local/libexec/xdg-desktop-portal-wlr` (the previous one kept
as `.prev`), writes the systemd user drop-in that points
`xdg-desktop-portal-wlr.service` at it and restarts the service. The
distribution's package stays installed and untouched. The portal routing
(`~/.config/xdg-desktop-portal/niri-portals.conf`, `ScreenCast=wlr`) and the
backend's own configuration (the output chooser, `max_fps`) are the
session's, not this script's. Rollback: delete the drop-in and restart the
service, or copy `.prev` back.

## Architecture

| Area | Responsibility |
|---|---|
| `../celestina-rs/crates/selenita-core` | Targets, file names, history and the `Adopt` rule, niri client, tool argv and the deadline runner, the recording pipeline, its state machine and the stop file, the focused recording's pick request (`pick`), a paused recording's segment names, concat list and join argv (`segments`), the poster's argv, a PNG's size and an MP4's length; no toolkit |
| `../celestina-rs/crates/selenita-engine` | The capture worker and its backends (real and fake), the recording worker with the discard, the focused start, pausing and the join, its recorders, the ScreenCast portal client, the portal's output chooser (`picker`), the preview's hand-off to Fluorita, the key-binding flags; no toolkit |
| `src/app.rs`, `args.rs` | The one `App` value on `celestina-app`: the window, the single instance and hand-off, the launch a key binding asks for |
| `src/capture/`, `record/`, `history/` | The capture line, the recording line and the history card: state, reactions to keys and clicks, and their views |
| `src/preview/` | The corner preview: its state and five seconds' clock, and its layer view |
| `src/bus/` | `org.celestina.Selenita1`: the methods, and `State` and `Elapsed` with their change signals |
| `src/copy.rs`, `round.rs` | The product copy (Spanish), and the round buttons of the tool card |
| `../celestina/src/recording/` | The shell's recording capsule over `State` and `Elapsed` |
| `../celestina-style` | Canonical visual tokens, controls and assets, linked |
| `org.celestina.Selenita.desktop` | Desktop discovery |

## Build and use

Selenita needs Rust only. It builds on the shell's target
(`celestina/target`), as Hematita does. The canonical production workflow is:

```sh
scripts/build-production.sh
scripts/verify-production.sh
scripts/status-production.sh
scripts/complete-production.sh # canonical agent completion; updates ~/.local
```

After completion, launch `selenita` or use the desktop entry.

## Project documents

- [Current status](STATUS.md)
- [Implementation roadmap](ROADMAP.md)
- [Author validation](VALIDATION.md)
- [Local agent delta](AGENTS.md)
