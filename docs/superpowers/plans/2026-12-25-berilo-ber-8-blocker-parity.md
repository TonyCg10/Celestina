# BER-8: Berilo's blocker at uBlock Origin's default level

Unit `BER-8`, ledger `docs/plans/active/2026-11-25-cel-tracks-docs.md`, branch `unit/suite/BER-8`,
kind `maintenance`. The author's report (2026-12-25): "el bloqueador de anuncios es muy laxo,
bloquea menos que ublock". Threat model: `docs/superpowers/specs/2026-12-20-berilo-threat-model.md`
5.7 already allows bundled scriptlets (no `trusted-`), `removeparam` and `csp`. Nothing visible in
Berilo's own UI changes (the list names are not shown anywhere), so no preview.

## Diagnosis (measured 2026-12-25 on copies of the author's lists)

| Gap | Measure |
|---|---|
| `ublock-filters` is `filters.txt`, whose 10 `!#include` lines are not followed | 5 884 rules instead of 24 068 (`filters.min.txt`); 2 355 scriptlet rules instead of 9 530 |
| uBO privacy, quick fixes, unbreak, Peter Lowe's, URLhaus missing | Peter Lowe's: 42 % of its 3 571 hosts pass; URLhaus: 2 330 of 2 331 pass |
| `ublock-badware` feeds the phishing engine only | its 4 700 non-host rules (paths, cosmetics, scriptlets) never apply |
| `!#if` blocks not evaluated | both branches of 301 blocks kept (`env_safari`, `ext_ubol`, `env_mobile` …) |
| Every `##+js` rule dropped, no resources | 0 bytes injected on `youtube.com`; ~10 700 rules across uBO lists |
| Generic simple cosmetics (`##.x`, `###x`) never applied | 13 076 in EasyList; `hiding_css` only returns the 451 complex ones |
| Procedural cosmetics (`:has-text`, `:upward`, `:remove()` …) ignored | 294 in EasyList, 748 in uBO filters |
| `$removeparam` ignored (`rewritten_url` unused) | 290 rules, most on documents |
| `$csp`, `responseheader()` | 95 and 6 rules; CEF cannot edit response headers |
| `##^` HTML filtering | dropped; uBO on Chromium drops it too (`cap_html_filtering` false) |
| Caps, shield | no list near a cap (largest 2.2 MB, 85 k rules); shield keys unchanged |

## Decisions

- D1 Sources: uBO's nine default lists. uBO lists by their `.min.txt` URL on
  `ublockorigin.github.io/uAssets/filters/` (includes resolved upstream). Peter Lowe's in
  `hostformat=adblockplus`. URLhaus `urlhaus-filter-agh-online.txt`. `phishing-filter` stays.
- D2 `Source.feeds` becomes two flags. Badware and URLhaus feed both engines; the phishing engine
  still takes host-anchored block rules only (5.7 unchanged).
- D3 `!#if` evaluated as uBO on desktop Chromium: true `env_chromium`, `ext_ublock`,
  `cap_user_stylesheet`; every other token false; `!`, `&&`, `||`; nesting; `!#else`, `!#endif`.
  An unbalanced block closes at the list's end.
- D4 Generic cosmetics: `Lists` keeps the classes and ids that lead generic `##` selectors; one
  sheet from `hidden_class_id_selectors` is built with the lists. A URL with `generichide` gets only
  its specific selectors; a URL with exceptions gets a sheet built with them. Cap 60 000 selectors.
- D5 Procedural: `config` carries `procedural` (adblock's JSON, at most 2 000 entries, 4 KiB each).
  The page script runs them: `css-selector`, `has-text`, `matches-attr`, `matches-css`(`-before`,
  `-after`), `matches-media`, `matches-path`, `min-text-length`, `upward`, `xpath`; actions hide,
  `remove`, `style` (same refusals as 5.7), `remove-attr`, `remove-class`; on load and on DOM
  changes, at most every 100 ms.
- D6 `removeparam`: the resource filter answers `Allow`, `Block` or `Rewrite(url)`. Documents can be
  rewritten, never blocked. A rewrite keeps scheme, host and path; CEF redirects with `set_url`.
- D7 Scriptlets at document start, in the renderer:
  - uBO 1.78.2 `src/js/resources/*.js`, extracted statically (no uBO code runs) by
    `berilo/blocker/scriptlets/extract.py` into `berilo/blocker/scriptlets/ubo-1.78.2.json`
    (adblock `Resource`s, `fn/javascript`); `requiresTrust` ones left out; file SHA-256 pinned in
    Rust and checked by a test; `node --check` on every function at extraction.
  - The browser puts the scriptlet rules (`##+js`, `#@#+js`, at most 4 MiB) and the profile's
    shield-off sites in `extra_info` of every `CreateBrowser`. The renderer's `OnBrowserCreated`
    builds a small adblock engine with the bundled resources (cached by content hash).
  - `OnContextCreated`: unless the frame's site or the top site is shield-off, the frame URL's
    `injected_script` runs, wrapped as `(function(){const scriptletGlobals={};…})()`, before the
    page's scripts.
  - Shield toggle: `berilo-shield` (off sites) goes to every frame of every view; the renderer
    updates its set. `FrameReady` says whether scriptlets ran; a shield-off frame that ran them
    reloads its view once (at most once per 10 s), for a renderer made before the toggle.
- D8 Left: `$csp`, `responseheader()` (no response-header hook in CEF), `$redirect` bodies (the
  request stays blocked, as today), strict blocking of documents on ad hosts, cosmetic sheet at
  document start (it still comes on `FrameReady`).

## Chunks (one delivery, one landing)

| Chunk | What | Files | Model (heuristic estimate) |
|---|---|---|---|
| BER-8.1 | D1–D4, D6, parity fixture test | `berilo/blocker/src/*`, `berilo/engine/src/cef/{filters,client}.rs`, `berilo/engine/src/seam.rs` | Opus 5.5 medium (this session) |
| BER-8.2 | D7 extractor and vendored resources | `berilo/blocker/scriptlets/*` | Sonnet 5.5 medium (subagent) |
| BER-8.3 | D7 renderer delivery and shield sync | `berilo/engine/src/cef/{mod,bridge_cef}.rs`, `berilo/blocker/src/page.rs`, `berilo/src/{main.rs,guard/*}`, harness | Opus 5.5 medium (this session) |
| BER-8.4 | D5 procedural executor | `berilo/engine/src/cef/procedural.js`, `page_script.rs`, `berilo/bridge/src/lib.rs` | Sonnet 5.5 medium (subagent) |
| BER-8.R | Final review, `/code-review` | branch diff | Sonnet 5.5 high |

Not touched: `berilo/src/ui/mod.rs`, `celestina-app/src/menu.rs` (BER-7).

## Proof

- `berilo-blocker` tests: `lists::tests` (sources, preprocessor, feeds), `parity` (fixture
  `berilo/blocker/tests/fixtures/parity.txt`: a YouTube `json-prune` scriptlet, a generic banner,
  a Peter Lowe's tracker, a `removeparam`, a `:has-text` rule, an `$important` over an exception,
  a badware path), `scriptlets_pinned` (hash, no trusted resource).
- Harness (`berilo/engine/tests/cef_harness.rs`, local servers only): `scriptlet_runs_before_page`,
  `scriptlet_in_cross_site_frame`, `shield_off_skips_scriptlets`, `removeparam_rewrites`,
  `procedural_hides`.
- Before and after counts from the same measurement over the list copies, in the evidence.
- Commands: `cd berilo && CARGO_BUILD_JOBS=3 cargo test -p berilo-blocker`, `cargo check -p berilo`,
  the harness `cargo test -p berilo-engine --test cef_harness`; at the end `cargo fmt` and
  `python3 scripts/session-checks.py berilo`, `bash scripts/check-architecture-contract.sh`.
