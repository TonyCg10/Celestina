# Cuprita «Arranque» section: the niri fallback copies

Unit `CEL-I-077` (`suite:`), small, two chunks, one session. Extends the
[session fallback design](../specs/2026-12-31-celestina-session-fallback-design.md).

**Goal:** see and manage the fallback copies of the forked niri from Cuprita.

**Approved preview** (author, 2026-12-31, variant A, chosen backup pinned):
`CODIGO/docs/planes/2026-12-31-cuprita-arranque-preview-artefactos/index.html`.
It fixes layout, texts, states and dialogs; the Spanish copy is taken from it.

**Approaches:** pinned choice (chosen: a chosen backup stays) or temporary
(no supervisor change, lost after 10 minutes of the current niri).

## Constraints

- No root, no `sudo`: greeter entry and hook are only read.
- Domain in `cuprita-core`, no new dependency; views never touch disk or spawn.
- Every process read is bounded (5 s); no blocking IO on the window's loop.
- A write never removes a copy before its replacement exists.
- Delete only regular files named `niri.pre-*` inside `~/.local/lib/celestina`.
- Local dates come from `/usr/bin/date -r`, `systemctl` and `journalctl`.

## Chunk A: domain and pin

Files: create `celestina-rs/crates/cuprita-core/src/boot.rs`,
`tests/boot.rs`; modify `lib.rs`, `celestina/contrib/session/celestina-niri-session`,
`celestina/tests/session_scripts.rs`.

```rust
pub struct Paths { pub lib: PathBuf, pub state: PathBuf, pub entry: PathBuf, pub hook: PathBuf }
pub enum Problem { MissingLibrary(String), Other(String) }
pub struct Copy { pub name: String, pub modified: String, pub size: u64, pub version: Result<String, Problem> }
pub enum Running { Current, Previous, Rescue }
pub enum Fallback { NotInstalled, NextLogin { since: String }, Active { since: String, running: Running } }
pub struct Failure { pub at: String, pub code: i32, pub seconds: u64, pub error: Option<String> }
pub struct Snapshot { pub fallback: Fallback, pub current: Option<Copy>, pub previous: Option<Copy>,
    pub old: Vec<Copy>, pub same: bool, pub pinned: bool, pub pin_honoured: bool,
    pub entry: bool, pub hook: bool, pub failure: Option<Failure> }
pub enum Error { Name(String), Broken(String), Io { what: &'static str, source: io::Error } }
pub trait Probe: Send {
    fn service(&self) -> Option<Service>;            // since, supervised, running exe
    fn version(&self, copy: &Path) -> Result<String, Problem>;
    fn modified(&self, path: &Path) -> String;
    fn journal(&self) -> Vec<String>;                // niri.service, short-iso, bounded
}
pub struct System;                                   // the real Probe
pub struct Store<P: Probe> { /* paths, probe */ }
impl<P: Probe> Store<P> {
    pub fn snapshot(&self) -> Snapshot;
    pub fn use_as_backup(&self, name: &str) -> Result<(), Error>;  // "niri" = save current
    pub fn unpin(&self) -> Result<(), Error>;
    pub fn delete(&self, name: &str) -> Result<(), Error>;
}
```

- `use_as_backup`: refuse a copy whose version fails. If `niri.prev` is not the
  chosen file and has no other `niri.pre-*` link, hard-link it first to
  `niri.pre-<commit>-<yyyymmdd>` (suffix `-2`… if taken). Then link the chosen
  file to a temporary name, rename over `niri.prev`, write
  `<state>/respaldo-fijo`.
- `pin_honoured`: the installed `celestina-niri-session` contains `respaldo-fijo`.
- Supervisor, in `keep_when_it_lasts` after the wait: keep `niri.prev` when
  `$state/respaldo-fijo` exists **and** `niri.prev` exists.

Tests (red first):

- `session_scripts`: `a_pinned_previous_is_not_replaced` (flag + survivor →
  `niri.prev` unchanged), `a_pin_without_a_previous_still_keeps_one`.
- `boot`: `choosing_keeps_the_outgoing_previous`, `choosing_pins`,
  `a_broken_copy_is_refused`, `choosing_the_same_file_changes_nothing`,
  `delete_refuses_niri_prev_and_outside_names`, `delete_refuses_a_symlink`,
  `unpin_removes_the_flag`, `failure_comes_from_the_last_journal_line`
  (`rescue niri (requested)` is no failure), `service_before_install_is_next_login`.

Check: `cargo test -p cuprita-core --test boot`,
`cargo test -p celestina --test session_scripts`.

## Chunk B: the page

Files: create `cuprita/src/boot/{mod,view,worker,tests}.rs`; modify
`section.rs` (`Section::Boot`, index 5, icon `power`, title `Arranque`),
`app.rs`, `lib.rs`, `copy.rs`, `main.rs` if needed, `tests.rs`; `README.md`,
`STATUS.md`, `VALIDATION.md` of Cuprita.

- Same shape as `material/`: the worker owns a `Backing` (`Disk` over
  `Store<System>`, `Memory` for `CUPRITA_FAKE=1`); commands `Refresh`,
  `UseAsBackup(name)`, `Unpin`, `Delete(name)`, `Stop`; each answers with a
  fresh snapshot. `shown()` refreshes.
- Dialogs: `pieces::confirm` for delete; choosing and saving use `dialog` with
  an accent verb. Focus opens on `Cancelar`.
- Beyond the preview: one warning row when pinned and `!pin_honoured`.

Tests: Ctrl+6 selects it; `check_fit` case for page and both dialogs; a broken
copy has no use button; delete asks before the command; current equal to
previous disables `Guardar como anterior`; loading and error states.

Check: `cargo test --locked boot` from `cuprita/`.

## Review focus

- A new niri installed while pinned: the pin keeps the old copy.
- Copy deleted or replaced between the read and the click: error, fresh read.
- `niri.prev` absent; `~/.local/lib/celestina` absent.
- `journalctl`, `systemctl` or `--version` hanging or missing.
- Two hard links to one inode: deleting one frees no space; the row says so.

## After the chunks

`cargo fmt`, `session-checks.py` for `cuprita`, `celestina` and `celestina-rs`
once; `/simplify`; evidence; final review (Opus, high; up to 3 rounds,
sensitive path); land with `--kind milestone`. The author then reinstalls the
supervisor (step 1 of `install.sh`, no root).

| Chunk | Model | Effort | Why |
|---|---|---|---|
| A | Sonnet 5.6 (this session) | medium | two-line supervisor change under tests; the sensitive part is reviewed by Opus |
| B | Sonnet 5.6 (this session) | medium | follows an existing section |
| R final review | Opus 5.6 | high | sensitive path |
