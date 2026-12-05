# STYLE-T1 — Icons for the shell's standing tracks

- **Opened:** 2026-11-25
- **Plan ID:** shell-track-icons
- **Status:** active
- **Standing:** yes. The shell's standing tracks (`CEL-TRACKS`) need new icons
  now and then; each batch is one unit here, and the plan is not archived
  while the author keeps the tracks
- **Authorization:** on 2026-11-25 the author approved the preview of the
  session menu, the icon tabs and the per-app mute button, which need four
  new glyphs, and the order that lands them first; on 2026-11-28 the author
  widened the plan by one row, `STYLE-CORNER-1`, for a named exception in the
  design contract that the shell's corner of minimized windows needs; on
  2026-11-29 the author widened it by one more row, `STYLE-SHELF-1`, which
  rewrites that exception for the shelf of minimized windows; on 2026-11-30
  the author approved the Now Bar preview and design, whose media controls need
  four filled glyphs (`STYLE-ICONS-3`); on 2026-12-01 the author chose variant A
  of the capture menu preview, whose piece and rows need five glyphs
  (`STYLE-ICONS-4`); on 2026-12-01 too, the author chose
  variant B of the network and Bluetooth preview, whose airplane mode needs one
  glyph (`STYLE-ICONS-5`); on 2026-12-04 the author approved the third wave
  design, whose storage notices and updates row need four glyphs
  (`STYLE-ICONS-7`)
- **Scope:** celestina-style
- **Implementation checkpoint:** STYLE-T1
- **Author-validation checkpoint:** none (the shell's entries carry the live rows)

## Hypothesis

The shell's track entries draw semantic icons from this catalogue. Adding the
glyphs they need here, as vendored Lucide like the rest, keeps one source of
icons for the whole suite.

## Tangible outcome

Each batch's glyphs in `icons/`, registered in `CMakeLists.txt`, `icons.qrc`
and `CelestinaIcons.qml`, and named in `tests/tst_iconcatalog.qml`.

## Scope

- `STYLE-ICONS-1`: `calendar`, `lock`, `log-out` and `moon` from Lucide
  1.27.0, with the catalogue's colour and stroke recipe (`#fff`, 2.5).
- `STYLE-ICONS-3`: filled `media-play`, `media-pause`, `media-skip-back` and
  `media-skip-forward`, local copies of the four vendored outline glyphs with
  `fill="#fff"`.
- `STYLE-ICONS-4`: `camera`, `crop`, `pipette`, `ruler` and `video` from Lucide,
  with the catalogue's colour and stroke recipe (`#fff`, 2.5).
- `STYLE-ICONS-5`: `plane` from Lucide, with the catalogue's colour and stroke
  recipe (`#fff`, 2.5).
- `STYLE-ICONS-7`: `usb`, `package` and `hourglass` from Lucide, with the
  catalogue's colour and stroke recipe (`#fff`, 2.5); `eject`, the notices
  preview's own drawing in the same recipe, kept out of the sync script.
- `STYLE-CORNER-1`: the named exception of `DESIGN.md` for the shell's
  corner of minimized windows (blur-only glass, no tint). It changes no code,
  token or glyph.
- `STYLE-SHELF-1`: the named exception of `DESIGN.md` rewritten for the band
  of the shell's shelf of minimized windows. It changes no code, token or
  glyph.
- Later rows: one per batch of glyphs a track entry needs.

## Exclusions

- Any change to existing glyphs, tokens or controls.

## Build order

1. `STYLE-ICONS-1`.
2. Later rows as the tracks need them.

## Implementation exit

Standing: each row closes on its own landing; the plan is archived when the
author ends the tracks.

## Change and commit ledger

| Unit | Commit prefix | Status | Files / areas | Diffstat | Intended change | Automated evidence | Author validation |
|---|---|---|---|---|---|---|---|
| STYLE-ICONS-1 | `celestina-style:` | done | [inventory](../../inventories/2026-11-25-shell-track-icons/STYLE-ICONS-1.numstat.tsv) | 15 files, +231/-8 | Add the calendar, lock, log-out and moon glyphs for the shell's session menu and Island tabs | [evidence](../../evidence/2026-11-25-shell-track-icons.md) | None |
| STYLE-ICONS-2 | `celestina-style:` | done | [inventory](../../inventories/2026-11-25-shell-track-icons/STYLE-ICONS-2.numstat.tsv) | 14 files, +183/-4 | Add the rotate-ccw-clock, arrow-down-a-z, globe and calculator glyphs for the shell's launcher tabs and calculator | [evidence](../../evidence/2026-11-26-launcher-icons.md) | None |
| STYLE-CORNER-1 | `celestina-style:` | done | [inventory](../../inventories/2026-11-25-shell-track-icons/STYLE-CORNER-1.numstat.tsv) | 4 files, +82/-2 | Add the named exception of the design contract for the shell's corner of minimized windows: blur-only glass with no tint, for that surface alone (approved by the author on 2026-11-28) | [evidence](../../evidence/2026-11-28-corner-glass-exception.md) | None |
| STYLE-SHELF-1 | `celestina-style:` | done | [inventory](../../inventories/2026-11-25-shell-track-icons/STYLE-SHELF-1.numstat.tsv) | 4 files, +87/-15 | Update the named exception of the design contract from the corner of minimized windows to the band of the shelf: blur-only glass with no tint, for that surface alone (approved by the author on 2026-11-29) | [evidence](../../evidence/2026-11-29-shelf-glass-exception.md) | None |
| STYLE-ICONS-3 | `celestina-style:` | done | [inventory](../../inventories/2026-11-25-shell-track-icons/STYLE-ICONS-3.numstat.tsv) | 14 files, +170/-7 | Add the filled play, pause and skip glyphs for the shell's media controls | [evidence](../../evidence/2026-11-30-media-fill-icons.md) | None |
| STYLE-ICONS-4 | `celestina-style:` | done | [inventory](../../inventories/2026-11-25-shell-track-icons/STYLE-ICONS-4.numstat.tsv) | 15 files, +191/-5 | Add the camera, crop, pipette, ruler and video glyphs for the shell's capture menu | [evidence](../../evidence/2026-12-01-capture-icons.md) | None |
| STYLE-ICONS-6 | `celestina-style:` | done | [inventory](../../inventories/2026-11-25-shell-track-icons/STYLE-ICONS-6.numstat.tsv) | 12 files, +125/-5 | Add the loader-circle and smile glyphs for the launcher's file search and emoji mode | [evidence](../../evidence/2026-12-01-launcher-search-icons.md) | None |
| STYLE-ICONS-5 | `celestina-style:` | done | [inventory](../../inventories/2026-11-25-shell-track-icons/STYLE-ICONS-5.numstat.tsv) | 11 files, +104/-5 | Add the plane glyph for the airplane mode of the shell's network sheet | [evidence](../../evidence/2026-12-01-plane-icon.md) | None |
| STYLE-ICONS-7 | `celestina-style:` | done | [inventory](../../inventories/2026-11-25-shell-track-icons/STYLE-ICONS-7.numstat.tsv) | 14 files, +179/-8 | Add the usb, eject, package and hourglass glyphs for the shell's storage notices and the updates row | [evidence](../../evidence/2026-12-04-storage-updates-icons.md) | None |

This plan records intent; it grants no authority.
