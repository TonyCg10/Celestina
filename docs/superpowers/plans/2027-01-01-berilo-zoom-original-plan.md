# Berilo image zoom finds the original (BER-29) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or executing-plans. Checkboxes track progress.

**Goal:** the zoom shows the sharpest version of a picture, never stretched past its pixels.
**Architecture:** the house package shows and collects; a new package `berilo-zoom` ranks candidates; a
hidden sandboxed resolver view runs the rewrites, Image Max URL and the comparison.
**Spec:** `docs/superpowers/specs/2027-01-01-berilo-zoom-original-design.md` (read it whole).

## Delivery

| Delivery | Chunks | Landings |
|---|---|---|
| BER-29 | T0–T6, commits on `unit/suite/BER-29` | One, at the end |

Order T0 → T1 → T2 → T3 → T4 → T5 → T6. One worktree, one writer at a time.

| Chunk | Model (heuristic) | Reasoning | Reason |
|---|---|---|---|
| T0 resolver in CEF (gate) | Opus 5.6 | high | Unproven; isolation |
| T1 page side | Sonnet 5.6 | medium | One script, testable |
| T2 bridge and guard | Opus 5.6 | medium | Sensitive; hostile input |
| T3 resolver package | Sonnet 5.6 | high | Closed by T0 |
| T4 fetch and compare | Opus 5.6 | medium | Network from page hints |
| T5 per-site memory | Sonnet 5.6 | medium | Small |
| T6 settings, copy, docs | Sonnet 5.6 | medium | Small |
| Final review | Fable 5.2 | high | Neither implementer; critical security, allowed by the author |

## Global Constraints

- Worktree `CELESTINA.worktrees/suite-BER-29` (open). Declare the BER-29 row in
  `docs/plans/active/2026-11-25-cel-tracks-docs.md` before code. This spec and plan go with the first commit.
- Chunk proof, `CARGO_BUILD_JOBS=3`: `cargo check --manifest-path berilo/Cargo.toml -p <crate>`,
  `cargo test --manifest-path berilo/Cargo.toml -p <crate> <filter>`; `node --check` for scripts.
  No clippy, battery, smoke or nest in a chunk. The CEF harness only for T0 and T4, filtered
  (`sh berilo/scripts/cef-sistema.sh` once in this worktree).
- Never run Berilo or `rbw`. No new crate from outside the workspace. No change in `celestina/crates/**`.
- No `expect`/`panic`/`unwrap`, tests included. App package is under a 20k line cap: logic goes to
  `berilo-zoom`.
- Vendored file: exact bytes of spec "Third-party file", copy from `CODIGO/spikes/berilo-zoom/maxurl/`
  (re-download if gone; the SHA-256 must match).
- Spanish copy only in `berilo/copy`.

## Review Focus

- A page that sends thousands of search messages, or one with no pointer input: nothing is fetched.
- A candidate that is a placeholder, a logo or an error image with status 200: it never replaces.
- The pointer leaves before the answer: a late answer shows nothing.
- A `data:`, `blob:`, `http:` or private-file address as source: no fetch, today's behaviour.
- The resolver view crashes or answers nothing: the zoom still works with page candidates.

## Interfaces shared by all chunks

```
// berilo_zoom
pub struct Search { pub shown: String, pub width: u32, pub height: u32, pub named: Vec<String>, pub page: Vec<String> }
pub struct Candidate { pub url: String, pub kind: Kind }
pub enum Kind { Link, Srcset, LinkedPage, Rewrite, Rules }
impl Kind { pub fn needs_comparison(self) -> bool }   // false for Link and Srcset
pub fn order(search: &Search, rewritten: Vec<String>, remembered: Option<Kind>) -> Vec<Candidate>  // https only, deduped, shown removed, at most 8
pub fn same_picture(a: (u32, u32), b: (u32, u32), mean_diff: Option<u8>, a_url: &str, b_url: &str) -> bool
```

Bridge: page → Berilo `zoom-find` (token u32, shown ≤ 4096 B, width, height, named ≤ 8, page ≤ 4);
Berilo → page `zoom-found` `{"token": n, "urls": [{"url": "…", "kind": "…"}]}`;
page → Berilo `zoom-used` (token, kind) once a candidate is shown.

### T0: resolver view (gate)

**Files:** `berilo/engine/src/cef/resolver.rs` (new), `engine/src/seam.rs`, harness case `engine/tests/cef_harness_cases/resolver.rs`.
**Produces:** `Engine::resolve(&mut self, url: &str) -> u32`; `EngineEvent::Resolved { id: u32, urls: Vec<String> }`.

- [ ] Harness test `resolver_runs_rules_with_no_network`: resolving the spec's Wikimedia and Reddit samples answers their originals; a server on loopback sees no request; the sandbox probe passes for its renderer.
- [ ] Load the vendored file in a hidden view of its own request context (Worker, or the view's main world with `module` defined and no `window` use). How the script goes in and the answer comes out is this chunk's decision; `CdpCall` gains nothing without being written into the threat model.
- [ ] Measure inside CEF: load time, answer time, renderer RSS. Record in the evidence.
- [ ] **Gate:** if it cannot run isolated and without network, or the renderer passes 200 MB, stop and ask the author.
- [ ] Commit.

### T1: page side

**Files:** `berilo/paquetes/ampliador/ampliador.js`, `packages/src/lib.rs` (tests).

- [ ] Sizing: `k = min(innerWidth*size/100/nw, innerHeight*size/100/nh, 1)`; at `k == 1` the label is `"tamaño real · + / −"`.
- [ ] Show `currentSrc` at once for any image with an http(s) source that is at least 32 px on screen (the 1.5 rule goes).
- [ ] Collect `named` (image link, largest `srcset`/`source` entry) and `page` (same-origin linked page: `fetch`, `DOMParser`, `og:image`, `link[rel=image_src]`; once per link, 5 s, 2 MiB).
- [ ] Send `zoom-find`; on `zoom-found` try `urls` in order in an offscreen `Image`; swap on the first that loads larger in both sides and, unless `Link`/`Srcset`, keeps the aspect within 2 %. Token checked: a late answer is dropped.
- [ ] `node --check`; manual reading against Review Focus. Commit.

### T2: bridge and guard

**Files:** `engine/src/bridge.rs`, `engine/src/cef/page_script.rs`, `guard/src/lib.rs`, `guard/src/tests.rs`, `berilo/src/window/viewer.rs`.
**Produces:** `BridgeMessage::ZoomFind(Box<ZoomFind>)`, `ZoomUsed { token, kind }`; `Task::ZoomFind { view, frame, search }`.

- [ ] Tests: `a_search_without_pointer_input_is_dropped`, `a_search_of_a_foreign_frame_is_dropped`, `a_search_from_behind_is_dropped`, `an_oversized_search_is_dropped`, `one_search_a_resting_pointer`.
- [ ] Implement; the gesture is the window's own last pointer motion over that view within 2 s. Commit.

### T3: resolver package

**Files:** `berilo/zoom/` (new package `berilo-zoom`), `berilo/Cargo.toml`, `docs/projects.toml` inputs, `berilo/zoom/third-party/maxurl/{userscript_smaller.user.js,LICENSE.txt}`.

- [ ] Tests for `order` (https only, dedupe, cap 8, remembered kind first) and `same_picture` (ratio 2 %, mean 12, stem fallback).
- [ ] Generic rewrites in Rust: `pub fn rewrites(url: &str) -> Vec<String>`; tests for `-800x450`, `?w=200`, `/thumb/a/ab/F.jpg/280px-F.jpg`.
- [ ] Wire: `zoom-find` → `rewrites` + `Engine::resolve` → `order` → `zoom-found`. Resolver silent after 1 s: answer without it. Commit.

### T4: fetch and compare

**Files:** `engine/src/cef/fetch.rs`, `engine/src/cef/resolver.rs`, `berilo/src/window/viewer.rs`, harness case.

- [ ] Fetch the shown image and each `needs_comparison` candidate (8 MiB, 5 s, at most 4); the resolver view decodes both and returns sizes and mean difference.
- [ ] `zoom-found` carries only candidates that pass `same_picture`; `Link`/`Srcset` pass without a fetch.
- [ ] Harness test `a_logo_never_replaces_the_thumbnail` over loopback. Commit.

### T5: per-site memory

**Files:** `berilo/profiles` or `berilo/data` (next to the zoom levels), `berilo/src/window/viewer.rs`.

- [ ] Domain → `Kind`, at most 512, `perfiles/<p>/ampliador.toml`; not written with history off; cleared with history. Tests for those three. Commit.

### T6: settings, copy, documents

**Files:** `berilo/settings`, `berilo/copy`, `settings-ui` row, threat model, `berilo/VALIDATION.md`, `berilo/STATUS.md`.

- [ ] Settings of the spec; off-switch tests (`originals` off sends no `zoom-find` work; `linked_page` off fetches no page).
- [ ] Threat model: spec "Security changes"; fix the stale `viewer` row (`image_zoom_size`, 0/1/2 → `image_zoom_percent`).
- [ ] VALIDATION rows `VAL-BER-29-1..5`: srcset page; thumbnail → photo page; X or Reddit; small-only image says `"tamaño real"`; both switches off. Commit.

## Close

Battery once: `cargo fmt`, `python3 scripts/session-checks.py berilo`. `/simplify`, evidence, final review
(2 rounds at most; 3 as it touches security), then land with
`python3 scripts/land-unit.py unit/suite/BER-29 --kind maintenance --summary "Add original-resolution image zoom to Berilo"` on the author's word.
