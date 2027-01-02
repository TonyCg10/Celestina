# Berilo paginator chooser and "load more" (BER-38)

**Goal:** when a page has several next/previous or "load more" controls, Berilo asks which one once,
remembers it for that site and kind of page, and lets the person forget it. A `v` gesture loads more.

**Builds on:** BER-36 (`berilo/src/window/pager.{rs,js}`, `berilo/gesture`, threat model 6.17).
**Worktree:** `/home/toni/CODIGO/CELESTINA.worktrees/suite-BER-38`. One delivery, one landing
(`--kind maintenance`, authorized by the author on 2027-01-02). `BER-37` belongs to another session.

## Approved design (author, 2027-01-02)

- One candidate: click it, no question. Several: outline each with a 2 px accent border and a number
  badge, **page not dimmed** (preview variant A, approved), and a capsule asking which one, naming
  click, keys 1–N and Esc. All copy strings are in the session brief.
- Click on a badge or outline, or keys `1`–`9`, picks; `Esc`, a second gesture, navigating or
  switching tab cancels. At most 9 candidates.
- The pick is remembered per profile, by site and page shape (path with digit runs as `#`), and
  covers both directions of that pager. "Load more" is remembered apart.
- Remembered control gone: ask again. Never click another one instead.
- Page menu: a row that forgets this page's paginator, only when something is stored, then a capsule
  saying it will ask again. Settings, beside the gestures: an action row forgetting all of them.
- History off: remembered until Berilo closes, nothing written. Clearing history and the retention
  age apply as in `zoom_memory`.

## Global constraints

`AGENTS.md` (root and `berilo/`), product copy in Spanish only in `berilo/copy`, no literal colours
or metrics outside tokens (the overlay takes the accent as `ampliador.js` takes its colours),
`unsafe` forbidden, everything the page says is hostile and bounded. Chunks: `cargo check -p` and
filtered tests only. No smoke or nest.

## Chunk 1 · `v` gesture and candidates for "load more"

Files: `berilo/gesture/src/lib.rs`, `web/src/gesture.rs`, `copy/src/lib.rs`, `src/window/gesture.rs`,
`pager.rs`, `pager.js`.

- `Gesture::LoadMore`: a chevron pointing down. Same rules as `>` with the axes swapped: tip = lowest
  point, its x within 0.25..0.75 of the run, each arm rises ≥ `CHEVRON`, slope within
  `SLANT..=STEEP`, arms within `LOPSIDED`. Either horizontal direction. Reuse `Stroke::chevron`,
  do not copy it.
- Tests in `the_five_gestures` / `a_chevron_turns_the_page`: `v` both ways → `LoadMore`; `↓→`
  (close), `↓` bowed, `←` and `→` bowed, `↑↓` keep their old reading.
- Labels it clicks: the Spanish and English forms of load more, show more, see more and more
  results, optionally followed by a noun, up to 40 chars. Never a submit button, a carousel, or a
  link that leads to another address when its label is only see more.
- Capsule on click and when there is no such button.

## Chunk 2 · Choose and remember

Files: `src/window/pager.{rs,js}`, `pager_tests.rs`, new `berilo/data/src/pager_memory.rs`,
`src/window.rs`, `viewer.rs` (key routing order), `data.rs`, `profiles.rs`.

- `pager.js` collects candidates instead of returning the first: one per pager container (the
  nearest `PAGER_NAME` ancestor, else the control's parent block); controls with the same resolved
  `href` are one. `link[rel]` counts only when there is no visible control.
- Signature of a pick: container's tag path from `body` with `id` and classes without digits, plus
  the control's kind (`next`/`prev` pager, or `more` with its word). Max 512 bytes. No page text
  other than the fixed words.
- Words page → Berilo: `ready`, `none`, `ask <n>` (2..=9), `picked <signature>`, `lost`. Berilo →
  page: `{"go":"next"|"prev"|"more","sig":string|null}`, `{"pick":n}`, `cancel`. Anything else is
  ignored.
- Overlay: shadow root, fixed boxes that follow scroll and resize; only `isTrusted` clicks; the
  click never reaches the page.
- Keys while asking: Berilo takes `1`–`9` and `Esc` before the page; all others cancel and pass.
- `pager_memory.rs`, modelled on `zoom_memory.rs`: `paginador.toml`, 0600, ≤ 512 entries, ≤ 256 KiB,
  key `site|shape`, value `{pager: Option<sig>, more: Option<sig>, used: u64}`; `load`, `note`,
  `forget(key)`, `clear`, `forget_since`, `prune`, `save`; disk IO on a worker. With history off,
  `note` keeps it in memory and `save` is not called.
- Tests: `pager_memory` round trip, cap, prune, damaged and oversized file, history off writes
  nothing; window tests over the fake engine: `ask` then key `2` sends the pick; remembered
  signature is sent with the next gesture; `lost` asks again; tab switch cancels; a forged `picked`
  with no question open is ignored.
- `pager.js` is checked as in BER-36: a scratch page of synthetic pagers served on 127.0.0.1 in the
  built-in browser (`node --check` too). Include: two pagers, top and bottom copies of one pager, a
  pager plus a load-more button, a remembered signature after a page change.

## Chunk 3 · Forget

Files: `ui/src/page_menu.rs`, `ui/src/lib.rs`, `src/window/page_menu.rs`,
`settings/src/registry.rs` (`ActionId::ForgetPagers`, row after `mouse_gestures`),
`settings-ui/src/{lib,words}.rs`, `copy/src/lib.rs`, `src/window/settings_flow.rs`.

- `PageAction::ForgetPager`, shown when the front page's key is stored.
- The settings action clears every loaded profile's memory and its file; no confirmation (it lowers
  no protection and the next gesture asks again). Note beside it: the count remembered, or none.
- Tests: menu row present only when stored; action empties memory; settings table tests updated.

## Close

- Docs: threat model 6.17 (new words both ways, overlay in the page, what is stored, page forging),
  `berilo/STATUS.md`, `VALIDATION.md` rows `VAL-BER-38-1..4` (two pagers; remember across pages;
  forget by menu and Settings; `v` on a "load more" list), ledger row in
  `docs/plans/active/2026-11-25-cel-tracks-docs.md` as `active`, evidence
  `docs/evidence/2027-01-02-ber-38.md` (cite the approved preview: variant A, 2027-01-02).
- Before the battery: `cargo fmt --all --check` inside `berilo/`, `/simplify`.
- Battery: `python3 scripts/session-checks.py berilo` (run `berilo/scripts/cef-sistema.sh` first in
  the worktree). Review: one Opus reviewer, high, up to two rounds.
- Land from the canonical checkout: `python3 scripts/land-unit.py unit/suite/BER-38 --kind
  maintenance --summary "..."`. Harness cases `autoplay_follows_the_policy`,
  `newer_rules_reach_old_frames`, `procedural_hides`, `share_frames_reach_page` fail under load:
  rerun alone, then `--continue`.

## Review focus

1. A page that forges the overlay click or `picked` to make Berilo store or press something.
2. Keys `1`–`9` or `Esc` swallowed while no question is visible (typing in a field).
3. A remembered signature matching a different control after a redesign or on another page shape.
4. A `v` read from a curved `←`/`→` on a small hand movement.
5. Overlay left on the page after back/forward, tab move between windows or profile switch.

## Models (heuristic)

| Chunk | Model | Effort | Why |
|---|---|---|---|
| 1 | Sonnet 5.6 | medium | geometry with tests |
| 2 | Sonnet 5.6 | medium | follows `zoom_memory` and `pager` |
| 3 | Sonnet 5.6 | medium | settings and menu plumbing |
| Review | Opus | high | page script, stored hostile input |
