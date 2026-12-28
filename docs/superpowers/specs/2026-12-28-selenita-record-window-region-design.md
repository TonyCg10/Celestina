# Selenita: record a window or a region — design

Date: 2026-12-28. Approved by the author on 2026-12-28.

## Intent

Recording gets the same three targets as screenshots, on the keyboard:
focused monitor (exists), a window picked with a click, a region drawn with
`slurp`.

## Behaviour

- `selenita --record-window`: niri's window picker; the clicked window is
  recorded alone. Escape ends the launch quietly.
- `selenita --record-region`: `slurp`; the rectangle is recorded. Escape ends
  the launch quietly.
- Every record key stops a recording under way.
- The shell's capture menu gets a row per target (preview variant A, approved
  2026-12-28: <https://claude.ai/artifact/Ad79S7ZkpniQHZh6JEDdbE>). Keys,
  no Shift: `R` focused monitor, `V` choose, `N` window, `A` region.
- Recording bar, pause, discard, sound and history work as today.
- Window video keeps the size the window had at the start; later sizes (resize,
  popups past its edge) are scaled into it with borders.
- A closed window ends the recording and publishes it.
- Region: fixed rectangle, one monitor, everything above it is recorded, no
  frame on screen.

## Approaches

| Target | Way | Trade-off | Choice |
|---|---|---|---|
| Region | monitor stream + GStreamer `videocrop` | no new tool | picked |
| Region | `gpu-screen-recorder -w region` | second recorder: pause, discard, bar again | no |
| Region | patch the portal for region capture | more C | no |
| Window | the portal (`ext-image-copy-capture`) | SEL-6 records that this path cuts the stream on this niri; needs a C patch | no |
| Window | niri's `org.gnome.Mutter.ScreenCast` `RecordWindow` | niri-only interface (Selenita is niri-only), Rust only | picked |

The approved proposal named the portal first and niri's interface as its
fallback. The order is reversed because of the SEL-6 record
(`selenita/docs/plans/active/2026-12-05-sel-6-portal-screencopy.md`,
"Hypothesis"), read after approval.

## Non-goals

Recording frame or overlay, regions across monitors, rotated monitors, a
button in Selenita's window, portal window sharing for other applications.

## Unknowns, checked live by the author

- A window on a hidden workspace: frame rate.
- A minimized window: the picture is expected to freeze.
- A resize mid-recording: GStreamer renegotiation.
