# Fluorita — local contract

This file inherits the root [`AGENTS.md`](../AGENTS.md) in full. It only adds
Fluorita constraints; it cannot relax the root or grant authority.

## Required context

- [README.md](README.md), [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md), and
  [VALIDATION.md](VALIDATION.md)
- [Content activation](../docs/contracts/content-activation.md)
- [Production artifacts](../docs/contracts/production-artifacts.md)
- [Architecture](../docs/standards/architecture.md)
- [Verification](../docs/standards/verification.md)
- [Visual design](../celestina-style/DESIGN.md) for visual changes

## Local boundary

- `fluorita-core` owns media identity/type, catalogue/projections,
  capabilities, generations, and confirmed state; it contains no Qt or decode.
- `fluorita-engine` owns scan, watch, metadata, persistence, artwork, trailers,
  and playback behind bounded contracts.
- The window is Rust on `celestina-app` with no Qt, QML or C++: `src/` is the
  application and `edit/` (`fluorita-edit`, its own package under the
  crate-size cap) the image editor. It renders video with `celestina-video` on
  a client handle of the engine's core, thumbnails images with
  `celestina-image` and rasterises edits over `celestina-paint`.
- `fluorita-qt` (`celestina-rs/crates/fluorita-qt`) is the C++/Qt Quick render
  seam of Siderita's Qt build, which still embeds Fluorita; no Fluorita code
  uses it. Siderita owns its own adapter/modal and duplicates no core/engine
  rules.
- Gallery and Music project configured local roots; they are not file managers
  and do not authorize scanning the whole system.

## Resources, lifecycle, and security

- A freedesktop thumbnail is static PNG. A trailer is live, bounded,
  cancellable, and never published as a standard thumbnail.
- Navigation does not initialize the playback backend. Playback begins only on
  explicit request and its session closes deterministically. Images are
  thumbnailed by `celestina-image`, never the media backend; the static
  video/audio poster pass runs in the background after a scan settles and when
  new items arrive, bounded and cancellable — the author's decision of
  2026-10-07.
- Scan, metadata, extraction, and playback never block the GUI thread. Every job
  validates generation and identity before publishing; discard stale responses.
- Treat names, tags, dimensions, duration, and content as hostile. Byte, pixel,
  time, depth, and count limits precede allocation or decode.
- Removing a catalogue item never deletes its source file. Requested state is
  not presented as confirmed until the engine reports it.

## Two surfaces

- In Siderita, Space on image/video/audio opens minimal Fluorita; double-click
  or Enter opens the full app on that item.
- The embedded surface exposes only content, honest state, and supported
  transport. Gallery, Music, sources, and settings belong to standalone.
- The modal blocks the folder, contains/restores focus, and closes/cancels its
  session on exit. Normal navigation consumes static artwork only.

## Local verification

- `fluorita/scripts/build-production.sh`
- `fluorita/scripts/verify-production.sh`
- `fluorita/scripts/status-production.sh`

Verification uses the canonical release artifact without replacing the
installed binary or registering MIME. Closing a bug or milestone runs
`fluorita/scripts/complete-production.sh`; when a shared Fluorita crate changes,
it also runs `siderita/scripts/complete-production.sh` so both installed
consumers carry the verified bytes. A docs-only change or audit does not deploy.
Report any effective handler change. Playback, frame pacing, tearing, focus,
and real visual perception belong in `VALIDATION.md`. Review ownership, thread
affinity, libmpv/render lifecycle and both engine consumers. The fast checks
are `python3 scripts/session-checks.py fluorita` (the whole workspace: window
and `edit`).
