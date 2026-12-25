# Barita plan (BAR-1, E2 of F3)

Unit `BAR-1`, prefix `suite:`, one landing. Goal, models, global constraints and review focus are those of
`/home/toni/CODIGO/docs/planes/2026-12-24-barita-f3-plan.md`, copied below. Spec:
[the Barita design](../specs/2026-12-24-barita-design.md). Approved by the author on 2026-12-24.

## Models (heuristic estimate, per chunk)

| Chunk | Who | Model | Effort | Why |
|---|---|---|---|---|
| E1 session | — | Sonnet 5.5 | medium | Plan carries the design |
| C1 | session | Sonnet 5.5 | medium | Types and fixtures |
| C2 | subagent | Sonnet 5.5 | high | Byte-exact writer, hostile input |
| C3 | subagent | Sonnet 5.5 | high | Undo correctness; raise to Opus if a round of review finds a defect of the goal |
| C4 | session | Sonnet 5.5 | medium | Wiring, private D-Bus peer test |
| C5 | session | Sonnet 5.5 | medium | CLI and text |
| E1.R | reviewer | Opus 5.5 | high | Different from implementer; writes user files |
| E2 session | — | Sonnet 5.5 | medium | |
| B1 | subagent | Sonnet 5.5 | medium | Follows `melibea-client` |
| B2, B3 | session | Sonnet 5.5 | medium | Small toolkit changes |
| B4 | subagent | Sonnet 5.5 | medium | Seven pages after Hematita's pattern |
| B5 | subagent | Sonnet 5.5 | high | The editor: most states, most copy |
| B6 | session | Sonnet 5.5 | medium | Registration traps listed below |
| E2.R | reviewer | Opus 5.5 | high | |
| E3 (S1) | session | Sonnet 5.5 | medium | Small |
| E3.R | reviewer | Opus 5.5 | medium | Launch path of every application |

Review rounds: 2 per delivery at most. Model, effort, rounds and defects go in each evidence.

## Global constraints

- Calisto never names Celestina. v1 messages and `proto/fixtures/v1/*` stay byte-identical.
- No test touches `~/.local/share/flatpak`, `~/.local/state/calisto` or the session permission store: temporary
  directories and a private `dbus-daemon`/peer only. Nothing is installed, enabled or restarted.
- Chunk checks only: `cargo check -p <crate>` and `cargo test -p <crate> <filter>`, `CARGO_BUILD_JOBS=3`.
  Full battery once per delivery: Calisto `cargo fmt --all --check && cargo clippy --workspace --all-targets
  -- -D warnings && cargo test --workspace`; Celestina `cargo fmt` then
  `python3 scripts/session-checks.py <project>`.
- No smoke, nest or screenshots. Evidence says what stays unseen.
- Repo text English; product copy Spanish in one `copy.rs` per crate (`language-contract: product-copy`).
  Every new source file starts with a header comment. No `unsafe`, no production `unwrap`.
- Bounds (spec 5.1, 5.3): request ≤ 64 actions; `entry`/`name`/`value` ≤ 256 bytes, no `;`, newline or control
  character; override file ≤ 64 KiB; `flatpak` item lists ≤ 256, `raw` ≤ 8 KiB; journal keeps 256 undoable records.
- No commit lands, pushes or installs without the author. Subagent prompts start with
  "Responde en modo caveman: frases cortas, sin relleno", carry their chunk text, and say: no battery, no
  clippy, no landing documents, no plans.

## Review focus

1. An override edited by Flatseal between Barita's `dry_run` and `act`: the action applies to the file as it is
   now, and the result's `before` shows it. Test in C3 (`act_uses_the_file_as_it_is_now`).
2. An override that is a symlink, a directory or a FIFO: `refused`/`invalid_target`, nothing written. Test in C3.
3. Undo after the application was uninstalled or its override removed by hand: `changed_since`, no file
   recreated. Test in C3 (`undo_refuses_when_the_target_changed`).
4. Calisto restarts while Barita shows a dialog: the client reconnects, the dialog closes with the failure copy,
   no action is resent. Test in B1 (`a_dropped_connection_fails_the_pending_call_once`) and B5.
5. A desktop id with characters systemd must escape (`org.example.App-Name`, spaces, `@`): the unit name is
   valid and Calisto's `identify` returns the id. Test in S1 with the cases of `calisto-core/src/identity.rs`.

---

## E2 · Barita (`/home/toni/CODIGO/CELESTINA`, unit `BAR-1`)

Worktree `scripts/worktree.sh`; ledger row first; the spec part (design sections 7 and 7.5) goes to
`docs/superpowers/specs/2026-12-24-barita-design.md` and this E2 part beside it as the unit's plan.

### B1 · `calisto-client` (subagent)

**Files:** create `celestina-rs/crates/calisto-client/{Cargo.toml,README.md,src/{lib,proto,socket,client,fake,copy}.rs,fixtures/v1,fixtures/v2}`;
modify the workspace `Cargo.toml`.

- Fixtures copied from the E1 commit named in `README.md`. Own serde types; unknown fields ignored, unknown enum
  values kept as `Other(String)` so a newer Calisto does not break a page.
- Socket: the check and bounded reader of `melibea-client::socket` (`check_socket`, `read_line_bounded`) move to
  `celestina-core` as `user_socket` and both clients use it; `melibea-client` re-exports the old names.
- **Produces:** `CalistoConfig::from_env()` (`CALISTO_SOCKET`, `XDG_RUNTIME_DIR/calisto.sock`);
  `enum Link { Absent, Stopped, Disabled, ReadOnly, Ready, Incompatible }`;
  `Client::spawn(config, areas: &[Area], wake: impl Fn() + Send) -> Client`; `Client::link() -> Link`;
  `Client::area(Area) -> AreaView { state, revision, items }`; `Client::act(actions, dry_run) -> Result<ActionResult, CallError>`;
  `Client::undo(id)`; `trait Source` implemented by `Client` and `FakeSource` (`FakeSource::from_fixtures()`,
  `FakeSource::preview()` with the preview's data, actions applied in memory).
- [ ] Tests (`cargo test -p calisto-client`): every fixture line parses; v2 refused → falls back to v1 →
  `ReadOnly`; no socket → `Absent`; socket with wrong owner or mode → `Absent` with a logged reason; snapshot then
  deltas give the same items as the final snapshot; Review focus 4; backoff capped at 10 s.
- [ ] Commit `Add the Calisto client crate`.

### B2 · Notice with an action

**Files:** `celestina/crates/celestina-app-kit/src/notice.rs`, `celestina/crates/celestina-app/src/{notice.rs,notice/tests.rs,host.rs}`.

- `Notice.action: Option<NoticeAction { label: String, id: u32 }>`; the capsule gains a text button after the
  message (preview section "Acciones"); `App` receives `Event::NoticeAction(id)`. Enter/Space on it when focused,
  Tab reaches it, pointer hover pauses the timeout, focus returns where it was.
- [ ] Tests (`cargo test -p celestina-app notice`): without `action` the layout is unchanged (existing tests
  stay green untouched); click and key deliver the id once; the notice closes after the action.
- [ ] Commit `Add an action button to the app notice`.

### B3 · Table with column titles

- [ ] Read `hematita/src/processes/table.rs` (1432 lines) against the preview's three tables (Vulnerabilidades,
  Puertos, Inicio): columns with fixed and flexible widths, a sortable header, virtual rows, row focus.
- [ ] If the intersection is real, extract `celestina/crates/celestina-app/src/table.rs`
  (`Column { title, width: Fixed(f32) | Flex(f32), align }`, `TableHead`, `row_cells`) and move Hematita to it in
  the same chunk, its tests unchanged. If not, Barita keeps `barita/src/table.rs` and the evidence says why in
  three lines. `celestina-app` line budget: check `scripts/` guard before adding.
- [ ] Tests (`cargo test -p celestina-app table` or `-p barita table`): widths at 960 and 640 px; sort toggles.
- [ ] Commit.

### B4 · Window and read-only pages (subagent)

**Files:** create `barita/{Cargo.toml,rust-toolchain.toml,src/{main,args,activation,app,copy,source,summary,vulnerabilities,sensors,reviews,listeners,services,drift,states,tests}.rs}`.

- Pattern: `hematita/src` (`app`, `copy`, `fake`, `section`, `activation`, `args`). `BARITA_FAKE=1` uses
  `FakeSource::preview()`. Side list order and labels as the preview; rail under 720 px.
- Pages render `AreaView`s only; states `starting`, `unavailable`, `disabled`, and `Link::{Absent, Stopped,
  Disabled, Incompatible}` use the preview's "Estados" boards and copy verbatim.
- Drift `Marcar como visto` and `Marcar todo como visto` send `DriftAck` (one `act`); notice with `Deshacer`.
- `Abrir en Hematita`: `org.celestina.Hematita` activation; pass `--section services` only if
  `hematita/src/args.rs` accepts it today, otherwise plain.
- [ ] Tests (`cargo test -p barita`): each page from the fake at 960×640 and 640×420 has the preview's rows and
  counts (22 vulnerabilities, 3 drift items, 93 + 21 units at boot); every link state shows its copy and no
  page content; drift ack removes the row and `undo` returns it.
- [ ] Commit `Add Barita's window and read-only pages`.

### B5 · Permissions editor (subagent)

**Files:** create `barita/src/permissions/{mod,list,editor,vocabulary,leftover,screencast,dialogs,tests}.rs`.

- `vocabulary.rs`: the entries the editor lists while off, grouped as the preview does (the group names are
  in the preview's permission editor) with Spanish labels; unknown entries from Calisto show with their raw name.
- A toggle: `act(dry_run: true)`; `Warning::Broad` → confirmation dialog (360) with the added and removed lines
  of `before`/`after`; else `act`. Result `Applied` → notice with `Deshacer` (`undo_id`); `Already` → nothing;
  `Refused`/`Failed` → failure dialog with the reason's copy. Controls are disabled while a call is pending.
- Reset, leftover removal, `Olvidar todos` (screencast grants): always confirm, showing `raw`; one `act`.
- `Link::ReadOnly`: controls disabled and one line telling the author that the installed Calisto cannot change permissions yet and must be
  updated (the wording is in `copy.rs`, taken from the plan the author approved on 2026-12-24).
- Under 720 px: list and editor are two pages with a back button (preview decision 2).
- [ ] Tests (`cargo test -p barita permissions`), on the fake: the preview's live-window script (grant a broad
  permission → dialog → grant → notice → undo; `devices=all` off shows `quitado por ti`; remove the Lutris
  leftover → 6 left → undo → 7); each `Reason` maps to copy; `ReadOnly` sends nothing; keyboard: Tab order,
  Space toggles, Escape closes the dialog and restores focus; a dropped link mid-call shows the failure once.
- [ ] Commit `Add Barita's permission editor`.

### B6 · Project, icon, documents

- [ ] `barita/{AGENTS.md,README.md,STATUS.md,ROADMAP.md,VALIDATION.md,org.celestina.Barita.desktop,scripts/*}`
  copied in shape from `turmalina/` (five production scripts; `build-production.sh` passes `-p barita`).
- [ ] `docs/projects.toml`: project `barita` (id, path, `commit_prefix = "barita"`, version source), and
  `production_inputs` listing every linked path crate (`calisto-client`, `celestina-core`, `celestina-tokens`,
  the two app crates, fonts, icons, `tokens.toml`). Root `Cargo.toml` member.
- [ ] `celestina-style/icons/apps/org.celestina.Barita.svg` = `icono/icon-A.svg`, unchanged.
- [ ] `VALIDATION.md` rows `VAL-BAR-1..6` (design 7.5). `stop-slop` on the documents.
- [ ] `/simplify`; `cargo fmt`; `python3 scripts/session-checks.py barita` once; evidence (no smoke; unseen on
  screen: everything); review E2.R with `/code-review`.
- [ ] Landing, when the author says: `scripts/land-unit.py` as a `suite:` unit with `--kind maintenance`
  (traps: crate cap 20k lines per app package, activation allowlist, `Cargo.toml` member conflicts on rebase,
  imperative `--summary`). It touches `celestina-app-kit`, so the shell is a dependent project.

---

