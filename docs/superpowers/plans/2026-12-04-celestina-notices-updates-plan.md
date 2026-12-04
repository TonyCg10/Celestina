# Shell notices with their own actions and the updates row — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development (or
> superpowers:executing-plans). Steps use `- [ ]`. Read first: `AGENTS.md`, `celestina/AGENTS.md`,
> `celestina-style/AGENTS.md`, `docs/standards/verification.md`, the spec, and this plan. Three small
> units, one execution session, in this order: `STYLE-ICONS-7`, `CEL-I-042`, `CEL-I-043`. No
> per-task reviewer: the session reads each diff; each unit ends with its own `.R` review.

**Goal:** (1) four new glyphs in the style catalogue; (2) a shell-owned notice whose action choice,
close and expiry come back to the event loop, which is persistent, updates in place, and may show a
danger button or a spinner; (3) a count of pending CachyOS updates (repositories and AUR, no VCS
packages) with a dot on the session piece, a row in the session menu and a 420 px list step that
opens `kitty -e paru`.

**Architecture:** The notification state machine (`celestina-shell`) learns an origin: a bus
notice is as today; a shell notice has a producer tag and a slot, replaces its own live notice in
place, and reports invoke, close and expiry as an event instead of D-Bus signals. The updates count
is a pure parser and a pure schedule in `celestina-shell`, run by one worker thread in
`celestina/src/providers/` that spawns `checkupdates` and `paru -Qua` and publishes whole
snapshots; the session piece and the session menu read the snapshot.

**Tech stack:** Rust (pinned by `celestina/rust-toolchain.toml`), `zbus` blocking (existing),
`notify-debouncer-full` (existing), Qt/QML only for the style's catalogue and its CTest.

**Spec:** `docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md` (sections
"CEL-I-042", "CEL-I-043", "Constraints"; approved by the author on 2026-12-04). Preview (copy and
values): `/home/toni/CODIGO/previews/2026-12-04-tercera-ola/template.html` (published privately:
https://claude.ai/artifact/EJvocnJtAKDQt8CwA4urBc).

## Global Constraints

- Product copy only in `celestina/src/copy.rs` (head `language-contract: product-copy`); repository
  text in English; a Spanish literal in a document appears only inside a code span with quotes.
- Never run `celestina` or `celestina-lock` against the live session; never write to NetworkManager,
  BlueZ, PipeWire, udisks or the keyring; never touch `/etc`; tests use fakes and private buses.
- The updates worker never runs `sudo`, `pacman -Sy`, or `paru` with any flag but `-Qua`; it runs
  `checkupdates` (own temporary database) and `paru -Qua`; each run bounded to 120 s, niced to 19,
  `LC_ALL=C`; output parsed, never shown raw.
- Updates timing: first check 2 min after start, then every 6 h, after a resume, when
  `/var/lib/pacman/local` changes (debounced 10 s); opening the list with a last check older than
  1 h starts a check and shows the old list meanwhile.
- VCS exclusion: names ending in `-git`, `-svn`, `-hg`, `-bzr`, `-cvs`, `-darcs`, and any line whose
  new version is `latest-commit`.
- The session menu is 240 px wide, its list step 420 px; the dot is 7 px (the bell's mark, see
  `attention_dot`); the list is capped like the page lists (`BASE_SURFACE_H` 560 times
  `LIST_ROOM_SHARE` 0.7 = 392 px, `celestina/src/island/state.rs:33-36`).
- Danger button: roles `Danger` / `DangerInk` (as `celestina/src/session_menu/view.rs` confirm card);
  spinner: `loader-circle`, one turn per 900 ms, still under reduced motion.
- Keep out of the sensitive paths of `docs/standards/verification.md`: do not edit
  `celestina/src/polkit/`, `celestina/scripts/`, `scripts/`, any `AGENTS.md`. (`Incoming` keeps a
  `Default`, so `polkit::notice_incoming`'s `..Incoming::default()` compiles untouched.)
- New code goes under existing zones only (`celestina/src/providers/`, `session_menu`, `pieces`,
  `notifications`, `celestina-shell`): a new zone under `celestina/src` must be claimed in a smoke
  phase or `scripts/landing-tiers.toml`, both sensitive.
- Commits: `celestina-style-maintenance:` for STYLE-ICONS-7, `celestina-maintenance:` for the two
  Celestina units (the landing applies the real kind), imperative subject, one unit per branch.
  Land and push only on the author's word in chat.

## Review Focus

1. **A hung or missing tool:** `checkupdates` absent, `paru` absent, either exceeding 120 s, exit
   codes other than 0/1/2. Expect: absent `checkupdates` hides the feature (no row, no dot, one
   journal line); absent `paru` counts the repositories only; a timeout or failure is the error
   state with the last good list kept. Tests: 043.1 `exit_codes_map_to_outcomes`, 043.2
   `a_run_past_its_bound_is_killed`, `missing_checkupdates_is_unavailable`.
2. **A package list that is huge or odd:** 3000 lines, `[ignored]` suffix, a `1:` epoch, a blank
   line, a line without `->`. Expect: counted or skipped without a panic, rows bounded. Tests: 043.1
   `odd_lines_are_skipped`, `a_huge_list_is_bounded`.
3. **A notice answered after it is gone:** `Invoke` for a closed notice, a producer posting to a slot
   whose notice was dismissed, a bus client trying to send the shell's danger flag. Expect: no event,
   a fresh notice, no danger style. Tests: 042.1 `invoke_on_a_closed_shell_notice_is_ignored`,
   `a_bus_notice_never_gets_a_danger_style`.
4. **Persistent notices pushing each other out:** six shell notices with `MAX_VISIBLE` 5. Expect: the
   oldest shell notice stays unless every live one is persistent. Test: 042.1
   `persistent_shell_notices_survive_routine_arrivals`.
5. **No notification server of ours:** another program holds `org.freedesktop.Notifications`.
   Expect: `Post` is refused at the sender, the producer gets `false` and logs. Test: 042.2
   `post_is_refused_when_the_worker_serves_nothing`.

## Units, sizes and models

The table is an estimate by heuristic, not a measurement.

| Chunk | Unit size / tier | Model | Reasoning | Why |
|---|---|---|---|---|
| STYLE-ICONS-7.1 · four glyphs | light (maintenance, about 60 lines outside docs, no sensitive path); landing tier small | Haiku | low | mechanical copy of a pattern |
| STYLE-ICONS-7.R · review | one round | Sonnet | high | different from implementer, `/code-review` |
| CEL-I-042.1 · origin in the state machine | small unit (2 chunks of logic, few files); expected tier medium, full smoke because `app.rs` is shared | Sonnet | medium | clear plan, pure tests |
| CEL-I-042.2 · worker, events, loop route | same | Sonnet | medium | one mutex worker, existing pattern |
| CEL-I-042.3 · danger button and spinner | same | Sonnet | medium | small view change |
| CEL-I-042.R · review | two rounds (not sensitive) | Opus | high | different from implementer |
| CEL-I-043.1 · parser and schedule (pure) | small unit; expected tier medium, full smoke (`app.rs`) | Sonnet | medium | pure, fixtures pin it |
| CEL-I-043.2 · the worker | same | Opus | high | processes, bounds, kill, inotify, resume: concurrency |
| CEL-I-043.3 · piece dot, row, list step, button | same | Sonnet | medium | UI with a clear plan |
| CEL-I-043.R · review | two rounds | Fable | high | differs from both implementers |

Every unit: `/simplify` on the code in the session, then `stop-slop` on documents, then the `.R`
review; the second round rereads only the first round's fixes; what remains after the last round is
a defect of the unit (fix and check it yourself) or a pending item.

## Verification (the light lane)

- Per unit, in its own worktree: `python3 scripts/session-checks.py celestina` from the worktree
  root (fmt, clippy `-D warnings`, tests; writes the check stamp). For the style unit see Task S1.
- One smoke only: the landing's, at its tier. No nest, no capture, no second smoke. Never two
  landings or smokes at once (`pgrep -af 'land-unit.py unit'`).
- Cross-cutting guards each unit runs once: `bash scripts/check-architecture-contract.sh`,
  `python3 scripts/check-language-contract.py`, `bash scripts/check-documentation-contract.sh`. A
  new `Command::new` may move a ratchet baseline (`scripts/*-baseline.tsv`, not sensitive): update it
  only if the scanner says so.
- Evidence: the short template (`docs/templates/evidence-light.md`) for STYLE-ICONS-7; the normal
  one for the other two; commands, exits and limits only.
- **Stays unseen by the session:** how the danger button, the spinner, the dot, the row and the 420
  px step look on a real screen; the real `checkupdates` with updates pending; a real `paru` run;
  the widening animation of the sheet. The author checks them live (VAL rows below). The danger
  button and the spinner have no live producer until CEL-I-044 and CEL-I-045 land.

## Worktrees and order

```sh
scripts/worktree.sh open celestina-style STYLE-ICONS-7
scripts/worktree.sh open celestina CEL-I-042
scripts/worktree.sh open celestina CEL-I-043 --from unit/celestina/CEL-I-042
```

CEL-I-043 is stacked on CEL-I-042 (both edit `celestina/src/app.rs`). Land one at a time:
STYLE-ICONS-7, CEL-I-042, CEL-I-043; the later landing merges the ledger and `VALIDATION.md` rows
by rebuilding them from `main` (memory: stacked units rebuild by cherry-pick). If a guard checks
semantic icon names against the style catalogue, cherry-pick the STYLE-ICONS-7 commit under 043.

---

## STYLE-ICONS-7 · usb, eject, package, hourglass

### Task S1: the four glyphs

How STYLE-ICONS-5 (`plane`, commit `e8d1176a`) did it is the template: a vendored SVG with the
catalogue's recipe (`fill="none"`, `stroke="#fff"`, `stroke-width="2.5"`, round caps and joins,
24 x 24, the layout of `celestina-style/icons/plane.svg`), and its registrations. The shell needs no
registration to draw a new icon: it names it with `IconKey::Semantic("usb")` and the painter
resolves the file from the suite's icon directories (`celestina_paint::default_icon_dirs`).

**Files:**
- Create: `celestina-style/icons/usb.svg`, `eject.svg`, `package.svg`, `hourglass.svg`. Geometry is
  the preview's `ICONS` table (`template.html:342-345`), the same source `build.py` inlines from
  `celestina-style/icons/`:
  - `usb`: `<circle cx="10" cy="7" r="1"/>`, `<circle cx="4" cy="20" r="1"/>`,
    `<path d="M4.7 19.3 19 5"/>`, `<path d="m21 3-3 1 2 2Z"/>`, `<path d="M9.26 7.68 5 12l2 5"/>`,
    `<path d="m10 14 5 2 3.5-3.5"/>`, `<path d="m18 12 1-1 1 1-1 1Z"/>`
  - `eject`: `<path d="M5 15h14L12 6.5z"/>`, `<path d="M5 19.5h14"/>`
  - `package`: the four paths at `template.html:344`
  - `hourglass`: the four paths at `template.html:345`
- Modify: `celestina-style/CMakeLists.txt` (`icons/<name>.svg` entries, alphabetical, beside
  `icons/plane.svg`), `celestina-style/icons.qrc` (`<file alias="<name>.svg">` entries),
  `celestina-style/CelestinaIcons.qml` (`"<name>": true` in the available map),
  `celestina-style/scripts/sync-lucide-icons.sh` (`usb:usb eject:eject package:package
  hourglass:hourglass` in `icons=(...)`), `celestina-style/tests/tst_iconcatalog.qml` (the four
  names in the list that ends `"loader-circle", "smile"`).
- Modify (documents): `celestina-style/ROADMAP.md` and `STATUS.md` (one clause each, as ICONS-5/6),
  `celestina-style/docs/plans/active/2026-11-25-shell-track-icons.md` (Authorization sentence, the
  scope bullet `STYLE-ICONS-7`, one table row).
- Create (documents): `celestina-style/docs/evidence/2026-12-04-storage-updates-icons.md`,
  `celestina-style/docs/inventories/2026-11-25-shell-track-icons/STYLE-ICONS-7.numstat.tsv`
  (copy the layout of `STYLE-ICONS-5.numstat.tsv`; hashes are the final bytes' SHA-256, the
  inventory's own row says `self`).

**Interfaces:** Produces the semantic names `usb`, `eject`, `package`, `hourglass`. CEL-I-043 uses
`package`; CEL-I-044 and CEL-I-045 use the rest.

- [ ] **Step 1: failing test.** Add the four names to `tst_iconcatalog.qml`'s list. Run the style
  CTest (command in Step 4): FAIL, no `<name>.svg` source.
- [ ] **Step 2: write the four SVGs and the registrations** listed above.
- [ ] **Step 3: render check.** `rsvg-convert -w 96 celestina-style/icons/<name>.svg -o
  <scratch>/<name>.png` on a dark background for each; each reads as its object (a USB trident,
  an eject triangle over a bar, a box, an hourglass).
- [ ] **Step 4: run the style checks** (the commands of `2026-12-01-plane-icon.md`):

```sh
bash celestina-style/scripts/check-style-contract.sh
cmake -S celestina-style -B target/style-test -G Ninja -DCMAKE_BUILD_TYPE=Debug
cmake --build target/style-test
QT_QPA_PLATFORM=offscreen ctest --test-dir target/style-test --output-on-failure
bash scripts/check-architecture-contract.sh
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

  Expected: every exit 0, CTest 1/1.
- [ ] **Step 5: ledger row** in the plan file's table, written by this unit at landing:
  `| STYLE-ICONS-7 | celestina-style: | done | inventory | N files, +A/-D | Add the usb, eject, package and hourglass glyphs for the shell's removable storage and updates | evidence | None |`.
  The inventory's numbers come from `git diff --numstat`.
- [ ] **Step 6: commit** `celestina-style-maintenance: Add the usb, eject, package and hourglass glyphs for the shell's storage notices and the updates row`.
- **Limits to record in the evidence:** the geometry is the preview's, written by hand; the pinned
  Lucide tag (`1.27.0`) was not fetched (the sync script downloads); if `eject` is not a Lucide
  glyph its sync entry is a lie, so note that the glyph is the preview's own drawing and keep the
  sync entry out (see Questions).

---

## CEL-I-042 · notices of the shell with their own actions

### Task 042.1: origin, slots, persistence, danger and busy in the state machine (pure)

**Files:**
- Modify: `celestina-rs/crates/celestina-shell/src/notifications.rs` (types near `Action`/`Incoming`
  at ~120-160; `post` ~335; `close`, `expire`, `accepts_action`; in-module tests)

**Interfaces (Produces, exact):**
- `pub enum NoticeSource { Polkit }` — one variant per producer; later units add `Storage` and
  `Unresponsive`. `#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]`. (Polkit keeps posting as a
  bus-style notice in this unit; the variant exists so the enum is not empty and a test can use it.)
- `pub struct ShellOrigin { pub source: NoticeSource, pub slot: u64 }` (same derives): the slot tells
  two notices of one producer apart (a device, a window).
- `pub enum Origin { Bus, Shell(ShellOrigin) }` with `Default` = `Bus`.
- `pub enum ActionStyle { Neutral, Danger }` with `Default` = `Neutral`; `Action` gains
  `pub style: ActionStyle`.
- `Incoming` gains `pub origin: Origin`, `pub danger: Option<String>` (the key drawn as danger;
  honoured only when `origin` is `Shell`) and `pub busy: bool` (a spinner replaces the buttons;
  honoured only for `Shell`).
- `Notification` gains `pub origin: Origin`, `pub busy: bool`; `Action` keeps `key`, `label`.
- `Notifications::post(&mut self, incoming: &Incoming, now_ms: u64) -> u32` unchanged signature.
- `Notifications::find_shell(&self, origin: ShellOrigin) -> Option<&Notification>`.
- `Notifications::close_shell(&mut self, origin: ShellOrigin, reason: CloseReason) -> Option<Closed>`.
- `Notifications::origin_of(&self, id: u32) -> Option<Origin>` (live notices only).

**Rules (decisions the tests pin):**
- A `Shell` notice replaces the live notice with the same `ShellOrigin` in place (same id, same
  place in the stack, `read` false again): this is "update in place". `replaces_id` is ignored for a
  `Shell` origin.
- A shell notice posted with `expire_timeout` 0 never expires. Eviction at `MAX_VISIBLE` skips
  entries that are critical or are shell notices with no deadline, falling back to the oldest only
  when every live entry is such.
- The danger style and `busy` are dropped for a `Bus` origin.
- `accepts_action` is unchanged; invoking is decided by the worker (Task 042.2).

- [ ] **Step 1: failing tests** in the module's `tests`: `a_shell_notice_updates_in_place` (post
  twice with one `ShellOrigin`: one live entry, same id, new summary and actions),
  `different_slots_are_different_notices`, `a_bus_notice_never_gets_a_danger_style` (an `Incoming`
  with `danger: Some("go")` and `Origin::Bus` yields `ActionStyle::Neutral` and `busy == false`),
  `a_shell_notice_marks_one_action_danger` (`actions: ["a","Uno","b","Dos"]`, `danger: Some("b")`
  gives `[Neutral, Danger]`), `persistent_shell_notices_survive_routine_arrivals` (one shell notice
  with timeout 0, then five bus notices: the shell one is still live, the oldest bus one went to
  history), `a_shell_notice_with_no_deadline_never_expires` (`expire(u64::MAX)` leaves it),
  `close_shell_reports_the_reason_and_forgets_the_slot` (close, post again: a new id).
- [ ] **Step 2:** `cargo test -p celestina-shell notifications` from `celestina-rs/` → FAIL.
- [ ] **Step 3: implement.** Keep every existing test green (the new fields default).
- [ ] **Step 4:** same command → PASS. Then `cargo clippy -p celestina-shell --all-targets
  --locked -- -D warnings`.
- [ ] **Step 5: commit** `celestina-maintenance: Give shell notices an origin, slots, danger and busy in the notification state machine`.

### Task 042.2: events to the loop, the shell's raise function

**Files:**
- Modify: `celestina/src/providers/notifications.rs` (`NotificationsEvent` ~85, `NotificationsCommand`
  ~105, `Signal` ~265, `Core::command` ~300 and `tick`, `emit` ~540, `serve` loop ~600; tests)
- Modify: `celestina/src/app.rs` (`Message::Notifications` arm ~5070; `PolkitHost::notice` ~4288
  stays; add `fn raise_notice(&mut self, incoming: Incoming) -> bool` beside it)
- Modify: `celestina/src/notifications/mod.rs` (`apply` ~129: a `Shell` event changes no state)

**Interfaces:**
- Produces `pub enum ShellNoticeEvent { Invoked { origin: ShellOrigin, key: String }, Closed {
  origin: ShellOrigin, reason: CloseReason } }` and the variant `NotificationsEvent::Shell(ShellNoticeEvent)`;
  both `Clone, Debug, PartialEq, Eq`. It travels in the existing `Message::Notifications(..)`.
- Produces `NotificationsCommand::CloseOwn(ShellOrigin)`: the producer withdraws its notice
  (reason `Requested`).
- Consumes 042.1's types. `Core` keeps its `Mutex`; events are collected under the lock and
  published after it is released.
- `App::raise_notice(&mut self, incoming: Incoming) -> bool`: `send(Post(Box::new(incoming)))`;
  `false` means no server of ours (the producer logs and falls back). 044 and 045 call it.

**Rules:**
- `Invoke(id, key)` on a `Shell` notice: no D-Bus `ActionInvoked`; push
  `Shell(Invoked{origin,key})`; the notice stays (the producer answers with a `Post` of the same
  origin or `CloseOwn`). On a `Bus` notice: as today.
- A `Shell` notice that closes (dismissed by `Close`/`DismissAll`/`Clear`, expired, `CloseOwn`) pushes
  `Shell(Closed{..})` and emits no `NotificationClosed` D-Bus signal. A `Post` that replaces a notice
  pushes nothing.
- In `Message::Notifications`, a `Shell` event is routed to `App::shell_notice(&mut self, event:
  ShellNoticeEvent, ctl)`, which in this unit only logs at `debug` (the dispatch table by `source`
  is filled by CEL-I-044/045). `NotificationsState::apply` returns `Applied::Unchanged` for it.

- [ ] **Step 1: failing tests** in `providers/notifications.rs` (the `Core` tests run without a
  bus): `invoking_a_shell_action_reports_it_and_keeps_the_notice`, `invoking_a_bus_action_still_signals_the_bus`
  (existing behaviour pinned), `closing_a_shell_notice_reports_it_and_sends_no_bus_signal`,
  `expiry_of_a_shell_notice_is_reported`, `invoke_on_a_closed_shell_notice_is_ignored`,
  `close_own_withdraws_the_notice`; in `notifications/mod.rs`: `a_shell_event_changes_nothing`;
  in `celestina/tests/notifications_bus.rs` (private bus, existing file): `a_shell_notice_posted_by_command_is_shown_and_never_on_the_bus`
  (no `Notify` is needed; assert no `NotificationClosed` is received when it is closed).
  `post_is_refused_when_the_worker_serves_nothing` goes beside the existing refusal test.
- [ ] **Step 2:** `cargo test -p celestina providers::notifications` (from `celestina/`) → FAIL.
- [ ] **Step 3: implement** the enum, the signal split, the loop route and `raise_notice`.
- [ ] **Step 4:** the same tests and `cargo test -p celestina --test notifications_bus` → PASS.
- [ ] **Step 5: commit** `celestina-maintenance: Report a shell notice's action, close and expiry to the loop instead of the bus`.

### Task 042.3: the danger button and the spinner

**Files:**
- Modify: `celestina/src/notifications/banners.rs` (`buttons()` ~140, the shared content builder
  ~388-415, the page card ~300-330, `banner_height`), `celestina/src/notifications/island_notice.rs`
  (~588: height with buttons), `celestina/src/island/pages/notifications.rs` (`RowAction` gets
  `danger: bool`; the page's rows ~143), `celestina/src/copy.rs` (accessible name of the spinner:
  `"Trabajando"`)
- Test: in-module tests of these files

**Interfaces:**
- Consumes `Action.style` and `Notification.busy`.
- Produces `pub(crate) fn spinner_angle(elapsed: Duration, reduced: bool) -> f32` in
  `banners.rs` (360 degrees per 900 ms, `0.0` when reduced) and the key
  `banner_spinner_key(id: u32) -> Key`.

**Look (preview values):** a danger button fills `Role::Danger` with text `Role::DangerInk`
(`template.html:124-125`); all other buttons keep `ControlFill`/`TextHi`. A busy notice shows no
buttons; its body line is preceded by a `loader-circle` glyph tinted `Role::TextLo`, turned by
`spinner_angle`, as the launcher's loader does (`celestina/src/launcher/view.rs:498-520`: one node,
`.rotate(angle).at_once()`). A busy notice has the no-buttons height. The dismiss "x" stays.

- [ ] **Step 1: failing tests:** `a_danger_action_is_filled_with_the_danger_role` (find the button's
  fill in the view tree), `a_neutral_action_keeps_the_control_fill`,
  `a_busy_notice_shows_a_spinner_and_no_buttons`, `a_busy_notice_has_the_height_without_buttons`,
  `the_spinner_turns_a_full_turn_in_900_ms` (`spinner_angle(900ms,false) == 360.0`,
  `spinner_angle(450ms,false) == 180.0`), `reduced_motion_keeps_the_spinner_still`,
  `actions_for_ignores_buttons_of_a_busy_notice` (a click on key index 0 asks nothing),
  and the page card's twin of the first two.
- [ ] **Step 2:** `cargo test -p celestina notifications::banners` → FAIL.
- [ ] **Step 3: implement.** The banner needs a frame per turn only while a busy notice is shown
  (follow `is_animating` at `banners.rs:~888-925`); no timer when none is busy.
- [ ] **Step 4:** PASS. Then `python3 scripts/session-checks.py celestina`.
- [ ] **Step 5: commit** `celestina-maintenance: Draw a shell notice's danger button and spinner`.

### Task 042.4: ledger, evidence, validation row

**Files:**
- Modify: `celestina/docs/plans/active/2026-11-25-cel-tracks.md` (one row after `CEL-I-041`, line
  ~166), `celestina/VALIDATION.md` (one `VAL-` section after `VAL-CEL-I-041`),
  `celestina/STATUS.md`/`README.md` only if the landing's guard asks.
- Create: `celestina/docs/evidence/2026-12-04-cel-i-042-shell-notice-actions.md`,
  `celestina/docs/inventories/2026-11-25-cel-tracks/CEL-I-042.numstat.tsv` (layout of
  `CEL-I-041.numstat.tsv`).

The unit writes its own rows at landing (as CEL-I-041 and CEL-D-040 did). Proposed text:

- **Intended change:** `Add the shell's own notices: a notice posted by the shell carries a producer and a slot, replaces itself in place, stays until closed, may draw one action as a danger button or show a spinner instead of buttons, and reports its action, close and expiry to the loop instead of the bus (the author's request of 2026-12-04; third wave design `docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md`; plan `docs/superpowers/plans/2026-12-04-celestina-notices-updates-plan.md`)`.
- **VAL row:** `VAL-CEL-I-042`, status pending; related implementation CEL-I-042; requires
  CEL-I-044 or CEL-I-045 landed and installed (the first shell producers); procedure: plug a USB
  stick (044) or hang a window (045) and press `"Expulsar"` / `"Forzar cierre"`; pass condition:
  the button is red, the spinner turns while it works, the notice changes in place and stays until
  dismissed. Until then: `not run`, `Evidence: none`.
- [ ] **Step 1:** write the three documents and the two rows. **Step 2:** `bash
  scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`: exit 0.
- [ ] **Step 3:** `stop-slop` on the documents; `/simplify` on the code; commit
  `celestina-maintenance: Record CEL-I-042's evidence and validation row`.
- **Exit:** `CEL-I-042.R`, up to two rounds; land on the author's word.

---

## CEL-I-043 · updates in the session menu (variant B)

### Task 043.1: parse and schedule (pure)

**Files:**
- Create: `celestina-rs/crates/celestina-shell/src/updates.rs` (register `pub mod updates;` in
  `lib.rs`); fixtures `celestina-rs/crates/celestina-shell/tests/fixtures/updates/` loaded with
  `include_str!`.

**Real samples (recorded 2026-12-04, host `checkupdates` 1.13.1, `paru` v2.2.1, read-only):**
- `checkupdates`: no updates pending: stdout empty, exit `2` (0.7 s). With updates the tool prints
  `name old -> new` lines (`pacman -Qu` format) and exits `0`; any other exit is an error.
  **A with-updates sample could not be recorded (none were pending): write
  `checkupdates-some.txt` by hand in that format, including an epoch (`1:24.2.7-1 -> 1:24.3.1-1`), a
  blank line and a line ending in `[ignored]`, and say in the evidence that it is synthetic.**
- `paru -Qua` (exit `0`), verbatim fixture `paru-qua.txt`:

```
decent-sampler-bin 1.43.2-1 -> 1.46.0-1
input-remapper-git 2.2.1.r23.ge38b3a31-1 -> latest-commit
it87-dkms-git 365.92bd278-1 -> latest-commit
noctalia-git 1:5.6.0.r6463.g30daf36c1-1 -> latest-commit
noctalia-greeter-git 1.7.1.r329.gec778fcba-1 -> latest-commit
```

  What `paru -Qua` exits with when nothing is pending was not recorded; assume it mirrors pacman
  (`1` with empty stdout) and treat exit `1` with empty stdout as "none" (pinned by a test, flagged
  in the evidence).

**Interfaces (Produces, exact):**
- `pub enum Origin { Repo, Aur }`; `pub struct Package { pub name: String, pub from: String, pub to: String, pub origin: Origin }`.
- `pub fn parse_list(text: &str, origin: Origin) -> Vec<Package>`: one `name from -> to` per line;
  skips blank lines, lines without exactly the shape, and lines ending `[ignored]`; applies the VCS
  exclusion (suffixes and `latest-commit`) for both origins; bounded to `MAX_PACKAGES` (2000) and
  each field to 64 chars with `crate::bounded::bounded`.
- `pub enum Outcome { None, List(String), Failed }` and `pub fn checkupdates_outcome(exit: Option<i32>, stdout: &str) -> Outcome`
  (`0` list, `2` none, else failed; a signal or timeout is `Failed`) and
  `pub fn paru_outcome(exit: Option<i32>, stdout: &str) -> Outcome` (`0` list, `1` with empty stdout
  none, else failed).
- `pub struct Snapshot { pub packages: Vec<Package>, pub checked_at_unix: Option<u64>, pub failed_at_unix: Option<u64> }`
  with `pub fn count(&self) -> usize`, `pub fn split(&self) -> (usize, usize)` (repo, aur),
  `pub fn has_error(&self) -> bool` (`failed_at_unix` newer than `checked_at_unix`),
  `pub fn merged(repo: Outcome, aur: Option<Outcome>, now: u64, last: &Snapshot) -> Snapshot` (both
  ok → new list and `checked_at`; either failed → `last`'s list kept, `failed_at` set; `aur: None`
  = no `paru`, repo list alone).
- `pub struct Schedule` with `pub fn new(started: Duration) -> Schedule` and
  `pub fn on(&mut self, trigger: Trigger, now: Duration)`,
  `pub fn due(&mut self, now: Duration) -> bool` (true once per due check),
  `pub fn finished(&mut self, now: Duration)`, `pub fn next_wake(&self, now: Duration) -> Duration`;
  `pub enum Trigger { Resumed, PacmanChanged, ListOpened, Retry }`. Constants `FIRST: 120 s`,
  `PERIOD: 6 h`, `STALE: 1 h`, `DEBOUNCE: 10 s`, `RUN_BOUND: 120 s`, `RESUME_GAP: 60 s`.
  `ListOpened` only schedules when the last finished check is older than `STALE`; `PacmanChanged`
  waits `DEBOUNCE` after the last such trigger; `Resumed` and `Retry` are due at once; while a
  check runs no second starts.
- `pub fn resumed(mono_elapsed: Duration, wall_elapsed: Duration) -> bool`: the monotonic clock
  stops during suspend, the wall clock does not; true when wall exceeds mono by `RESUME_GAP`.
- `pub fn age_minutes(now: u64, then: u64) -> u64` (whole minutes, floor).

- [ ] **Step 1: failing tests** (names are the spec): `checkupdates_none_is_exit_two`,
  `exit_codes_map_to_outcomes`, `parse_paru_sample_keeps_only_the_real_update` (the fixture gives
  one package, `decent-sampler-bin`, `Aur`), `vcs_suffixes_and_latest_commit_are_dropped` (each
  suffix of the constraint, plus a non-VCS name with `latest-commit`), `epochs_are_kept`
  (`1:24.2.7-1`), `odd_lines_are_skipped` (blank, no arrow, `[ignored]`, three fields),
  `a_huge_list_is_bounded` (3000 lines give 2000), `merged_keeps_the_last_list_on_failure`,
  `merged_without_paru_counts_the_repos_alone`, `split_counts_repo_and_aur`,
  `first_check_is_two_minutes_after_start`, `then_every_six_hours`, `resume_is_due_at_once`,
  `pacman_change_waits_the_debounce`, `list_opened_checks_only_when_stale`,
  `no_second_check_while_one_runs`, `resume_is_detected_by_the_clock_gap`.
- [ ] **Step 2:** `cargo test -p celestina-shell updates` from `celestina-rs/` → FAIL.
- [ ] **Step 3: implement** (pure, no I/O, no clock reads: time arrives as arguments).
- [ ] **Step 4:** PASS, then clippy for the crate.
- [ ] **Step 5: commit** `celestina-maintenance: Parse the pending updates and decide when to check`.

### Task 043.2: the worker

**Files:**
- Create: `celestina/src/providers/updates.rs`; modify `celestina/src/providers/mod.rs` (declare it),
  `celestina/src/message.rs` (`Updates(crate::providers::updates::UpdatesEvent)`), `celestina/src/app.rs`
  (start the worker where the other workers start, stop it with the shutdown flag, route the
  message to `App.updates: celestina_shell::updates::Snapshot`, request redraw of bars when the
  count's zero-ness or the error flag changes).
- Tests: in-module (a fake runner) and `celestina/tests/updates_runner.rs` (fake `checkupdates` and
  `paru` scripts in a temp dir put first on `PATH` for the spawned child only; never the real tools).

**Interfaces:**
- Produces `pub enum UpdatesEvent { Snapshot(Snapshot), Unavailable }` (`Unavailable`: no
  `checkupdates` on `PATH`; sent once).
- Produces `pub struct UpdatesProvider` (cloneable) with `pub fn request(&self, trigger:
  Trigger) -> bool` over a bounded queue (depth 8); `pub fn spawn(sender: Sender<Message>,
  shutdown: &Arc<AtomicBool>) -> io::Result<(UpdatesProvider, Worker)>` and `spawn_with(runner:
  impl Runner + Send + 'static, watch_dir: Option<PathBuf>, timing: Timing, shutdown, publish)`.
- Produces `pub trait Runner: Send { fn run(&mut self, program: Program, shutdown: &AtomicBool) -> Run; }`
  with `pub enum Program { Checkupdates, ParuQua }` and `pub struct Run { pub exit: Option<i32>,
  pub stdout: String, pub missing: bool }`; `SystemRunner` is the real one.
- `SystemRunner::run` builds `nice -n 19 <program>` (`checkupdates` or `paru -Qua`, nothing else) with
  `LC_ALL=C`, stdin `/dev/null`, stdout piped (read to at most 4 MiB), stderr to `/dev/null`; polls
  `try_wait` every 100 ms; at 120 s or on `shutdown` it kills the child and reaps it (`exit: None`).
  A program not found sets `missing`.

**Behaviour:**
- One thread (`Worker::spawn("updates", ..)`), the pattern of `connectivity/power.rs`: `recv_timeout`
  on the queue with `Schedule::next_wake`; checks `shutdown` every wait.
- A check = `checkupdates` then, unless `missing`, `paru -Qua`; the outcomes go through
  `Snapshot::merged`; the snapshot is published only when it differs from the last one. `checkupdates`
  missing → `Unavailable`, the worker keeps serving `request` calls but never spawns (journal once).
  `paru` missing → `aur: None`.
- The watcher: `notify-debouncer-full` on `/var/lib/pacman/local` (the pattern of
  `providers/desktop.rs:132`, 10 s debounce) sends `Trigger::PacmanChanged`; a watch that cannot be
  created is logged once and the other triggers keep working.
- Resume: each wake the worker computes `updates::resumed(mono, wall)` from an `Instant` and
  `SystemTime` taken at the previous wake; true → `Trigger::Resumed`. The wake interval is capped at
  30 s so a resume is seen within 30 s.
- `now` for the snapshot's times is Unix seconds from `SystemTime`.

- [ ] **Step 1: failing tests:** with a fake `Runner`: `first_check_runs_two_minutes_after_start`
  (a `Timing` that scales the constants down), `a_failed_run_keeps_the_last_good_list`,
  `missing_checkupdates_is_unavailable`, `missing_paru_counts_the_repos_alone`,
  `retry_runs_at_once`, `a_snapshot_equal_to_the_last_is_not_published`,
  `shutdown_stops_the_worker_between_runs`; with fake scripts: `a_run_past_its_bound_is_killed`
  (script sleeps; bound set to 300 ms through `Timing`; child gone, `exit: None`),
  `the_runner_never_runs_anything_but_the_two_programs` (the scripts log their argv: exactly
  `checkupdates` and `paru -Qua`, under `nice -n 19`), `output_is_capped`
  (a script printing 10 MiB gives at most 4 MiB read, no hang); with a temp dir as `watch_dir`:
  `a_change_in_the_pacman_dir_triggers_a_check_after_the_debounce`.
- [ ] **Step 2:** `cargo test -p celestina providers::updates` and `--test updates_runner` → FAIL.
- [ ] **Step 3: implement.** Never let the spawned program inherit the shell's stdout; never run
  through a shell; the child is reaped on every path.
- [ ] **Step 4:** PASS; `bash scripts/check-architecture-contract.sh` (a baseline may move).
- [ ] **Step 5: commit** `celestina-maintenance: Count the pending updates with a bounded worker`.

### Task 043.3: the piece's dot, the row, the list step, the button

**Files:**
- Modify: `celestina/src/pieces/mod.rs` (`BarCx` gets `pub updates: &'a celestina_shell::updates::Snapshot`;
  every `BarCx {` site: `src/island/mod.rs:719`, `src/bar/view.rs:278`, `src/pieces/brightness.rs:109`,
  `src/island/bar_tree.rs` x7, `src/pieces/mod.rs` test support), `celestina/src/pieces/session.rs`
  (dot), `celestina/src/session_menu/mod.rs` and `view.rs` (row and step), `celestina/src/sheet/body.rs`
  (`SheetBody::Session` sizes, `BodyOutcome::UpdateInTerminal`, `BodyOutcome::UpdatesOpened`),
  `celestina/src/island/sheets.rs` (~474 build the core with the snapshot; ~1262 turn the two new
  outcomes into actions), `celestina/src/island/mod.rs` (the actions reach the app),
  `celestina/src/launcher/spawn.rs` (`pub const UPDATE_ARGV: [&str; 3] = ["kitty", "-e", "paru"]`),
  `celestina/src/copy.rs`, `celestina/src/app.rs`.
- Tests: in-module.

**Interfaces:**
- `pieces::session::dot(snapshot: &Snapshot) -> bool`: `count() > 0`. The error state shows no dot
  unless a good list with updates is kept.
- `session_menu::Mode` gains `Updates`; `SessionCore::new(theme, reduced, now, updates: &Snapshot)`;
  `SessionCore::set_updates(&mut self, snapshot: &Snapshot, now: Instant) -> bool`;
  `session_menu::updates_size(theme, rows: usize) -> (f32, f32)` = width `UPDATES_W` (420.0), height
  from the subtitle, label line, up to 392 px of rows (row height `theme.row_height`), and the footer.
- `session_menu::updates_row_key()`, `back_key()`, `retry_key()`, `terminal_key()` (`Key::named`).
- `BodyOutcome::UpdateInTerminal` → `IslandAction::UpdateInTerminal` → the app calls
  `launcher::spawn::spawn_command(&UPDATE_ARGV)` and closes the sheet.
  `BodyOutcome::UpdatesOpened` → `IslandAction::CheckUpdates(Trigger::ListOpened)` →
  `provider.request(Trigger::ListOpened)`; the button `"Reintentar"` → `Trigger::Retry`.

**Copy (new items in `copy.rs`, quoted literals):** `"1 actualización"` and `"{n} actualizaciones"`
(`fn updates_count(n: usize) -> String`), `"Oficial"`, `"AUR"`, `"{r} oficiales · {a} AUR"`
(`fn updates_split`), `"Comprobado hace {n} min"` / `"Comprobado hace {n} h"` / `"Comprobado ahora mismo"`
(`fn updates_checked(minutes: u64)`), `"Actualizar en terminal"`, `"Sin conexión: no se pudo comprobar"`,
`"No se pudo comprobar"` (the row when there is no good list), `"Último intento hace {n} min"`,
`"Reintentar"`, `"Volver"`, and the piece's accessible name `"Sesión, hay actualizaciones"`.

**Layout (preview values, `template.html:172-200,498-520`):**
- The row sits first in the menu list, above Lock, followed by a divider; hidden at zero and
  at an error with no list. It is a normal 40 px menu row: `package` glyph tinted `Role::Accent`,
  the count text, a trailing `chevron-right` tinted faint. Error with no list: `circle-alert`,
  `"No se pudo comprobar"`, no dot. The menu list's height grows by the row and divider.
- Activating the row switches the same sheet to `Mode::Updates` and the body to 420 px wide (the
  sheet's `resize` takes a rect, `celestina/src/sheet/motion.rs:182`); the subtitle gets a back button
  (`chevron-left`, `"Volver"`) and the title `updates_count(n)`; Escape goes back to the list, then
  closes.
- The step: a label line (`updates_split` left, `updates_checked` right), the rows (name; below it
  `from → to` in the faint tab style; at the right `"Oficial"` faint or `"AUR"` in the warning
  role), the list capped at 392 px and scrolling like the page lists, and the footer with the accent
  button `"Actualizar en terminal"` with the `terminal` glyph.
- Error with a kept list: a panel in the danger-fill role above the list (`circle-alert`,
  `"Sin conexión: no se pudo comprobar"`, `"Último intento hace {n} min"`, button `"Reintentar"`); error
  with no list: that panel alone.

- [ ] **Step 1: failing tests:** piece: `the_session_piece_shows_the_dot_while_updates_wait`,
  `no_dot_at_zero`, `no_dot_for_an_error_without_a_list`, `the_dot_is_the_bells_mark_size` (7 px);
  menu: `the_updates_row_is_first_and_hidden_at_zero`, `the_row_shows_the_count_and_opens_the_step`,
  `the_step_is_420_wide_and_the_list_is_capped_at_392`, `the_step_lists_name_versions_and_origin`,
  `escape_in_the_step_goes_back_then_closes`, `opening_the_step_asks_for_a_check` (`UpdatesOpened`
  emitted once), `the_terminal_button_closes_with_update_in_terminal`,
  `the_error_row_has_no_dot_and_says_so`, `a_kept_list_shows_the_error_panel_above_it`,
  `the_retry_button_asks_for_a_check`; spawn: `update_argv_is_kitty_dash_e_paru`
  (`UPDATE_ARGV == ["kitty","-e","paru"]`, and `spawn_command` prefixes `setsid -f`; no test starts
  a process); copy: `updates_count_singular_and_plural`, `updates_checked_units`; island:
  `the_session_sheet_grows_to_420_and_back` in `src/island/tests/` (the `session` tests at
  `src/island/mod.rs:3484-3950` are the pattern).
- [ ] **Step 2:** `cargo test -p celestina session_menu pieces::session island` → FAIL.
- [ ] **Step 3: implement.** One-way data: the app owns the `Snapshot`; `BarCx` and the open core
  read it; an event with a different snapshot calls `set_updates` on an open core and redraws.
- [ ] **Step 4:** `python3 scripts/session-checks.py celestina` → every step exits 0.
- [ ] **Step 5: commit** `celestina-maintenance: Show the pending updates in the session menu and open the terminal to update`.

### Task 043.4: ledger, evidence, validation row

Same shape as Task 042.4. Files: the ledger row after CEL-I-042's, a `VAL-CEL-I-043` section,
`celestina/docs/evidence/2026-12-04-cel-i-043-updates-row.md` (records the real samples, the
synthetic `checkupdates-some.txt`, the unrecorded `paru -Qua` empty exit, the real `checkupdates`
timing 0.7 s), `celestina/docs/inventories/2026-11-25-cel-tracks/CEL-I-043.numstat.tsv`.

- **Intended change:** `Add the pending updates to the session menu: a bounded worker counts repository and AUR updates (no VCS packages) with checkupdates and paru -Qua, two minutes after the start, every six hours, after a resume and when pacman's database changes; the session piece shows a dot, the menu a row that opens a 420 px list, and a button opens kitty running paru; the shell never updates by itself (the author's request of 2026-12-04; third wave design, updates variant B approved 2026-12-04; plan `docs/superpowers/plans/2026-12-04-celestina-notices-updates-plan.md`)`.
- **VAL row `VAL-CEL-I-043`** (pending; requires the deployed shell after the landing and a restart
  of the shell by the author): procedure (1) wait two minutes after the shell starts, or open the
  session menu; (2) look at the session piece and the menu; (3) open the row and scroll the list;
  (4) press `"Actualizar en terminal"`; (5) run the update in the terminal, then reopen the menu;
  (6) with the network off, press `"Reintentar"`. Pass: (1) and (2) a dot while updates exist, the
  row shows the count; (3) the sheet widens to 420 px with the packages and `"AUR"` marked, no
  `-git` packages; (4) a kitty window runs `paru`; (5) the dot and row go away within about 20 s of
  the pacman run ending; (6) `"Sin conexión: no se pudo comprobar"` with the old list kept.
- [ ] **Steps:** write, run the document and language guards (exit 0), `stop-slop`, `/simplify`,
  commit `celestina-maintenance: Record CEL-I-043's evidence and validation row`.
- **Exit:** `CEL-I-043.R`, up to two rounds (Fable, high, `/code-review`); land on the author's word
  after CEL-I-042; then the author installs and restarts the shell.

---

## Self-review

- Spec coverage: 042 (origin tag and `Invoke` → `Message`, close and expiry reported, persistent,
  update in place, danger, spinner): 042.1-042.3. 043 (worker, VCS rule, timing, dot, row, 420 px
  step, button via launcher, error with kept list, no root): 043.1-043.3. STYLE-ICONS-7: S1.
  Unplaced by design: the producers (CEL-I-044/045), the `Reintentar` in notices of those units.
- Types: `ShellOrigin`, `ShellNoticeEvent`, `Snapshot`, `Trigger`, `Outcome` are named once and used
  by the same spelling in later tasks.

## Questions only the author can answer

1. `eject` is the preview's own drawing and may not exist in Lucide 1.27.0. Keep it as a local
   glyph (no sync-script entry), or draw Lucide's if one exists? Default in this plan: keep the
   preview's.
2. A kept good list with a failed check: this plan keeps the dot and count and puts the error panel
   above the list. The preview only drew the error with no list. Fine?
3. When another program owns `org.freedesktop.Notifications`, no shell notice (this wave's USB,
   hang) can show. Same limit as polkit's today; accepted?

## What this plan did not check

No code was compiled or run; paths and line numbers come from reading `main` 40f046df. The real
`checkupdates` with updates pending and `paru -Qua` with nothing pending were not recorded; the
availability of `eject` in Lucide was not checked; whether the sheet's `resize` animates a width
change (only height changes exist today) is read from `motion.rs`'s signature, not exercised: the
step `the_session_sheet_grows_to_420_and_back` in 043.3 is the first proof.
