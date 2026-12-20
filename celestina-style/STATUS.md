# CelestinaStyle status

- **Updated:** 2026-12-20
- **Implementation:** the package is data at 1.15.0 (tokens, fonts, icons);
  the Qt/QML module is retired (`QT-RETIRE-1`, 2026-12-20); `STYLE-G7` closed on
  2026-11-25 and its plan is archived (`STYLE-G7-K` delivered by `1e30380a`,
  `STYLE-G7-J` obsolete with the Qt shell); `STYLE-M1` remains planned with
  no execution plan; the standing plan `STYLE-T1` (2026-11-25) adds the
  glyphs the shell's track entries need, starting with `calendar`, `lock`,
  `log-out` and `moon` (`STYLE-ICONS-1`), then `rotate-ccw-clock`,
  `arrow-down-a-z`, `globe` and `calculator` (`STYLE-ICONS-2`), then the filled
  play, pause and skip glyphs of the shell's media controls (`STYLE-ICONS-3`), then `camera`, `crop`, `pipette`,
  `ruler` and `video` for the capture menu (`STYLE-ICONS-4`), then `loader-circle` and `smile` (`STYLE-ICONS-6`),
  then `plane` for the network sheet's airplane mode (`STYLE-ICONS-5`), then
  `usb`, `eject`, `package` and `hourglass` for the storage notices and the
  updates row (`STYLE-ICONS-7`)
- **Author validation:** previous real-session review exists, with focused
  follow-ups pending in [VALIDATION.md](VALIDATION.md)

## Current checkout truth

- `celestina-style` holds `tokens.toml`, `fonts/` (Geist and Geist Mono),
  `icons/` (vendored Lucide and Phosphor shapes), `scripts/gen-tokens.py` and
  the contrast scripts. Rust crates and deploy scripts read them; no
  QML, C++ or CMake remains. The QML-era entries of this file (`STYLE-G7-*`,
  `IDN-2`, `IDN-7`, the 1.x module deliveries) were removed on 2026-12-20; the
  records under `docs/evidence/` keep their bytes.
- `IDN-2` set the suite identity (ADR 0014): window `#101115` at 0.90, card
  white 6.7 %, control plates 13 % / 19 % / 6 %, floating `#1c1e25` at 0.80, a
  hairline per level, no grain, grey content hover, one secondary text tone
  `#bfc5ce`. `DESIGN.md` describes it; the contrast guard composites the real
  stack.
- Some applications still set elapsed times and device values in the mono
  face. ADR 0014 keeps the mono face for code only; moving those labels to the
  sans face with `tnum` is not done.

## Planned implementation debt

- Define and enforce the compatibility/deprecation policy for token names and
  icon filenames (`STYLE-M1`).
- Complete the written font fallback and mono-face contract.

Further controls are demand-driven and are not an open widget backlog.

## Evidence boundary

The S1-S6 migration, component follow-ups and recorded captures through
2026-08-03 are preserved in the
[historical roadmap](docs/history/roadmap-through-2026-08-03.md); dated records
of later work are under [docs/evidence](docs/evidence/README.md). Compositor
and AT results belong only to [VALIDATION.md](VALIDATION.md).

## Records

- [Visual contract](DESIGN.md)
- [Implementation roadmap](ROADMAP.md)
- [Author validation](VALIDATION.md)
- [Registry entry](../docs/projects.toml)
