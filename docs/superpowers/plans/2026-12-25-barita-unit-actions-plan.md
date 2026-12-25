# Barita unit actions plan (BAR-3, E2 of Calisto F6)

Unit `BAR-3`, prefix `suite:`, kind `maintenance`, one landing. Ledger: `docs/plans/active/2026-11-25-cel-tracks-docs.md`.

- Spec: section 10 of Calisto's `docs/superpowers/specs/2026-12-24-f6-unit-actions-design.md` (protocol in section 6,
  undo in 7), plan `docs/superpowers/plans/2026-12-24-f6-calisto-0.6.md` (E2 row, models table), both on Calisto's
  branch `f6-unit-actions`. Approved by the author on 2026-12-25.
- Approved preview (2026-12-24, eight decisions): `CODIGO/docs/planes/2026-12-24-calisto-f6-preview-resumen.md`;
  page and copy in `"…-preview-artefactos/src/units.js"` (card `unitCard`, row `bootPage`, dialog `unitDialog`, wait
  `unitWait`, outcomes `unitOutcome`, notice `applyUnit`). Reference of the implementation and of the review; no
  new preview.
- Protocol: Calisto `PROTOCOL-V4.md` and `proto/fixtures/v4/` at `1d69ae1` (branch `f6-unit-actions`, not on
  `main`; the number 4 is provisional: F8 uses it on another branch, the second to merge renumbers). Before
  landing: Calisto 0.6 is on Calisto's `main`, and `git -C ../CALISTO diff 1d69ae1 main -- PROTOCOL-V4.md proto/`
  (or the renumbered file) is read; any change is applied to C1 and the tests.

- **Renumbered 2026-12-25:** Calisto's `main` took v4 for the AUR approval, so F6 is v5 (`PROTOCOL-V5.md`,
  `proto/fixtures/v5/` at `b054961`). Every "v4" of the unit actions below reads "v5"; the client copies no v4
  fixture. Before landing, compare against `b054961` instead of `1d69ae1`.

## Delivery → chunks

| Delivery | Chunks | Lands |
|---|---|---|
| BAR-3 · Barita: acciones en Inicio | C1 client v4 and fake, C2 Inicio card and row marks, C3 dialog, calls and outcomes | once, after Calisto 0.6 is on `main` and the review, on the author's word |

## Models (heuristic estimate, per chunk)

| Chunk | Who | Model | Effort | Why |
|---|---|---|---|---|
| Session | this session | Opus 5.5 | medium | Plans, briefs, reads each diff, battery, evidence; implements only fixes |
| C1 | subagent | Sonnet 5.5 | medium | Types and fixtures from a fixed protocol; the fake follows the preview's rule |
| C2 | subagent | Sonnet 5.5 | medium | One card and two row marks, copy from the preview |
| C3 | subagent | Sonnet 5.5 | high | The dialog's states, stale dry runs, four outcomes, undo |
| BAR-3.R | reviewer subagent | Opus 5.5 | high | Different from the implementers; `/code-review`; the path asks for authorisation, 3 rounds at most |

The F6 plan's table gives E2 to a Sonnet session at medium; the implementation stays on Sonnet, the session that
coordinates is Opus. Model, effort, rounds and defects go in the evidence.

## Global constraints

- Barita depends on no Calisto crate. No test opens the real `calisto.sock` or calls systemd; `BARITA_FAKE=1` and
  `FakeSource` only. Nothing touches the Calisto repository or its services.
- The fake's data: `preview/services.jsonl` now carries the v4 fields (`protected_by`, `triggered_by`, filled
  descriptions) and `preview/units.jsonl` one line per unit with `stop`, `mask`, `wanted_by` (stop and mask reach,
  at most 32), `hit` (`stop`/`mask`/`disable`: protected units each op reaches) and `trig_state`, all derived from the
  preview's `build.py` rule over the author's `systemctl show` of 2026-12-24 (unit names only, already in BAR-1's
  preview data). Absent keys mean empty.
- Product copy Spanish in `barita/src/copy.rs` (`language-contract: product-copy`), the preview's words verbatim.
  New source files start with a header comment. No `unsafe`, no production `unwrap`/`expect`/`panic!`.
- Chunk checks only: `CARGO_BUILD_JOBS=3 cargo check -p <crate>` and `cargo test -p <crate> <filter>`. No clippy,
  battery, smoke, nest or screenshots. Check the load (`cat /proc/loadavg`) before compiling; wait while it is
  above 8.
- Subagent prompts start with "Responde en modo caveman: frases cortas, sin relleno", carry their chunk text, and
  say: no battery, no clippy, no landing documents, no plans, no ledger.

## C1 · `calisto-client` speaks v4

**Files:** `celestina-rs/crates/calisto-client/{README.md,src/{proto,client,fake,lib,tests}.rs,src/fake/tests.rs}`,
`fixtures/v4/*.jsonl` (copied at `1d69ae1`), `preview/{services,units}.jsonl` (generated).

- `ActionKind::{UnitDisable, UnitMask, UnitStop}`; `Action::UnitDisable { scope: Scope, unit: String }`,
  `UnitMask`, `UnitStop` (same fields); `needs_version` 4 for them.
- `pub fn valid_unit_name(name: &str) -> bool` (PROTOCOL-V4 §2: ≤ 256 bytes, `[A-Za-z0-9:_.\@-]`, ends `.service`,
  `.socket` or `.timer` with a non-empty stem, no `/`, no `@.`); `check_actions` answers `CallError::Invalid` before
  sending for a unit action that fails it.
- `open_enum!(UnitOp { Disable, Mask, Stop })`; `UnitState { enabled: String, active: String }`;
  `Effect::Unit { scope, unit, ops, before, after, stops_with, cannot_start, wanted_by, triggered_by: Vec<String>,
  and *_more: u32 skipped when 0 }`.
- `Reason::Protected`; `ActionResult.protected_by: Vec<String>` (default, skipped when empty);
  `Warning::{Stopping, InstallDiffers}`.
- `ServiceItem.protected_by`, `triggered_by: Option<Vec<String>>` (absent below 4, present at 4 even when empty, so
  every fixture re-serialises to the same value), `protected_by_more`, `triggered_by_more: u32` skipped when 0.
- `JournalSummary.unit: Option<String>` (`<scope>:<unit>`).
- Negotiation tries 4, then 3, 2, 1. A v3 service keeps every page as today and lists no unit kind in `actions()`.
- Fake (`preview()`; `from_fixtures()` reads `fixtures/v4` too): `actions()` lists the three kinds. `act` on unit
  kinds, dry run or not:
  - state table of spec 6 against the services item (`invalid_target` otherwise; stop needs `active`);
  - refused `protected` with sorted `protected_by` when the item is `protected` or `units.jsonl` `hit[op]` is
    non-empty for any action;
  - one `Effect::Unit` per unit in batch order of first appearance, `ops` in execution order (disable/mask before
    stop); `before` from the item; `after`: disable → `disabled`, mask → `masked`, stop → `inactive`;
    `stops_with` = `units.jsonl` `stop` when the batch stops it, `cannot_start` = `mask` when it masks it,
    `wanted_by` when it disables or masks it, `triggered_by` = the item's, each minus units in the batch;
    warning `stopping` when the batch stops an active unit;
  - applied: items change, one journal record with one summary entry per action (`kind`, `unit`), `undo_id`;
    `undo` checks every unit (current == `after`, or == `before` counts as done, else `changed_since`, nothing
    written) and restores `before`.
  - `FakeSource::set_unit_outcome(Option<(ResultStatus, Option<Reason>)>)`: the next non-dry-run unit `act` or
    `undo` answers that status and changes nothing (tests of `denied`, `no_agent`, `failed`/`bus`).
- README: v4, fixtures from Calisto `1d69ae1` (branch `f6-unit-actions`, to compare before landing).
- [ ] Tests (`cargo test -p calisto-client`): every v1 to v4 fixture line parses and re-serialises to the same
  value; `valid_unit_name` table (accepts `avahi-daemon.service`, `getty@tty1.service`,
  `dbus-org.freedesktop.login1.service`; refuses `""`, `.service`, `a/b.service`, `../x.service`, `x.mount`,
  `foo@.service`, a NUL, 257 bytes) and `Invalid` before any byte is sent; a v3-only service: no unit kind, never
  sent; fake: avahi disable + socket + two stops → two effects, `stopping`, one record with four summary entries,
  undo restores; `dbus.socket` stop refused with `protected_by` `[NetworkManager.service, dbus-broker.service,
  wpa_supplicant.service]`; static disable → `invalid_target`; undo after an outside change → `changed_since`;
  injected `denied` changes nothing.
- [ ] Commit `Speak Calisto's protocol 4 in the Calisto client`.

## C2 · Inicio: the unit card and the row marks

**Files:** `barita/src/services.rs` becomes `barita/src/services/{mod,card,tests}.rs`; modify `barita/src/copy.rs`,
`barita/src/tests.rs` if a test moves.

- Card (units.js `unitCard`) replaces today's foot detail: title, sub line, three chips (scope, enabled word from
  `ENABLED_ES`, running or stopped) and the facts lines, copy word for word from `unitCard`.
- Protected line (`protLine`): `protected` → `"Protegida: Calisto nunca actuará sobre ella."`; non-empty
  `protected_by` → `"Protegida: la necesitan A, B y C. Pararla o enmascararla los tumbaría."`, no buttons but
  «Abrir en Hematita».
- Mine line (F6-4): the journal area's newest record with `state: applied`, `undoable`, and a summary `unit` equal
  to the item key; text as units.js `mine` (the "with" form when the record's first unit is another, the "also" form
  listing its other units), button to undo (C3 wires it; C2 emits the event).
- Hand-masked line (F6-6) when `masked*` and no record; static/disabled line (F6-5) per units.js `nodis`.
- Buttons (spec 6 table, units.js `acts`): `Desactivar` (`power`) off unless enabled-like or an enabled trigger;
  `Enmascarar` (`lock`) hidden when masked; link `Detener hasta reiniciar` only when active; `Abrir en Hematita`
  always. All off while a call is pending; none when `actions()` lacks the unit kinds (read-only Inicio: one hint
  line, wording in the tone of the client's `ReadOnly` copy, recorded as copy not in the preview).
- Row (units.js `bootPage`): second line `" · desactivada con Calisto"` (accent) for a unit in an applied record;
  lock column: `lock` for `protected` or non-empty `protected_by`, else `undo` icon for a changed unit, with the
  preview's tooltips.
- Card height: the foot grows to the card; the table keeps at least three rows at 640×420.
- [ ] Tests (`cargo test -p barita services`): on the fake at 1000×680 and 640×420: avahi card (chips, facts, both
  buttons, the link); ModemManager disabled → `Desactivar` off; `plocate-updatedb.timer` static line; `greetd`
  protected by name, no buttons; `dbus.socket` protected by the rule with the three names; a v3 fake (no unit
  kinds): no buttons and the hint; a journal record marks the row and the card; keyboard reaches each button.
- [ ] Commit `Show each unit's state, protection and Calisto's changes in Barita's Inicio`.

## C3 · Inicio: the dialog, the calls and the outcomes

**Files:** create `barita/src/services/{dialog,calls}.rs`; modify `barita/src/services/{mod,card,tests}.rs`,
`barita/src/{app,copy}.rs`.

- Opening one of the three verbs builds the batch: the unit's action, the stop-now switch (on; adds `unit_stop` of
  the unit when active), one switch per `triggered_by` entry (on, adds the same action and, with the stop switch, a
  stop of the trigger; a trigger whose item is `protected` or has `protected_by` is shown off and disabled with the
  protected line's reason, F6-3). Sends `act` `dry_run:true` on a worker; again on every switch change. Each call
  carries a generation; an answer older than the newest is dropped.
- Dialog (units.js `unitDialog`, copy word for word), built only from the newest dry run's effects: title, lead
  paragraph per verb, the changed group with the unit and its trigger switches, the stop-now switch, the groups
  from `stops_with` and `cannot_start`, the boot line from `wanted_by`, the warning when a trigger is left out, the
  password line by scope; `*_more` as the "and N more" form. While a dry run is pending or after one is refused,
  the confirm button is off; a refused dry run shows its reason (protected list, `invalid_target`). The mask
  confirm is the danger kind. Focus enters the dialog and returns to the card button.
- Confirm sends the same batch `dry_run:false`. System scope: the wait dialog (units.js `unitWait`; its cancel
  closes it, the call goes on and its answer still lands). User scope: no wait dialog.
- Outcomes (units.js `applyUnit`, `unitOutcome`): `applied` → notice with undo of `undo_id`; `already` → notice that
  nothing changed (copy not in the preview); `denied` → the preview's error notice; `no_agent` → the preview's
  dialog with the matching `calisto services …` or `calisto undo <id>` command and a copy button; `failed` → the
  preview's failure dialog with `failed (<reason>)`; `refused` → the dialog's refused state; a `CallError` → the
  existing failure copy.
- Undo from the card or the notice: `undo(id)`, system scope with the wait dialog `Deshaciendo el cambio de X`;
  `applied` → notice `"<unit>: vuelve a estar como antes"` (warning `install_differs` adds one line, recorded as
  copy not in the preview); `changed_since` → dialog `No se pudo deshacer` with the preview's text and the manual
  commands derived from the record's summary in reverse (`sudo systemctl enable|unmask|start …`, `systemctl --user
  …` for user units).
- `app.rs`: `modal`/`modal_dismissed`, `Acted` and the notice action route to Inicio as they do for Permisos.
- [ ] Tests (`cargo test -p barita services`): avahi disable with socket and stop sends four actions, dialog shows
  the stops-with group and the boot line; turning the socket off resends and shows the warning; a
  stale dry-run answer is dropped; confirm → wait dialog → applied notice → row marked; `Deshacer` restores; user
  `pipewire.service` stop has no wait dialog; injected `denied`, `no_agent` (command copied), `failed`; undo
  `changed_since`; a protected trigger shown off; Escape and `Cancelar` close and restore focus.
- [ ] Commit `Disable, mask and stop units from Barita's Inicio, with their dependents first and an undo`.

## After the chunks (session)

- Documents: `barita/{STATUS,ROADMAP,README,VALIDATION}.md` (rows `VAL-BAR-10` disable avahi with its socket and
  undo from Barita, `VAL-BAR-11` user unit stop and undo, `VAL-BAR-12` `dbus.socket` and `greetd` refused,
  `VAL-BAR-13` the password window and its cancel), `calisto-client/README.md`; `stop-slop`.
- `cargo fmt`, `python3 scripts/session-checks.py barita` once; `/simplify` in the session; evidence
  `docs/evidence/2026-12-25-bar-3.md` (no smoke; unseen on screen: everything); review BAR-3.R.
- Stop until Calisto 0.6 is on Calisto's `main`; compare its protocol with `1d69ae1`, fix, then give the author:
  `python3 scripts/land-unit.py unit/suite/BAR-3 --kind maintenance --summary "…"` from the canonical checkout.

## Review focus

1. A stale dry run never reaches the dialog or the confirmed batch (generation drop).
2. The confirmed batch is exactly the last dry-run batch; no action is sent for a protected trigger.
3. A unit action never reaches a v3 service; an invalid unit name never leaves the client.
4. The mine line and undo follow the journal, not local guesses; `changed_since` writes nothing.
5. `Cancelar` in the wait closes the dialog and the late answer still reports the outcome.
