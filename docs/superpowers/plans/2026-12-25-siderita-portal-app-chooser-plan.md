# SID-AC-1 · The portal's app chooser in Siderita — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use
> `- [ ]`. Read the root `AGENTS.md`, `siderita/AGENTS.md`, `docs/standards/verification.md` and the
> spec first. One session, one delivery, one landing. No per-chunk reviewer: the session reads each
> diff; the final review is the gate. Chunk subagents do not land: they read neither
> `docs/contracts/landing.md` nor the ledger, and write no plans.

**Goal:** Siderita serves `org.freedesktop.impl.portal.AppChooser` in its own window that looks and
behaves as its «Abrir con…» dialog, so the portal's chooser stops coming from `xdg-desktop-portal-gtk`.

**Architecture:** a pure chooser model in `siderita-parts` (rows, badges, selection, search,
updates), a window of the process (`src/chooser/`) on the picker's pattern, and an `AppChooser`
object beside `FileChooser` on the same connection, obeying only the owner of
`org.freedesktop.portal.Desktop`.

**Tech stack:** Rust; zbus 5 object server (as `src/picker/service.rs`); `celestina-app`
(`SecondWindowSpec`, `controls::button`, text field); `celestina_core::desktop_entry`. No new crate.

**Spec:** `docs/superpowers/specs/2026-12-25-siderita-portal-app-chooser-design.md`. **Approved
preview:** variant A, 2026-12-25, `/home/toni/CODIGO/previews/2026-12-25-appchooser/index.html`.

## Global Constraints

- Size: one delivery `SID-AC-1`; not a security path. Review up to **two** rounds, another model.
- Ledger row in `docs/plans/active/2026-11-25-cel-tracks-docs.md` (Siderita's rows live there),
  status `in progress`, declared first. Prefix `siderita:` under answer T2, `suite:` under T1 (the
  toolkit joins). Session: `scripts/worktree.sh open siderita SID-AC-1` (`suite` under T1). Land
  with `python3 scripts/land-unit.py <branch>` from the canonical checkout, with the kind the
  landing contract gives a feature, once the review is closed.
- Compile: chunks `cd siderita && cargo check -p <crate>` and `cargo test --locked -p <crate>
  <filter>` only. With every chunk done: `cargo fmt`, then `python3 scripts/session-checks.py
  siderita` once. `CARGO_BUILD_JOBS=3`. No smoke, no nest (author's rule of 2026-12-17).
- Crate cap 20 000 lines (`scripts/check-crate-size.py`): `siderita` src is ~12.6k, `siderita-parts`
  ~10.2k, `siderita-model` ~8.7k without tests. New code goes where the table below says.
- Test safety: never own `org.freedesktop.impl.portal.desktop.celestina` on the real bus; bus tests
  use the private pair of `src/picker/tests.rs` (`served`, `call`). Never touch
  `~/.config/xdg-desktop-portal/`, `~/.local/share/xdg-desktop-portal/` or the PermissionStore.
- Copy: Spanish only in `siderita/model/src/copy.rs`, exactly spec §4.4; repository text English;
  dark scheme only; values from `celestina_tokens` (no literal colours or sizes except the spec's
  440 / 560 / 296 / 512 / 255 / 120).
- `unsafe` forbidden; no production `unwrap`/`expect`/`panic!`; bus input hostile and bounded;
  never log the caller's strings at `info` or above.
- The `.portal` change is in the repository only; installing it and the `portals.conf` line are
  the author's switch after VAL (spec §4.6).

## Question for the author (does not block chunks .1–.3)

**Activation token** (spec §4.5). **Recommended T1:** a new `xdg_activation` token from the toolkit,
so the chosen app takes the focus (adds chunk .4 and `celestina-wayland`/`celestina-app` to the
landing reach). **T2:** pass the incoming token through, no toolkit change; niri may mark the app
urgent instead of focusing it. Without an answer by the end of .3 the session asks once; .3 returns
the incoming token, which T1 then replaces.

## Review Focus

1. A caller that disconnects while the window is open: the window closes, nothing is answered twice
   (Task 2, `a_vanished_caller_closes_the_window`).
2. Two requests at once (two apps): two windows, each answers its own handle (Task 2,
   `two_requests_answer_their_own_handles`).
3. `UpdateChoices` for a handle already answered or unknown: ignored, no panic (Task 2,
   `updates_for_unknown_handles_are_ignored`).
4. A choice whose `.desktop` vanished between the call and the press: «Abrir» still answers its id;
   xdp's launch fails and stores nothing (F3); the window never launches anything itself (Task 3,
   `the_window_never_launches_the_choice`).
5. A 2 000-character `filename` with control characters: one line, cut with an ellipsis (Task 1,
   `long_names_are_cut`).

## Deliveries and chunks

One delivery, one landing: `SID-AC-1` = chunks .1–.3 (+ .4 under T1). The `.portal`/`portals.conf`
switch is the author's step after VAL (case b of the author's rules), not a landing.

An estimate by heuristic, not a measurement.

| Chunk | Depends on | Model | Reasoning | Why |
|---|---|---|---|---|
| SID-AC-1.1 · chooser model, copy, MIME description | — | Sonnet 5.5 | medium | pure logic with tests |
| SID-AC-1.2 · `AppChooser` service, owner filter, `.portal` | .1 | Sonnet 5.5 | medium | follows `picker/service.rs` |
| SID-AC-1.3 · chooser window, keys, motion, store row, wiring | .1, .2 | Sonnet 5.5 | medium | follows `OpenWithDialog` and the picker windows |
| SID-AC-1.4 · launch token in the toolkit (T1 only) | .3 | Opus 5.5 | medium | Wayland protocol in the shared toolkit |
| SID-AC-1.R · final review | all | Opus 5.5 | high | `/code-review`, up to two rounds; implementer was Sonnet |

Before the review: `/simplify` on the code in the session, `stop-slop` on the documents.

---

### Task 1 (SID-AC-1.1): the chooser model

**Files:**
- Create: `siderita/parts/src/chooser.rs`, `siderita/parts/src/chooser/tests.rs`; register
  `pub mod chooser;` in `siderita/parts/src/lib.rs`.
- Modify: `siderita/model/src/copy.rs` (spec §4.4), `siderita/model/src/apps.rs`
  (`mime_description`), `siderita/model/src/ownicon.rs` (`resolve_icon` → `pub`).

**Interfaces:**
- Produces (`siderita_parts::chooser`):
  - `pub struct ChooseRequest { pub token: String, pub app_id: String, pub requester: Option<String>,
    pub choices: Vec<String>, pub last_choice: Option<String>, pub content_type: String, pub
    filename: Option<String>, pub uri: Option<String>, pub activation_token: Option<String>, pub
    answer: ChooseAnswer }`; `ChooseAnswer` = the picker's `Answer` shape (a shared slot the service
    awaits) carrying `Option<String>` (the chosen id; `None` = response 1).
  - `pub const MAX_CHOICES: usize = 512; pub const MAX_ID_BYTES: usize = 255; pub const
    SEARCH_FROM: usize = 8; pub const VISIBLE_ROWS: usize = 7; pub const NAME_CHARS: usize = 120;`
  - `pub fn valid_id(id: &str) -> bool` (`[A-Za-z0-9._-]`, 1..=255 bytes).
  - `pub fn bounded(choices: Vec<String>) -> Vec<String>` (drops invalid ids and duplicates, keeps
    the first 512).
  - `pub fn display_line(s: &str) -> String` (control characters removed, at most 120 chars, `…`).
  - `pub struct Row { pub id: String, pub name: String, pub badge: Option<Badge> }`; `pub enum Badge
    { Default, Last }`.
  - `pub struct Chooser` with `new(rows: Vec<Row>, last_choice: Option<&str>) -> Chooser`,
    `visible(&self) -> &[usize]`, `selected(&self) -> Option<&str>`, `move_selection(&mut self,
    delta: isize)`, `select(&mut self, id: &str)`, `set_query(&mut self, q: &str)`, `query(&self) ->
    &str`, `has_search(&self) -> bool`, `update(&mut self, rows: Vec<Row>) -> Update` where `pub
    struct Update { pub entered: Vec<String>, pub left: Vec<String> }`.
  - `pub fn badge(id: &str, default: Option<&str>, last: Option<&str>) -> Option<Badge>`.
- Produces (`siderita_model`): `apps::mime_description(content_type: &str) -> Option<String>`
  (reads `/usr/share/mime/<type>.xml` through `mime_description_in(root: &Path, ..)` for tests;
  `xml:lang="es"` comment, else the untagged one; string search, no XML crate; file read bounded
  to 64 KiB); `ownicon::resolve_icon(icon: &str) -> Option<PathBuf>` made `pub`.
- Copy constants: `CHOOSER_WINDOW_TITLE`, `fn chooser_title_link(host: &str) -> String`,
  `fn chooser_subtitle(description: Option<&str>, content_type: &str) -> String`, `fn
  chooser_requester(name: &str) -> String`, `OPEN_WITH_LAST_BADGE`, `CHOOSER_EMPTY`,
  `CHOOSER_SEARCH_PLACEHOLDER`, `fn chooser_no_match(q: &str) -> String`, `CHOOSER_STORE`; reuse
  `open_with_title`, `OPEN_WITH_DEFAULT_BADGE`, `DIALOG_CANCEL`, `OPEN_WITH_OPEN`.

- [ ] **Step 1: failing tests** in `chooser/tests.rs` and in `apps.rs`'s tests:
  - `ids`: `org.celestina.Berilo`, `vim`, `krita_png` valid; `""`, `a/b`, `a b`, 256 bytes invalid;
    `bounded` of 600 valid ids keeps 512; duplicates dropped, order kept.
  - `long_names_are_cut`: 2 000 chars with `\n`/`\u{7}` → no control char, 120 chars ending `…`.
  - `badges`: id = default → `Default` (also when it is the last); id = last only → `Last`; else
    `None`.
  - `initial_selection`: last choice present → selected; absent → first row; empty → `None`.
  - `arrows_stop_at_the_ends`: on the first row −1 stays; on the last +1 stays.
  - `search`: 14 rows → `has_search`; 7 rows → not; query `"gr"` keeps Grafita only and selects it;
    `"xyz"` → `visible()` empty, `selected()` `None`; clearing the query restores all rows and the
    last selection.
  - `updates_keep_the_id`: selected `gimp`, update without `gmic_qt` and with `krita_png` → selected
    `gimp`, `entered == ["krita_png"]`, `left == ["gmic_qt"]`; update without `gimp` → selection
    falls to the last choice, else the first row.
  - `mime_description`: a temp root with `text/plain.xml` holding an English and a `xml:lang="es"`
    comment → the Spanish one; only English → English; no file → `None`.
  - Copy: `chooser_subtitle(Some("Documento de texto"), "text/plain") == "Documento de texto ·
    text/plain"`; `chooser_subtitle(None, "model/stl") == "model/stl"`; `chooser_title_link
    ("example.org") == "Abrir example.org con"`; `chooser_no_match("xyz") == "Ninguna aplicación
    coincide con «xyz»."`.
- [ ] **Step 2:** `cd siderita && cargo test --locked -p siderita-parts chooser` and `cargo test
  --locked -p siderita-model mime_description` → FAIL.
- [ ] **Step 3:** implement. **Step 4:** → PASS.
- [ ] **Step 5:** commit `siderita-maintenance: Add the portal app chooser's model and copy`.

### Task 2 (SID-AC-1.2): the `AppChooser` service

**Files:**
- Create: `siderita/src/chooser/mod.rs` (`pub mod service;` and the windows of Task 3),
  `siderita/src/chooser/service.rs`, `siderita/src/chooser/tests.rs`.
- Modify: `siderita/src/services.rs` (serve `AppChooser` at `PORTAL_PATH` beside `FileChooser`;
  the connector type gains it), `siderita/parts/src/message.rs` (`Choose(Box<ChooseRequest>)`,
  `ChooseUpdate { token: String, choices: Vec<String> }`, `ChooseClose { token: String }`),
  `siderita/portal/celestina.portal` (`Interfaces=…FileChooser;…AppChooser;`), `siderita/src/lib.rs`.

**Interfaces:**
- Consumes: Task 1 `ChooseRequest`, `bounded`, `valid_id`.
- Produces: `pub struct AppChooser` with `new(post: Post, owner: OwnerWatch) -> AppChooser`; `pub
  struct OwnerWatch` (unique name of `org.freedesktop.portal.Desktop` from `GetNameOwner`, kept
  current from `NameOwnerChanged`; tests build one with a fixed name).
- Interface `org.freedesktop.impl.portal.AppChooser`, methods `ChooseApplication` and
  `UpdateChoices` (spec F1); each call reads `#[zbus(header)]` and refuses a sender ≠ owner with
  `zbus::fdo::Error::AccessDenied`. `RequestObject` at the handle with `Close` (posts
  `ChooseClose`). The handle → token map lives in the service; `UpdateChoices` for an unknown handle
  is ignored. A caller vanishing is xdp's to handle (it calls `Close`).
- Reply: chosen id → `(0, {"choice": s, "activation_token": s})` (token from Task 3 or .4, else the
  incoming one when present, else the key is left out); `None` → `(1, {})`.

- [ ] **Step 1: failing tests** in `chooser/tests.rs`, over the private pair (`served`/`call` of
  `src/picker/tests.rs`, moved to a shared `src/test_bus.rs` if both modules need them):
  - `only_the_portal_may_call`: sender ≠ owner → `AccessDenied`, no message posted.
  - `a_call_becomes_one_choose_message` with choices `["org.celestina.Berilo","one.ablaze.floorp",
    "zen"]`, `last_choice` `org.celestina.Berilo`, `content_type` `x-scheme-handler/https`, `uri`
    `https://example.org` → one `Message::Choose` with those values.
  - `a_pick_answers_zero_with_the_choice`: the test fills the answer with `"zen"` → `(0, {choice:
    "zen", activation_token: "t1"})` when the call carried `activation_token` `"t1"`.
  - `cancel_answers_one`; `close_answers_one_and_posts_choose_close`.
  - `hostile_choices_are_bounded`: 600 ids → 512 in the message; `"a/b"` dropped.
  - `two_requests_answer_their_own_handles`; `updates_for_unknown_handles_are_ignored`;
    `update_choices_posts_choose_update` (bounded the same way).
  - `a_vanished_caller_closes_the_window`: xdp's `Close` after the caller left → `ChooseClose`, one
    reply only.
- [ ] **Step 2:** `cargo test --locked -p siderita chooser::` → FAIL.
- [ ] **Step 3:** implement. **Step 4:** → PASS.
- [ ] **Step 5:** commit `siderita-maintenance: Serve the portal's app chooser interface`.

### Task 3 (SID-AC-1.3): the chooser window

**Files:**
- Create: `siderita/src/chooser/window.rs`, `siderita/src/app/choose.rs` (the app's side, as
  `app/pick.rs`).
- Modify: `siderita/src/app.rs` (route `Choose`, `ChooseUpdate`, `ChooseClose`), `siderita/src/chooser/tests.rs`,
  `siderita/parts/src/dialogs/open_with.rs` (export the row builder as `pub fn app_row(cx, key,
  icon: AppIcon, name: &str, badge: Option<&str>, selected: bool) -> View` and use it in both).

**Interfaces:**
- Consumes: Task 1 (`Chooser`, `Row`, `badge`, copy, `mime_description`, `resolve_icon`), Task 2
  messages, `apps::default_app_id`, `desktop_entry::read`.
- Produces: `pub struct ChooserWindow` with `open(req: ChooseRequest, rows: Vec<Row>) ->
  ChooserWindow`, `view(&self, cx: &ViewCx) -> View`, `press(&mut self, key: Key) -> Outcome`,
  `key(&mut self, key: KeyInput) -> Outcome`, `update(&mut self, rows: Vec<Row>)`, `tick(&mut self,
  now: Instant) -> bool`; `pub enum Outcome { Stay, Chose(String), Cancel, Store }`. Window spec:
  width 440 (`celestina_app_kit::dialog::WIDE_WIDTH`), height = content, max 560, title
  `CHOOSER_WINDOW_TITLE`.
- Rows are built off the loop (worker, as `read_choices`): `<id>.desktop` read; `NoDisplay`/`Hidden`
  or unreadable → no row; icons through `resolve_icon` uploaded as `OpenWithDialog` does
  (`AppIcon::Generic` until then).
- Store: shown when the application scan finds `org.celestina.Malaquita.desktop`; `Outcome::Store`
  spawns `malaquita --search <content_type>` detached (spawn as `apps::launch_with` does) and
  answers `None`.
- Motion: entering rows 200 ms `standard`, leaving rows 160 ms linear, through the app's existing
  animation clock; skipped under the reduced-motion setting.

- [ ] **Step 1: failing tests** in `chooser/tests.rs` (views built with `build`/`find` of the picker
  tests):
  - `the_window_shows_the_approved_parts`: title `Abrir «notas.txt» con`, subtitle `Documento de
    texto · text/plain`, rows Zed (`"la última vez"`) and Vim (`"predeterminada"`) with the generic
    glyph for Vim, store row present when the fake scan lists Malaquita, buttons `Cancelar`/`Abrir`.
  - `a_link_titles_by_host`: `uri` `https://example.org`, no filename → `Abrir example.org con`.
  - `zero_choices_offer_the_store`: empty text and main button `Buscar en la tienda`; without
    Malaquita only `Cancelar`.
  - `keys`: ↓ ↓ Enter → `Chose(third id)`; Esc → `Cancel`; a printable key with 14 rows fills the
    query; double click on a row → `Chose`.
  - `hover_does_not_select`; `abrir_is_disabled_without_a_visible_row`.
  - `the_window_never_launches_the_choice`: `Chose` posts only the answer; no process spawned
    (spawner seam records calls; only `Store` records one, `malaquita --search text/plain`).
  - `update_animates_entering_and_leaving_rows`: after `update`, the entering row's height grows
    0 → 40 over 200 ms of `tick`; with reduced motion it is 40 at once.
  - `requester_line_only_for_a_named_sandboxed_app`: `app_id` `one.ablaze.floorp` with a name →
    `Lo pide Floorp`; `""` → no line.
- [ ] **Step 2:** `cargo test --locked -p siderita chooser::` → FAIL.
- [ ] **Step 3:** implement. **Step 4:** → PASS.
- [ ] **Step 5:** commit `siderita-maintenance: Open the portal's app chooser in its own window`.

### Task 4 (SID-AC-1.4, only under T1): a launch token from the toolkit

**Files:**
- Modify: `celestina/crates/celestina-wayland/src/activation.rs`, `.../src/runtime.rs`,
  `celestina/crates/celestina-app/src/` (the `InputEvent` and window-input plumbing the picker
  windows receive), `siderita/src/app/choose.rs`.

**Interfaces:**
- Produces: `Shell::request_launch_token(&mut self, app_id: &str) -> u64` (sends
  `xdg_activation_v1.get_activation_token` with the seat and the serial of the last press, the
  surface and `app_id`; no global → returns an id whose `LaunchToken` carries `None`); event
  `InputEvent::LaunchToken { id: u64, token: Option<String> }`.
- Siderita: on `Chose(id)` it asks a token for `<id>` and answers when it arrives, or after 500 ms
  with the incoming token (`LAUNCH_TOKEN_WAIT`).

- [ ] **Step 1: failing tests:** `cargo test --locked -p celestina-wayland activation` —
  `no_global_answers_none`; Siderita — `the_answer_waits_for_the_token`,
  `a_late_token_falls_back_to_the_incoming_one`.
- [ ] **Step 2:** → FAIL. **Step 3:** implement. **Step 4:** → PASS.
- [ ] **Step 5:** commit `suite-maintenance: Hand applications an activation token for another app`.

## VAL-SID-AC-1 — The portal's «Abrir con» comes from Siderita

- **Status:** pending
- **Related implementation:** SID-AC-1
- **Requires:** the deployed Siderita after SID-AC-1; `~/.local/share/xdg-desktop-portal/portals/celestina.portal`
  declaring `AppChooser`; `org.freedesktop.impl.portal.AppChooser=celestina` in
  `~/.config/xdg-desktop-portal/portals.conf`; `systemctl --user restart xdg-desktop-portal`; the
  probe `ask.py` (OpenURI with `ask=true`, kept on the bus) copied to `CODIGO/spikes/appchooser/`
- **Procedure:** (1) `python3 ask.py https://example.org t1 60`. (2) Press ↓, Enter. (3) Run (1)
  again and press Esc. (4) From Floorp (Flatpak) open a downloaded `.txt` with «Abrir con».
  (5) While the chooser of (4) is open, install or remove an app that declares `text/plain`.
  (6) Remove the `portals.conf` line and restart the portal; run (1)
- **Pass condition:** (1) Siderita's window, not GTK's: «Abrir example.org con», Berilo marked.
  (2) Floorp opens and takes the focus (T1) or is marked urgent (T2); the probe prints
  `response (0, …)`. (3) the probe prints `response (1, {})`. (4) «Lo pide Floorp» and the file's
  name. (5) the row enters or leaves without the window jumping, the selection stays. (6) gtk's
  chooser again
- **Result:** not run
- **Evidence:** none

## What stays unseen before the author's live check

The window on DP-1 at scale 1.5 and how niri places it; real app icons in every theme size; the
focus hand-off of the launched app (T1); Malaquita's answer to a content-type search (its own unit).
