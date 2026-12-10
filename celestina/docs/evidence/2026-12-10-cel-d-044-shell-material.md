# Evidence: CEL-D-044, the shell's material

- **Date:** 2026-12-10
- **Scope:** `CEL-D-044`, the identity plan's `IDN-4`
  (`docs/superpowers/plans/2026-12-06-suite-identity.md`), stacked on `IDN-2`
  (`unit/suite/IDN-2` at `528b0ad8`). Paths: `crates/celestina-paint/src/`,
  `crates/celestina-ui/src/`, the bar pieces, rows, Island, banners, keymap
  and launcher under `src/`.
- **Environment:** `celestina/rust-toolchain.toml`, cargo with 3 jobs; nested
  niri through `scripts/dev-session.sh --own-bus` on the second monitor at
  1920 × 1080, with private `XDG_CONFIG_HOME` and `XDG_STATE_HOME`, every
  duty off but the wallpaper, niri's soft blur.
- **Artifact:** a dev build of `celestina` from the session worktree; not a
  production artifact.

## What changed

- **Roles.** `celestina-paint` gains `PieceHover`, `PiecePressed`,
  `RowHover`, `RowPressed` (the scheme's `piece_hover`, `piece_pressed`,
  `content_hover`, `pressed_wash`) and `HairlineCard`, `HairlineControl`,
  `HairlineControlHover`, `HairlineFloating`. `Role::ALL` grows from 33 to 41.
  `TextLo` and `TextFaint` read the scheme's `text_muted_floating`. All three
  secondary tones are `#bfc5ce`, so the shell needs no separate floating text
  tone.
- **`Plate`.** `celestina-ui` has `Plate { Control, Piece, Row }`, set with
  `.plate(...)` and carried to `box_fill` and `box_wash` in `highlight.rs`.
  The plate picks the hover and press roles. A press drops a control below
  rest (6 %) and raises a piece (22 %) or a row (10 %) above its hover. On a
  row, a `ControlFill` rest fill is the row's selection. It stays under the
  pointer, with the row's wash drawn on top. The plate that was a struct is
  now `HeldPlate`. Every bar piece is `Plate::Piece`. Every list or menu row,
  and the whole notification box, is `Plate::Row`. A piece held open on its
  sheet takes `PiecePressed`, and a tray row held open takes `RowPressed`.
- **Hairlines.** `box_hairline` in `highlight.rs` is the one rule. It follows
  the plate a box is drawn with: `ControlFill` gets `HairlineControl`,
  `ControlHover` gets `HairlineControlHover` and `Card` gets `HairlineCard`.
  Only an interactive box is a control, so a track, a meter or a scroll thumb
  painted with a control fill gets no hairline. A pressed control, a piece, a
  row, any other fill and a box with its own stroke get none. The shelf's
  notch near the pointer takes `PiecePressed`, so it stays brighter than the
  notch at rest after `IDN-2` lowered `ControlPressed` to 6 %. `Painter::haze` strokes `HairlineFloating` 1 px inside the
  rounded rect, with or without the compositor's blur. The keymap's own fading
  edge is gone.
- **No grain.** The unit removes the grain layer, its texture upload,
  `GrainError`, `ImageKind::Tile`, `fill_image_path`, the PNG include and
  `Theme::grain_alpha`.
- **Shadows (the author's choice of 2026-12-10, "only where it is paint").**
  One recipe, `celestina-paint`'s `Shadow`, `Caster` and `Painter::shadow`,
  draws one blurred layer bounded to the casters. The keymap now uses it in
  place of its own copy. The capsule shadow (tokens `shadow.capsule*`: 10,
  28, black 30 %) falls under the bar's capsules, the compact Island and the
  notification banners. The floating shadow (`shadow.floating*`: 24, 60,
  black 45 %) falls under the launcher card. The shadow is erased under all
  glass on the surface, the Island's joined paths included. Capsule menus,
  Island pages, the OSD and the overview cast none.

## Procedure

```sh
cd celestina
cargo test -j 3 -p celestina-paint -p celestina-ui
cargo test -j 3 -p celestina
cargo clippy -j 3 --workspace --all-targets --locked -- -D warnings
cargo fmt --all -- --check
cd .. && bash scripts/check-architecture-contract.sh
```

A throwaway runner modelled on `scripts/wallpaper-backdrop-probe.sh` made
the captures under the host-wide nest lock. It used
`island open clock`, `island open notifications`, `launcher toggle` and a
`notify-send`, over the author's current wallpaper and the whitest one.

## Result

- **Exit:** every command above exits 0. `celestina` lib: 3606 passed,
  0 failed.
- **Observed:**
  - The 1 px hairline lies inside each shape, with no glass pixel outside it
    (×4 crops of a capsule edge and a launcher corner). The shadow lies
    outside the glass and darkens none of it.
  - Contrast read on the captures over the whitest wallpaper, against the
    brightest 0.5 % of an empty patch (primary / secondary `#bfc5ce`):
    capsule 8.2 / 5.0, Island menu 11.4 / 7.0, launcher 11.4 / 7.0,
    banner 8.2 / 5.0, Island joined to a drop 10.7 / 6.6.
  - A card's edge against the window (level 1 on level 0) reads 1.12:1 to
    1.23:1 on `IDN-2`'s Cuprita capture
    (`docs/evidence/2026-12-06-idn-2-cuprita-nest.png`). That is under 3:1, as
    expected for a 6.7 % fill with a 7.5 % hairline. It concerns the Qt
    applications, not the shell, and goes to the author with that capture.
- Captures: [bar and notice](2026-12-10-cel-d-044-bar-notice.png),
  [launcher corner](2026-12-10-cel-d-044-launcher.png), over the whitest
  wallpaper. The full set and the author's board are outside the repository,
  under `previews/2026-12-09-idn-4-material/`.

## Limits

- `Painter::haze_path`, the Island's glass joined to a page or a drop, has
  no hairline. femtovg strokes every contour of the joined path and cannot
  clip a stroke to it. The author's board proposes a later unit: an
  offscreen layer that erases the inside.
- The nest never showed the joined drop with its shadow: the virtual
  pointer's click did not open it. Only tests cover its erase.
- The captures leave out capsule menus, the shelf and the OSD. Nobody saw
  hover or press under a real pointer; tests cover them.
- This unit did not measure GPU cost per frame or the shadow layer's
  reallocations.
- This session did not run the shell's smoke: the unit touches shared paths
  and the landing runs the full smoke.
- The typeface in the captures is still Inter (Geist is `IDN-3`).

## Follow-up

`VAL-CEL-D-044` in [VALIDATION.md](../../VALIDATION.md).

## Landing

- **Base revision:** `7c709bf5c05144e6aaa169892d514b2154db37f0`
- **Tier:** large (milestone, 15 zones: celestina/crates/celestina-paint, celestina/crates/celestina-ui, celestina/src/island, celestina/src/keymap, celestina/src/launcher, celestina/src/notifications, celestina/src/osd, celestina/src/overview, celestina/src/pieces, celestina/src/screenshot, celestina/src/session_menu, celestina/src/sheet, celestina/src/shelf, celestina/src/storage, celestina/src/tray)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier large, full smoke, manifest source_fingerprint sha256:c28c39c0ac21c6fbc4fdb0ff0f62131da2e156cf453f80d55198e82418284340, verification_fingerprint sha256:8dc7a72b68cba853f998c55bc05805db6a802d0b81459649b40cf755aee66299
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
- **CI:** GitHub workflows had failed on main (celestina.yml https://github.com/TonyCg10/Celestina/actions/runs/48621381603); landed with `--accept-red-ci`
