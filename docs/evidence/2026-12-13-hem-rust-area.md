glide: dropped (0.033 % of one core without glide, 7.144 % with it; threshold 1.0 % and at most +0.5 points)

# Evidence: the graph's fill, glyph accents and monotone curve (HEM-RUST-AREA)

- **Date:** 2026-12-13
- **Scope:** unit AREA of the [Hematita-in-Rust plan](../superpowers/plans/2026-12-13-hematita-rust-plan.md), design section 5.3: `DrawShape::Area`, the six `Role::GlyphAccent` roles, `celestina_paint::shape::monotone`, the gallery's graph section and the measure of the glide.
- **Environment:** worktree `suite-HEM-RUST-AREA`; the gallery ran only in nested niri (`celestina/scripts/dev-session.sh --own-bus --monitor none`, scale 1.5); nothing against the live session.
- **Artifact:** not applicable; no production input changes.
- **Model and reasoning:** implementer Sonnet 5.5, medium; final review `HEM-RUST-AREA.R` by Opus 5.5, high, with `/code-review` (see "Review").
- **session-checks:** `run 2` in this worktree, exit 0: run 1 with the code finished, run 2 after the review's fixes.

## Procedure

```sh
export CARGO_BUILD_JOBS=3
cargo test -p celestina-paint -- monotone glyph_accent every_role
cargo test -p celestina-ui --lib an_area
cargo build -p celestina-app --example gallery --release
# six nest passes, alternating off and on; wrapper reads /proc/<pid>/stat at s10 and s70
celestina/scripts/dev-session.sh --own-bus --monitor none --binary WRAPPER --once PREFIX -- GALLERY off|on OUT
python3 scripts/session-checks.py celestina
```

## Result

### Glide measure

Gallery `--graph-glide off|on --exit-after 75`, window of the nest at scale 1.5. CPU is `utime+stime` of the gallery process from `/proc/<pid>/stat` between second 10 and second 70 (100 Hz ticks), as a percentage of one core. Runs alternate off, on. Each run began with load average under 8 and no `cargo`/`rustc`/smoke process of any session (`pgrep -x`), and none appeared during the passes.

| Run | off | on |
|---|---|---|
| 1 | 0.033 % (2 ticks) | 7.333 % (440) |
| 2 | 0.033 % (2) | 7.200 % (432) |
| 3 | 0.033 % (2) | 6.900 % (414) |
| mean | 0.033 % | 7.144 % |

Verdict by the plan's rule (glide kept if its mean is under 1.0 % and at most 0.5 points above the mean without glide): the glide adds 7.1 points, so **glide: dropped**. H2 draws the jump. The cost is the frames: a 200 ms travel after each sample redraws the whole window at the display rate for a fifth of every second, and idle redraws nothing (2 ticks in 60 s).

Passes discarded, not counted:

- First attempt, three passes started while another session's `session-checks.py` was running `cargo test --workspace` (HEM-RUST-LIST): stopped at once, results thrown away.
- Second attempt, six passes with all sections shown: 81.0–81.2 % in both modes. Cause: the gallery's Spinner section asks for a frame every vsync, so the window never rested and buried the graph. The gallery now shows only the graph section when `--graph-glide` is given; the six passes above are the third attempt.
- The first gate looked for `cargo` with `pgrep -f` and found the session's own watcher command line; it was replaced by exact process names.

## What changed

- `celestina-paint`: `Role::GlyphAccent{Blue,Violet,Cyan,Green,Amber,Coral}` (appended after `BadgeAccentFill`, `Role::ALL` is 62), resolved to the scheme's `glyph_accent_*` colours, never tinted; `pub mod shape` and `shape::monotone` (Fritsch–Carlson with the Fritsch–Butland tangent, weighted for unequal steps; equal steps give the plan's `2/(1/d0+1/d1)`).
- `celestina-ui`: `DrawShape::Area { path }`, painted with `Painter::fill_path` after closing any open sub-path.
- `celestina-app` gallery: section `graph` (English label "Graph"; the plan's Spanish label does not fit the gallery's English strings), 60 samples from a seeded walk, blue curve stroke 2, fill at 0.14 alpha, 100 % at the top; `--graph-glide on|off` feeds one sample a second and shows the graph alone.
- Ledger row `HEM-RUST-AREA` in TRK-1, born `active`.

## Tests

`monotone_passes_through_every_sample`, `monotone_never_leaves_the_samples_range`, `flat_samples_give_a_flat_line`, `two_points_give_one_straight_cubic`, `non_finite_points_count_as_zero`, `fewer_than_two_points_are_a_move_or_nothing`, `glyph_accent_roles_resolve_to_the_scheme` (paint); `an_area_part_fills_its_closed_path` (ui, on the closing step: there is no headless painter, so the pixels are checked in the nest screenshot).

## Screenshot

[`gallery-graph-scale-1.5.png`](2026-12-13-hem-rust-area/gallery-graph-scale-1.5.png): the gallery's graph in the nest at scale 1.5. Not compared with the preview's Rendimiento board: the real graph, its size and its kind colours belong to H2. At scale 1 no capture was taken. The nest window was narrower than the 480 px box, so the right end is clipped.

## Limits

- No scale-1 capture; no comparison with the preview board (H2).
- The area's pixels were checked by eye in one screenshot only; no pixel test.
- The glide was measured only at the nest's scale 1.5 on this host.

## Review

Round 1 of 2, `HEM-RUST-AREA.R`: Opus 5.5, high, `/code-review` on the uncommitted diff. No blocker; one important defect, the rest nits. Fixed here, no second reviewer:

- Important: `.clip()` on a `view::draw` node cuts nothing (only boxes clip), so the curve bled 12 px past the box's left edge and its corners were square. The drawing now sits in a clipping box of the same size with the theme's radius (screenshot retaken: the curve starts at the box's edge).
- A slope that overflows to infinity (`(0,-3e38),(1,3e38)`) gave non-finite controls: such a slope now counts as flat. Test `unequal_steps_and_extreme_slopes_stay_finite_and_in_range` covers unequal steps, a repeated x and the overflow.
- The doc of `monotone` said a non-advancing step is flat; it is a straight chord. The glide comment had the entering side reversed. `flat_samples_give_a_flat_line` now counts the cubics.
- `--graph-glide` with `--page`, `--focus`, `--open-menu` or `--open-dialog` is refused (they wait for sections it hides).
- Left as is: `pub mod shape` exposes `ShapePath`, `Seg`, `KAPPA` and `slices_of_path` by a second path, because the plan fixes `celestina_paint::shape::monotone`; the area test checks the closing step and not the `paint_parts` branch (no headless painter); the role test reads the dark scheme only (the theme has no light scheme yet).

Defects found: 1 important, 7 nits (5 fixed or documented, 2 left above). The reviewer did not run the gallery, the nest or the checks.

## Landing

- **Base revision:** `3c7591ac02a09d04dd154a5e7fd58e518761c26a`
- **Tier:** medium (maintenance, 508 lines, 3 zones: celestina/crates/celestina-app, celestina/crates/celestina-paint, celestina/crates/celestina-ui)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; artifact digest or set does not match the recorded build
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:5e7ab8d0f35db628507db0583e704623feb41be3282b7cd31974a56aa11567b8, verification_fingerprint sha256:b1a8e8467707528dbf8a821d23e37bcfe1b684ff6e09122cb54100ec4e31fd19; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:279f4e742835dbdc36c380f42345456c7b45d20341f64ac666009e8f263665ae, verification_fingerprint sha256:74f483943d5e1c44e1b358a78d333e29c4ce1619957cf79d2078b0873a530853
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh
