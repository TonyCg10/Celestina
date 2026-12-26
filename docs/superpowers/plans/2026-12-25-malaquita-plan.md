# Malaquita plan (program: E1 Calisto, E2 Celestina `MAL-1`)

> **For agentic workers:** chunks marked "subagent" use superpowers:subagent-driven-development; the rest the
> delivery session does itself. Steps are checkboxes. Execution rules: `~/.config/claude/CLAUDE.md` (one session
> per delivery, chunk checks only, one battery, `/simplify`, final review, one landing).

**Goal:** Malaquita, the suite's software store and update centre (repos, AUR, Flathub, updates, cleanup), replacing
Shelly; AUR packages approved in Barita without a terminal.
**Architecture:** unprivileged window and domain (`malaquita`, `malaquita-core`) over a read-only libalpm handle;
privileged work in a one-shot `pkexec` helper (`malaquita-helper`, local pacman package) with one polkit action per
operation; AUR through paru with an unprivileged `paru-sudo` shim bridged to one `aur-session` helper per
operation; Calisto records pending reviews and approves them through a new protocol version.
**Tech stack:** Rust on `celestina-app`; `alpm`, `pacmanconf`, `rustix`, `quick-xml`, `flate2`, `serde_json`;
paru 2.2.1, flatpak 1.18.6, polkit; Calisto protocol v<N>.
**Approved by the author on 2026-12-25 (plan, models, dependencies).**
**Spec:** `/home/toni/CODIGO/docs/planes/2026-12-24-malaquita-design.md` (approved 2026-12-25, D5 = Barita).
Preview: `…/2026-12-24-malaquita-preview-artefactos/` (approved; `malaquita-preview`, port 8816), summary
`2026-12-24-malaquita-preview-resumen.md`. Each delivery copies its spec part into its repository with its first
commit: E1 → `CALISTO/docs/superpowers/specs/2026-12-25-aur-window-approval-design.md` (spec §5.9 + threat note);
E2 → `CELESTINA/docs/superpowers/specs/2026-12-24-malaquita-design.md` (the rest) and this plan's E2 part beside it.

## Deliveries → chunks

| Delivery | Repository, branch | Chunks | Lands |
|---|---|---|---|
| E1 · Calisto: approval without a terminal | `CALISTO`, `aur-window-approval` | A1–A4 | merge on the author's word, before E2's M10 |
| E2 · Malaquita | `CELESTINA`, unit `MAL-1`, prefix `suite:` | M0–M12 | `land-unit.py`, once |

Order: E1 and E2 start together; E2 does M0–M9 meanwhile and M10 only after E1 is on Calisto `main`. E2 also waits
for the F4 phase E2 (Barita Conexiones, in flight in Celestina, same files: `calisto-client`, Barita) to land before
its first commit to those crates (M10). Shelly's removal and the switch are the author's, after validation.

## Models (heuristic estimate, per chunk)

| Chunk | Who | Model | Effort | Why |
|---|---|---|---|---|
| E1 session | — | Sonnet 5.5 | medium | Small delivery, plan carries the design |
| A1 | session | Sonnet 5.5 | medium | Types and fixtures |
| A2 | subagent | Sonnet 5.5 | high | Atomic private writes, no-tty path |
| A3 | subagent | Sonnet 5.5 | high | Approval of root-bound code: hash, typed rule, undo |
| A4 | session | Sonnet 5.5 | medium | CLI and docs |
| E1.R | reviewer | Opus 5.5 | high | Different from implementer; security path; 3 rounds max |
| E2 session | — | Opus 5.5 | medium | Root helper and bridge are sensitive paths |
| M0, M1 | session | — | — | Spike and a move |
| M2, M3 | subagent | Sonnet 5.5 | medium | Parsers against recorded data |
| M4 | session | — | — | Wire contract every other chunk uses |
| M5 | subagent | Opus 5.5 | high | Root code (stated reason for Opus in a subagent) |
| M6 | subagent | Sonnet 5.5 | medium | Packaging, policy, shim |
| M7 | session | — | — | Bridge and runners: peer checks, process lifetime |
| M8, M9 | subagent | Sonnet 5.5 | medium | Pages after Hematita/Barita patterns and the preview |
| M10, M11 | session | — | — | Barita, client, shell: small, cross-crate |
| M12 | session | — | — | App icon preview, stop for the author |
| E2.R | reviewer | Fable 5.2 | high | Implementers Opus + Sonnet; root helper (Fable allowed for critical security); 3 rounds |

Model, effort, rounds and defects go in each delivery's evidence.

## Global constraints

- Copy Spanish, one `copy.rs` per crate; repo text English; every new source file starts with a header comment;
  no `unsafe` (`rustix` gives the syscalls), no production `unwrap`/`expect`/`panic`; clippy as the workspace sets.
- Dependencies, each named for the author's approval (spec §3): `alpm` (system libalpm.so.16; M0 fixes the version;
  a git revision or the `generate` feature goes back to the author before use), `pacmanconf`, `rustix` (openat2,
  setsid; pure Rust syscalls), `quick-xml`, `flate2`, `serde`, `serde_json`. Network only through `curl` children.
- Never: partial upgrade (only `upgrade` refreshes); a root path a user process can alter; removal without size
  and list shown; a daemon, a cached credential, `_keep` in polkit, setuid.
- Helper bounds: ≤ 500 names, each `[a-z0-9@._+-]{1,128}`; files ≤ 2 GiB; question deadline 10 min; `aur-session`
  idle exit 30 min.
- Calisto: `CALISTO/AGENTS.md`; older protocol versions and fixtures byte-identical; N = newest `PROTOCOL-V*.md` on
  Calisto `main` when A1 starts, plus one (renumber on rebase if F5, F6 or F8 lands first); workspace version =
  main's with patch + 1 at merge.
- Tests never touch `/var/lib/pacman`, `~/.cache/paru`, `~/.local/state/calisto`, flatpak installations or polkit:
  traits and temp dirs. Nothing installed, enabled or restarted by sessions.
- Chunk checks only: `cargo check -p <crate>`, `cargo test -p <crate> <filter>`, `CARGO_BUILD_JOBS=3`. Battery
  once per delivery: Calisto `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings &&
  cargo test --workspace`; Celestina `cargo fmt` then `python3 scripts/session-checks.py malaquita` (and the
  projects M1/M10/M11 touch, as the script's dependent mode says).
- No smoke, nest or screenshots (author's rule): the helper and the bridge are verified by tests and the author's
  validation rows; evidence says what stays unseen.
- Subagent prompts start with "Responde en modo caveman: frases cortas, sin relleno", carry their chunk text and
  the workspace lints, and say: no battery, no clippy, no landing documents, no plans.

## Review focus

1. Install a repo package days after the last upgrade (mirror 404): outcome `needs-upgrade`, panel offers
   "Actualizar todo e instalar", nothing half-installed. Test in M5 (`download_404_is_needs_upgrade`).
2. A conflict answer during `upgrade` that would remove `systemd` or the running kernel's package: `protected`,
   transaction released. Test in M5 (`replace_answer_cannot_remove_protected`).
3. Window closed mid-commit: the helper finishes and the result is in `pacman.log`; Historial shows it next start.
   Test in M5 (`broken_stdout_after_commit_keeps_going`) and M3 (`log_reads_a_transaction_without_window`).
4. A package edited after the person opened the review: approve refuses `changed`, the sheet says so, paru is not
   rerun. Test in A3 (`approve_refuses_on_hash_mismatch`) and M10.
5. A process outside the paru tree connects to the bridge socket: refused, logged, the session helper never sees it.
   Test in M7 (`bridge_refuses_a_stranger`).

---

## E2 · Malaquita (`/home/toni/CODIGO/CELESTINA`, unit `MAL-1`)

Worktree `scripts/worktree.sh`; ledger row `MAL-1` (`suite:`) first; spec and E2 plan copied in the first commit.
New packages: `malaquita/` (window), `malaquita-helper/` (root helper + packaging), crates
`celestina-rs/crates/{malaquita-core,malaquita-proto,celestina-updates}`.

### M0 · Spike: paru's sudo calls and the alpm crate (session)

- [ ] Logging shim (scratch, not committed) as `--sudo`: records argv to a file and exits 1; run
  `paru -S --rebuild --noconfirm --skipreview --batchinstall --nopgpfetch --sudo <shim> xdg-ninja` (approved,
  unchanged: Calisto's gate passes silently). Record every argv shape paru sends (expect `pacman -U …` and, with deps,
  `-S --asdeps --needed`, `-D`). Copy them into `malaquita-proto` tests as fixtures.
- [ ] `alpm` crate: newest release that binds libalpm.so.16 without `generate`; if none, stop and ask the author.
- [ ] Note both in the evidence. No commit of the shim.

### M1 · `celestina-updates` (session)

- [ ] Move `celestina-rs/crates/celestina-shell/src/updates.rs` (+ its `bounded` helper use) into
  `celestina-rs/crates/celestina-updates/` unchanged; `celestina-shell` re-exports `pub use celestina_updates as updates;`
  so the shell compiles untouched. Existing update tests move with it and pass.
- [ ] Commit.

### M4 · `malaquita-proto` (session; before M2/M3/M5)

**Files:** `celestina-rs/crates/malaquita-proto/src/{lib.rs,request.rs,event.rs,cache.rs,paru.rs,bin/paru-sudo.rs}`.
**Produces:**
- `enum Request { Upgrade { install: Vec<Name> }, Install(Vec<Name>), Remove(Vec<Name>), RemoveDeps(Vec<Name>),
  RemoveOrphans, CleanCache, VacuumJournal, AurSession { names: Vec<Name> } }`; `Request::to_argv(&self) -> Vec<String>`,
  `Request::from_argv(&[String]) -> Result<Request, Refused>`; `Name::parse(&str) -> Result<Name, Refused>`.
- Session ops: `enum SessionOp { InstallDeps(Vec<Name>), InstallFiles { paths: Vec<PathBuf>, asdeps: bool },
  Mark { names: Vec<Name>, asdeps: bool }, RemoveMakeDeps(Vec<Name>), Probe }`;
  `paru::parse_sudo_argv(&[String]) -> Result<SessionOp, Refused>` (grammar = M0's fixtures, nothing else).
- `enum Event { Progress { stage: Stage, package: String, done: u32, total: u32, bytes: u64 }, Log(String),
  Question { id: u32, kind: QuestionKind, choices: Vec<String> }, Result(Outcome) }`, JSON lines;
  `enum Outcome { Done, NoAgent, Denied, Cancelled, Locked, NeedsUpgrade, Conflict { files }, Protected { names },
  Failed { message }, Refused }`; `Outcome::from_pkexec(status: Option<i32>, stderr: &str) -> Option<Outcome>` (126 →
  Denied, 127 + no-agent text → NoAgent, 127 else → Failed).
- `cache::plan_keep(files: &[CacheFile], keep: usize) -> Vec<CacheFile>` (the keep-2 rule, used by the helper and by
  Maintenance's sizing).
- `bin/paru-sudo`: connect to `$MALAQUITA_BRIDGE`, send argv, print relayed text, exit with the relayed status.
- [ ] Tests: argv round trip for every request; every refused shape (empty, unknown op, bad name, 501 names);
  `parse_sudo_argv` accepts each M0 fixture and refuses `pacman -Syu`, `-Rdd`, `--root`, `--dbpath`, `--config`,
  extra flags; `from_pkexec` table; `plan_keep` with epochs and split packages.
- [ ] Commit.

### M2 · Catalog and search (subagent)

**Files:** `celestina-rs/crates/malaquita-core/src/{catalog/{mod,appstream,index}.rs,search.rs,alpm_read.rs,card.rs}`.
**Consumes:** M4 types. **Produces:** `Catalog::load(sources: &CatalogSources, cache: &Path) -> Catalog` (repos
`/usr/share/swcatalog/xml/*.xml.gz` → package names; each Flatpak installation's `appstream.xml.gz` → refs; cache keyed
by mtimes); `search(catalog, db: &dyn PackageDb, query: &str, scope: Scope::{Apps,All}) -> Vec<Hit>` (apps with a
card first, one hit per app across origins with `origins: Vec<Origin>` and `recommended`, D2 A/D3 A);
`trait PackageDb { fn search(&self, q) ; fn info(&self, name) -> Option<PkgInfo>; fn installed(&self) -> … }` with
the `alpm` implementation opening `/var/lib/pacman` read-only; `TechnicalCard::from(PkgInfo)` (`-Si`/`-Qi` fields,
files when installed, required by, optional deps).
- [ ] Tests against the preview's recorded data (copy the needed files from `…-preview-artefactos/data/` into test
  fixtures): `firefox_is_one_hit_with_two_origins_repos_recommended`, `apps_before_packages`,
  `cache_reused_when_mtimes_same`, `component_without_package_is_skipped`.
- [ ] Commit.

### M3 · Flatpak, history, cleanup (subagent)

**Files:** `celestina-rs/crates/malaquita-core/src/{flatpak.rs,history.rs,cleanup.rs,news.rs}`.
**Produces:** flatpak list/remote-ls/progress parsers; `flatpak::parse_unused_dry_run(stdout) -> Option<Vec<Ref>>`
(None = cannot compute, row off); `history::read(log: &str, limit: 500) -> Vec<Transaction>` +
`flatpak history` parser; `cleanup::size_rows(fs: &dyn Fs, …) -> Vec<CleanRow>` for the six rows of spec §5.6
(user-cache rows default off) and `cleanup::remove_user_rows(fs, rows)` for the paru and `~/.cache` rows (as the user, permanent); `news::parse_rss(xml) -> Vec<NewsItem>` and `news::since(items, last_upgrade)`;
reboot rule `needs_reboot(names) -> bool` (`linux*`, `systemd`, `mesa`, `nvidia*`, `glibc`).
- [ ] Tests on recorded data: `log_groups_transactions`, `log_reads_a_transaction_without_window`,
  `unused_dry_run_parses_or_none`, `journal_row_disabled_under_200mb`, `user_cache_rows_default_off`,
  `kernel_upgrade_needs_reboot`.
- [ ] Commit.

### M5 · `malaquita-helper` (subagent, Opus)

**Files:** `malaquita-helper/{Cargo.toml,src/{main.rs,config.rs,trans.rs,protected.rs,files.rs,session.rs,copy.rs},tests/it/main.rs}` (own workspace like Barita's; lockfile aligned).
**Consumes:** M4. **Produces:** the binary; `trait Transactions` over libalpm so tests never open `/var/lib/pacman`.
- argv → `Request::from_argv`, refused before libalpm; caller from `PKEXEC_UID`; `pacmanconf` for every option of
  spec §5.1; `setsid`; write errors on stdout after commit started are ignored.
- Protected set on the resolved remove list after prepare, every operation (spec §5.1 list + HoldPkg + the
  running kernel's owner + `malaquita-helper`).
- `install_files`: `openat2(RESOLVE_NO_SYMLINKS)`, regular file, owner = caller, `.pkg.tar.zst`, ≤ 2 GiB, copied into
  a 0700 root temp dir, installed from the copy.
- `aur-session`: serve `SessionOp`s line by line until stdin closes or 30 min idle; `RemoveMakeDeps` only names this
  session installed as deps.
- Questions: every libalpm kind to `Event::Question`; import key answered no + `Log`; deadline 10 min → cancel.
- [ ] Tests (fake `Transactions`): `refuses_before_opening_alpm`, `download_404_is_needs_upgrade`,
  `replace_answer_cannot_remove_protected`, `cascade_cannot_remove_protected`, `symlink_in_path_refused`,
  `file_owned_by_other_refused`, `installs_the_copy_not_the_path`, `session_refuses_foreign_makedeps`,
  `import_key_always_no`, `broken_stdout_after_commit_keeps_going`, `exit_codes_avoid_126_127`.
- [ ] Commit.

### M6 · Packaging, policy, install check (subagent)

**Files:** `malaquita-helper/packaging/{PKGBUILD,org.celestina.malaquita.policy}`, `malaquita/scripts/*-production.sh`,
`malaquita/org.celestina.Malaquita.desktop`.
- Policy: actions `org.celestina.malaquita.{upgrade,install,remove,remove-orphans,clean-cache,vacuum-journal,aur}`,
  each `auth_admin` for active, `exec.path` = `/usr/lib/malaquita/malaquita-helper`, `exec.argv1` = the op word;
  messages Spanish. PKGBUILD builds the helper from the repo checkout (`pkgver` from `Cargo.toml`), installs it 0755
  and the policy 0644; `makepkg -si` is the author's.
- Deploy script installs `malaquita` and `paru-sudo` (`~/.local/libexec/malaquita/`).
- `malaquita-core::install::check(path) -> HelperState { Missing, Unsafe(reason), Ready }` (root owner, no g/o write
  on the file and its directory).
- [ ] Tests: policy XML parses and lists the seven actions with argv1; `check` cases.
- [ ] Commit.

### M7 · Runners and bridge (session)

**Files:** `celestina-rs/crates/malaquita-core/src/{run/{mod,helper,paru,flatpak,curl}.rs,bridge.rs}`.
**Produces:** `Operation` state machine fed by `Event`s; `run_helper(req: &Request, answers: Receiver<Answer>) -> impl
Iterator<Item = Event>` (spawns `pkexec /usr/lib/malaquita/malaquita-helper <argv>`, maps pkexec status);
`Bridge::open(runtime_dir) -> Bridge` (socket in `$XDG_RUNTIME_DIR/malaquita/`, 0700) with
`accept_from(root_pid)` checking `SO_PEERCRED` pid ancestry under `/proc`; `run_aur(names) -> …` (aur-session
first, then paru with the spec's flags and `MALAQUITA_BRIDGE`; on exit code from Calisto's gate path, reads
`aur_pending` and yields `ReviewStop { pkgbase }`; rerun after approval); flatpak runner (`--noninteractive -y`,
installation chosen per spec §5.3); curl fetch with size and time caps into `$XDG_CACHE_HOME/malaquita/`. AUR search/info: `paru -Ssa <words>` / `paru -Sia <names>` parsed into `Hit`s (cached per query).
- [ ] Tests (fake processes): `bridge_refuses_a_stranger`, `bridge_accepts_a_grandchild_of_paru`,
  `aur_review_stop_then_rerun`, `pkexec_127_no_agent`, `upgrade_then_aur_is_two_sessions`.
- [ ] Commit.

### M8 · Window: frame, Explorar, Buscar, cards (subagent)

**Files:** `malaquita/src/{main,lib,app,args,activation,copy,section,worker,fake,tests}.rs`, `malaquita/src/{explore,search,card}/`.
Follow Hematita's template and the preview exactly (sidebar 208/56, top bar 48 with search, column 720, five
sections, `--page <explorar|instalados|actualizaciones|mantenimiento|historial>`, `MALAQUITA_FAKE=1` scripted source).
Card: origin selector (D3 A), sizes, new deps, Flatpak permissions summary + "Abrir en Barita"
(`barita --page permisos --app <id>`), AUR Calisto state; technical card for packages without AppStream.
- [ ] Layout/navigation tests with the scripted source, as Hematita's `tests.rs`.
- [ ] Commit.

### M9 · Window: Instalados, Actualizaciones, Mantenimiento, Historial, panel (subagent)

**Files:** `malaquita/src/{installed,updates,maintenance,history,panel,dialogs}/`.
Bottom panel (D4 A) with queue, "Ver registro", question dialog, outcomes copy per `Outcome`, review stop
(`"Calisto necesita tu revisión"` + `"Revisar"` → `barita --page aur --pkg <base>`), helper missing/unsafe line with
the `makepkg -si` command, fallback "Actualizar en la terminal" (`kitty -e sudo pacman -Syu`) when the helper is not
`Ready`; Actualizaciones grouped with reboot notice and news; Mantenimiento rows + confirm dialog listing items
and total; closing with an operation running asks first.
- [ ] Tests with the scripted source for every `Outcome` and the review stop.
- [ ] Commit.

### M10 · Barita and `calisto-client` (session; after E1 on Calisto `main` and F4's E2 landed)

- [ ] `calisto-client`: v<N> types and fixtures copied from Calisto `proto/fixtures/v<N>/`; `act` for
  `aur.approve`/`aur.reject`.
- [ ] Barita: activation `--page <name>`, `--app <id>`, `--pkg <base>`; AUR page group "Pendientes de revisar" and the
  review sheet of the preview's sheet 11 (A): hosts, serious/mild warnings, "Ver PKGBUILD", typed name for serious,
  "Rechazar", toast; `changed` and Calisto-stopped states.
- [ ] Tests: activation parsing; sheet enables "Aprobar" only with the typed name when serious; fake client
  `approve_refuses_on_hash_mismatch` shows the changed copy.
- [ ] Commit.

### M11 · Shell (session)

- [ ] `celestina/src/launcher/spawn.rs`: the update action runs `malaquita --page actualizaciones` when `malaquita`
  is on the search path; otherwise the current `UPDATE_ARGV*`/`FLATPAK_UPDATE_ARGV` stay (fallback).
- [ ] Test the choice both ways. Commit.

### M12 · App icon (session; stop for the author)

- [ ] Three icon variants in the suite family (`celestina-style/icons/apps/`, as Barita's `icono/` preview), shown
  to the author; the approved one is committed as `org.celestina.Malaquita.svg`.

### After the chunks

Battery (once), `/simplify`, `stop-slop` on docs, evidence `docs/evidence/2026-12-xx-mal-1.md` (model, effort,
rounds, defects, what stays unseen: every privileged path live), E2.R (Fable, `/code-review`, 3 rounds max),
fixes, landing with `land-unit.py` on the author's word, then tell the author: `cd malaquita-helper/packaging &&
makepkg -si`, deploy, validation rows (spec §10), and that Shelly's removal is theirs.
