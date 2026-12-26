# Barita network blocks plan (BAR-5, E2 of Calisto F7)

Unit `BAR-5`, prefix `suite:`, kind `maintenance`, one landing. Ledger: `docs/plans/active/2026-11-25-cel-tracks-docs.md`.

- Spec: Calisto `docs/superpowers/specs/2026-12-25-f7-network-block-design.md` §9 (Barita), §2 (B1–B18), §7
  (protocol), on Calisto's `main` (`0fdbbed`), approved by the author on 2026-12-25.
- Approved preview (2026-12-25, the five recommendations of its §10):
  `CODIGO/docs/planes/2026-12-25-calisto-f7-preview-resumen.md`; page and copy in
  `…/2026-12-25-calisto-f7-preview-artefactos/src/block.js` (`cdBar`, `blockModal`, `blockBtn`, `blockTags`,
  `blockMeta`, `cutRow`, `unblock`, `ruleStatus`, `rulePage`), the side entry and summary row in `src/app.js` (lines
  101–102, 193). Reference of the implementation and of the review; no new preview. Its data are the F4 spike's real
  connections: no host name of the preview enters the repository.
- Protocol: Calisto `PROTOCOL-V6.md` and `proto/fixtures/v6/` at `0fdbbed`, copied byte for byte into
  `celestina-rs/crates/calisto-client/fixtures/v6/`. v7 extends v6, so a v7 peer speaks every v6 addition. No v8 or
  v9 (profiles, AppImage: a later delivery).

## Delivery → chunks

| Delivery | Chunks | Lands |
|---|---|---|
| BAR-5 · Barita: network blocks | N1 client v6, N2 change flow and the 60 s bar, N3 Conexiones gains, N4 page `Bloqueos`, side entry and summary row | once, after the review, on the author's word |

## Models (heuristic estimate, per chunk)

| Chunk | Who | Model | Effort | Why |
|---|---|---|---|---|
| Session | this session | Opus 5.5 | medium | Plan, briefs, reads each diff, battery, evidence; implements only fixes |
| N1 | subagent | Sonnet 5.5 | medium | Types and fixtures from a fixed protocol; the held net connection and the fake |
| N2 | subagent | Sonnet 5.5 | high | Window state from `pending` plus a held change id, countdown, keep/revert/timeout, unheld windows |
| N3 | subagent | Sonnet 5.5 | medium | One card, row buttons and marks, a dialog, the browser lookup |
| N4 | subagent | Sonnet 5.5 | medium | One page with its states and editor, a side entry, a summary row |
| BAR-5.R | reviewer subagent | Opus 5.5 | high | Different from the implementers; `/code-review`; F7 is a security path, 3 rounds at most |

## Decisions taken here (the documents leave them open)

- D1 Net requests go through one held connection per change (PROTOCOL-V6 §3 relay): `Client::net(request)` runs on
  a worker; the connection that got a `change` stays open until keep, revert, removal of the pending rule, the
  deadline or 90 s, and `net_keep`/`net_revert` go on it. A dropped connection makes keep `unauthorized`: Barita
  says it could not keep it and that the block undoes itself (fails open). Barita's own `net_rules` subscription
  is what tells the session it holds the change (no shell notice then).
- D2 The window comes from the area: the `pending` item (`change_rule`, `deadline`) is the truth; the countdown is
  `deadline − Env::now`, redrawn by `App::tick` once a second while it exists. A pending window whose change Barita
  does not hold (CLI, a restart) shows the bar without `"Mantener"`: words point to the shell notice or the terminal,
  and `"Deshacer ya"` becomes `net_rule_remove` of the rule (B18). A `resume` window keeps and reverts the same way.
- D3 Ids, names and addresses are checked in the client before sending (app 1–512 UTF-16 units, no control
  characters; name 1–253 bytes; addr 1–64; id `n<digits>`; change 32 hex); `Invalid` otherwise. A destination field
  that parses as an address or CIDR is `{addr}`, anything else `{name}`; Calisto decides `bad_name`.
- D4 Browser warning: a worker in `barita/parts/src/source.rs` reads `Categories` of the application's desktop entry
  (`celestina_core::desktop_entry`, XDG data dirs, flatpak exports included) for `desktop:` and `flatpak:` keys,
  cached per key; `WebBrowser` shows the DNS-over-HTTPS warning. The fake answers from its own preview data.
- D5 Protected applications: one generic reason as Calisto's CLI (`"sin él te quedarías sin red"`); the preview's
  per-unit lines are not copied. `blockable:false` with `why` from `connections` decides, never a list in Barita.
- D6 `"intentos rechazados hoy"` on a blocked destination row is its rule's `hits_today` (the protocol has no
  per-destination count); absent `hits_today` shows no number.
- D7 Removing (`"Quitar el bloqueo"`, `"Devolverle la red"`, the × in Bloqueos) is `net_rule_remove` at once; its
  notice's `"Deshacer"` sends the same `net_rule_add` again, which opens a new window. `"Volver a aplicar"` of a
  reverted item does the same.
- D8 The editor's placeholder is `"p. ej. example.com"`, not the preview's domain; the fake's rules, connections and
  destinations use `example.com`/`example.net` and documentation addresses.
- D9 Side list: `Bloqueos` after Puertos. Eleven entries, ten digits: numbers follow the list (Bloqueos Ctrl+8,
  Antivirus Ctrl+9, Inicio Ctrl+0) and Cambios has none. The list scrolls at 640×420 if it does not fit.
- D10 States (preview sheet 6): `net_rules` unavailable `no CAP_NET_ADMIN` → "no permission" board; session
  `unavailable` / calistod down → `"calistod no está en marcha"` board; mode `disabled` → switch board; `detail`
  `paused` → card with `"Volver a aplicarlas"` (`net_resume`, a window); `bad_file` → a card of its own.
- D11 Copy the preview does not have, recorded in the evidence: `busy`, each `refused` reason (`self`, `limit`,
  `duplicate`, `bad_name`, `never_destination`, `protected`, `unblockable_kind`), `unauthorized` (password refused,
  no agent), keep lost (D1), the unheld window (D2), `bad_file`, the password wait.

## Global constraints

- Barita depends on no Calisto crate. No test opens the real `calisto.sock`; `BARITA_FAKE=1` and `FakeSource` only.
  No test creates a real block, runs `nft`, polkit or systemd. Nothing touches the Calisto repository or services.
- Product copy Spanish in `barita/parts/src/copy.rs` (`language-contract: product-copy`), the preview's words
  verbatim. New source files start with a header comment. No `unsafe`, no production `unwrap`/`expect`/`panic!`.
- Crate cap 20 000 lines: `barita` ≈ 11 840, `barita/parts` ≈ 11 590 now. New pages go in `barita/src/blocks/`.
- Chunk checks only: `CARGO_BUILD_JOBS=3 cargo check -p <crate>` and `cargo test -p <crate> <filter>`. No clippy,
  battery, smoke, nest or screenshots. `cat /proc/loadavg` before compiling; wait while it is above 8.
- Subagent prompts start with "Responde en modo caveman: frases cortas, sin relleno", carry their chunk text, and
  say: no battery, no clippy, no landing documents, no plans, no ledger; report what was not done or not checked.

## N1 · `calisto-client` speaks v6

**Files:** `celestina-rs/crates/calisto-client/{README.md,src/{proto,client,fake,lib,tests}.rs,src/fake/*}`,
`fixtures/v6/*.jsonl`, `preview/{net_rules,connections,destinations}.jsonl`.

- Negotiation 7, 6, 5 … 1; drop `UNSPOKEN_VERSION`. `Area::NetRules` (min 6, subscribed with the rest).
- `NetRulesItem` by key: rule (`n<k>`), `pending`, `reverted:<…>`; `RuleDest` (`null`, `{name,subdomains}`,
  `{addr}`); `open_enum!` for `state` and `why`. `ConnectionItem.{cut,blockable,why}`, `DestinationItem.blocked`,
  `hello` mode `enforce` and area `detail` `paused`/`bad_file`.
- Requests `net_rule_add`, `net_rule_remove`, `net_keep`, `net_revert`, `net_resume`; reply `net_result`; error
  `refused.reason` open enum, `busy`, `unauthorized`, `unavailable`. Below 6 never sent (`NeedsNewer`).
- The held connection of D1 (`NetLink` or similar on `Source`), with D3's checks.
- Fake: add → pending rule plus `pending` item with deadline from its clock; keep, revert, timeout, remove,
  resume; `busy` while pending; `set_outcome` injects `denied`, `no_agent`, a refusal; `exe`/protected rows refuse.
- Tests: every v6 fixture line parses and writes back; negotiation; checks; held connection over a fake socket;
  fake state machine.

## N2 · Change flow and the 60 s bar

**Files:** `barita/src/blocks/{mod,window,calls}.rs` (new), `barita/src/app.rs`, `barita/parts/src/{copy,source,
message}.rs`.

- App-level state: the held change (id, rule), the `pending` item, the in-flight call (password wait).
- The floating bar under the top bar on every page (`cdBar`): ring, `"<app>: bloqueado <dest>"` / `"sin red"`,
  `"Se deshace solo en 0:SS si no lo mantienes"`, `"Deshacer ya"`, `"Mantener"`; full width under 720 px; role alert;
  reduced motion stills the ring's sweep. D2 for the unheld window.
- Notices: kept, undone, undone by timeout (error), removal with `"Deshacer"`, each failure of D11.
- Tests: flow on the fake with a fake clock (keep, revert, timeout, busy, unheld window, keep lost, resume).

## N3 · Conexiones gains

**Files:** `barita/src/connections/{detail,list,tests}.rs`, `barita/src/blocks/dialog.rs` (new),
`barita/parts/src/{copy,source}.rs`.

- The `"Red"` card (`cutRow`): can use the network / `"Sin red"` (pending: `"· sin confirmar"`) with
  `"Cortar su red"` / `"Devolverle la red"`; `"Protegida"`; `"No se puede bloquear"` (`exe`); the no-permission line;
  the count of blocked destinations.
- Per destination row: `"Bloquear este destino"` (disabled with the state's reason), `"Quitar el bloqueo"` on a
  blocked one; struck name, chip `"bloqueado"` / `"sin confirmar"`, D6's line. The list row of a cut application says
  `"sin red"`.
- Confirm dialog (`blockModal`, kind `block`): by-name facts, LAN line, D4's warning, password line; `"Bloquear"`
  starts N2's flow; Escape and `"Cancelar"` close, focus on `"Cancelar"`.

## N4 · Bloqueos, side entry, summary row

**Files:** `barita/src/blocks/{page,editor,tests}.rs` (new), `barita/src/{app,summary,tests}.rs`,
`barita/parts/src/{copy,message,args}.rs`.

- `Section::Blocks` (`--page bloqueos`), D9. Page (`rulePage`): status line (`ruleStatus`), search, `"Nueva regla"`,
  rules grouped by application with `"Ver sus conexiones"`, chips `"y subdominios"` / `"sin confirmar"`, the × (D7),
  `"Ningún bloqueo"`, `"Deshechos hace poco"` with `"Volver a aplicar"` (off while a window runs),
  `"Lo que nunca se bloquea"` folded, the stop-command hint, and D10's boards.
- `"Nueva regla"` editor (`blockModal` kind `rule`): application (blockable ones only), `"Toda su red"` /
  `"Un destino"`, name or address, `"Y sus subdominios"` with `(*.<dest>)`, its note.
- Resumen row `"Bloqueos"` (count of kept rules, `ruleStatus`).

## Close

Battery once (`cargo fmt`, `python3 scripts/session-checks.py barita` and `calisto-client`'s project),
`bash scripts/check-architecture-contract.sh` and the pre-guards before the last commit, `/simplify`, evidence
`docs/evidence/2026-12-26-bar-5.md`, review, fixes. Docs: client `README.md`, `barita/{README,STATUS,ROADMAP,
VALIDATION}.md` (VAL-BAR-18 onwards). Integrate `main` right before the battery; keep both ledger rows on conflict.
