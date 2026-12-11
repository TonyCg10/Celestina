# CelestinaStyle status

- **Updated:** 2026-12-06
- **Implementation:** the shared source contract is at 1.13.4, with the
  reading controls, the shared treemap and usage list, the glass material
  roles and the vendored icon catalogue published; `STYLE-G7` closed on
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

- `IDN-7` tints the hover fills of the Qt applications with the wallpaper tone:
  `CelestinaAppearance` takes `wallpaperTone`, and `contentHover` and
  `controlHover` derive from it. The eight applications follow
  `appearance.toml` and the palette together. Press fills and `surfaceHover`
  stay white. Seen in a nested niri in Cuprita only.
- `IDN-2` moves the tokens and components to the suite identity (ADR 0014):
  window `#101115` at 0.90, card white 6.7 %, control plates 13 % / 19 % /
  6 %, floating `#1c1e25` at 0.80, a hairline per level, no grain, grey content
  hover (`contentHover` 6.7 %), one secondary text tone `#bfc5ce`. `DESIGN.md`
  describes it; the contrast guard composites the real stack. Not built
  here: the new controls, shadows, Geist and the wallpaper tint. Known:
  `inputFillFocus` is darker than a resting field, and `glassHighlight`
  remains only as the contextual veil's tint. The entries below that state the
  old values (opaque `#0b0c10` card, grain, 10 % / 16 % plates) are history.
- `STYLE-G7-S` repairs the hover vocabulary `STYLE-G7-Q` broke: `controlFill`
  is the neutral control plate again (10 % white) with `controlHover` one
  step above it (16 %), `surfaceHover` lifts to 10 % so a row or a ghost
  button is seen on the `#0b0c10` card, and a floating pill's Haze tint is
  now `pillFill`. The contrast guard refuses a plate darker than the card and
  a hover that does not lift, and `tst_button.qml` walks both ladders under
  the pointer. See [the record](docs/evidence/2026-10-06-hover-ladder.md).
- `STYLE-G7-Q` makes the window canvas compositor glass: applications set a
  transparent window, Niri blurs what lies behind it, and `CelestinaBackdrop`
  paints the Haze material over that blur with a lighter grain
  (`glassCanvasNoiseOpacity` 0.05). Cards take the opaque black a Haze-tinted
  bar shows over that canvas (`card` `#0b0c10`) and pills wear the Haze tint
  at rest (`controlFill`). Two shared fixes ride with it: a modal's opening
  focus placement is no longer a keyboard reason, so no focus ring lights on
  show, and `GlassContextMenu` is modeless behind its own pointer shield, so
  the wheel keeps scrolling the view under an open menu. See
  [the record](docs/evidence/2026-10-05-glass-canvas.md).
- `STYLE-G7-P` publishes `CelestinaTopBar` and `CelestinaSegmentedControl`,
  the two types every application's fixed top bar needs; the style guard keeps
  a bar's trailing slot free of text buttons. See
  [the record](docs/evidence/2026-09-30-top-bar-and-segments.md).
- `STYLE-G7-O` paints the phone's Haze recipe in `GlassSurface` — σ ≈ 12 px
  blur, Haze's grain at 0.15 under the canvas tint at 0.70, an opaque canvas
  fallback, no outline and no lit edge — and moves the theme to the desktop
  ladder behind the existing token names: `radiusLg` 20, `radiusMd` 12,
  `radiusSm` 8, `radiusButton` 10, `radiusInput` 12 (multi-line input areas;
  a single-line search field is a pill), `rowHeight` 40,
  `rowHeightLg` 52, `windowMargin` 16, `iconMd` 20, with `iconLg`,
  `spaceCardGap`, `spaceCardInset`, `topBarHeight`, `compSegmentHeight` and
  `cornerInset()` new. Every application inherits the values through its
  symlinks and carries its layout debt in the radius ratchet until its own
  unit. See [the record](docs/evidence/2026-09-30-haze-recipe-and-desktop-scale.md)
  and [the design](../docs/superpowers/specs/2026-09-30-desktop-glass-design.md).

- `STYLE-G7-N` closes the 2026-09-26 audit's style findings.
  `CelestinaScrollBar` names itself in Spanish through `qsTr`; the
  `GlassMenuItem` swatch takes `compMenuSwatchSize`, `compMenuSwatchSlash` and
  `swatchOutline`, and the style guard refuses a numeric alpha passed to
  `withAlpha`/`multiplyAlpha` outside the theme; `CelestinaSwitch` and
  `CelestinaTextField` have Qt Quick tests. See
  [the record](docs/evidence/2026-09-26-tokens-and-lock-contrast.md).

- Delivered as `1.9.1`: `STYLE-G7-H`. `CelestinaTreemap` and
  `CelestinaUsageList` take a `radiusMd` panel with their content inset
  `spaceSm`, concentric with the `radiusSm` tiles and rows, so nothing pokes
  through the corners; tiles stand `spaceSm` apart with padded labels only
  where they fit, row names elide right beside a numbers column of one probed
  width, and `CelestinaTheme.usagePalette` gives consumers a six-hue rank
  palette for share visualizations. See
  [the record](docs/evidence/2026-09-25-usage-controls-corners.md).

- Delivered as `1.9.0`: `STYLE-G7-G`. `CelestinaTreemap` and
  `CelestinaUsageList` are published, extracted from Hematita's local treemap
  and usage list so Siderita can become their second consumer. They carry
  navigation only: marking, dimming and tone colours come from the host, and
  Space and Delete bubble to it. See
  [the record](docs/evidence/2026-09-25-usage-controls.md). The byte formatter
  `bytesText` now exists in three QML copies (Siderita's `FolderUsage.qml`,
  Hematita's `StoragePage.qml` and `PerformancePage.qml`) and awaits a shared
  formatter unit.

- Delivered as `1.8.7`: `FEEDBACK-5-STY`. The Tonal and Ghost button roles
  press in `pressedWash` like the row plate, instead of the darker grey that
  read as nothing happening; a button and the sidebar row beside it now answer
  the finger in one language. See
  [the record](../docs/evidence/2026-09-07-the-press-that-stayed-grey.md).

- Delivered as `1.8.6`: `FEEDBACK-4-STY`. `CelestinaRowHighlight` has two
  families — `Control`, the neutral lift of a sidebar row or a tab, and
  `Content`, the accent's own hue at 7 % under the pointer — and both sink on
  press by `rowRecoilScale` and take the 26 % `pressedWash`, so hover, press
  and selected are three depths of one colour in the middle of a window and
  nothing goes grey → blue on the release. `DESIGN.md` §7 names the two
  families. See
  [the record](../docs/evidence/2026-09-07-two-families-and-a-path-editor.md).

- The 2026-09-03 delivery answers the author's recording of Siderita's pills:
  hover and open state painted the same colour, a click that drifted a pixel
  was lost, and the apps spelled their actions out in words. `CelestinaButton`
  now sinks its fill and content by `pressRecoilScale` while down (the §2
  recoil, never applied to the hit box) and paints a checked `checkable` button
  as Selected, so a toggle no longer switches its role by hand;
  `CelestinaIconButton` is a circle at every density; two components are
  published for what every app had hand-rolled — `CelestinaCapsule` for a
  group of glyph actions and `CelestinaRowHighlight` for the one row fill,
  with a pressed state Siderita's rows had never had. `CelestinaInputShield`
  gains `yieldsToHost`: under a Button its zero-threshold drag handler took the
  grab on the first pixel and the Button lost its click. Fourteen Lucide
  glyphs join the catalogue for the verbs the apps used to write (`undo`,
  `redo`, `save`, `replace`, `zoom-in`, `circle-stop`, `link`, `unlink`…), at
  the catalogue's 2.5 stroke. Gallery and Qt Quick tests cover recoil, the
  circle, the toggle and the drifting click.
- `CelestinaScrollBar` and `CelestinaLineGutter` are published: a scroll
  position built from primitives so its whole anatomy comes from tokens, and
  line numbers that build only the delegates a viewport shows. Grafita's window
  and Siderita's two text surfaces are their consumers.
- `qmldir` and `CMakeLists.txt` expose the same canonical type set, including
  `CelestinaSlider`, `CelestinaInputShield` and the filled folder/file icons.
- Siderita, Magnetita, Grafita and Fluorita consume canonical files through
  relative links. The shell imports the same source module in its panel,
  chooser and newer overlay/provider surfaces.
- The declared compiled-module floor is Qt 6.9. `DESIGN.md` also records APIs
  observed on the author's newer Qt environment; those observations do not
  silently raise the minimum.
- Tokens, glass, semantic surfaces, controls, Lucide icons, Geist and Geist Mono,
  content icons and host-controlled reduced motion are implemented.
- Some applications still set elapsed times and device values in `monoFamily`,
  which now resolves to Geist Mono. ADR 0014 keeps the mono face for code only;
  moving those labels to `sansFamily` with `tnum` is not done.
- The semantic Lucide catalogue includes the finite network, Bluetooth,
  resource, notification, power-profile, brightness and session glyphs used by
  Celestina's accepted panel baseline. The shell still owns their state,
  accessibility copy and interaction.
- The verified 1.3.0 extension adds only `toolbox`, `pin`, `eye`, `eye-off` and
  `system-tray`. `toolbox` maps to Lucide's literal tool case rather than its
  briefcase; `system-tray` maps to the bounded inbox anatomy instead of the
  launcher grid or generic application window. All tray and wallpaper behavior
  remains local to Celestina.
- The same 1.3.0 delivery keeps `InSceneCapture` as the compatible default and adds
  an explicit external-backdrop path. That path never activates
  `ShaderEffectSource`; it renders the same tint, noise, outline, lit edge and
  readable fallback above a compositor effect owned by the consuming host.
- The same 1.3.0 delivery leaves the default material pixel-compatible. Celestina
  alone opts its information-bearing menu cards and panel capsules into one
  `ContentSurface`, while its contextual carrier uses `ContextualVeil`.
  `ContentSurface` applies strength to the complete decorative stack;
  `ContextualVeil` attenuates tint and noise while suppressing outline and
  lit-edge layers entirely. Both roles are shadowless, never capture another
  Wayland client and preserve one compositor region for the complete menu.
- The 1.5.1 delivery adds one glyph, `minus`, and its catalogue entry. The
  catalogue carried `plus` and not its pair, so a consumer building a stepper
  had a raise with no lower — which is what the shell's per-monitor brightness
  and per-application volume rows needed. The icon is the vendored Lucide
  shape at the catalogue's own 2.5 stroke width, and the case that covers it
  names the two together, because a catalogue that can only raise leaves every
  consumer of it unable to lower anything. Recorded under `STYLE-G7-L`.
- The 1.5.0 milestone corrects the shared icon vocabulary in two ways, neither
  of them a size change. `CelestinaIcon` asked for its vendored SVG at the
  item's logical size; `IconImage` renders that SVG once at exactly the size
  requested, so on any output above 1.0 scale the compositor received a pixmap
  smaller than the physical area it filled — the pixelation the author saw on a
  fractionally scaled monitor and never on an integer-scaled one. The requested
  size now follows the screen's real device pixel ratio. Separately, the
  catalogue's stroke width rises from 2 to 2.5 across all 96 icons, because the
  author asked for thicker glyphs at unchanged dimensions: this is weight, not
  scale, and it reaches every consumer in the suite because the catalogue is
  shared. Recorded under `STYLE-G7-K`.
- The 1.4.0 milestone prototype leaves that rounded default unchanged and adds
  `GlassSurface.silhouettePath` only for an explicitly shaped external
  backdrop. The path paints the same semantic tint without a rectangular
  shaped-surface shadow; `silhouetteEdgePath` is retained public API that no
  stroke reads since the outline and lit edge were removed. The
  semantic `ContextualVeil` role suppresses both outline and lit edge on
  rounded and shaped paths without adding a mutable content-surface switch. The
  current Celestina composition reuses the existing `ContextualVeil` role for
  one continuous panel backdrop and keeps its inset `ContentSurface` capsules
  on the ordinary rounded path at all times. Only the contextual membrane uses
  the generic shaped path, and it uses `ContextualVeil` alone. Style retains
  only proportional vertical travel; Celestina owns the droplet membrane: one
  narrow icon-proportional mouth clinging to the bar seam with a meniscus,
  centred on the clicked glyph and clamped inside the body's flat top span, a
  hanging neck that tension only thins, and a concave swell landing tangent
  on the body's top edge inside its ordinary rounded corners.
  Celestina also owns the panel region, derived polygon, live anchor tracking,
  placement and opener policy. None of those ratios, curve controls or tension
  calculations adds a Style token or API. The shell likewise owns the tokened
  state that keeps only the opener's ordinary hover feedback visible while its
  surface is open; this introduces no Style property or component contract.
  There is no dense bridge or cross-window material transition. The veil
  suppresses rounded and shaped outline/lit-edge layers so neither body leaves
  an apparent edge halo; no compositor or shell layout policy enters this
  module.
- The installed/versioned module is not current delivery architecture. It
  remains gated on a consumer outside this repository.

## Planned implementation debt

- Define and enforce the compatibility/deprecation policy for the 1.0 public
  QML surface.
- Finish the finite legacy-motion audit and make missing reduced-motion routes
  reproducibly detectable.
- Complete the written font fallback and mono-face contract.
- Keep in-scene glass, compositor glass and translucent fallback terminology
  unambiguous in public APIs and documentation.

Further controls are demand-driven and are not an open widget backlog.

## Evidence boundary

The S1-S6 migration, component follow-ups and recorded captures through
2026-08-03 are preserved in the
[historical roadmap](docs/history/roadmap-through-2026-08-03.md). On 2026-08-03
the canonical compiled module passed its contract guards, `all_qmllint`, CTest
1/1 and an eight-second compiled-module smoke; all registered consumers were
also verified through their own production entries. Exact commands and limits
are in the suite [evidence](../docs/evidence/2026-08-03-repository-governance.md).
The external-backdrop prototype passed the same production guard, lint, QtTest
and gallery smoke on 2026-08-11; exact commands and limits are in the
[external-backdrop evidence](docs/evidence/2026-08-11-external-backdrop-glass.md).
The final 1.3.0 snapshot passed the same canonical production workflow and its
focused semantic-role construction tests; exact results are recorded in
[semantic glass material roles](docs/evidence/2026-08-11-semantic-glass-material-roles.md).
The preceding droplet-pill, fixed-anatomy, narrow proportional-connector,
whole-capsule/dense-bridge, glyph-mouth, body-wide icon-scaled and fluid
body-proportional-waist experiments
remain as explicitly superseded prototype evidence. The glyph-mouth revision's
focused consumer CTest 4/4 and QuickTest 208/208 do not verify either later
geometry. The body-wide icon-scaled revision's focal QuickTest 210/210,
canonical Style verification with 29 production-common fixtures and CTest 1/1,
and registered Celestina completion with CTest 17/17 verify that superseded
revision only. The fluid body-proportional-waist revision verified cleanly at
211/211 but the author rejected its live hourglass read on 2026-08-11; it
does not verify the current droplet mouth, neck and tangent landing. For the
current revision, canonical Style verification passes
production-common 29/29, the architecture, contrast and QML visual guards,
`qmllint` with only the pre-existing `CelestinaLineGutter` warnings, CTest 1/1
and the eight-second smoke. Registered Celestina completion passes the full
Rust suites, CTest 17/17 and its eight-second release smoke, then reports the
deployed artifacts current and verified without activating a session.
Author-visible consumer validation remains pending. The exact compatibility
and evidence boundary is recorded in
[edge-attached glass silhouette](docs/evidence/2026-08-11-edge-attached-glass-silhouette.md).
Compositor and AT results belong only to [VALIDATION.md](VALIDATION.md).

## Records

- [Visual contract](DESIGN.md)
- [Implementation roadmap](ROADMAP.md)
- [Author validation](VALIDATION.md)
- [Registry entry](../docs/projects.toml)
