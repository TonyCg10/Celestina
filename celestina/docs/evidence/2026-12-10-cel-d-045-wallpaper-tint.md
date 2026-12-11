# Evidence: CEL-D-045, the shell tints its state fills

- **Date:** 2026-12-10
- **Scope:** `CEL-D-045`, the identity plan's `IDN-6`
  (`docs/superpowers/plans/2026-12-06-suite-identity.md`), stacked on `IDN-8`
  (`unit/suite/IDN-8`, the grey fade of the tone). Paths:
  `crates/celestina-paint/src/`, `crates/celestina-ui/src/`, `src/app.rs`,
  `src/wallpaper/surface.rs`, `src/island/menu.rs` and three paint sites
  under `src/`.
- **Environment:** `celestina/rust-toolchain.toml`, cargo with 3 jobs; nested
  niri (the installed Melibea build) through `scripts/dev-session.sh
  --own-bus` at 1592 × 868, scale 1, with private `HOME`,
  `XDG_CONFIG_HOME` and `XDG_STATE_HOME`, `CELESTINA_PALETTE=1`, every duty
  off but the wallpaper and the OSD, a virtual pointer.
- **Artifact:** a release build of `celestina` from the session worktree in a
  private target; not a production artifact.

## What changed

- **`Theme::tinted(role, tone)`.** With no tone it is `Theme::color`. With a
  tone, `PieceHover`, `PiecePressed`, `ControlHover`, `RowHover` and
  `RowPressed` become the tone at the `[tint]` alphas (0.16, 0.30, 0.28, 0.08,
  0.15). Every other role is unchanged: the accent, a pressed control, glass
  and text keep their colours.
- **`Painter::color`.** The painter resolves roles through `tinted` with
  the tone of the surface it paints. Trees and layout hold roles only and
  never see the tone. `celestina-ui`'s tree paint, the slider, the waves, the
  menu and sheet scroll thumbs and the shelf's ink resolve through
  `Painter::color`. A hover or press wash over a fill that carries meaning
  (the accent, danger) keeps its white wash, so the tone never shifts that
  colour; over no fill, a neutral one or a state fill it takes the tone.
- **Per output.** The painter holds every output's tone (`set_tones`) and
  each surface's frame picks its own before painting (`use_output`):
  `App::frame` and the Island's popup menu. The shell hands the tones over
  after the wallpaper, settings, command and appearance messages and every
  output event, from `Wallpapers::tones`, or none
  when `wallpaper_tint` is off; when they change it redraws the Islands,
  shelves and keymaps. The shell uses its own per-output tones, not the
  palette file it writes; `Look` stays for the applications.

## Procedure

```sh
cd celestina
cargo test -j 3 -p celestina-paint
cargo test -j 3 -p celestina-ui
cargo test -j 3 -p celestina
cargo clippy -j 3 --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
cd .. && bash scripts/check-architecture-contract.sh
```

Two nests under the host-wide nest lock, with a throwaway kit modelled on the
`CEL-D-034` one. Over the whitest wallpaper: a bar piece under the pointer,
the volume sheet open (its piece held) with a row under the pointer, then the
same scene after writing `wallpaper_tint = false` to the nest's
`appearance.toml`. Over a nearly grey wallpaper (`wallhaven-45d2y5`), the same
open sheet with the tint on and off. Both nests ran a build with `IDN-8`'s
formula applied on top, reverted after the build; the whitest one ran again
after the final review's fixes and read the same values.

## Result

- **Exit:** every command above exits 0 (`celestina-paint` 148 tests,
  `celestina-ui` 187, `celestina` lib 3627, 0 failed in every group).
- **Observed:**
  - The nest's palette held `#c9b0a6` for the whitest wallpaper and
    `#bab5b8` for the grey one, the values of the author's board.
  - Over the whitest wallpaper the held piece read `(144,136,138)` tinted and
    `(143,141,145)` with the switch off; the hovered row `(70,70,75)` and
    `(72,73,79)`. The switch took effect without a restart.
  - Over the grey wallpaper the held piece read `(139,140,145)` and
    `(141,144,148)`; no hue appears.
  - The author's `~/.local/state/celestina/palette.toml` kept its time and
    size through both nests.
- Captures: [whitest wallpaper, tint on and off](2026-12-10-cel-d-045-white-wallpaper.png),
  [grey wallpaper, tint on and off](2026-12-10-cel-d-045-grey-wallpaper.png).
  The author's board and the full set are outside the repository, under
  `previews/2026-12-10-idn-6-tinte/`.

## Limits

- There is no headless painter, so no test paints a frame. Tests cover
  `Theme::tinted`, `Wallpapers::tones` and which washes take the tone
  (`a_wash_takes_the_tone_only_over_a_neutral_fill`). No test covers
  `Painter::use_output`, `App::sync_tones` or the wiring in `App::frame` and
  the popup menu; the nests alone cover them.
- A tone change redraws the Islands, shelves and keymaps. An open popup, the
  launcher, the overview, the OSD and banners show it on their next frame.
- Some roles of the five also paint at rest and follow the tone there: the
  scroll thumbs, the shelf's notches, the keyring's checkbox outline, the
  media page's play button and the workspaces' selection.
- The `[tint]` alpha `rowHover = 0.08` over the tone `#b8b8b8` lights a row
  about as much as white at 5.8 %, under the scheme's 6.7 %.
- The nests covered one output. A second output with another tone was not
  run.
- The tint is subtle by design (a 6 to 8 point shift on the captures); the
  author judges it on the live session.

## Follow-up

None in this unit.

## Landing

- **Base revision:** `e22e8928249cc9cc3b052fa4ec4f7530754a153e`
- **Tier:** large (milestone, 8 zones: celestina/crates/celestina-paint, celestina/crates/celestina-ui, celestina/src/app, celestina/src/island, celestina/src/sheet, celestina/src/shelf, celestina/src/tray, celestina/src/wallpaper)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier large, full smoke, manifest source_fingerprint sha256:a59f10798dc8b63e538bd0dd5c4be2192fefb8c4f521fad94d264aa48184361a, verification_fingerprint sha256:490c5fe46c659cabcc32469df676c2773682838b581c1c3c49a53e39aaa9d014
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
