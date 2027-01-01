# FLU-GLASS-1 — liquid glass for the viewer's controls

Size: small, 2 chunks, one session. Approved preview (variant A, 2026-12-31):
`CODIGO/docs/planes/2026-12-31-fluorita-vidrio/index.html`, outside this
repository.

## Decisions

- The photo or film is inside the window, so the compositor cannot blur it.
  The UI tree blurs it itself, as a `frosted` box does: `View::liquid()`.
- Recipe: Gaussian sigma 2 logical px; a per-pixel knee from
  `material.liquid.brightness` (0.78 on dark) and `material.knee.ceiling`
  (0.42 on white), drawn with two blend passes inside the blur layer; capsule
  shadow; rim; ink on text and glyphs.
- No saturation (femtovg has no colour filter), no refraction.
- Where no layer can be made (inside a dialog's own blur), the box keeps
  today's `mediaScrim`.
- Arrows, top capsules, filmstrip and transport change. The seek time bubble
  stays `mediaScrim`.
- Siderita's quick look shares the transport and changes with it: one owner,
  no flag.

## Chunks

| Chunk | What | Files | Model, effort | Why |
|---|---|---|---|---|
| 1 | Painter: `liquid_glass`, knee | `celestina-paint` | Sonnet, medium | small, pure math plus GL calls |
| 2 | `View::liquid`, media controls, docs | `celestina-ui`, `celestina-media`, `DESIGN.md`, ledger | Sonnet, medium | wiring over chunk 1 |

Final review: a different model, high.

## Checks

`cargo test -p celestina-paint|celestina-ui|celestina-media <filter>` per
chunk; then `cargo fmt` and `python3 scripts/session-checks.py` once. No smoke.
