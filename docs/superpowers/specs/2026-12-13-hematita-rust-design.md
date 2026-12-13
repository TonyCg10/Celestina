# Hematita in Rust: design

Status: approved by the author on 2026-12-13. Size: a project (several units, several sessions).
Inputs: [ADR 0015](../../decisions/0015-app-windows-on-the-shell-toolkit.md),
[ADR 0016](../../decisions/0016-the-shell-uses-the-suite-controls.md),
[ADR 0017](../../decisions/0017-one-workspace-and-compile-rules.md) and its plan-2
amendment, the "Rust applications" template of `docs/standards/architecture.md`, the Cuprita precedent
(`docs/superpowers/specs/2026-12-11-cuprita-rust-design.md`, its plan, and `cuprita/` as it stands), the apps
study of 2026-10-16 (outside the repository, not linked), and the Qt Hematita
1.3.2 (`hematita/`, its design `docs/superpowers/specs/2026-09-21-hematita-design.md`, its storage design
`2026-09-23-hematita-storage-design.md`, `hematita/AGENTS.md`, `hematita/VALIDATION.md`).

Approved look: the preview the author approved on 2026-12-13, version 2
(https://claude.ai/artifact/YBKCirV4CoxcMuPh1eZmRQ; its page and sources are
outside the repository, not linked). Its screenshots are in
[`docs/evidence/2026-12-13-hematita-preview/`](../../evidence/2026-12-13-hematita-preview/), recorded in
[the preview evidence](../../evidence/2026-12-13-hematita-preview.md).

## 1. Intent

Hematita is the suite's resource monitor: Rendimiento, Procesos, Aplicaciones, Sensores, Servicios and
Almacenamiento. It is the second application to leave Qt, after Cuprita. The reason is the suite's direction (one
visual stack in one language, no Qt on the machine, no CXX-Qt seams), not a defect of Hematita. The author asked for
a **faithful translation**: the same sections, layout and behaviour, drawn with the suite's controls.

## 2. Goals, non-goals, anti-goals

Goals

- Every behaviour the Qt Hematita has and its validation rows check (`VAL-H1` to `VAL-H5`, `VAL-VIS-2`, `VAL-S1` to
  `VAL-S3`, `VAL-HEM-H1`, `VAL-HEM-H1-B`), except what section 7 lists as knowingly short.
- The approved preview's look, the reference for every unit's review.
- One owner for each rule: the pure logic that lives in the Qt package today moves to one crate both builds use;
  what the toolkit lacks is built in the toolkit, for its first consumer.
- Idle cost no worse than today's row: Hematita idles under 1 % of a core (`VAL-H1`).

Non-goals

- New features. No history across runs, no alerts, no non-AMD GPU, no per-process network (the design of 2026-09-21,
  §1, stands).
- Accessibility through AT-SPI (unit `A11Y` of the app base).
- Any change to `hematita-core`'s public API, to tokens, or to the shell's look.

Anti-goals (a failure even if it technically works)

- The author's daily Hematita broken while the Rust one is validated.
- A second copy of the sampler, the signal gate, the unit actions, the deletion path or the treemap geometry.
- A visible difference from the approved preview that nobody decided.
- A graph animation that costs more than the idle row allows.

## 3. Constraints

- The base's constraints: no new `unsafe`; no production `unwrap`, `expect` or `panic!`; one loop with worker
  threads; typed errors; every dependency justified in its manifest.
- Product copy is Spanish, in one `copy.rs` whose head says `language-contract: product-copy`; the words are the Qt
  build's `qsTr()` strings unless the preview changed them.
- Strangler (ADR 0015 point 5): the Qt build stays installed and is what the desktop entry and Siderita's «Abrir en»
  start until the author passes the Rust build's validation rows. The switch and the removal of Qt are separate
  units, each with the author's go-ahead.
- Compile rules (root `AGENTS.md`): `cargo check -p` and filtered `cargo test -p` while working; `cargo fmt` then
  `python3 scripts/session-checks.py <project>` once when the code is finished; subagents run only the first rule;
  `CARGO_BUILD_JOBS=3`; at most two sessions compiling; never two smokes at once; nothing against the live session;
  measure and land only with load under 8.
- The Rust package builds on the shell's target (`CARGO_TARGET_DIR=celestina/target`) and keeps its lockfile aligned
  with the shell's (`scripts/check-lock-alignment.py`), as Cuprita does.
- Session worktrees through `scripts/worktree.sh`; the canonical checkout is never edited.
- Ledger rows go in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`) with prefix `suite:`, ids
  `HEM-RUST-<unit>`, born `active` and linking their evidence (the Cuprita units were `CUP-4-*` rows there too).
- The root `AGENTS.md` is 2 bytes under its budget: nothing is added to it without removing as much.
- Every new source file starts with a header comment (the pre-commit hook checks it).

## 4. Approaches considered

How to build it (the author chose A on 2026-12-13):

- **A. The base first, for its first consumer, then the application (chosen).** Units LIST, AREA and USAGE add what
  the toolkit lacks; the sections follow.
- B. The application first on today's `scroll_area`, LIST only if measured slow. Rejected: the list keys are missing
  either way, and a slow process list would mean redoing four sections.
- C. Everything local to Hematita. Rejected: the treemap and the usage list are already shared controls of the
  style (Siderita uses them), so a local copy would be a second owner.

Where the pure logic of today's `hematita/src/` goes (the author chose A on 2026-12-13):

- **A. A shared crate first (chosen).** Unit E moves it to `celestina-rs/crates/hematita-engine`; the Qt build uses it
  from there; the Rust build uses it from its first unit. Not `hematita-core`: the shell and Siderita depend on it and
  would inherit the sampler's dependencies (zbus, `siderita-ops`).
- B. Copy it into the Rust package and freeze the Qt sources. Rejected: two live copies for weeks.

Navigation (the author chose on 2026-12-13): the side list of Cuprita, collapsing to an icon rail under 720 px, with
the fixed top bar, instead of today's pill strip. Graphs (the author chose on 2026-12-13): a rounded monotone curve,
and a one-step glide per sample if its measured cost is proportionate; otherwise today's jump, with the curve.

## 5. The design

### 5.1 Unit E: `hematita-engine`

A new crate in the `celestina-rs` workspace, no toolkit and no Qt. It receives, unchanged in behaviour and with their
tests:

- `sampler.rs` (the thread that reads the machine once a second and publishes an immutable `Snapshot`),
  `kernel_text.rs` (the bounded reader), `publish.rs` (the 80/90 load thresholds, staleness, the revision ticket,
  which numbers each kind publishes), `privilege.rs` (`pkexec /usr/bin/kill` with a fixed argument shape),
  `watchdog.rs`, `locations.rs`, `browse.rs`, `analysis_view.rs`, `analysis_session.rs`.
- The parts of `actions.rs` and `usage_worker.rs` that are not Qt (the three storage actions, the scan, the content
  check and the graft scan): their Qt seams (5 and 7 lines today) stay in the Qt adapter.
- Two rules that today live inside Qt adapters and that the Rust build must reach without copying them:
  - **the signal gate** of `processes.rs`: the PID must be in the latest snapshot, `/proc` must still show the start
    time and owner it showed then, never PID 1 or this process; the user's own process is signalled through
    `rustix`, another user's through `privilege.rs`;
  - **the unit actions** of `services.rs`: start, stop and restart through systemd on the right bus, polkit on the
    system bus, every outcome typed.

  Each becomes one engine function the Qt adapter now calls; the adapter keeps only the Qt properties.
  `hematita/AGENTS.md`'s boundary lines that name `processes.rs` and `services.rs` as the only place are rewritten
  to name the engine functions.

The engine's dependencies are today's: `hematita-core`, `celestina-core` (`desktop_entry`, cancellation; not the
`activation` feature, which stays with each window), `rustix`, `zbus`, `siderita-ops`. The Qt build's behaviour does
not change and its validation rows are not re-run; its own tests and the engine's tests are the proof.

### 5.2 Unit LIST: virtual lists and list keys

- **One owner for the row window.** `celestina/src/scrolling.rs` (the shell's `reveal`, `built`, `thumb`) moves to
  `celestina-ui` as its scrolling arithmetic; the shell and `celestina-app::scroll` delegate to it. `built` gains a
  variant for rows of different heights (prefix sums), which Aplicaciones needs (group rows 52 px, process rows 34).
- **A key the focused node did not use reaches the product.** `celestina-ui`'s `Interaction::key` returns a new
  `UiEvent::Key(Key, ListKey)` for Up, Down, Left, Right, Home, End, Page Up, Page Down, Delete and BackSpace (with
  Shift and Ctrl) when no built-in rule (field, slider, Tab, Activate, Escape) took it. Enter and Space stay
  `Activate`. The shell ignores the new event.
- **`celestina-app::list`.** `ListState` (cursor, the `ScrollState`, the first built row) and
  `list(key, &ListState, rows, viewport, build_row)`: it builds only the rows in view plus a margin, with spacers
  above and below, each row keyed by the product's own identity (PID, unit name, path), so a refresh keeps the
  cursor, the selection and the scroll where they were. The list moves its cursor and scrolls to show it for
  Up/Down/Home/End/Page keys and hands the others (Left, Right, Delete, BackSpace, Activate) to the product.
- Gallery section with 10,000 rows; a bench test asserts how many rows one frame builds.

### 5.3 Unit AREA: the graph's fill

- `celestina-ui`'s `DrawShape` gains `Area { path: ShapePath }`, a closed path filled with its ink
  (`Painter::fill_path` already exists).
- `celestina-paint`'s `Role` gains the six glyph accents (`glyphAccentBlue`, `Violet`, `Cyan`, `Green`, `Amber`,
  `Coral`) that the scheme already defines: the graph's kind colours and the usage palette. No token is added.
- The monotone curve (Fritsch–Carlson: no overshoot, so no invented peaks) is a pure function in `celestina-paint`'s
  shape module beside `ShapePath`, with tests that the curve never leaves the samples' range.
- The glide is measured here, on a gallery graph fed one sample a second, at idle, against the same graph without
  glide: if the glide keeps the window under 1 % of a core and adds no more than 0.5 percentage points, Hematita uses
  it; otherwise H2 draws the jump. The evidence states both numbers.

The graph itself (the history graph, the sparkline, the per-core grid) stays in Hematita: one consumer.

### 5.4 Unit USAGE: treemap and usage list controls

- `celestina-app::controls::treemap` takes tiles already laid out (rect in 0..1, label, size text, tone, marked,
  dimmed, remainder) and draws them with a cursor, marks and dimming, as `CelestinaTreemap.qml` does. The geometry
  stays in `hematita-core::usage::layout::squarify` (Siderita depends on `hematita-core` already); the control does
  not depend on it.
- `celestina-app::controls::usage_list`, on `list`: icon, name, the proportion bar in the tone, size and percentage,
  detail, mark; empty text supplied by the product.
- Tones: the product passes a role per tone; the usage palette's order (blue, violet, cyan, green, amber, coral) and
  the tile fill `usageTile` (0.48) come from the tokens.
- Gallery sections beside the Qt controls' captures.

### 5.5 The application: `hematita/rust/`

A second Cargo package in the project, as Cuprita had (`cuprita/rust/`): its own workspace and lockfile, on the
shell's target, binary `hematita-rust`, single-instance name `org.celestina.HematitaRust` until the switch, one
constant in `activation.rs`. Following the template: a library and a thin `main.rs`; state and views in `src/`;
the domain in `hematita-core` and `hematita-engine`; one integration test binary; test support as a crate under
`[dev-dependencies]` only if needed.

- **Window.** 1000×680 at open (a named constant, token candidate), minimum 640×420. Side list of the six sections
  with their glyphs (gauge, view-list, app-window, zap, toolbox, hard-drive), 208 px, a 56 px rail under 720 px,
  the top bar with the section's title. Ctrl+1 to Ctrl+6 select sections (Ctrl or Alt only, as Cuprita's rule).
- **One sampler subscription** publishes `Snapshot`s to the loop through `Sender`; the `publish.rs` rules decide what
  each row shows; a stale snapshot is dropped.
- **Fake mode** `HEMATITA_FAKE=1`: a scripted snapshot source built from `hematita-core`'s fixtures, fake services
  and fake actions that record what they were asked and never signal, start, stop, trash or delete anything. The
  smoke and every screenshot run in it.
- **Sections** as the preview: Rendimiento (resource list with sparklines, detail with the big graph and facts, the
  per-core grid behind an icon toggle); Procesos (search with 150 ms debounce, count, sortable columns both ways,
  Terminar and Matar with the confirm dialog, the foreign-owner line); Aplicaciones (groups with the desktop icon,
  folded on first open, Left/Right and Space fold); Sensores (a card per chip, a row per channel, extremes and limit);
  Servicios (search, the three scope toggles, Iniciar/Detener/Reiniciar with confirmation, the bus error line);
  Almacenamiento (locations, browsing with crumbs, scan with progress and cancel, the analysed list with details and
  the treemap at 42/58, duplicate and empty filters, marks with Space, Supr to the trash, the permanent deletion
  dialog, the folder argument and the `Open` hand-off).
- **The appearance file** through `celestina-settings`' follower, as Cuprita.
- **Smoke phase** `hematita` in `celestina/scripts/smoke/hematita.sh`, modelled on `cuprita.sh`: built beside the
  binary under test, started in fake mode by name, one window with `org.celestina.HematitaRust`, Ctrl+2 and Ctrl+6
  move the section, a second launch raises and exits 0.
- **Session checks**: `scripts/session-checks.py` learns the Rust package's fast checks (fmt, clippy `-D warnings`,
  tests) from `hematita/rust/`, and the lock-alignment guard its lockfile; the first unit proves the layout against
  every guard before it writes code.

### 5.6 Delivery

| Unit | Delivers | Waits for |
|---|---|---|
| D | this design and its plan in the repository, the preview's screenshots | the author's approval |
| E | `hematita-engine`; the Qt build on it | D |
| LIST | the row window's one owner, `UiEvent::Key`, `celestina-app::list` | D |
| AREA | `DrawShape::Area`, the glyph accent roles, the monotone curve, the glide measurement | D |
| USAGE | treemap and usage list controls | LIST, AREA |
| H1 | `hematita/rust/`: window, navigation, hand-off, appearance, fake mode, smoke phase, session checks | E |
| H2 | Rendimiento | H1, AREA |
| H3 | Procesos and Aplicaciones | H1, LIST |
| H4 | Sensores and Servicios | H3 |
| H5 | Almacenamiento | H4, USAGE |
| V | validation rows of the Rust build | H2–H5 |
| S | the switch: installed `hematita`, desktop entry, the name `org.celestina.Hematita` | V passed, the author's go-ahead |
| Q | removal of the Qt code | S validated, the author's go-ahead |

E, LIST and AREA can run at the same time (disjoint files: `celestina-rs` and `hematita/src`; `celestina-ui`'s input
and scrolling with `celestina-app`; `celestina-ui`'s draw parts with `celestina-paint`). LIST and AREA both touch
`celestina-ui`: different files, but each verifies the shell, so they land one after the other.

## 6. Risks

| Risk | Mitigation |
|---|---|
| E changes the daily Qt Hematita | characterization first: the Qt build's tests and the moved tests pass unchanged; no behaviour change; the landing builds and verifies the Qt project |
| `UiEvent::Key` changes what a key does in the shell | the shell ignores it; the shell's tests and smoke run in LIST |
| A virtual list loses the cursor or the scroll on refresh | rows keyed by identity; tests that refresh a list of 500 rows with the cursor at 300 |
| The glide costs too much | measured in AREA with a written threshold; the fallback is decided before H2 |
| The signal gate or the deletion path drifts in the move | security review cap of 3 rounds for E and H3, H5; the gate's tests move with it |
| The Rust build cannot be reached from Siderita during validation | known: «Abrir en» starts the Qt build until S; the validation rows open folders by argument |

## 7. Knowingly short until later units

- No AT-SPI tree until `A11Y`: the rows that ask Orca to read list rows (`VAL-S3`'s pass condition) are marked as
  not checkable on the Rust build.
- The activation token from the launcher (as Cuprita).
- Siderita's «Abrir en» reaches the Qt build until S.

## 8. Calls made in this design (the author may change them)

- **Application icons** need no new toolkit work: `celestina-paint`'s `IconKey::desktop_icon(value)` already resolves
  a `.desktop` `Icon=` value through the icon theme (absolute path → file, name → theme), as the shell's launcher
  and overview use it. H3 uses it, with `app-window` as the fallback the Qt build has.
- **Hematita's own small pieces stay local** (one consumer, root `AGENTS.md`: an unspecified visual control stays
  local until two consumers prove the same semantics): the sortable column header (a ghost button with the sort
  glyph), the location's fill meter, the scan's progress line (count text, path elided at the left, the base's
  `spinner`, a Cancelar button), the scope toggles (the base's `icon_toggle` in a capsule group), the history graph,
  the sparkline and the per-core grid. The mark in the usage list belongs to USAGE.

## 9. Left to the builder

The exact names of the engine's public functions; the module split inside `hematita/rust/src/` (one module per
section, as Cuprita); the fake snapshots' contents; the order of steps inside each unit; the column widths, which
follow the Qt build's.
