# Selenita implementation roadmap

- **Status:** active
- **Active implementation checkpoint:** SEL-6
- **Related author validation:** none pending; the author deferred every
  pending row in [VALIDATION.md](VALIDATION.md) on 2026-12-05

## Hypothesis and tangible outcome

A capture tool built on `grim`, `slurp`, niri's IPC and the ScreenCast portal,
in the suite's conventions, can take screenshots and screen recordings out of
the terminal: one window with the capture, the recording and the history.

## Scope

| Unit | Outcome |
|---|---|
| EXT-1-B (`suite`) | Registration, with the skeleton, the icon and the document set |
| SEL-1-A | Screenshots of the screen, a window or a region, with delay, destinations, history and the niri key-binding flags |
| SEL-1-B | Screen recording to MP4 through the portal and GStreamer, with sound and `--stop` |
| SEL-1-C | The keyboard and accessibility pass, and 1.0.0 |
| SEL-2-A | The corner preview after every capture and recording: drag the file out, click to edit in Fluorita, `Adopt` for the edited copy; no main window after a key-binding launch |
| SEL-3-A | The fixes after the author's first live use of the preview: a sharp preview, the screen key binding on the focused monitor, recordings into `Grabaciones`, the `Adopt` rule's folders named by `selenita_core::names` |
| SEL-4-A | The recording bar («Grabando»: dot, time, «Detener», «Descartar»), the discard, `--record-focused` and `--pick-output` as the portal's chooser |
| SEL-4-B | Pausing a recording by segments from the bar («Pausar»/«Reanudar»), the segments joined by `ffmpeg` into one file at the stop |
| SEL-RUST-2 (`suite`) | The Rust build `selenita-rust` beside the Qt one, on `selenita-engine`, with the recording state on `Selenita1` and the shell's capsule; the switch is SEL-RUST-3, on the author's word |
| SEL-RUST-3 (`suite`) | The Rust build becomes the installed `selenita` under `org.celestina.Selenita`; the Qt build is deleted; the shell no longer detects a recording by its window title |
| SEL-7-A (`suite`) | Recording one window (niri's own window cast) or a dragged area of one monitor, and their rows in the shell's capture menu |

## Exclusions

- Editing a capture beyond what Fluorita already does, OCR, and anything in
  the halted shell.
- Recording an area that crosses monitors or lies on a rotated one, and a
  frame on screen around the recorded area.
- For the preview, everything the
  [capture preview design](../docs/superpowers/specs/2026-10-10-capture-preview-design.md)'s
  §1 lists as out of scope.
- For the recording controls, editing the author's niri and portal
  configurations (the author or the coordinator does, after the landing).

## Build order

| Unit | Status | Dependency | Implementation result | Agent evidence |
|---|---|---|---|---|
| SEL-1-A | done | EXT-1-B | capture and history cards, delay, destinations, flags | [screenshots](docs/evidence/2026-10-09-screenshots.md) |
| SEL-1-B | done | SEL-1-A | recording card, portal, pipeline, sound, `--record`, `--stop` | [recording](docs/evidence/2026-10-09-recording.md) |
| SEL-1-C | done | SEL-1-B | keyboard, accessibility, 1.0.0 | [exit](docs/evidence/2026-10-09-exit.md) |
| SEL-2-A | done | SEL-1-C, PRV-1-A | the corner preview, the hand-off to Fluorita, `Adopt` | [preview](docs/evidence/2026-10-10-preview.md) |
| SEL-3-A | done | SEL-2-A | the preview decoded at its shown size, `FocusedOutput` for the screen binding, `Grabaciones`, `FolderPaths` | [preview fixes](docs/evidence/2026-10-10-preview-fixes.md) |
| SEL-4-A | done | SEL-3-A | the recording bar, the discard job, the focused start's pick request, `--pick-output` | [recording bar](docs/evidence/2026-10-10-recording-bar.md) |
| SEL-4-B | done | SEL-4-A | the `Paused` state, segments on one portal session, the `ffmpeg` join and its fallbacks, the bar's pause button | [recording pause](docs/evidence/2026-10-11-recording-pause.md) |
| SEL-5-A | done | SEL-4-B | the status keeps a summary; its account of the checkout moves to the history | [status trim](docs/evidence/2026-11-25-status-trim.md) |
| SEL-6-A | active | SEL-5-A | the portal captures a monitor through wlr-screencopy (patch 0002) | [portal screencopy](docs/evidence/2026-12-05-portal-screencopy.md) |
| SEL-6-B | active | SEL-6-A | every pending validation row closed as deferred | [deferred validations](docs/evidence/2026-12-05-deferred-validations.md) |
| SEL-6-C | active | SEL-6-B | closing the portal's chooser ends the recording launch quietly: no window, no notice | [cancelled chooser](docs/evidence/2026-12-28-cancelled-chooser.md) |

SEL-1 closed on 2026-10-10 at 1.0.2, after the bug units SEL-1-D and SEL-1-E
and the capture portal of SEL-1-F. The build order, exclusions, exit and
ledger are in the
[archived plan](docs/plans/archive/2026-10-09-sel-1-foundation.md).

SEL-2, Selenita's part of the suite's capture preview program `PRV-1`,
closed on 2026-10-10 at 1.1.0 with SEL-2-A. Its build order, exclusions, exit
and ledger are in the
[archived plan](docs/plans/archive/2026-10-10-sel-2-preview.md).

SEL-3, Selenita's part of the suite's preview fixes program `PRV-2`,
corrected what the author found in the first live use of the preview and
closed on 2026-10-10 at 1.1.1 with SEL-3-A. Its build order, exclusions, exit
and ledger are in the
[archived plan](docs/plans/archive/2026-10-10-sel-3-preview-fixes.md).

SEL-4, the recording controls the author approved on 2026-10-10, added
the recording bar, the focused recording without the portal's dialog and
pausing by segments, and closed on 2026-10-11 at 1.3.0 with SEL-4-A and
SEL-4-B. Its build order, exclusions, exit and ledger are in the
[archived plan](docs/plans/archive/2026-10-10-sel-4-recording-controls.md).

SEL-5, opened and closed on 2026-11-25 in one commit, moved the status's
account of the checkout to its history so that a session reads less before
acting. Its ledger is in the
[archived plan](docs/plans/archive/2026-11-25-sel-5-status-trim.md).

## Implementation exit

`scripts/complete-production.sh` succeeds and the installed binary captures
and records with every tool of the scope; for SEL-2, the preview shows after
every capture and recording, and its drag, click and `Adopt` are in with
their tests; for SEL-3, the preview decodes at its shown size, the screen
key binding takes the focused monitor and recordings land in
`Grabaciones`, with their tests; for SEL-4, the recording bar shows while
it records with «Detener» and «Descartar», `--record-focused` records the
focused monitor without the dialog through `--pick-output`, and pausing
by segments joins them, with their tests.

## Closed evidence

- [The skeleton](docs/evidence/2026-10-09-skeleton.md) (EXT-1-B).
- [Screenshots, delay, destinations and the history](docs/evidence/2026-10-09-screenshots.md) (SEL-1-A).
- [Screen recording through the portal and GStreamer](docs/evidence/2026-10-09-recording.md) (SEL-1-B).
- [The keyboard and accessibility pass and the exit at 1.0](docs/evidence/2026-10-09-exit.md) (SEL-1-C; the landing releases 1.0.0).
