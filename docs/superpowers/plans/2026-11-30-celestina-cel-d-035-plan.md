# CEL-D-035 Now Bar capsule Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The bar's media piece becomes a glass capsule of its own after the start capsule, with round cover, marquee title, play/pause and moving waves.

**Architecture:** `celestina-paint` gains the wave outline, the marquee math, a faded glyph draw and a multi-stop gradient. `celestina-ui` gains the node kinds `Waves` and `Marquee`, each with its own motion clock, and `Tree::ambient_wait`. The shell adds a fifth bar slot, rebuilds the media piece's view and arms a 33 ms redraw deadline while a tree asks for it.

**Tech Stack:** Rust (toolchain of `celestina/rust-toolchain.toml`), femtovg, taffy, zbus (fake player).

**Spec:** `docs/superpowers/specs/2026-11-30-celestina-now-bar-design.md` (read "Bar capsule", "Waves", "Title marquee", "Cost gate").

## Global Constraints

- Work in `CELESTINA.worktrees/celestina-CEL-D-035` (`scripts/worktree.sh open celestina CEL-D-035` from the canonical checkout, after `STYLE-ICONS-3` is on `main`; stack with `--from unit/celestina-style/STYLE-ICONS-3` if it is not). Read `AGENTS.md`, `celestina/AGENTS.md` first.
- Ledger row in `celestina/docs/plans/active/2026-11-25-cel-tracks.md`: `CEL-D-035 | celestina: | active`, kind milestone, only this row changes. Evidence `celestina/docs/evidence/<date>-cel-d-035-now-bar.md`. `VAL-CEL-D-035` row (pending) in `celestina/VALIDATION.md`. Never write a `VAL` status.
- Repository text in English. Product copy only in `celestina/src/copy.rs`. No tooltips. Dark scheme only.
- No colour or number literal for a token that exists: colours through `Role`.
- Fast checks from `celestina/`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo +1.100.0 clippy --workspace --all-targets --locked -- -D warnings` (use the runner's current stable), `cargo test --workspace --locked`; from the root `bash scripts/check-architecture-contract.sh`.
- Safety: never run any `celestina` binary against the live session, never `niri msg`. Nests only (`scripts/dev-session.sh --own-bus` or `smoke.sh`) under `env -i`, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, a guard that aborts if `NIRI_SOCKET` or the bus are the host's, fake `wpctl`/`pactl`, a fake MPRIS player only; `timeout -k 60 2700`; never `pkill -f`; use `~/.local/lib/celestina/niri`. Kit to copy: `/home/toni/CODIGO/spikes/nest-kit-cel-d-031/` (retarget to `~/.cache/cel-d-035-nest`). Build outside `env -i`; private target `~/.cache/cel-d-035-tgt`. Never run a smoke while another session runs one or lands (`pgrep -af 'smoke.sh|land-unit.py'`).
- femtovg: mark contours solid (`fv_path` does), never emit a repeated point (it spikes the fringe), never cross two contours on translucent glass.
- Sensitive unit (touches `celestina/scripts/`): up to 3 review rounds.
- Other sessions: `CEL-D-033` and `CEL-D-034` also edit `app.rs`, `copy.rs`, `VALIDATION.md`, the ledger. Whoever lands second rebases.

## Review Focus

- A player flapping between playing and paused many times a second: no leaked deadline, level and clock stay finite (Task 2 test).
- Hostile titles (10 000 chars, newlines, RTL, emoji): one line, bounded, no panic (Task 4 test).
- A narrow output or a long start capsule: the Now Bar disappears and nothing overlaps (Task 3 test).
- Media on two outputs with one covered by a fullscreen window: the hidden one draws nothing (check in the nest, Task 6; record the result).
- The player leaving while its menu is open: capsule and window go without a stuck deadline (Task 5 test).

---

### Task 1: Paint primitives

**Files:**
- Create: `celestina/crates/celestina-paint/src/wave.rs`, `celestina/crates/celestina-paint/src/marquee.rs`
- Modify: `celestina-paint/src/{lib.rs,theme.rs,painter.rs,backend.rs}`

**Interfaces:**
- Produces:
  - `Role::{AccentLink, GlyphDevice, MediaScrim, MediaProgress, MediaProgressTrack, MediaArtworkStart, MediaArtworkMid, MediaArtworkEnd}`, appended after `Success`; `Theme` fields of the same names from `Scheme`; `Role::ALL` has 32.
  - `wave::Layer { pub l1: f32, pub l2: f32, pub speed: f32, pub phase: f32, pub role: Role, pub alpha: f32 }`, `pub const LAYERS: [Layer; 3]` with the spec's table.
  - `wave::path(layer: &Layer, x0: f32, x1: f32, base: f32, amplitude: f32, step: f32, t: f32) -> ShapePath`: closed, from `(x0, base)` along the crest to `(x1, base)`; empty when `x1 - x0 < step`, or any input is not finite; consecutive points differ by at least 0.01.
  - `marquee::{HOLD: Duration = 2 s, SPEED: f32 = 30.0, GAP: f32 = 48.0, FADE: f32 = 20.0}`
  - `marquee::offset(run: Duration, text_w: f32, box_w: f32) -> f32`: 0 when the text fits; else with `span = text_w + GAP`, `period = HOLD + span / SPEED`, `max(0, (run mod period) - HOLD) * SPEED`, capped at `span`.
  - `marquee::slices(quad: GlyphQuad, window: Rect, left: bool, right: bool) -> Vec<(f32, GlyphQuad)>`: the quad cut to `window`, split into 2 px strips inside each 20 px fade band, each with its alpha (0 at the edge, 1 at 20 px), texture coordinates cut in proportion; one `(1.0, quad)` outside the bands.
  - `Painter::glyphs_windowed(&mut self, run: &TextRun, x: f32, y: f32, color: Color, window: Rect, left: bool, right: bool)`: groups strips by alpha and draws each group once.
  - `Painter::fill_gradient(&mut self, rect: Rect, radius: f32, from: (f32, f32), to: (f32, f32), stops: &[(f32, Color)])` (femtovg `Paint::linear_gradient_stops`).

- [ ] **Step 1: Failing tests** (`wave.rs`, `marquee.rs`, `theme.rs`)

```rust
#[test]
fn a_wave_closes_on_its_base_and_stays_within_its_amplitude() {
    let p = path(&LAYERS[0], 10.0, 210.0, 40.0, 11.0, 3.0, 1.25);
    let b = p.bounds().expect("bounds");
    assert!(b.x >= 10.0 - 0.01 && b.x + b.w <= 210.0 + 0.01);
    assert!(b.y >= 29.0 && b.y + b.h <= 40.0 + 0.01);
}
#[test]
fn a_wave_never_repeats_a_point() { /* flatten(1), every neighbour pair >= 0.01 apart */ }
#[test]
fn a_degenerate_wave_is_empty() { /* x1 == x0, NaN amplitude */ }
#[test]
fn a_title_holds_two_seconds_then_runs_and_restarts() {
    assert_eq!(offset(Duration::from_millis(1999), 300.0, 190.0), 0.0);
    assert_eq!(offset(Duration::from_secs(3), 300.0, 190.0), 30.0);
    let period = Duration::from_secs_f32(2.0 + 348.0 / 30.0);
    assert_eq!(offset(period, 300.0, 190.0), 0.0);
    assert_eq!(offset(Duration::from_secs(3), 190.0, 190.0), 0.0);
}
#[test]
fn slices_cut_to_the_window_and_fade_only_the_asked_edges() { /* quad across the right edge: no strip past it; alphas decrease; left=false leaves the left band at 1.0; texture s proportional */ }
```

- [ ] **Step 2:** `cargo test -p celestina-paint` → fails (unresolved names).
- [ ] **Step 3:** Implement; `fill_gradient` and `glyphs_windowed` sit beside `fill_vertical_gradient` and `glyphs`.
- [ ] **Step 4:** `cargo test -p celestina-paint` → pass.
- [ ] **Step 5:** Commit `celestina-maintenance: Add the wave, marquee and gradient primitives of the painter`.

### Task 2: Moving nodes in the tree

**Files:**
- Create: `celestina/crates/celestina-ui/src/ambient.rs`
- Modify: `celestina-ui/src/{lib.rs,view.rs,tree.rs,reconcile.rs,paint.rs,layout.rs}`

**Interfaces:**
- Consumes: Task 1.
- Produces:
  - `pub enum WaveShape { Band { amplitude: f32 }, Progress { fraction: f32 } }` (`Progress` is drawn as the spec says; `CEL-D-036` uses it).
  - `ViewKind::Waves { playing: bool, shape: WaveShape }`, `view::waves(key, playing, shape) -> View`.
  - `ViewKind::Marquee { text: String, style: TextStyle, playing: bool }`, `view::marquee(key, text, style, playing) -> View`. The view sizes the node; the text measures nothing.
  - `ambient::Clock { run: Duration, since: Option<Instant> }` with `fn run_at(&self, now) -> Duration`, `fn set(&mut self, moving: bool, now)`, `fn reset(&mut self)`.
  - `pub const AMBIENT_FRAME: Duration = Duration::from_millis(33)`.
  - `Tree::ambient_wait(&self, now: Instant) -> Option<Duration>`: `Some(AMBIENT_FRAME)` when a shown, not leaving node with effective opacity > 0 is a playing `Waves`, or a playing `Marquee` whose shaped text is wider than its rect; always `None` under reduced motion.
- Rules: a slot holds a `Clock` and a `level: Animated` (1.0 playing, 0.18 else, over the theme's slow step; instant under reduced motion; part of `Slot::is_animating`). `Waves` keeps `run` across pauses. `Marquee` resets on pause and on a text change. Reduced motion never sets `since`; a reduced `Marquee` draws one ellipsised line.
- Painting: `Band` paints the three layers between 8 % and 92 % of the rect, base at its bottom, then the 1 px line; clip is the parent's. `Progress` as the spec's "Menu" progress bullet.

- [ ] **Step 1: Failing tests**

```rust
#[test] fn a_playing_wave_asks_for_a_frame_and_a_paused_one_does_not() {}
#[test] fn reduced_motion_never_asks_and_never_advances() {}
#[test] fn a_hidden_or_transparent_wave_asks_for_nothing() {}
#[test] fn the_wave_clock_stops_in_pause_and_resumes_where_it_was() {
    // play 1 s, pause 5 s, play 1 s → run_at == 2 s
}
#[test] fn the_marquee_clock_restarts_on_pause_and_on_a_new_title() {}
#[test] fn flapping_play_state_keeps_level_in_range_and_the_clock_monotonic() {
    // 200 toggles 5 ms apart
}
#[test] fn a_title_that_fits_asks_for_no_frame() {}
```

- [ ] **Step 2:** `cargo test -p celestina-ui` → fails.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `cargo test -p celestina-ui` → pass.
- [ ] **Step 5:** Commit `celestina-maintenance: Add the wave and marquee nodes and their motion clock`.

### Task 3: The fifth bar slot

**Files:** `celestina/src/bar/{view.rs,layout.rs,silhouette.rs}`, `src/island/{bar_tree.rs,open_piece.rs,sheets.rs}`, `src/sheet/geometry.rs`

**Interfaces:**
- Produces:
  - `bar::view::MEDIA_ZONE: usize = 4`, `pub const NOW_BAR_W: f32 = 282.0`, `ZoneViews.media: Option<View>`; every `[_; 4]` and `0..4` over zones becomes five.
  - `Zones::build`: the piece id `media`, listed in any zone, goes to the media slot and to no other; owners and cells follow zone 4.
  - The media capsule: the piece's view at 282 × 40 in a row keyed `zone_key(4)`, no padding, `haze(theme.radius_lg)`; pieces are not forced to `PILL_H`.
  - `ZoneWidths.media`, `Placement.media: Option<Rect>`: x is `start.right + min_gap`, or `edge_margin` without a start capsule; `None` unless `x + w <= left_edge - min_gap`, where `left_edge` is the centre-left capsule's x or the Island's. Start, centre and end are placed as today.
  - `Edge::Lead`, `Edge::of_zone(4) == Edge::Lead`: window x = `piece.x - PIECE_LEAD`, then the surface margin clamp only.

- [ ] **Step 1: Failing tests**

```rust
#[test] fn the_media_piece_takes_its_own_slot_from_any_zone() {}
#[test] fn the_now_bar_sits_after_the_start_capsule_at_the_gap() {
    // 2560 wide, start 150 → media.x == 16 + 150 + 12, w == 282
}
#[test] fn without_a_start_capsule_it_sits_at_the_edge_margin() {}
#[test] fn it_is_left_out_when_its_whole_width_does_not_fit() {}
#[test] fn no_capsules_overlap_on_any_output_width_with_a_now_bar() {} // extend assert_clear
#[test] fn a_lead_window_starts_16_before_its_piece_and_stays_on_the_surface() {}
```

- [ ] **Step 2:** `cargo test -p celestina --lib -- bar:: geometry` → fails.
- [ ] **Step 3:** Implement. Check by reading that blur bands, input region, cells, pill, glide and `glass_paths` all iterate the new zone.
- [ ] **Step 4:** `cargo test -p celestina --lib` → pass.
- [ ] **Step 5:** Commit `celestina-maintenance: Add the bar slot of the media capsule`.

### Task 4: The piece

**Files:** `celestina/src/pieces/media.rs`, `src/pieces/tests_support.rs` if needed

**Interfaces:**
- Consumes: Tasks 2 and 3; `launcher::view::fit_end` is not needed (the node ellipsises).
- Produces:
  - `pub struct BarSignature { pub playing: bool, pub line: String, pub cover: Option<PixmapId> }`, `bar_signature(&MediaState) -> Option<BarSignature>`.
  - View: root `view::row(Key::named("media-now"))` 282 × 40, not interactive, children in paint order: `waves(Key::named("media-waves"), playing, Band { amplitude: 11.0 })` absolute 0,0 282 × 40; open row keyed `key()` (`Key::named("media")`), absolute 2,4 234 × 32, padding left 4, gap 10, radius 16, interactive and focusable, holding the 28 × 28 cover (`view::picture` radius 14, or the `control_fill` disc with `music` 16) and `marquee(..)` 190 wide; `pause_key()` = `Key::named("media-pause-button")`, absolute 242,4 32 × 32, radius 16, interactive, focusable, one 16 px glyph `media-pause-fill` / `media-play-fill`.
  - `activate`: `(key(), Primary)` → `OpenPage(MEDIA)`; `(pause_key(), Primary)` → `Media(PlayPause)`; `Middle` on either → `Media(PlayPause)`; else `None`. `LINE_GRAPHEMES = 96`.
  - The button's accessible name is `copy::MEDIA_PAUSE` / `copy::MEDIA_PLAY`; add it where `Media::label` is consumed.

- [ ] **Step 1: Failing tests** replacing the old ones: nothing without a shown player; the tree of the spec's rects (lay out with `fake_measure`, assert every rect of the spec table); the gestures table above; cover vs disc; `position` does not change the signature, `cover` does; a 10 000-char title with `\n` gives one line of 96 graphemes.
- [ ] **Step 2:** `cargo test -p celestina --lib -- pieces::media` → fails.
- [ ] **Step 3:** Implement and delete `LINE_W`, `GLYPH`, `HIT_PAD`, the old line.
- [ ] **Step 4:** pass.
- [ ] **Step 5:** Commit `celestina-maintenance: Replace the media line of the bar with the capsule's contents`.

### Task 5: Island wiring

**Files:** `celestina/src/island/mod.rs`, `src/island/tests/` (new `now_bar.rs`, registered like its siblings)

**Interfaces:**
- Produces: `Island::ambient_wait(&self, now) -> Option<Duration>`, the least of the bar tree's, the open sheet body's and the Island page tree's (the last two only while painted); `frame` calls `cx.ctl.redraw_after(wait)` when `Some`, never `request_redraw` for it.

- [ ] **Step 1: Failing tests:** playing with a placed bar → `Some(33 ms)`; paused → `None`; reduced → `None`; duty off, player gone, capsule not placed → `None`; player leaving with the `"Medios"` sheet open → `None` once faded; a position tick still redraws no bar node (existing test adjusted); a cover arriving redraws the bar once.
- [ ] **Step 2:** fail. **Step 3:** implement. **Step 4:** `cargo test --workspace --locked` → pass; clippy both toolchains.
- [ ] **Step 5:** Commit `celestina-maintenance: Draw the moving media capsule at thirty frames a second`.

### Task 6: Smoke, nest check, cost

**Files:** `celestina/examples/fake-mpris-player.rs`, `celestina/scripts/{smoke-media.sh,smoke/media.sh}`, `celestina/README.md`, `celestina/STATUS.md`, `VALIDATION.md`, evidence

- Fake player: optional fourth argument `playing` → `PlaybackStatus` `Playing`; `play_pause` toggles it and emits the change.
- New run `playing` in `smoke/media.sh` (shell 9 s, one output, page never opened): fail unless `frames` of the metrics line is between 90 and `30 * 9 + 40`; the `steady` run's `rest_frames <= 2` stays the proof that paused costs nothing.

- [ ] **Step 1:** Write the run; execute it against the `main` binary and see it fail (too few frames).
- [ ] **Step 2:** `timeout -k 60 2700 sh scripts/smoke.sh --binary ~/.cache/cel-d-035-tgt/release/celestina --only bar,media` → pass.
- [ ] **Step 3:** Cost: nest, one output, 60 s playing then 60 s paused; record shell CPU seconds (`/proc/PID/stat`), nested niri CPU seconds, `frames`, `cpu_p50_ms`, `cpu_p99_ms`. Apply the spec's gate.
- [ ] **Step 4:** Nest captures at scale 1.0 and 1.5: playing long title, short title, paused, no cover, reduced motion, menu open (old menu), narrow output; compare with the preview; scan wave frames at 8× for fringe spikes; check two outputs with one fullscreen.
- [ ] **Step 5:** Documents, ledger row, evidence (commands, exits, numbers, what was not run). `bash scripts/check-architecture-contract.sh`.
- [ ] **Step 6:** Commit `celestina-maintenance: Add the smoke, evidence and validation of the media capsule`.

### Review and landing

- `/simplify` in the session, then `CEL-D-035.R`: `/code-review` high, a model other than the implementers'.
- Landing only with the author's direct permission: `python3 scripts/land-unit.py unit/celestina/CEL-D-035 --kind milestone --smoke bar,media --summary "Replace the media line of the bar with a capsule of its own after the start capsule, with the round cover, a running title, play or pause and moving waves (the author's request of 2026-11-30; Now Bar preview version 5)"`.
