# Evidence: the controls of `celestina-app` (CEL-I-061)

- **Date:** 2026-12-11
- **Scope:** `CEL-I-061`, unit A2 of [the app-base plan](../../../docs/superpowers/plans/2026-12-06-app-base-plan.md): the controls under `celestina/crates/celestina-app/src/controls/`, the glyph tables and the motion table of the crate, the host's input for them, the gallery example, a stroked path and twelve roles in `celestina-paint`, and a drawing node in `celestina-ui`
- **Environment:** worktree `celestina-CEL-I-061`; nested niri only (the suite's niri build, `dev-session.sh --own-bus --once`), never the live session
- **Artifact:** not applicable: the unit adds library code and an example; the landing builds and verifies the shell
- **Preview:** [the Cuprita preview](../../../docs/evidence/2026-12-10-cuprita-preview.md), which the author approved on 2026-12-10. Its board of controls and states is [`07-controls-and-states.png`](../../../docs/evidence/2026-12-10-cuprita-preview/07-controls-and-states.png); its motion is the preview's `src/style.css`

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-smoke-paths.py
python3 celestina-style/scripts/check-contrast-contract.py
python3 scripts/session-checks.py celestina
cargo build -p celestina-lock --locked             # from celestina/
# captures: a nest with the live session's window rules for suite windows,
# the gallery floating over today's wallpaper, output scales 1 and 1.5,
# screenshots over the nest's own IPC; a virtual pointer and wtype for the
# real hover, drag, click and typing
```

The gallery takes `--page NAME` (scroll to a section), `--focus NAME` (focus its live control) and `--flip MILLISECONDS` (turn every toggle, check and mute over at that pace), so a script can take every capture.

## Result

- **Exit:** `check-architecture-contract.sh` 0; `check-smoke-paths.py` 0; `check-contrast-contract.py` 0
- **Exit:** `python3 scripts/session-checks.py celestina` 0 at a load average of 1.6: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` pass (65 test binaries, 5026 tests, none failed) and it wrote the stamp. Its first run failed in clippy: a test of the shell (`src/island/pages/mod.rs`) names every node kind and lacked the new one; the arm was added
- **Exit:** `celestina-app` 159 tests pass (26 before the unit); `cargo build -p celestina-lock --locked` 0
- **Observed, every control and state** at both scales: [gallery ×1](2026-12-11-cel-i-061-app-controls/gallery-x1.png), [gallery ×1.5](2026-12-11-cel-i-061-app-controls/gallery-x1.5.png); the slider's boards after the review's fix: [×1](2026-12-11-cel-i-061-app-controls/slider-x1.png), [×1.5](2026-12-11-cel-i-061-app-controls/slider-x1.5.png). The hover and pressed boards are posed (`ViewCx::pose`); the live control of each section takes the real pointer
- **Observed, focus rings** of the button, icon toggle, check capsule, slider, field (with its line), select, segment and row: [×1](2026-12-11-cel-i-061-app-controls/focus-x1.png), [×1.5](2026-12-11-cel-i-061-app-controls/focus-x1.5.png)
- **Observed, motion** as frames about 225 ms apart while the gallery flips its state every 1.5 s. Icon toggles (the Wi-Fi arcs rise one after another, the Bluetooth rune dims and is struck through, the colour travels): [×1](2026-12-11-cel-i-061-app-controls/motion-icon-toggles-x1.png), [×1.5](2026-12-11-cel-i-061-app-controls/motion-icon-toggles-x1.5.png). Check capsule (fill and check): [×1](2026-12-11-cel-i-061-app-controls/motion-check-capsule-x1.png), [×1.5](2026-12-11-cel-i-061-app-controls/motion-check-capsule-x1.5.png). Slider mute (waves leave, the cross is drawn, the fill turns grey): [×1](2026-12-11-cel-i-061-app-controls/motion-slider-mute-x1.png), [×1.5](2026-12-11-cel-i-061-app-controls/motion-slider-mute-x1.5.png)
- **Observed, the real pointer and keyboard** at scale 1: the slider grows and shows its knob under the pointer, follows a drag that leaves the node, and its glyph mutes on a click without moving the level ([frames](2026-12-11-cel-i-061-app-controls/pointer-slider-x1.png)); the live button under the pointer and held down matches the posed boards, and typed text enters the focused field ([frames](2026-12-11-cel-i-061-app-controls/pointer-button-and-field-x1.png))
- **Segment height:** the token `segmentHeight` (32) is the control's height; the segments inside come out 24 tall from the `xs` padding on each side, with no 24 written anywhere. The preview's board draws the same outer height: [zoom ×3](2026-12-11-cel-i-061-app-controls/segmented-x1-zoom-3.png)
- **Contrast**, from the IDN-9 tokens ([its record](../../../docs/evidence/2026-12-10-idn-9-app-base-tokens.md)): the strong hairline of a control against the card 3.87 over black and 3.40 over white, on the input fill 3.65 and 3.24 (floor 3); the destructive label on its fill 7.69, hovered 8.72, pressed 5.86 (floor 4.5). The check capsule, the slider and the fields paint that hairline, and the destructive button that ink on those fills; the contrast contract passes on this tree
- **Review:** `/simplify` by the session, then `/code-review` at high effort, one round and a reread of its fixes. Six findings: the slider's knob stuck out of the capsule at very low levels under the pointer (fixed: a clipped box holds the fill, and the gallery gained the board `empty, hover`); a drawing node ignores `clip()` (documented on `view::draw`); any button's release ended a slider drag (fixed); Enter and Space on a focused slider reached the app as an activation (fixed); `Ink`'s public fields skipped its bounds (bounded where it is painted); two section labels with one text share a key (already in its doc comment, see "Follow-up")

## Decisions

The author decided the first five on 2026-12-11.

1. **The glyph seam is an additive toolkit change.** The two other ways fail: icon parts cannot stagger, follow a curve each, trim a stroke or mix a colour, and their files would live in `celestina-style/`; the tree's node kinds are closed, and an overlay of the host would not follow clip, opacity, recoil, slide or order. `celestina-paint` gained `Painter::stroke_path` (round caps and joins) and `celestina-ui` the node `ViewKind::Draw`: parts (`Fill`, `Edge`, `Line`, `Plate`, `Rim`) painted in order, each in an `Ink` (a role, a mix toward a second role, an alpha). The tree never lifts a drawing; it clicks, recoils and rings it like a box. The shell, the greeter and the lock use neither.
2. **Twelve roles** in `Theme`, read from the generated tokens and held by a test: the four of IDN-9 (`HairlineControlStrong`, `HairlineControlStrongHover`, `Danger*` with its ink), `AccentHover`, `AccentPressed`, `AccentDisabledFill`, `AccentDisabledInk`, `InputFill`, `SurfaceHover`, `SurfaceSelected`, and `compositor_glass_fallback`, which the window's no-blur backdrop now uses (A1's follow-up 1).
3. **A strong hairline stays when pressed**, painted with `HairlineControlStrongHover`; a test of the check capsule and one of the slider hold it. The capsule button keeps the ordinary hairline, which goes when pressed, as the preview's.
4. **The preview's choreography values that have no token are named constants** beside their control, each with the CSS rule it copies. They are token candidates:
   - `glyph.rs`: `GRID` 24, `STROKE` 2.5, the dash lengths `SLASH_DASH` 26, `SPEAKER_CROSS_DASH` 9, `CHECK_DASH` 24, and the glyphs' path data
   - `toggle.rs`: `ICON_TOGGLE_RADIUS` 10, `ARC_FADE` 180 ms, `ARC_SHIFT` 300 ms, `ARC_STAGGER` 80 ms, `ARC_OFF_OPACITY` 0.2, `ARC_DROP` 2, `RUNE_FADE` 200 ms, `RUNE_OFF_OPACITY` 0.5, `SLASH_DRAW` 300 ms, `CHECK_SIZE` 16, `CHECK_STROKE` 3, `CHECK_DRAW` 320 ms
   - `slider.rs`: `SLIDER_MIN_WIDTH` 80, `KNOB_REST_SCALE` 0.6, `MARK_INSET` 6, `GLYPH_BOX` 26, `GLYPH_INSET` 1, `GLYPH_SIZE` 16, `WAVE_FADE` 180 ms, `WAVE_MOVE` 300 ms, `WAVE_SHIFT` 5, `NEAR_WAVE_MUTE_DELAY` 60 ms, `FAR_WAVE_UNMUTE_DELAY` 80 ms, `STROKE_DRAW` 300 ms, `CROSS_DELAYS` 120 and 200 ms, `BODY_FADE` 200 ms, `BODY_MUTED_OPACITY` 0.5
   - the gallery: `BOARD_WIDTH` 260
5. **Slider colours with no token take the shell's roles:** the muted fill is `TextLo` and the knob `TextHi`. The dark plate under the glyph while the pointer is on it is left out.
6. **What A1's contract lacked.** Ctrl+V on a focused text field asks for the clipboard's text, which edits the field through the tree. A password field is `SecretInput` over the toolkit's `SecretField`: the app holds the secret, the tree holds a focusable box, and the host hands that box's keys to the field whole (`App::secret`, `App::secret_changed`); it never copies, and a paste or the input method's text into it is wiped. The input method is on only while a text field has the focus, with the caret's place sent each frame. The pointer is a text cursor over both kinds of field. None of this touched `celestina-wayland`.
7. **The host gained three small tables the view fills each frame:** gliding values (`ViewCx::glide`, keyed by a control and a slot, forgotten when a view stops asking), groups (`ViewCx::neighbours`: Left and Right move the focus within a segmented control and activate the new segment, with no wrap), and sliders (`ViewCx::slides`: a press and a drag ask for the level under the pointer across the node's whole width, the arrows step it, Page Up and Page Down move a tenth, Home and End reach the ends). The toolkit's own `Slider` is fixed at 0 to 100 and paints itself, so the capsule slider does not use it.

## Deviations from the plan

- Tests live beside each control (`src/controls/<name>/tests.rs`); the plan put them under `tests/controls/`, but the bench drives the crate-private host.
- `AppCx::field_text` and `AppCx::set_field_text` are new: an app could not read or set a text field.
- `ViewCx::pose` (the gallery's boards), `ViewCx::phase` (the spinner), `ViewCx::neighbours` and `ViewCx::slides` are new.
- `card` and `row` take a key; `icon_button` takes a `&'static str` icon name; `SliderSpec::glyph` is the enum `SliderGlyph`, and the spec borrows nothing.
- The destructive button is a danger fill with its own ink and no hairline, as the unit's brief asked; the preview draws a red label on a control plate.

## Visible differences from the preview

| Control | Here | Preview | Cause |
|---|---|---|---|
| Destructive button | danger fill, dark ink | red label on the control plate | the brief's choice; the IDN-9 tokens are a fill and its ink |
| Pressed button, toggle, glyph | sinks to 0.96 | 0.9 for the icon toggle and glyph | the tree's press recoil is one value; a zoom of the view runs on a spring, which is another motion |
| Button label colour | changes at once | fades | a text's role does not glide |
| Long button label | cut earlier than it must be | cut at the edge | a view has no text measure; the cut assumes glyphs as wide as the type is tall |
| Section label | letters set tight | letter spacing | `TextStyle` has no letter spacing |
| Disabled row | whole content dimmed | label dimmed | the row dims what it holds |
| Field edge | `HairlineControlStrong` | the lighter input border | the token's own note names the field; it is the edge that passes 3:1 |
| Field placeholder | `TextFaint` | the muted text tone | the toolkit's field paints its placeholder so |
| Password field | text bullets, no caret, focus shown by the line (its ring is cut by the box) | dots | no token for a dot's size; the shell's is private to its prompts |
| Select | chevron 18 px, no gap token between label and chevron | 16 px, 6 px gap | `icon::SM` is 18; no 6 px spacing token |
| Check capsule edge | fades out as it turns on | shrinks | one hairline part, faded |
| Slider, muted fill and knob | `TextLo`, `TextHi` | `#8a93a0`, white | decision 5 |
| Slider glyph under the pointer | no plate | a dark plate | decision 5 |
| Slider at rest | takes the pointer over its 28 px | over 34 px | the ring follows the capsule |
| Spinner | the refresh glyph, half a turn per `motion.ceiling` | absent from the board | the plan lists it; the preview never drew one |

## Limits

- Nothing ran in the live session. Scale 1.5 has the pages, the focus rings and the flip frames; the real pointer and typing were driven at scale 1 only.
- Not seen in any compositor: the pressed recoil of each control as motion (only resting frames), the field's focus line growing, the spinner turning (one frame at each scale), reduced motion (tests only), text scale 1.3 (tests only), Ctrl+V against a real clipboard, the input method with a real IME, the text cursor's shape (captures hide the pointer), a password field being typed into, the arrow keys on a segmented control and on a slider (tests only), the light scheme.
- The flip frames sample a 300 ms travel every 225 ms, so each shows one or two steps of a travel. The curves and delays are held by tests against the constants.
- The smoke phase `appwindow` was not run by the session: the gallery opened and exited 0 under `--exit-after` in every capture run, and the landing runs the smoke its tier asks for.
- The text scale reaches the controls through the theme's type scale; control heights do not grow with it.
- The capture kit is outside the repository (`~/.cache/nest-kit-cel-i-061`); it reuses the Cuprita prototype's binary to paint the wallpaper.

## Follow-up

For the author to decide; none is fixed here.

1. Tokens for the named constants of decision 4, and for the muted slider fill, the knob and the glyph's hover plate.
2. A one-line ellipsis in the tree's text, so a button cuts its label at its edge.
3. A text's own padding does not move it: the tree paints a text from its node's edge. The button and the section label carry their inset on a box; the toolkit could honour it or refuse it.
4. `section_label` derives its key from its text, so two labels with one text under one parent collide; it could take a key as `card` and `row` do.
5. Ctrl+V matches the Latin keysyms of V only, as copy and cut do theirs (A1's follow-up 4). A shortcut fires before a focused password field sees the key (A1's follow-up 2); the event is wiped.
6. The keyboard leaving the window wipes the focused password field, as the shell's prompts do. Cuprita may want to keep a half-typed Wi-Fi password.
7. `text_field` has no disabled state; the preview's board shows one.
8. A dot size token and a caret for the password field.

## Landing

- **Base revision:** `185cf7dab1dff0f48a39b2afead3761826462583`
- **Tier:** medium (maintenance, 7354 lines, 4 zones: celestina/crates/celestina-app, celestina/crates/celestina-paint, celestina/crates/celestina-ui, celestina/src/island)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:2c57434ac808f158601b9e94e71d5fe0cf8b8c0f01bff2d241cb655e892d7d98, verification_fingerprint sha256:aea0e2d91ed693372235b02a4a1dd96fa382ed38bd39c96858864a65eb52a2c0
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
