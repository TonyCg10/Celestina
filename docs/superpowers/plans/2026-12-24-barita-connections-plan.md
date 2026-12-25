# Barita Conexiones plan (BAR-2, E2 of Calisto F4)

Unit `BAR-2`, prefix `suite:`, kind `maintenance`, one landing. Ledger: `docs/plans/active/2026-11-25-cel-tracks-docs.md`.

- Spec: section 12 of Calisto's `docs/superpowers/specs/2026-12-24-f4-calistod-design.md` (protocol in sections 8 and 9).
- Approved preview (2026-12-24, six decisions): `CODIGO/docs/planes/2026-12-24-calisto-f4-preview-resumen.md`,
  page in `"…-preview-artefactos/src/net.js"`, rows in `src/app.js` (nav 102, badge 128, status 141, summary 190,
  ports 395-417). Reference of the implementation and of the review; no new preview.
- Protocol: Calisto `PROTOCOL-V3.md` and `proto/fixtures/v3/` at `d22567f` (equal to `030dee6` for both).
  Before landing: `git -C ../CALISTO diff d22567f main -- PROTOCOL-V3.md proto/` must be empty, or C1 is redone.

## Delivery → chunks

| Delivery | Chunks | Lands |
|---|---|---|
| BAR-2 · Barita Conexiones | C1 client v3, C2 Conexiones page, C3 Resumen, Puertos and `Ver` | once, after the review, on the author's word |

## Models (heuristic estimate, per chunk)

| Chunk | Who | Model | Effort | Why |
|---|---|---|---|---|
| Session | this session | Opus 5.5 | medium | Plans, briefs, reads each diff, battery, evidence; implements nothing but fixes |
| C1 | subagent | Sonnet 5.5 | medium | Types, fixtures, one more subscription after the existing pattern |
| C2 | subagent | Sonnet 5.5 | high | The page: most states, most copy, list/detail at two widths |
| C3 | subagent | Sonnet 5.5 | medium | Three small pieces; the shell part follows the notice code |
| BAR-2.R | reviewer subagent | Opus 5.5 | high | Different from the implementers; `/code-review` |

Review rounds: 2 at most (the second rereads the fixes). Model, effort, rounds and defects go in the evidence.

## Global constraints

- Barita depends on no Calisto crate; `calisto-client` keeps its own serde types and copies of the fixtures.
- No test opens the real `calisto.sock`, `calistod.sock` or `~/.local/state/calisto`. `BARITA_FAKE=1` and the
  tests use `FakeSource`. Nothing touches the Calisto repository, `calistod` or `calisto-session`.
- The preview's captured destinations (`data/connections.json`) are the author's browsing and never enter this
  repository: the fake's Conexiones data has the preview's seven applications, kinds, counts, loopback numbers
  and programs, with destination names under `example.com`/`example.net` and documentation addresses
  (`192.0.2.0/24`, `198.51.100.0/24`, `2001:db8::/32`, LAN `192.168.1.x`).
- Product copy Spanish, in `barita/src/copy.rs` / `calisto-client/src/copy.rs` (`language-contract: product-copy`),
  the preview's words verbatim. New source files start with a header comment. No `unsafe`, no production `unwrap`.
- Chunk checks only: `CARGO_BUILD_JOBS=3 cargo check -p <crate>` and `cargo test -p <crate> <filter>`. No clippy,
  battery, smoke, nest or screenshots. Another session compiles Calisto: one compilation at a time here.
- Subagent prompts start with "Responde en modo caveman: frases cortas, sin relleno", carry their chunk text,
  and say: no battery, no clippy, no landing documents, no plans, no ledger.

## C1 · `calisto-client` speaks v3

**Files:** `celestina-rs/crates/calisto-client/{README.md,src/{proto,client,fake,preview,copy,tests}.rs,src/fake/tests.rs}`,
`fixtures/v3/*.jsonl` (copy of Calisto `proto/fixtures/v3` at `d22567f`), `preview/connections.jsonl`,
`preview/destinations.jsonl` (synthetic, see constraints).

- `Area::Connections`, `Area::Destinations` (`min_version` 3). Items `ConnectionItem { key, app: AppRef, destinations,
  new, loopback, last_seen, notify, notify_default, learning_until: Option<String>, programs: Vec<Program { exe,
  package, exact }>, programs_more }` and `DestinationItem { key, app, name: Option<String>, addresses,
  addresses_more, port, proto, reach: Reach { Internet, Lan, Multicast, Other }, count, first_seen, last_seen, new }`.
  `OverviewItem.connections: Option<OverviewConnections { apps, destinations, new, learning }>` (absent or null).
  `Action::ConnectionNotify { app, on: Option<bool> }` (serialise `on: null`, never skip it),
  `Action::DestinationAck { app, keys: Option<Vec<String>> }`; their `ActionKind`s.
- Negotiation: subscription and calls try 3, then 2, then 1 (`incompatible_version` with `supported_versions`
  picks the highest common). Areas above the negotiated version are not asked for and read as
  `AreaView { state: Unavailable, reason: Some(NEEDS_NEWER) }` where `NEEDS_NEWER = "needs Calisto 0.4"`
  (development token; the page maps it).
- `AreaView.reason: Option<String>`: from the `unavailable` message and from `hello.areas[*].reason`; cleared on
  a snapshot.
- `destinations` is not part of `Area::ALL` subscriptions. `Source::focus_destinations(app: Option<&str>)`: the
  client keeps one extra thread subscribed to `["destinations"]` with `"app"`; a new key replaces it (old thread
  told to stop, its late messages dropped by a generation number); `None` stops it. `area(Destinations)` returns
  only the focused app's items. Request `Subscribe { areas, app: Option<String> }` and `Get { area, app }`
  serialise `app` only when set.
- `destination_ack` with 0 or more than 64 keys: `CallError::Invalid` before sending (split by the caller).
- Fake: `preview()` serves `connections`, `destinations` (honours focus) and `overview.connections` from
  `preview/`; Floorp learning ended with 3 new destinations, the others learning until 2026-12-31. `act`:
  `ConnectionNotify` sets `notify` (`null` → `notify_default`), `DestinationAck` clears `new` (per key or all) and
  lowers the counts; both journaled with `undo_id` and undone by `undo`. `from_fixtures()` reads `fixtures/v3`.
- README names the Calisto commit `d22567f` and v3.
- [ ] Tests (`cargo test -p calisto-client`): every v1, v2 and v3 fixture line parses and re-serialises to the
  same value; a v2-only service gives `ReadOnly`/`Ready` as today and `Connections` with `NEEDS_NEWER`; a v1-only
  service still `ReadOnly`; focus switch drops the old app's late items; `on:null` on the wire; ack bounds;
  fake ack + undo restores `new`; fake notify + undo.
- [ ] Commit `Speak Calisto's protocol 3 in the Calisto client`.

## C2 · Conexiones page

**Files:** create `barita/src/connections/{mod,list,detail,states,tests}.rs`; modify `barita/src/{app,copy,lib,source,widgets}.rs`.

- `Section::Connections` between `Reviews` and `Listeners`; side label `Conexiones`, icon `wifi`; Ctrl+1..9;
  nav badge = sum of `new` when non-zero (preview app.js 128); top status line `"N aplicaciones · M destinos hoy"`
  + `" · K nuevos"` or `" · aprendiendo"` (net.js `netStatus`).
- List (net.js `netList`): groups `Aplicaciones` (kinds `flatpak`, `desktop`, `profile`), `Servicios` (`unit`),
  `"Sin aplicación reconocida"` (`exe`, `unknown`); row: icon, name, `N destinos` + `" · sin avisos"` when `notify`
  is off, chip `N nuevos`. Order inside a group: most recent `last_seen` first. The bucket `exe:unresolved` (Calisto
  `d22567f`: connections whose executable could not be named exactly) shows as `Programas sin nombre exacto`, last
  in its group, with the detail line `Calisto no pudo leer su ejecutable con certeza`.
- Detail (net.js `netDetail`): head with name and `"<rule> · <id or exe>"`; `Nuevos` section with chip and `"Los
  conozco todos"` (`destination_ack` `keys: null`); per new row `Lo conozco` (one key); notice
  `N destinos marcados como conocidos` with `Deshacer` (`undo`). `Destinos de hoy` with count chip, search field
  when more than 8, empty line `"Ningún destino coincide."`; rows: reach icon (`globe`/`monitor`/`share-2`), name or
  first address, chips `nuevo`, `sin nombre`, `red local`, `"difusión local"`, sub `"<service> · <address or N
  direcciones | puerto P>"`, meta `"N veces · hace X"` with tooltip times (`clock.rs`). `Avisos`: toggle `"Avisar de
  destinos nuevos"` → `connection_notify { on: !notify }`; when the result makes `notify == notify_default` send
  `on: null` instead. `"Cómo la reconoce Calisto"`: rule row, one row per program (`del paquete X`, `dentro de su
  Flatpak` for `/app/`, `"no es de ningún paquete"`), `programs_more` as `"y N más"`, loopback row `N conexiones
  dentro de este equipo` / `Se cuentan y no se listan`. Footer hint `"Calisto ve a dónde se conecta, no qué
  envía. Con F4 solo mira: no bloquea nada."` Selecting an app calls `focus_destinations`.
- Learning line (net.js `learnBar`) above the body while any item has `learning_until`; the date is the latest
  `learning_until` in the local zone (`clock.rs`), `31 dic` style.
- Under 720 px: list page, then detail page with the back button in the title line (`Volver a la lista`, title
  = app name, subtitle `Conexiones`) as app.js 153-154.
- States (preview sheet 7, net.js `netDown`) from `AreaView` of `Connections`: reason `calistod is not running` → board
  `"Falta el servicio de sistema de Calisto"` with the command and `Copiar orden`; reason ending `is disabled` or
  state `disabled` → `"La vista de red está desactivada"`; `calistod refused this session` → `"Esta sesión no puede
  ver las conexiones"`; `connecting to calistod` or `starting` → the existing loading board; `NEEDS_NEWER` → board
  telling that the installed Calisto does not see connections and must be updated (copy in `copy.rs`, same tone
  as `ReadOnly`); any other reason → error card `No se pueden leer las conexiones` / `Calisto dice: <reason>`
  plus hint `"La red funciona igual…"`; ready and empty → `"Todavía no hay conexiones"`. Link states keep the
  window-wide boards of `states.rs`.
- Controls disabled while a call is pending and when `actions()` lacks the kind; failures use the existing
  failure copy.
- [ ] Tests (`cargo test -p barita connections`): on the fake at 960×640 and 640×420: seven apps in three groups,
  Floorp 53 destinations with 3 new; `Lo conozco` sends one key and the row moves; `Los conozco todos` sends
  `keys: null`; undo returns them; the switch sends `on:false` then `on:null`; search filters and shows the empty
  line; each state reason shows its board and no list; under 720 the back button returns to the list; the
  unresolved bucket's name; keyboard: Tab reaches the rows, the switch and the buttons.
- [ ] Commit `Add the Conexiones page to Barita`.

## C3 · Resumen, Puertos and `Ver`

**Files:** `barita/src/{summary,listeners,args,activation,main,app,copy,tests}.rs`; shell
`celestina/src/providers/notifications.rs` and the place the shell launches applications
(`celestina/src/launcher/spawn.rs`), with their tests.

- Resumen row (app.js 190): `wifi`, `Conexiones`, `N aplicaciones hablaron con M destinos hoy` and
  `aprendiendo lo habitual` / `ninguno nuevo`; with new: `K destinos nuevos de <app>` (one app) or
  `K destinos nuevos` (several), accent; figure `M` / `destinos hoy`. From `overview.connections`; `null` →
  the row's loading form; absent (v2 service) → no row.
- Puertos: when a listener's `attribution` is `full`, no `Sin identificar`: a listener without `app` reads `"Del
  sistema"` (muted); the hint becomes `"Con calistod todos los puertos tienen dueño, también los del sistema."`.
  With `own_only` the page stays as today.
- `barita --app KEY`: `args.rs` accepts it (KEY ≤ 512 bytes, no control character); the window opens on
  Conexiones with that app selected (detail page under 720). A running instance gets it through the activation
  hand-off as one `Open` path `/calisto-app/<percent-encoded key>`; `activation.rs` decodes only that prefix
  and ignores other paths. A key no item has yet stays selected and selects when it arrives.
- Shell: a notice with hint `x-calisto-app` (a string ≤ 512 bytes, no control character) keeps it; invoking its
  action `view` emits `ActionInvoked` as today and also runs `barita --app <key>` through the launcher's normal
  spawn (own scope, no shell, argv only). Other notices are unchanged.
- [ ] Tests: `cargo test -p barita summary listeners args activation`; `cargo test -p celestina notifications`
  (hint kept, bounds, `view` asks for one launch with the key, other actions none).
- [ ] Commit `Add the Conexiones row, full port owners and the notice's way into Barita`.

## After the chunks (session)

- Documents: `barita/{STATUS,ROADMAP,README,VALIDATION}.md` (rows `VAL-BAR-7` page against the preview,
  `VAL-BAR-8` `Ver` from a real notice, `VAL-BAR-9` Puertos owners), `calisto-client/README.md`; `stop-slop`.
- `cargo fmt`, `python3 scripts/session-checks.py barita` once (it covers the dependents it lists; the shell is
  one through `celestina`); `/simplify` in the session; evidence `docs/evidence/2026-12-24-bar-2.md` (no smoke;
  unseen on screen: everything); review BAR-2.R.
- Landing, when the author says: `"python3 scripts/land-unit.py unit/suite/BAR-2 --kind maintenance --summary
  "…""` from the canonical checkout. Traps: crate cap 20k lines per app package, `Cargo.toml` member conflicts on
  rebase, imperative `--summary`; the shell is a dependent project.

## Review focus

1. Focus switch: no item of the previous app shows after selecting another (generation drop).
2. Version fallback: a v2 Calisto 0.3 keeps every other page working and says Conexiones needs 0.4.
3. `on: null` reaches the wire; acks over 64 keys never sent.
4. The `x-calisto-app` hint cannot make the shell run anything but `barita --app <bounded key>`.
5. No real destination of the author in the repository.
