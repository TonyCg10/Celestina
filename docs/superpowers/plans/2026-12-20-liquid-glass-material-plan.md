# Liquid glass material Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (chunks that write code) or superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** every surface the Rust stack paints uses the approved liquid glass material (liquid base with lit, refracting rim; strong untinted plates; matte white text with ink; colours B; radii B; local knee for 4.5:1), and every value of it is a setting in Cuprita's new `Material` section, applied live.

**Spec:** `docs/superpowers/specs/2026-12-20-liquid-glass-material-design.md` (approved values, decisions, configurability). Read it first; this plan does not repeat its tables.

**Approved previews:** `/home/toni/CODIGO/previews/2026-12-18-vidrio-liquido/index.html` v28 (§0e Cuprita page A, §0d local knee, §0c colours B, §0r radii B, B1 scenes). Nest prototype: `/home/toni/CODIGO/docs/planes/2026-12-18-vidrio-liquido-prototipo-niri.md` §9, patch `/home/toni/CODIGO/docs/parches-prototipos/niri-vidrio-liquido.patch` (base `c93d17b0`), screenshots `/home/toni/CODIGO/previews/2026-12-18-vidrio-liquido/nido/`.

## Deliveries → chunks

| Delivery | Repo | Chunks | Landings |
|---|---|---|---|
| **U12 · Melibea liquid effect** | NIRI-MELIBEA | U12.1 brightness + layer corner clip; U12.2 refraction (incl. xray); U12.3 local knee; U12.4 plates and overlays by subsurface stacking | 1 (merge to fork `main`). Install waits for the author |
| **LIQ-1 · liquid glass material** | CELESTINA | 1 tokens, contract, DESIGN.md; 2 settings files; 3 Wayland subsurfaces; 4 theme and paint; 5 toolkit host; 6 shell; 7 Cuprita `Material`; 8 packaging, validation | 1 |

Two landings because the compositor is another repository (as U06–U11). Switching the running niri binary and adding the `include` line to `~/.config/niri/config.kdl` wait for the author's word. No other landing without asking.

The deliveries run in parallel in two sessions: LIQ-1 compiles and tests without U12 (the protocol does not change); only seeing it on screen needs U12.

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session U12 | Opus 5.5 | medium (high if the xray or damage path sticks) | blend shader, render tree, damage |
| U12.1–U12.4 | Opus (session itself) | medium | shader and render code; the prototype diff is the start |
| U12.R review | Sonnet 5.5 | high | other than the implementer; `/code-review` |
| Session LIQ-1 | Opus 5.5 | medium | security-path unit (polkit, keyring repaint), landing tooling (contrast guard) |
| 1 tokens, contract, DESIGN.md | Sonnet 5.5 subagent | medium | data, generator and guard script, rule text |
| 2 settings files | Sonnet subagent | medium | file owner pattern already exists (`appearance.rs`) |
| 3 Wayland subsurfaces | Sonnet subagent | high | commit order and sync with the parent; raise reasoning before model |
| 4 theme and paint | Sonnet subagent | medium | wide but mechanical: constants to theme, two new paint helpers |
| 5 toolkit host | Sonnet subagent | high | plate rectangles from layout, overlays, live reload |
| 6 shell | Sonnet subagent | medium | haze path swap; polkit and keyring only repaint |
| 7 Cuprita `Material` | Sonnet subagent | medium | one section on existing patterns |
| 8 packaging, validation | session | medium | text and a sample file |
| LIQ-1.R review | Opus 5.5 | high | sensitive unit; other than the implementers; up to 3 rounds |

Fable not used. Raise reasoning before model. Evidence records model, reasoning, rounds and defects per chunk.

## Global constraints (both deliveries)

- `CARGO_BUILD_JOBS=3`; at most two sessions compiling. Load < 8 before a battery.
- Chunk = one commit, checked only by `cargo check -p <crate>` and `cargo test -p <crate> <filter>` (fork: `cargo check`, `cargo test <filter>`). Battery, `/simplify`, review and landing once per delivery.
- No smoke, nest or screenshots, except: LIQ-1's landing runs the smoke's security phases (polkit and keyring repaint). Evidence lists what nobody saw on screen.
- No new dependency without the author's approval. `wp_viewport` and `wl_subcompositor` come from crates already in `celestina/Cargo.lock` (`wayland-protocols`, `smithay-client-toolkit`).
- No value of the material as a literal in a paint or layout path: tokens give defaults, settings override (spec, "Everything configurable").
- Every new source file starts with a one- or two-line header. Comments only for what code does not say.
- Subagent briefs: the chunk text copied from here, files, rules, commands; "do not read the landing contract or the ledger, do not write plans, do not run clippy, the battery or smoke".

---

## U12 · Melibea: liquid effect

> The U12 session copies this section, from this heading to "VAL-U12", unchanged to `NIRI-MELIBEA/docs/plans/U12-liquid-glass.md` (untracked, as U11), with `# U12 · liquid glass (copy of the approved plan section, 2026-12-20)` and the spec path on top, and appends a "State" section at the end.

Worktree: `git -C /home/toni/CODIGO/NIRI-MELIBEA worktree add ../NIRI-MELIBEA.worktrees/U12 -b U12 main`. Start by applying the prototype patch (`git apply --3way`) as the first commit's base and split it into the chunks below; record `main`'s baseline failures before the first change.

Checks: `cargo +nightly fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (once, all chunks done).

Config (all on the `background-effect` block of window and layer rules; every new field defaults to today's behaviour so an upstream config is unchanged):

| Option | Type, default | Meaning |
|---|---|---|
| `brightness` | f64, 1.0 | multiplies the effect's colour |
| `refraction` | f64 px, 0 (off) | inward reach of the edge displacement |
| `refraction-band` | f64 px, 30 | band width, capped at 0.3 × shorter side |
| `refraction-thin` | f64, 0.4 | factor for surfaces under 60 px tall |
| `knee` | bool, false | hue-keeping luma knee after brightness |
| `knee-start` / `knee-ceiling` | f64, 0.30 / 0.42 | the curve (spec, "Local knee") |
| `plate-passes`, `plate-offset`, `plate-saturation`, `plate-brightness`, `plate-radius` | as blur options; unset = no plate effect | strength for subsurfaces placed below their parent |

### U12.1 brightness and layer corner clip
**Files:** `niri-config/src/appearance.rs`, `src/render_helpers/background_effect.rs`, `src/render_helpers/shaders/postprocess.frag`, `src/render_helpers/shaders/mod.rs`, `src/layer/mapped.rs`.
- [ ] `brightness` option parsed and merged like `saturation`; applied in the post-process pass. Test: config parse and merge (`niri-config` tests).
- [ ] Layer effect clipped by `geometry-corner-radius` (prototype fix). Test or a render-element unit check if one exists; else note it unseen.
- [ ] Commit `Add brightness to the background effect and clip layer effects to their corners`.

### U12.2 edge refraction
**Files:** `src/render_helpers/shaders/effect_clip.frag`, `src/render_helpers/framebuffer_effect.rs`, `src/render_helpers/xray.rs`, `niri-config/src/appearance.rs`.
- [ ] Options `refraction`, `refraction-band`, `refraction-thin`. Shader: in the band along the rounded outline, sample up to `refraction` px inward with quadratic fall-off (prototype code).
- [ ] The xray path too (prototype skipped it).
- [ ] Commit `Refract the background effect along the rounded edge`.

### U12.3 local knee
**Files:** `effect_clip.frag` (after brightness), `niri-config/src/appearance.rs`.
- [ ] `knee`, `knee-start`, `knee-ceiling`. `l = dot(rgb, vec3(0.2126, 0.7152, 0.0722))` on sRGB values; `rgb *= knee(l) / l` (spec formula). Test: config parse; a CPU reference of `knee()` in Rust shared with the shader constants is optional.
- [ ] Commit `Cap bright backgrounds under the effect with a hue-keeping knee`.

### U12.4 plates and overlays by stacking
**Files:** `src/handlers/background_effect.rs`, `src/window/mapped.rs`, `src/render_helpers/background_effect.rs`, `niri-config/src/appearance.rs`.
- [ ] A direct subsurface of a window or layer with its own blur region gets its own effect: **below** the parent → `plate-*` strength (clipped by `plate-radius`); **above** → the parent's base strength (liquid). No xray for plates (prototype).
- [ ] Open items from the prototype: damage when a plate moves or resizes, `surface_anim_scale` (open and resize animations), overview scale, nested subsurfaces (only direct children get the effect; document it).
- [ ] Commit `Blur window subsurfaces as plates or overlays by their stacking`.

### U12.R
- [ ] Checks above once; `/simplify`; review Sonnet high `/code-review`, up to 2 rounds.
- [ ] Merge `U12` into fork `main` (fast-forward or merge commit as U11). Do not install, do not push without the author.
- [ ] Measure frames in a nest only if the author asks (spec target: ≤ 2 ms at 1280×700, prototype 1.78 ms).

### VAL-U12 (author, after install and a new login)
- With `celestina-material.kdl` included: windows show the clear liquid with refracting rims; settings windows show dark plates; a white wallpaper darkens under the liquid without a tint. `niri msg` shows no config error.

---

## LIQ-1 · Celestina: liquid glass material

Repo `/home/toni/CODIGO/CELESTINA`. Worktree `scripts/worktree.sh open suite LIQ-1` (branch `unit/suite/LIQ-1`). Before each area: `python3 scripts/agent-context.py PATH` and `code-map PATH`, then `rg`.

Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `LIQ-1`, prefix `suite:`, evidence `docs/evidence/2026-12-DD-liq-1.md`. The session reads `docs/contracts/landing.md` only when it lands. Security-path unit: review up to 3 rounds; landing waits for the smoke's security phases.

### Chunk 1: tokens, contrast contract, DESIGN.md
**Files:** `celestina-style/tokens.toml`, `celestina-style/scripts/gen-tokens.py`, `celestina-style/scripts/test-gen-tokens.py`, `celestina-style/scripts/check-contrast-contract.py`, `celestina-rs/crates/celestina-tokens/src/generated.rs` (generated), `celestina-style/DESIGN.md`.
- [ ] New `[material]` table with every default of the spec (liquid, rim, ink, knee, plates, refraction); `[radius]` window 32, inset 12, lg 20, row 12; spacing scale; `weightBody = 500`, `weightTitle = 500`; `textMuted`/`textFaint`/`textMutedFloating` = `#f7f8fc`; `surfaceSelected` = white 10 %; hover roles white (`contentHover`, `surfaceHover`, `controlHover`); remove `[tint]` hover alphas and their derivations; accent unchanged.
- [ ] Regenerate (`gen-tokens.py`, `--check` clean); fix `test-gen-tokens.py:54` (selected derivation).
- [ ] `check-contrast-contract.py:233-271`: replace the tint checks with: text on the liquid against the knee ceiling (pure white → ceiling → ≥ 4.5:1); text on the plate against white × plate brightness × liquid brightness (≥ 4.5:1); the Cuprita clamps (ceiling ≤ 0.42, plate brightness ≤ 0.58) checked as the worst case.
- [ ] `DESIGN.md`: rewrite §5.2 (no relief/no light → liquid, rim, refraction, plates), §5.3 where it covers glass, "Blue means selected and nothing else" → "Blue means on", remove the wallpaper tint paragraph and its known gap, text tones and weight. Language guard: Spanish only as quoted code spans.
- [ ] Commit `suite-feature: Describe the liquid glass material in tokens and rules`.

### Chunk 2: settings files
**Files:** `celestina-rs/crates/celestina-settings/src/{appearance.rs,look.rs,lib.rs}`, new `src/material.rs`, new `src/niri_material.rs`, tests in `tests/`.
- [ ] `appearance.toml` gains a `[material]` table (app side values of the spec); same line-preserving writer style as the root keys (keep unknown lines). Clamps from the spec. Retire `wallpaper_tint` (read and ignore an old key).
- [ ] `niri_material.rs`: writes `~/.config/niri/celestina-material.kdl` (atomic rename), the compositor values as `window-rule` and `layer-rule` `background-effect` blocks matching the suite's app-ids and layer namespaces (list them from today's `config.kdl` rules and `docs/projects.toml`). Owner of that file only.
- [ ] `Look` carries the material; `follow_look` delivers changes of it.
- [ ] Tests: round trip, unknown lines kept, clamps, the KDL text for the defaults (golden string).
- [ ] Commit `suite-feature: Keep the material settings and write the compositor's share`.

### Chunk 3: Wayland subsurfaces
**Files:** `celestina/crates/celestina-wayland/src/{surface.rs,runtime.rs,blur.rs,window.rs}`, new `src/subsurface.rs`.
- [ ] `wl_subcompositor` and `wp_viewporter` bound at start (absent → no plates, no overlays; the window falls back to today's single region).
- [ ] A child surface kind for **plates** (placed below the parent, empty: a 1×1 transparent `wl_shm` buffer scaled with `wp_viewport` to the rect) and **overlays** (placed above; same, used under the modal and in-window notices). Each owns a `BlurSurface` region with its corner radius.
- [ ] `SurfaceCtl` API: set the list of plate rects and overlay rects per frame; cache like `RegionCache`; synchronized mode so position changes land with the parent's commit.
- [ ] Tests: the rect diff cache, the commit order (unit-level, no compositor).
- [ ] Commit `suite-feature: Give windows plate and overlay subsurfaces with their own blur`.

### Chunk 4: theme and paint
**Files:** `celestina/crates/celestina-paint/src/{theme.rs,painter.rs,haze.rs,backend.rs}`, new `src/rim.rs`, `celestina/crates/celestina-ui/src/paint.rs`.
- [ ] `Theme` built from tokens + `Material` overrides (radii, spacing, weight, text tones, accent, selected and hover strengths, rim, ink). Remove `Theme::tinted`, `Painter.tones`/`set_tones`, `wash_takes_tone`.
- [ ] Replace `radius::*`/`spacing::*` constants and colour or alpha literals in paint and layout paths with theme fields (`rg` the crates; list the moved sites in the evidence).
- [ ] `rim.rs`: the rim (four strokes and the inner glow) with antialias, sizes and alphas from the theme. Shadow from the theme.
- [ ] Text ink: glyphs drawn twice (ink pass offset 0,1 with the theme's two shadows, then the text) only for text and glyphs on the liquid; plates and filled controls without ink. Measure the cost on the gallery in `cargo test` timing only if a bench exists; else note it.
- [ ] Fix the tests the explore listed: `theme.rs` `tinted_*`, `dark_matches_design_md`, the role table, tone tests; `celestina-ui/src/paint.rs` tone tests; controls tests that pin hover and selection roles.
- [ ] Commit `suite-feature: Paint the liquid material from a configurable theme`.

### Chunk 5: toolkit host
**Files:** `celestina/crates/celestina-app/src/{host.rs,host/windows.rs,modal.rs,notice.rs,label_popup.rs,app.rs}`, `celestina/crates/celestina-app-kit/src/menu.rs`, `host/tests.rs`, `app-kit/src/menu/tests.rs`.
- [ ] `Backdrop::of`/`glass`: with blur, no fill, the rim; without, `compositorGlassFallback` as today.
- [ ] Plates: cards and sidebars report their rects through layout to the frame; the host sends them as plate subsurfaces (chunk 3). Plates are not painted by the app except their 1 px edge (white 13 %).
- [ ] Menus, submenus, label popups: liquid only (`glass_fill` → none + rim). Modal and in-window notices: the app's own blur of the content under them (`Painter::blurred`) + rim; the modal keeps the `scrim` over the window (amended 2026-12-20: no overlay subsurface, spec "Decisions").
- [ ] Live material: `follow_look` → rebuild `Theme`, relayout, resend plates and regions.
- [ ] Fix `host/tests.rs:860-875` and menu tests.
- [ ] Commit `suite-feature: Build windows, menus and dialogs from the liquid material`.

### Chunk 6: shell
**Files:** `celestina/src/{bar,island,osd,launcher,notifications,overview,polkit,keyring}/`, `celestina/src/app.rs` (`set_tones` calls at 2697 and 5214).
- [ ] `haze`/`haze_path` → liquid + rim + ink; bar silhouettes keep their regions. Drop the tone plumbing.
- [ ] Polkit and keyring dialogs only repaint (no logic change); their tests stay green.
- [ ] Commit `celestina-feature: Paint the shell with the liquid material`.

### Chunk 7: Cuprita `Material`
**Files:** `cuprita/src/{section.rs,app.rs,copy.rs}`, new `cuprita/src/material/{mod.rs,view.rs,worker.rs,tests.rs}`, `cuprita/src/appearance/view.rs`.
- [ ] Section as preview v28 §0e A (spec lists cards, controls, ranges, copy). Writes through `celestina-settings` (both files) on the section's worker; live.
- [ ] Remove `"Color del fondo en la interfaz"` from Apariencia.
- [ ] Tests on the fake backend: each card's reset, the radius link, the clamps, the six swatches.
- [ ] Commit `cuprita-feature: Add the Material section`.

### Chunk 8: packaging and validation
**Files:** `celestina/packaging/niri/README.md`, new `celestina/packaging/niri/celestina-material.example.kdl`, `VALIDATION.md`, `cuprita/VALIDATION.md`, `STATUS.md`.
- [ ] How to switch: install U12's niri, add `include "celestina-material.kdl"` to `config.kdl`, open Cuprita once (writes the file).
- [ ] VAL rows: VAL-LIQ-1 material on the shell and a settings window on the author's wallpaper and a white one; VAL-LIQ-2 Cuprita `Material` live changes and resets; VAL-LIQ-3 polkit and keyring dialogs read well.
- [ ] Commit `suite-maintenance: Document the material switch and its checks`.

### LIQ-1.R
- [ ] `cargo fmt`, then `python3 scripts/session-checks.py <projects>` once.
- [ ] `/simplify` (session, no subagents); `stop-slop` on DESIGN.md, README and VALIDATION text.
- [ ] Review Opus 5.5 high `/code-review` against this plan, the spec and preview v28; up to 3 rounds.
- [ ] Land per `docs/contracts/landing.md` with the security phases. Evidence: models, rounds, defects, battery runs, what nobody saw (no smoke beyond security, no nest).
