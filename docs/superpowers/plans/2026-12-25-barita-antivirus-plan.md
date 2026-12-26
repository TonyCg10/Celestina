# Barita antivirus plan (BAR-4, E2 of Calisto F8)

Unit `BAR-4`, prefix `suite:`, kind `maintenance`, one landing. Ledger: `docs/plans/active/2026-11-25-cel-tracks-docs.md`.

- Spec: Calisto `docs/superpowers/specs/2026-12-24-f8-antivirus-design.md` (sections 5.4, 6, 7, 9, 12), plan
  `docs/superpowers/plans/2026-12-24-f8-calisto-0.8.md` (section "E2 · Celestina chunks", models table), both on
  Calisto's branch `f8-antivirus`, approved by the author on 2026-12-24.
- Approved preview (2026-12-24, six decisions of its section 10, plus A13): `CODIGO/docs/planes/2026-12-24-calisto-f8-preview-resumen.md`;
  page and copy in `"…-calisto-f8-preview-artefactos/src/scan.js"` (`avStatus`, `avDown`, `avBanner`, `runCard`, `scanTab`,
  `quarTab`, `avPage`, `restoreModal`), sidebar entry and summary row in `src/app.js` (lines 102, 129, 143, 193).
  Reference of the implementation and of the review; no new preview.
- Protocol: Calisto `PROTOCOL-V7.md` and `proto/fixtures/v7/` at `7fa76f6` (Calisto 0.8.0, `main`; v5 is F6 and v6 is
  F7, both on Calisto's `main`), copied byte for byte into `fixtures/v7/`. Compared again on 2026-12-25: equal.

## Delivery → chunks

| Delivery | Chunks | Lands |
|---|---|---|
| BAR-4 · Barita: Antivirus | B1 client v7 and fake, B2 page `"Análisis"` and summary row, B3 page `"Cuarentena"`, restore dialog, notice route, B4 shell `IdleHint` | once, after Calisto 0.8 is on `main` and the review, on the author's word |

Same table as the F8 plan's E2 row (B1–B4, one landing).

## Models (heuristic estimate, per chunk)

| Chunk | Who | Model | Effort | Why |
|---|---|---|---|---|
| Session | this session | Opus 5.5 | medium | Plans, briefs, reads each diff, battery, evidence; implements only fixes |
| B1 | subagent | Sonnet 5.5 | medium | Types and fixtures from a fixed protocol, fake rules |
| B2 | subagent | Sonnet 5.5 | medium | One page and a summary row, copy from the preview |
| B3 | subagent | Sonnet 5.5 | high | Restore dialog, exemption switch, held items, undo |
| B4 | subagent | Sonnet 5.5 | medium | One logind call beside `SetLockedHint` |
| BAR-4.R | reviewer subagent | Opus 5.5 | high | Different from the implementers; `/code-review`; quarantine and restore are sensitive, 3 rounds at most |

As the F8 plan says: implementation on Sonnet, review on Opus. The session coordinating is Opus, as in BAR-3.

## Decisions taken here (the documents leave them open)

- D1 `"Elegir…"` opens the portal's folder chooser (`OpenFile` with `directory: true`): one portal dialog cannot pick
  "a folder or a file". The row keeps the preview's words; a single file stays `calisto scan PATH`. Adds
  `Ask::OpenFolder` to `celestina-app-kit::portal` (new variant, no change to the others).
- D2 `"Repasar ahora"` (late bar), `"Seguir ahora"` (paused card) and `"Reintentar"` (engine fails) send `scan`
  `what: daily`; Calisto restarts the engine for any job. `"Detener"` sends `scan_stop`.
- D3 `"Añadir carpeta…"` opens the same folder chooser and sends `scan_path_add`; the × of an added folder sends
  `scan_path_remove`; both notices carry `"Deshacer"` (`undo` of `undo_id`).
- D4 The notice route: the shell reads `x-calisto-area` (only the word `quarantine`, anything else ignored) on a
  Calisto notice's `view` action and runs `barita --area quarantine`; Barita's args gain `--area KEY` (`quarantine`
  opens Antivirus on its `"Cuarentena"` tab), handed to a running window like `--app`.
- D5 Copy the preview does not have (recorded as such in the evidence): `busy` refusal of a scan, a call error, the
  disabled `Repasar` while a job runs, `gone` (`"ya no está"`) and `held` (`"sin mover"`, `"Mover a cuarentena"`: A13 words
  from the plan).
- D6 In Calisto `job.paused` means that new arrivals are scanned first, and the job goes on by itself (`scan` answers
  `busy` meanwhile). When the person comes back the daily pass ends (`stopped` in the history, cursor kept). So the
  paused job keeps its card with a line of its own and `"Detener"`; the preview's "daily pass on hold" card with
  `"Seguir ahora"` shows with no job while the newest daily run is `stopped` and no complete pass came after it. Its
  words do not claim the person came back: a stop by hand looks the same.
- D7 `found` in the history counts held detections too, so the row says the file was moved only while nothing is
  `held`; otherwise it points to the quarantine tab.
- D8 The tabs stay in every state of the engine while the quarantine area has items: `off`, `missing` or an
  unavailable `scans` area never hides a file that can be restored.

## Global constraints

- Barita depends on no Calisto crate. No test opens the real `calisto.sock`, a portal or logind; `BARITA_FAKE=1`,
  `FakeSource` and the energy fakes only. No test scans, moves or restores a real file. Nothing touches the Calisto
  repository or its services.
- Product copy Spanish in `barita/src/copy.rs` (`language-contract: product-copy`), the preview's words verbatim. New
  source files start with a header comment. No `unsafe`, no production `unwrap`/`expect`/`panic!`.
- Chunk checks only: `CARGO_BUILD_JOBS=3 cargo check -p <crate>` and `cargo test -p <crate> <filter>`. No clippy,
  battery, smoke, nest or screenshots. Check `cat /proc/loadavg` before compiling; wait while it is above 8.
- Subagent prompts start with "Responde en modo caveman: frases cortas, sin relleno", carry their chunk text, and
  say: no battery, no clippy, no landing documents, no plans, no ledger; report what was not done or not checked.

## B1 · `calisto-client` speaks v7

**Files:** `celestina-rs/crates/calisto-client/{README.md,src/{proto,client,fake,lib,tests}.rs,src/fake/*}`,
`fixtures/v7/*.jsonl`, `preview/{scans,quarantine}.jsonl` (new, from `scan.js` `AV`, `EICAR`, `EXEMPT`).

- `Area::{Scans, Quarantine}` (needs 6); `ScansItem` as two shapes by key (`engine`, `s-NNNNNN`), `QuarantineItem`
  (`q-NNNNNN`, `allow:<sha256>:<sig>`); `open_enum!` for engine `state`, job/history `kind`, quarantine `how` and
  `state` (`quarantined`, `held`, `gone`). `OverviewItem.antivirus: Option<Antivirus>`.
- Requests `scan {what, path?}` and `scan_stop`, sent like `act` (one connection, negotiated version, never below
  7, never resent); `Source::scan(ScanWhat)` and `Source::scan_stop()`.
- `ActionKind`/`Action::{QuarantineRestore{id, allow}, QuarantineMove{id}, ScanAllowRevoke{sha256, signature},
  ScanPathAdd{path}, ScanPathRemove{path}}`, `needs_version` 7; client-side bounds of PROTOCOL §5 (`q-` + six digits,
  64 lowercase hex, signature 1–512 bytes, path 1–4096 bytes no NUL) answer `CallError::Invalid` before sending.
- `Reason::Busy`; `Effect::{Quarantine{id, from, to}, ScanAllow{sha256, signature, before, after}, ScanPath{path,
  before, after}}`.
- Negotiation tries 7, then 5, 4, 3, 2, 1 (v6 is F7, which this client does not speak); a v6 or older service keeps today's pages, its `scans` and `quarantine` read
  `Unavailable`/`NEEDS_NEWER`.
- Fake: `preview()` serves both areas from `preview/`; `from_fixtures()` reads `fixtures/v7`. `scan` queues a job
  in the engine item (`busy` while one runs); `scan_stop` clears it. `act`: restore moves the item out and, with
  `allow`, adds `allow:` item; path occupied → `to` gets ` (devuelto)` before the extension (fake rule:
  `FakeSource::set_occupied(path)`); `quarantine_move` turns `held` into `quarantined`; revoke and path add/remove
  edit the items; one journal record each with `undo_id`; `undo` reverts. `set_unit_outcome` generalises to any
  action outcome (tests of `denied`/`failed`/`changed_since`).
- [ ] Tests (`cargo test -p calisto-client`): every v1–v7 fixture line parses and re-serialises to the same value;
  the bounds table; nothing sent below v7; fake restore with and without `allow`, occupied path, undo, move of a
  `held` item, `busy` scan.
- [ ] Commit `Speak Calisto's protocol 7 (antivirus) in the Calisto client`.

## B2 · Antivirus: entry, tab `"Análisis"`, summary row

**Files:** create `barita/src/antivirus/{mod,scan,tests}.rs`; modify `barita/src/{app,copy,summary,lib}.rs`,
`celestina/crates/celestina-app-kit/src/portal.rs` (D1), `barita/src/tests.rs` if the side list test moves.

- Side entry `"Antivirus"` (icon `search`) after `"Puertos"`, with the count of `quarantined` items as the entry's number
  (`app.js` 129). Top bar status `avStatus`. Tabs `"Análisis"` / `"Cuarentena · n"` (`avPage`); B2 renders `"Análisis"` and a
  placeholder for `"Cuarentena"`.
- `"Análisis"` (`scanTab`): banners (`avBanner`: old signatures, engine `unavailable` with its `reason`, `daily.late`),
  the running/paused card (`runCard`, from `job`), `"Analizar ahora"` (quick scan row with `"Qué mira"` list, `"Elegir…"`),
  `"Vigiladas"` with `"Añadir carpeta…"`, the daily row, `"Firmas"`, `"Últimos análisis"` (history), the closing hint. Down
  states (`avDown`): `missing` (commands and `"Copiar órdenes"`), `off`. Area `Unavailable`/`NEEDS_NEWER` uses the
  existing boards.
- Summary row (`app.js` 193) from `overview.antivirus` and the quarantine area.
- 640×420 minimum: one column below 720 wide (preview section 7).
- [ ] Tests (`cargo test -p barita antivirus`): at 1000×680 and 640×420 on the fake: today's state, `qopen`, quick
  running, paused, path running with an added folder, old, fail, late, missing, off; buttons send the D2/D3 calls;
  buttons off while a job runs; keyboard reaches each button; summary row with and without a detection.
- [ ] Commit `Add the Antivirus page's scan tab and its summary row to Barita`.

## B3 · Antivirus: tab `"Cuarentena"`, restore, notice route

**Files:** create `barita/src/antivirus/{quarantine,dialogs}.rs`; modify `barita/src/antivirus/{mod,tests}.rs`,
`barita/src/{app,args,activation,copy}.rs`, `celestina/src/providers/notifications.rs`, the shell's `ViewApp` route
(`celestina/src/app.rs`, `celestina/src/launcher/spawn.rs`).

- `"Cuarentena"` (`quarTab`): list with the selected item's card (facts, `"Devolver…"`), empty card, `"No volver a avisar"`
  list with `"Quitar excepción"` (`scan_allow_revoke`), closing hint. `held` row: chip `"sin mover"`, button `"Mover a
  cuarentena"` (`quarantine_move`). `gone` row: `"ya no está"`, no button.
- Restore dialog (`restoreModal`): title, body with the signature and destination, the occupied-path warning when
  the destination exists (asked through a dry run: `act` `dry_run:true`, its `quarantine` effect's `to` differs from
  `from`), switch `"No volver a avisar de este archivo"` on by default; `"Devolver"` (danger) sends
  `quarantine_restore{id, allow}`. Focus enters on `"Cancelar"` and returns to `"Devolver…"`; Escape closes.
- Outcomes: `applied` → notice `"<name> devuelto a <dir>"` with `"Deshacer"`; exemption revoke → notice
  `"<name> vuelve a analizarse como cualquier otro"`; `changed_since`/`failed`/`denied`/`CallError` → existing
  failure copy pattern.
- Notice route (D4): shell hint `x-calisto-area`, `barita --area quarantine`, Barita opens Antivirus on `"Cuarentena"`.
- [ ] Tests (`cargo test -p barita antivirus`, `cargo test -p celestina notifications`): eicar card facts; dialog with
  and without `allow` sends the right action; occupied warning; undo; revoke; held move; gone; empty; Escape and
  focus; `--area quarantine` opens the tab; the shell's hint reader (text bounds, only `quarantine`).
- [ ] Commit `Add the Antivirus page's quarantine tab, the restore dialog and the notice route to Barita`.

## B4 · Shell: logind `IdleHint`

**Files:** `celestina/src/energy/{idle,logind}.rs`, the place in `celestina/src/` that performs `IdleAction`s.

- `SetIdleHint(true)` on `session/auto` when the first idle step fires; `SetIdleHint(false)` on resume (activity),
  on disarm and at shutdown when it was set. Same worker and failure handling as `SetLockedHint` (logged only).
- [ ] Tests (`cargo test -p celestina energy`): beside the `LockedHint` ones: the first step sets it, resume clears
  it, a disabled duty or caffeine never sets it, a failed call is only logged.
- [ ] Commit `Set logind's IdleHint at the shell's first idle step`.

## After the chunks (session)

- Documents: `barita/{STATUS,ROADMAP,README,VALIDATION}.md` (rows `VAL-BAR-14` `"Análisis"` today and the quick scan,
  `VAL-BAR-15` EICAR in `~/Descargas` reaches `"Cuarentena"` and the notice opens it, `VAL-BAR-16` restore with and
  without `"No volver a avisar"`, undo, revoke, `VAL-BAR-17` add and remove a watched folder), `celestina/VALIDATION.md`
  (`VAL-CEL-I-…` `IdleHint` after a shell restart: `loginctl show-session --property=IdleHint`),
  `calisto-client/README.md`; `stop-slop`.
- `cargo fmt`, `python3 scripts/session-checks.py barita` and `celestina` once each; `/simplify` in the session;
  evidence `docs/evidence/2026-12-25-bar-4.md` (no smoke; unseen on screen: everything); review BAR-4.R.
- Stop until Calisto 0.8 is on Calisto's `main`; recopy and compare (header), fix, then give the author:
  `python3 scripts/land-unit.py unit/suite/BAR-4 --kind maintenance --summary "…"` from the canonical checkout.

## Review focus

1. No restore without the dialog: the confirmed action is exactly the dialog's id and switch.
2. The occupied-path warning follows Calisto's dry run, not a local guess; Barita never stats the path.
3. A v7 action or request never reaches an older service; an invalid id, hash, signature or path never leaves the client.
4. The shell passes only the word `quarantine` to `barita --area`; any other hint value is dropped.
5. `IdleHint` is cleared on every way out of idle (activity, disarm, caffeine, shutdown).
