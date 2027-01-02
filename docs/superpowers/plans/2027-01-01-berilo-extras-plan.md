# Berilo extras (BER-30, BER-31, BER-32) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or executing-plans.
> One session per delivery. Checkboxes track progress.

**Goal:** twelve browser functions in three landings.
**Architecture:** page work in scripts of the house package or of Berilo's isolated world; hostile-input rules
in new pure packages; `engine` keeps only CEF glue; `src/window` only wires.
**Spec:** `../specs/2027-01-01-berilo-extras-design.md` (read it whole; section 3 is binding).
**Visual reference:** `CODIGO/docs/planes/2027-01-01-berilo-extras-preview/` (`python3 build.py`) and
`…-artefactos.md`. Real values from `celestina-style`; icons from Lucide's files, not the preview's strokes.

## Deliveries

| Delivery | Functions | Chunks | Landings |
|---|---|---|---|
| BER-30 A, video and images | 1 2 3 4 | A0–A5 | One |
| BER-31 B, browsing | 5 6 7 8 12 | B1–B6 | One |
| BER-32 C, translate, float, phone | 9 10 11 | C1–C5 | One |

A → B → C, each from `main` with the previous one landed. BER-30 starts only with BER-29 on `origin/main`.
Check the three ids are free in `docs/plans/active/2026-11-25-cel-tracks-docs.md`; declare the row first.

## Global constraints

- Prefix `suite:`, `--kind maintenance`. Land only on the author's word. No smoke, no nest.
- `CARGO_BUILD_JOBS=3`. Chunk proof: `cargo check --manifest-path berilo/Cargo.toml -p <crate>` and
  `cargo test --manifest-path berilo/Cargo.toml -p <crate> <filter>`; `node --check` for scripts; the CEF
  harness only where a chunk says so, filtered.
- One worktree, one writer. No per-chunk reviewer. Never run Berilo or `rbw`.
- Crate cap 20 000 lines (`scripts/check-crate-size.py`): `engine` is at 16 179, A0 makes room. New rules go to
  a pure package, never to `engine` or `src/`. Page scripts are `.js` files (`include_str!`), not Rust strings.
- A new package: member of `berilo/Cargo.toml`, `source_roots` of `docs/projects.toml`.
- Spanish copy only in `berilo/copy`. Every new action reachable by keyboard; motion honours reduced motion.
- `engine/**`, `guard`, `prompts`, `downloads`, `bridge`, `packages` are sensitive: threat model first.
- No `expect`, `panic`, `unwrap`. Only the third-party files of design 3.1; anything else asks the author
  with licence and size.
- Each delivery writes its functions' parts of design 3 into the threat model (and amends 4.4 in B), adds
  `VAL-BER-3x-*` rows and STATUS lines.

## BER-30 (A): video and images

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| A0 harness package | Sonnet 5.6 | low | Pure move |
| A1 video keys | Sonnet 5.6 | medium | One script, settings |
| A2 video settings page | Sonnet 5.6 | medium | Existing registry |
| A3 viewer: pin, copy, save | Sonnet 5.6 | high | Downloads from a page's address |
| A4 zoom for video and GIF | Sonnet 5.6 | medium | Extends BER-29's script |
| A5 gallery | Sonnet 5.6 | high | Hostile list, many downloads |
| Final review | Opus 5.6 | high | Not the implementer |

- [ ] **A0** `berilo/engine/tests/**` → package `berilo/engine-harness/` (as `vault-harness`); update
  `berilo/scripts/security-harness.sh`, `berilo/AGENTS.md`, `projects.toml`. Done: same test names pass
  filtered (`--list` count equal before and after); `engine` under 11 000 lines.
- [ ] **A1** `paquetes/video/{manifest.toml,video.js}` (house package, `packages/src/lib.rs`), settings
  `video_keys`, five keys, back and forward seconds (2 5 10 15 30); bridge message `video` (kind, rate,
  rectangle) and native capsule in `web/src/notice.rs` or a new `web/src/video.rs`. Tests:
  `typing_keeps_its_letters`, `no_video_keeps_the_key`, `rate_steps_and_limits`,
  `a_video_message_changes_no_setting`.
- [ ] **A2** settings rows with key recording (`settings`, `settings-ui`, `copy`). Tests in `settings-ui`.
- [ ] **A3** `src/window/viewer.rs`, `bridge`, `guard`, `ampliador.js`: viewer reports its address; `F C G`
  as `+ −` are taken; save through `downloads`, copy through `DownloadImage` or the address. Tests:
  `viewer_keys_need_a_viewer`, `save_goes_through_the_download_rules`, `blob_is_not_saved`,
  `a_credentialed_address_is_refused`.
- [ ] **A4** `ampliador.js`: `video` (muted, loop, `Z X S D R` through A1) and GIF. Done: `node --check`,
  test of `packages`, read against BER-29's Review Focus.
- [ ] **A5** new package `berilo-gallery` (filter, names, destination, caps), page-menu row
  (`ui/src/page_menu.rs`), native grid `web/src/gallery.rs`, collection script in `paquetes/`. Tests:
  `only_http_images`, `five_hundred_at_most`, `folder_from_site`, `a_non_image_answer_is_dropped`,
  `nothing_downloads_without_the_press`.

## BER-31 (B): browsing

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| B1 isolated world and channel (gate) | Opus 5.6 | high | Shared, security, unproven parts |
| B2 cookie notices | Opus 5.6 | high | Must not accept |
| B3 reading mode | Sonnet 5.6 | medium | Vendored library, view |
| B4 SponsorBlock | Sonnet 5.6 | medium | One bounded fetch |
| B5 mouse gestures | Sonnet 5.6 | high | Right button and menus |
| B6 full-page capture (gate) | Sonnet 5.6 | high | Unproven off-screen; touches Selenita |
| Final review | Fable 5.2 | high | Opus implemented B1, B2; critical security (author allows) |

- [ ] **B1** `engine/src/cef/world.rs` (glue: observer, calls of design 3.2), pure package `berilo-world`
  (message parsing, frame and context registry, caps, receiver envelope), `seam.rs`
  (`Engine::world(view, &Script)`, `Engine::world_off(view, feature)`,
  `Engine::world_send(view, frame, feature, text)`, `EngineEvent::World`). Start from
  the spike's `iso` path (`spikes/…/cef/src/main.rs`, `arm`). Harness (`engine-harness/…/world.rs`):
  `page_sees_neither_world_nor_binding`, `patched_prototypes_do_not_reach_it`,
  `a_cross_site_and_nested_frame_are_armed`, `an_attached_frame_never_hangs`,
  `a_main_world_message_is_dropped`, `no_remote_debugging`. **Gate:** `Runtime.enable` (design 3.2).
- [ ] **B2** package `berilo-consent`: `third-party/` (commit of design 3.1; `rules` joined by a checked
  script), `adapter.js` (reject-first list, click guard), platform host list, stored-consent parsers, state
  machine. `engine` cookie read for the top site; shield panel states, dot, capsule; settings and per-site
  off. Tests: `an_accept_click_is_refused`, `save_with_a_toggle_on_is_refused`, `done_is_not_a_result`,
  `stored_acceptance_is_failed` (one fixture per platform), `pay_wall_is_left`, `ad_frames_get_no_script`.
  Harness: a local imitation of each supported platform ends rejected or `fallo`, never silent acceptance.
- [ ] **B3** package `berilo-reader`: `third-party/` Readability, `reader.js`; `web/src/reader.rs` card,
  address button, `Ctrl+Alt+R`. Tests: `button_only_with_an_article`, `handlers_and_scripts_are_stripped`,
  `leaving_restores_the_page`.
- [ ] **B4** package `berilo-sponsor` (id from URL, prefix, answer parser, segment checks); `engine` fetch in
  the global context; skipping and capsule with undo; settings row with the attribution. Tests:
  `off_fetches_nothing`, `only_the_exact_id`, `bad_times_are_dropped`, `prefix_is_five_hex`.
- [ ] **B5** package `berilo-gesture` (path to gesture), `src/window` input, trail in `web/src/gesture.rs`,
  switch. Tests: `short_travel_is_a_click`, `the_five_gestures`, `page_sees_no_press_of_a_gesture`,
  `the_menu_opens_on_release`.
- [ ] **B6** `CdpCall`-free: through `world.rs`'s closed list; page-menu row, capsule, writer (`downloads`),
  launch of Selenita without a shell; `selenita-engine/src/flags.rs` `--open-capture <path>` and
  `selenita/src` opens its preview, with `only_a_png_inside_the_capture_folder`. **Gate:** if
  `captureBeyondViewport` does not give the whole page off-screen (harness `a_tall_page_is_captured_whole`),
  stop and ask. Check no other unit holds Selenita before editing it.

## BER-32 (C): translate, float, phone

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| C1 models and catalogue | Opus 5.6 | high | Downloads and integrity |
| C2 translator view | Opus 5.6 | high | New confined role |
| C3 page translation and UI | Opus 5.6 | medium | Hostile output, many states |
| C4 floating video (gate) | Opus 5.6 | high | Toolkit surface, popups |
| C5 send to phone | Sonnet 5.6 | medium | One additive method |
| Final review | Fable 5.2 | high | Not the implementer; critical security |

- [ ] **C1** package `berilo-translate` (catalogue from a dated snapshot with its generating script, pair
  routing through English, store, verify, language rules, E3), fetch in `engine`, card with size. Tests:
  `nothing_downloads_without_yes`, `a_wrong_hash_is_deleted`, `a_longer_file_is_refused`,
  `other_host_redirect_is_refused`, `a_tampered_model_does_not_load`, `one_target_per_source`.
- [ ] **C2** `engine/src/cef/translator.rs`, third `Role` in `confined.rs`, vendored engine and glue, bytes by
  shared-memory process message; loader from the spike's `web/mt-worker.js` run in the view's document.
  Harness: `translator_has_no_network`, `it_translates_a_fixture` (needs a model: skip without one and say
  so; the author's yes covers downloading en→es once for it), `it_closes_when_idle`.
- [ ] **C3** `translate.js` on `world.rs` (blocks, visible first, changes, restore), card under the button,
  settings lists. Tests: `field_values_are_never_sent`, `output_creates_no_element`,
  `see_original_restores`, `a_rule_translates_by_itself`, `never_offer_offers_nothing`.
- [ ] **C4** `celestina-wayland` and `celestina-app`: a second layer surface of a windowed app (test with
  their fakes; dependents rebuild at landing). `popups.rs` (engine and window) for `disposition=11`,
  `web/src/float.rs` controls, tab keep-visible and no discard. Tests: `a_page_without_input_gets_no_window`,
  `one_at_a_time`, `the_size_is_berilos`, `navigation_returns_the_video`. **Gate:** design 3.6.
- [ ] **C5** Magnetita: `SendText` in `magnetitad/src/devices.rs` and `link_wire`, `send_text` in
  `magnetita-client`; Berilo menu rows with a submenu for two or more devices, image cache. Tests:
  `text_over_the_cap_is_refused`, `it_goes_as_share_text`, `a_credentialed_address_is_refused`,
  `the_cached_image_is_removed`. Both projects in one landing; `magnetita/AGENTS.md` applies.

## Review focus (every delivery)

- A page that spams the new messages, or sends them without input.
- An address from a page that is `file:`, `data:`, private or carries credentials.
- A key or a right press the page needs and Berilo eats.
- B: any route that can store acceptance and show "rechazado". A frame left paused.
- C: a download without a yes; translated output that creates markup; an overlay the person cannot close.

## Close (each delivery)

`cargo fmt`; `python3 scripts/session-checks.py <project>` once per touched project (BER-31 `selenita` too,
BER-32 `magnetita` too); `bash scripts/check-architecture-contract.sh`; `/simplify`; `stop-slop` on documents;
evidence `docs/evidence/<date>-ber-3x.md` (models, rounds, runs, what was not seen on screen); final review
`/code-review`, at most 3 rounds; give the author the `land-unit.py` command. Tier critical.
