# Celestina greeter Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement
> this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. The session reads every
> task's diff itself; there is no reviewer per task. The final review (Task R) is the gate.

**Goal:** A greetd greeter of the suite's own (`celestina-greeter`) that logs the author into niri, with
the approved screen, proven without the real greetd, plus the instructions to switch to it and back.

**Architecture:** A pure crate, `celestina-rs/crates/celestina-greetd`, holds greetd's IPC codec, the
login state machine and the parsing of accounts and session files. A binary crate,
`celestina/crates/celestina-greeter`, draws the screen with the shell's toolkit on layer surfaces inside
a niri started with a private profile, and owns the socket, the secret and logind. greetd runs PAM.

**Tech Stack:** Rust (toolchains pinned by `celestina/rust-toolchain.toml` and
`celestina-rs/rust-toolchain.toml`), `celestina-wayland` (feature `gl`), `celestina-paint`,
`celestina-ui`, `celestina-tokens`, `celestina-core`, `celestina-lock-proto`, `serde`/`serde_json`,
`zbus` 5 (blocking), `zeroize`, `rustix`, POSIX sh.

**Spec:** `docs/superpowers/specs/2026-12-01-celestina-greeter-design.md` (until `CEL-TRACKS-DOCS-26`
lands: `/home/toni/CODIGO/docs/planes/2026-12-01-celestina-greeter-design.md`). Read it whole before
any task. **Approved preview (the visual reference):** <https://claude.ai/artifact/17w1EHPgW1XM5C23LzdSfT>,
local copy `/home/toni/CODIGO/previews/2026-11-30-celestina-greeter/index.html` (variant B, twelve fixed
dots; approved 2026-12-01).

## Global Constraints

- Repository text is English; Spanish only in `celestina/crates/celestina-greeter/src/copy.rs`, whose
  first line is `// language-contract: product-copy`. `celestina/src/copy.rs`, `celestina/src/app.rs`,
  `celestina/src/pieces/mod.rs` and `celestina/src/command.rs` are not touched by `CEL-I-020`.
- `#![forbid(unsafe_code)]` in both crates. No `unwrap`, `expect`, `panic!`, `#[allow]`, TODO or FIXME
  in production code.
- The password: never in `argv`, the environment, a log line, a `Debug` or a test's output. Every buffer
  that holds it is `Zeroizing` and reserved once. `celestina/crates/celestina-ui/src/secret.rs` is not
  modified.
- Nothing is sent to greetd before the user submits a non-empty password. One submit is one
  `create_session`. No automatic retry.
- Never run, in a session or a test: the real greetd, anything under `/etc`, the VT, `celestina`,
  `celestina-lock` or `niri msg` against the live session, PAM. Nests only through
  `celestina/scripts/dev-session.sh --own-bus` under `env -i`, with `CELESTINA_DDC=0` and
  `CELESTINA_BACKLIGHT=0`; bound a run with `timeout -k 60 2700`; never `pkill -f "niri -c"`; stop
  processes by recorded pid; never two measuring runs at once (`pgrep -af land-unit.py` and the nest
  lock first).
- Build cache: only the shared one `scripts/worktree.sh open` configures. No private target directory.
- Landing and pushing happen only on the author's direct permission in the executing session's chat.
- Fast lane (author, 2026-11-30), kept where it proves security: in the session fmt, clippy and the
  tests of the two crates plus `celestina/tests` files this plan adds; one rehearsal run (Task 8); the
  single full smoke is the landing's. After the review, only the tests of each fix.
- Subagent prompts start with "Responde en modo caveman: frases cortas, sin relleno" and must say what
  they did not do or could not check. Do not set `effort` on subagents.
- Commit subjects on a branch: `celestina-maintenance: <Imperative verb> …` (the landing writes the
  milestone subject). The verb must be in `scripts/commit_scope.py`'s `IMPERATIVE_VERBS` ("Add" is).
- Keep the session's task ledger in the shared notes folder
  (`/home/toni/.config/Claude/side-session-notes/local_306a3d35-bdfe-402d-9860-465ab8c52ddd/greeter/`),
  not in a worktree: the landing closes the worktree.

## Review Focus

1. A password with `"`, `\`, a control character or non-ASCII letters (U+00F1, U+20AC): it must reach greetd
   byte-exact after JSON escaping. Test in Task 1.
2. The user presses Enter twice quickly, or submits while a previous attempt is still answering: one
   `create_session`, never two. Test in Task 3.
3. greetd dies or the socket closes mid-conversation: the screen says the check failed, waits 2 s, and
   a later submit reconnects; the field never keeps the old secret. Test in Task 4.
4. A monitor is unplugged while the card is on it: the card moves to the next primary output and the
   field is wiped. Test in Task 6.
5. `/etc/passwd` lists no human account, or the remembered user no longer exists: the screen shows the
   fatal line with power buttons, or falls back to the first account; it never sends an empty or
   unlisted `username`. Tests in Tasks 2 and 3.

## Units, branches and order

| Unit | Prefix / kind | Worktree | Holds |
|---|---|---|---|
| `CEL-TRACKS-DOCS-26` | `suite:` maintenance | `scripts/worktree.sh open suite CEL-TRACKS-DOCS-26` | the design, this plan, the preview's evidence note |
| `GRT-1-A` (checkpoint `GRT-1`, Plan ID `greeter-registration`) | `suite:` maintenance | `scripts/worktree.sh open suite GRT-1-A` | registration (Task 0) |
| `CEL-I-020` | `celestina:` milestone | `scripts/worktree.sh open celestina CEL-I-020 --from unit/suite/GRT-1-A` | Tasks 1 to 9 |
| `CEL-I-021` | `celestina:` milestone | `scripts/worktree.sh open celestina CEL-I-021` after `CEL-I-020` landed | Task 10 |

Landing order: `CEL-TRACKS-DOCS-26`, `GRT-1-A`, `CEL-I-020`, then `CEL-I-021` in the assembly
queue. Each needs the author's permission. If another unit lands first, rebase (never merge `main`
into the branch).

Before Task 0, in the session: run `python3 scripts/agent-context.py celestina/crates` and read what it
lists; read `docs/contracts/landing.md`, `docs/governance/documentation.md` and the header of
`celestina/docs/plans/active/2026-11-25-cel-tracks.md`; check `CEL-I-020`, `CEL-I-021` and
`CEL-TRACKS-DOCS-26` are still free; add the open ledger rows (status `active`, an evidence link, the
intended change starting with "Add") in each unit's own worktree, changing only the unit's own row.

## File structure

```text
celestina-rs/crates/celestina-greetd/
  Cargo.toml            serde (derive), serde_json, celestina-lock-proto; each justified in a comment
  src/lib.rs            re-exports; #![forbid(unsafe_code)]
  src/ipc.rs            frames, Request, Response, encode_secret_response
  src/machine.rs        Machine, Input, Action, Scene
  src/users.rs          accounts from passwd / login.defs / shells text
  src/sessions.rs       session entries from .desktop text, Exec splitting
  src/text.rs           sanitize(): greetd's text bounded and stripped
celestina/crates/celestina-greeter/
  Cargo.toml
  src/main.rs           euid check, hardening, load, run
  src/copy.rs           every Spanish string
  src/harden.rs         non-dumpable, core limit, umask
  src/greetd.rs         the socket worker (the only UnixStream)
  src/system.rs         bounded reads: passwd, login.defs, shells, sessions dir, last-user, backdrop
  src/power.rs          logind worker over zbus
  src/clock.rs          the single Command::new site (/usr/bin/date +%z) and local time
  src/view.rs           Scene -> celestina_ui::View (card, clock, power row, fatal)
  src/backdrop.rs       bundle blocks -> textures, cover + scrim, gradient fallback
  src/app.rs            impl celestina_wayland::Shell: surfaces, input, focus, timers
  examples/fake_greetd.rs   scripted greetd for the rehearsal
  examples/fake_logind.rs   Can*/Suspend/Reboot/PowerOff recorder on a private bus
  tests/guards.rs  tests/closure.rs  tests/closure.allow  tests/flow.rs
celestina/contrib/greetd/
  celestina-greeter.kdl  celestina-greeter-session  config.toml.example  install.sh (prints, never runs)
celestina/scripts/greeter-rehearsal.sh
celestina/tests/greeter_scripts.rs    reads the contrib scripts and the rehearsal as text, runs the wrapper with a stub niri
```

---

### Task 0: Registration (`GRT-1-A`)

Model: lightest. Precedent to imitate exactly: commit `3f37f329`.

**Files:**
- Modify: `docs/projects.toml` (project `celestina`): add `celestina-rs/crates/celestina-greetd` to
  `source_roots`, `celestina-rs/crates/celestina-greetd/` to `commit_roots`,
  `celestina-rs/crates/celestina-greetd` to `production_inputs`, and
  `celestina/target/release/celestina-greeter` to `artifact_paths`.
- Modify: `celestina-rs/Cargo.toml` (`members`: `"crates/celestina-greetd"`), `celestina-rs/Cargo.lock`.
- Create: `celestina-rs/crates/celestina-greetd/Cargo.toml` and `src/lib.rs` (a crate doc line and
  `#![forbid(unsafe_code)]`, nothing else).
- Modify: `docs/standards/verification.md`, "Sensitive paths": add
  `celestina/crates/celestina-greeter`, `celestina-rs/crates/celestina-greetd` and
  `celestina/contrib/greetd` to the PAM-and-secrets bullet.
- Create: the suite plan `GRT-1` with its one row and its evidence. TRK-1 holds documents only and
  the suite has one active checkpoint, so the plan is born archived and sealed in the unit's
  own commit with the landing tool's inventory functions, as `DEV-2-A` was (`101f2da8`); it also adds the root `ROADMAP.md` and `STATUS.md` lines.

- [ ] Apply the edits; run `bash scripts/check-architecture-contract.sh` (exit 0) and, in
  `celestina-rs/`, `cargo fmt --all -- --check` and `cargo test -p celestina-greetd --locked` (0 tests,
  exit 0).
- [ ] Commit `suite-maintenance: Register the greeter binary and the celestina-greetd crate`. Ask the
  author for the landing.

### Task 1: `ipc` — greetd's wire format

Model: intermediate. Source of truth: `man 7 greetd-ipc` (installed, greetd 0.10.3): a frame is a
32-bit length **in native byte order** followed by UTF-8 JSON.

**Files:** Create `celestina-rs/crates/celestina-greetd/src/ipc.rs`, `src/text.rs`; test in the same
files' `#[cfg(test)]` modules.

**Interfaces — Produces:**

```rust
pub const MAX_FRAME: usize = 64 * 1024;
pub const MAX_TEXT_CHARS: usize = 512;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request { CreateSession { username: String }, PostAuthMessageResponse /* no response field */,
                   StartSession { cmd: Vec<String>, env: Vec<String> }, CancelSession }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum AuthMessageType { Visible, Secret, Info, Error }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum ErrorType { AuthError, Error }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Response { Success, Error { error_type: ErrorType, description: String },
                    AuthMessage { kind: AuthMessageType, text: String } }
#[derive(Debug, thiserror::Error)] pub enum IpcError { /* Io, FrameTooLarge(usize), Truncated, Json, UnknownType */ }
pub fn encode(req: &Request, out: &mut Vec<u8>);                       // header + JSON
pub fn encode_secret_response(secret: &[u8], out: &mut Vec<u8>) -> Result<(), IpcError>;
pub const SECRET_FRAME_CAPACITY: usize = 4 + 64 + 6 * 510;             // worst case, reserved by the caller
pub fn read_response(r: &mut impl std::io::Read) -> Result<Response, IpcError>;
pub fn sanitize(text: &str) -> String;                                 // text.rs
```

`Response.description`/`text` are passed through `sanitize` in `read_response`. `thiserror` is already
a workspace dependency; if it is not in `celestina-rs`, write the `Display`/`Error` impls by hand.

- [ ] **Tests first** (names are the contract):
  - `encode_matches_the_manual_example`: `CreateSession{username:"me"}` decodes back to the same JSON
    object and its header equals `(payload.len() as u32).to_ne_bytes()`.
  - `secret_frame_escapes_quote_backslash_and_controls`: secret `a"b\c` + byte `0x01` + U+00F1 U+20AC → the
    payload parses with `serde_json` to `{"type":"post_auth_message_response","response":<same string>}`.
  - `secret_frame_never_grows_its_buffer`: `out = Vec::with_capacity(SECRET_FRAME_CAPACITY)`; a 510-byte
    secret of `0x01` bytes; `out.capacity()` is unchanged after the call.
  - `secret_frame_refuses_invalid_utf8` → `Err`.
  - `info_response_has_no_response_field`: `PostAuthMessageResponse` encodes to
    `{"type":"post_auth_message_response"}`.
  - `oversized_frame_is_refused_before_reading_it` (header `MAX_FRAME + 1`, reader that panics on a
    second read), `truncated_frame_is_an_error`, `unknown_type_is_an_error`,
    `start_session_env_is_key_equals_value_strings`.
  - `sanitize_drops_controls_and_bounds_to_512_chars`.
- [ ] Run `cargo test -p celestina-greetd ipc` in `celestina-rs/`: FAIL (unresolved). Implement. PASS.
- [ ] `cargo fmt --all -- --check`, `cargo clippy -p celestina-greetd --all-targets --locked -- -D warnings`. Commit.

### Task 2: `users` and `sessions`

Model: intermediate.

**Interfaces — Produces:**

```rust
// users.rs
#[derive(Debug, Clone, PartialEq, Eq)] pub struct Account { pub name: String, pub display: String, pub uid: u32 }
pub fn accounts(passwd: &str, login_defs: &str, shells: &str) -> Vec<Account>; // sorted by uid, at most 256
pub fn initial(account: &Account) -> String;                                    // first grapheme, upper-cased
// sessions.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session { pub id: String, pub name: String, pub argv: Vec<String>, pub env: Vec<String> }
pub fn parse(id: &str, desktop: &str) -> Option<Session>;
```

Rules: uid in `UID_MIN..=UID_MAX` (defaults 1000 and 60000 when `login.defs` lacks them); shell listed
in `shells` and not ending in `nologin` or `false`; `display` is the first comma field of GECOS, else
`name`; a line with fewer than seven fields is skipped. `parse` reads only the `[Desktop Entry]` group;
skips `Hidden=true`/`NoDisplay=true`, a missing `Name` or `Exec`, any `%` field code and unbalanced
quotes; `env` is `XDG_SESSION_TYPE=wayland` plus `XDG_SESSION_DESKTOP=<first DesktopNames or id>` and
`XDG_CURRENT_DESKTOP=<DesktopNames joined by ':'>` when `DesktopNames` exists.

- [ ] Tests first: `this_machine_yields_toni` (fixture: the three real lines for `root`, `greeter`,
  `toni` → one account, display `Toni`); `system_and_nologin_accounts_are_left_out`;
  `no_human_account_yields_an_empty_list`; `gecos_falls_back_to_the_account_name`;
  `niri_desktop_parses` (`Exec=niri-session` → `argv == ["niri-session"]`, env has
  `XDG_SESSION_TYPE=wayland`); `quoted_exec_is_split`; `field_codes_hidden_and_garbage_are_skipped`.
- [ ] FAIL, implement, PASS, fmt, clippy, commit.

### Task 3: `machine` — the login state machine

Model: most capable. Pattern: `celestina/crates/celestina-lock/src/machine.rs` (`handle` + `scene`),
read it first; nothing is imported from it.

**Interfaces — Consumes:** `ipc::{Response, AuthMessageType, ErrorType}`, `users::Account`,
`sessions::Session`, `celestina_lock_proto::backoff::Backoff` and `verdict::Verdict` (`record(Verdict)
-> Duration`; `Refused` counts, `Unavailable` waits 2 s).

**Produces:**

```rust
pub struct Config { pub accounts: Vec<Account>, pub sessions: Vec<Session>, pub remembered: Option<String>,
                    pub socket_available: bool, pub can: PowerCan }
#[derive(Clone, Copy, Default)] pub struct PowerCan { pub suspend: bool, pub reboot: bool, pub power_off: bool }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Power { Suspend, Reboot, PowerOff }
pub enum Input { Submit { empty: bool }, FieldEdited, Escape, SelectUser(usize), CycleSession,
                 PressPower(Power), Greetd(Result<Response, ()>), PowerFailed(Power), Tick, Activity,
                 FocusLost, CapsLock(bool) }
#[derive(Debug, PartialEq, Eq)]
pub enum Action { CreateSession { username: String }, SendSecret, SendEmptyResponse, CancelSession,
                  StartSession { cmd: Vec<String>, env: Vec<String> }, RememberUser(String),
                  ClearField, Power(Power), Exit, WakeAt(Instant) }
pub enum Phase { Idle, Checking, Waiting { seconds: u32 }, Entering, Fatal(FatalKind), Dimmed }
pub struct Scene { pub phase: Phase, pub user: usize, pub session: usize, pub lines: Vec<Line>,
                   pub armed: Option<Power>, pub caps: bool, pub shake_started: Option<Instant> }
pub enum Line { Refused, Unavailable, MoreThanPassword, FaillockHint, Caps, Info(String),
                PowerFailed(Power), NotStartedByGreetd, NoAccounts }
pub const ARM_TIMEOUT: Duration = Duration::from_secs(5);
pub const DIM_AFTER: Duration = Duration::from_secs(60);
pub const REPLY_DEADLINE: Duration = Duration::from_secs(30);
impl Machine { pub fn new(cfg: Config, now: Instant) -> Self;
               pub fn handle(&mut self, input: Input, now: Instant) -> Vec<Action>;
               pub fn scene(&self, now: Instant) -> Scene; }
```

Transitions are the spec's §5.3 and §5.6, exactly. The machine never sees the password.

- [ ] Tests first, one per rule:
  - `idle_screen_sends_nothing` (Tick, Activity, FieldEdited, Escape, FocusLost → no greetd action);
  - `empty_submit_sends_nothing`;
  - `submit_creates_one_session_and_a_second_submit_is_ignored_while_checking`;
  - `secret_prompt_sends_the_secret_once`; `second_secret_prompt_cancels_with_more_than_password`;
    `visible_prompt_cancels_with_more_than_password`; `info_prompt_is_shown_and_answered_empty`;
  - `success_without_prompt_starts_the_session`; `success_after_secret_starts_the_session_with_the_selected_session_argv_and_env`;
    `start_success_remembers_the_user_and_exits`;
  - `auth_error_cancels_clears_and_waits_two_seconds`; `waits_grow_2_4_8_16_30`;
    `faillock_hint_appears_from_the_second_refusal`; `submit_while_waiting_is_ignored`;
  - `plain_error_or_broken_socket_waits_two_seconds_without_counting`; `no_reply_in_30s_cancels_and_reports_unavailable`;
  - `username_always_comes_from_the_account_list` (remembered `"ghost"` → first account);
    `no_accounts_is_fatal_with_power_still_working`; `missing_socket_is_fatal`;
  - `power_off_needs_a_second_press_within_five_seconds`; `anything_else_disarms`; `suspend_acts_at_once`;
    `a_power_action_logind_cannot_do_is_ignored`; `power_is_refused_while_checking`;
  - `sixty_idle_seconds_dim_and_clear_the_field`; `activity_undims`; `focus_lost_clears_the_field`;
  - `selecting_another_user_clears_the_field_and_the_lines`.
- [ ] FAIL, implement, PASS, fmt, clippy, commit.

### Task 4: the binary's core — hardening, system reads, the socket worker

Model: most capable. Exemplars: `celestina/crates/celestina-lock-verify/src/hardening.rs` (the
non-dumpable and core-limit recipe through `rustix`; write the greeter's own small `harden.rs`, the
verifier's returns its own `Verdict` type), `celestina/src/providers/polkit/helper/tests.rs:99` (a
`UnixListener` fake in a temp dir), `celestina_core::atomic_file::{read_bounded, replace}`
(`celestina-rs/crates/celestina-core/src/atomic_file.rs:582`, `:77`).

**Files:** Create `Cargo.toml`, `src/main.rs`, `src/harden.rs`, `src/system.rs`, `src/greetd.rs`,
`tests/flow.rs`.

**Interfaces — Produces:**

```rust
// harden.rs
pub fn apply() -> Result<(), HardenError>;   // refuse euid 0; PR_SET_DUMPABLE 0; RLIMIT_CORE 0; umask 022
// system.rs
pub const STATE_DIR: &str = "/var/lib/celestina-greeter";
pub struct Paths { pub passwd: PathBuf, pub login_defs: PathBuf, pub shells: PathBuf,
                   pub sessions_dir: PathBuf, pub state_dir: PathBuf }   // Default = the real paths
pub fn load(paths: &Paths) -> Loaded;       // accounts, sessions (root-owned, not world-writable files only), remembered, backdrop bytes
pub fn remember(paths: &Paths, user: &str); // atomic_file::replace; failure is logged, never fatal
// greetd.rs
pub enum Command { Create(String), Secret(Zeroizing<Vec<u8>>), Empty, Cancel, Start { cmd: Vec<String>, env: Vec<String> } }
pub fn spawn(socket: Option<PathBuf>, replies: impl Fn(Result<Response, ()>) + Send + 'static) -> Sender<Command>;
pub fn secret_command(secret: &celestina_ui::Secret) -> Zeroizing<Vec<u8>>; // write_line_to, strip '\n', encode_secret_response
```

The worker connects on the first `Create` (lazy), sets a 30 s read timeout, and on any IO error drops
the stream so the next `Create` reconnects. `Paths` exists so tests and the rehearsal point at fixtures;
the binary reads overrides from **no** environment variable: the rehearsal uses real `/etc/passwd` and
its own `GREETD_SOCK`, and tests call `load` with a temp `Paths`.

- [ ] Tests first (`tests/flow.rs`, an in-process fake greetd that scripts replies and records each
  request with the `response` value replaced by its byte length):
  - `a_correct_password_reaches_start_session` (the recorded sequence is `create_session`,
    `post_auth_message_response` (len N), `start_session`);
  - `the_secret_arrives_byte_exact` (password `pä"s\\€`; the fake compares against its own constant and
    answers `success` only on equality);
  - `a_refused_password_is_followed_by_cancel_session`;
  - `a_closed_socket_reports_failure_and_the_next_create_reconnects` (Review Focus 3);
  - `nothing_is_connected_before_the_first_create` (the listener's accept count stays 0);
  - `secret_command_strips_the_newline_and_keeps_its_capacity`;
  - `load_skips_session_files_not_owned_by_root_or_world_writable` (fixture files owned by the test
    user → skipped; assert through an injected ownership predicate);
  - `load_ignores_a_remembered_user_longer_than_64_bytes_or_with_a_newline`;
  - `harden_refuses_euid_zero` (through an injected euid).
- [ ] FAIL, implement, PASS; `cargo fmt --all -- --check`; `cargo clippy -p celestina-greeter --all-targets --locked -- -D warnings`; commit.

### Task 5: the view — the approved screen

Model: intermediate. Open the preview first and keep it beside the code. Exemplar for a card with a
secret field, dots, a status line and buttons built from `celestina_ui::View`:
`celestina/src/polkit/view.rs` (`FIELD_DOTS = 12`, `card`, `card_surface`). Sizes and tokens: the
spec's §5.6; every colour, radius and size comes from `celestina_tokens`/`Theme`, none is a literal.

**Files:** Create `src/copy.rs`, `src/view.rs`, `src/backdrop.rs`.

**Interfaces — Consumes:** `machine::{Scene, Phase, Line, Power}`, `users::{Account, initial}`.
**Produces:**

```rust
pub fn primary(theme: &Theme, size: (f32, f32), scene: &Scene, model: &ScreenModel<'_>) -> View;   // clock, card, power row
pub fn secondary(theme: &Theme, size: (f32, f32), clock: Option<&ClockText>) -> View;               // clock only
pub enum Hit { Enter, User(usize), Session, Power(Power) }   // keys the view gives its pressable nodes
pub fn decode_backdrop(bytes: &[u8]) -> Vec<OutputBlock>;     // bundle::decode with FileMeta { size, seals_ok: true }
```

Copy (`copy.rs`), exact: `"Contraseña"`, `"Comprobando…"`, `"Entrando…"`, `"Contraseña incorrecta"`,
`"No se ha podido comprobar la contraseña. Vuelve a intentarlo."`,
`"El inicio de sesión pide algo más que la contraseña, y esta pantalla solo pide la contraseña."`,
`"Tras varios intentos fallidos la cuenta puede quedar bloqueada unos minutos."`,
`"Espera {n} s para volver a intentarlo"`, `"Bloq Mayús activado"`, `"Suspender"`, `"Reiniciar"`,
`"Apagar"`, `"Pulsa otra vez para reiniciar"`, `"Pulsa otra vez para apagar"`,
`"No se ha podido suspender"`, `"No se ha podido reiniciar"`, `"No se ha podido apagar"`,
`"Esta pantalla no la ha iniciado greetd. No se puede iniciar sesión desde aquí."`,
`"No hay ninguna cuenta con la que entrar."`, the weekdays and months of
`celestina/crates/celestina-lock/src/copy.rs` and its date format `"{weekday} {day} de {month}"`.

- [ ] Tests first: `the_field_draws_twelve_dots_whatever_was_typed`; `the_enter_button_is_dimmed_while_empty`;
  `the_user_selector_is_absent_with_one_account_and_present_with_two`; `the_session_capsule_is_absent_with_one_session`;
  `a_power_button_logind_cannot_do_is_not_drawn`; `the_armed_capsule_says_press_again`;
  `fatal_draws_no_field_but_keeps_power`; `status_text_on_the_card_reaches_4_5_to_1` (contrast of
  `text` and `danger` on the card's fill over the scrim, using the helper the lock's `view.rs` tests
  use for the same check); `a_bad_backdrop_file_yields_no_blocks`.
- [ ] FAIL, implement, PASS, fmt, clippy, commit.

### Task 6: the app — surfaces, input, focus, clock, power

Model: most capable (thread and focus handling). API: `celestina/crates/celestina-wayland/src/runtime.rs`
— `run(Config, shell, setup)` (`:577`), `trait Shell { output, frame, input, message }` (`:179`),
`RuntimeCtl::create_layer_surface(LayerSpec { output, namespace: "celestina-greeter", layer:
Layer::Overlay, anchor: Anchoring::Fill, size: (0, 0), exclusive_zone: -1, keyboard })` (`:165`, `:418`),
`SurfaceCtl::set_keyboard_interactivity` (`:310`), `FrameCx { size, scale, now, proc_address, ctl }`
(`:208`). Painter construction: follow `celestina/src/app.rs:4117`. Key events:
`InputEvent::Key { keysym, utf8, modifiers }` and `SecretField::handle(&mut Secret, InputEvent) ->
SecretKey` (`celestina/crates/celestina-ui/src/secret.rs`). Logind: the calls of
`celestina/src/energy/logind.rs:435-528`, written again in `power.rs` without the lock proof (spec
§5.2 records why).

**Files:** Create `src/app.rs`, `src/power.rs`, `src/clock.rs`; finish `src/main.rs`.

Rules: the primary output is the one with the largest `logical_size.0 * logical_size.1 * scale²`, ties
by name; only its surface has `KeyboardInteractivity::Exclusive`, the others `None`; on
`OutputEvent::Removed` of the primary, pick again, move the interactivity, and feed `Input::FocusLost`.
Tab order: field, enter button, users, session, power capsules. `clock.rs` holds the crate's only
`Command::new`: `/usr/bin/date` with the single argument `+%z`, empty environment, at start and every
3600 s; a failure hides the clock. Reduced motion: `CELESTINA_REDUCED_MOTION` only.

- [ ] Tests first (pure helpers, no compositor): `the_largest_output_is_primary_and_ties_break_by_name`
  (HDMI-A-1 1920x1080@1, DP-1 2560x1440@1.5, DP-2 1920x1080@1 → DP-1);
  `removing_the_primary_moves_the_card_and_wipes_the_field` (Review Focus 4);
  `tab_walks_the_controls_in_order_and_skips_absent_ones`; `enter_on_the_field_submits_and_escape_clears`;
  `parse_utc_offset` (`"+0100"` → 3600, `"-0330"` → -12600, garbage → `None`);
  `power_worker_asks_can_before_acting` (against a `zbus` fake on a private bus, the pattern of
  `celestina/crates/celestina-fake-system`).
- [ ] FAIL, implement, PASS, fmt, clippy, commit.

### Task 7: guards, closure, the profile and the wrapper

Model: intermediate. Exemplars: `celestina/crates/celestina-lock/tests/guards.rs` and
`tests/closure.rs` + `closure.allow`; `celestina/tests/lock_scripts.rs`.

**Files:** Create `tests/guards.rs`, `tests/closure.rs`, `tests/closure.allow`, the four files of
`celestina/contrib/greetd/`, `celestina/tests/greeter_scripts.rs`.

- `guards.rs` (source scans of `celestina/crates/celestina-greeter/src` and
  `celestina-rs/crates/celestina-greetd/src`): no `unsafe`; no `unwrap(`/`expect(`/`panic!` outside
  `#[cfg(test)]`; exactly one `Command::new`, in `clock.rs`, whose line names `/usr/bin/date`;
  `UnixStream` only in `greetd.rs`; no `{:?}`/`{}` formatting of an identifier named `secret`,
  `password` or `response`; no `std::env::args`; `copy.rs` is the only file with non-ASCII string
  literals.
- `closure.rs`: `cargo tree -p celestina-greeter -e normal --prefix none` equals `closure.allow`;
  forbidden: `image`, `pam`, `pam-sys`, `niri-ipc`, `celestina-lock`, `celestina-lock-verify`.
- `celestina-greeter.kdl`: the spec's §5.5 list (validated in the session with
  `niri validate -c celestina/contrib/greetd/celestina-greeter.kdl`, which only parses a file).
- `celestina-greeter-session` (POSIX sh, `set -eu`): `profile=${1:-/etc/greetd/celestina-greeter.kdl}`;
  if `/usr/bin/niri validate -c "$profile"` succeeds, `exec /usr/bin/niri -c "$profile"`; else
  `exec /usr/bin/agreety --cmd niri-session`. The two program paths come from variables
  `NIRI`/`AGREETY` that default to the absolute paths, so the test can stub them.
- `install.sh`: **prints** the commands of the spec's §8 with the real built paths and the `awk` line
  that copies the `output` blocks from a given niri config; it runs nothing and needs no root.
- `greeter_scripts.rs`: `the_wrapper_starts_niri_when_the_profile_validates`,
  `the_wrapper_falls_back_to_agreety_when_it_does_not` (stub scripts in a temp dir that record their
  argv), `the_profile_has_no_bind_and_spawns_only_the_greeter`, `install_sh_only_prints` (no `sudo`
  executed: its output contains the commands, and the script has no command substitution that runs
  `install`), `the_rehearsal_never_names_the_real_greetd_socket_or_etc` (added in Task 8).

- [ ] Write the tests, see them fail, write the files, see them pass; in `celestina/`:
  `cargo test -p celestina-greeter --locked` and `cargo test --test greeter_scripts --locked`. Commit.

### Task 8: the rehearsal

Model: most capable (nest rules). Exemplar: `celestina/scripts/lock-rehearsal.sh` (nest lock through
`celestina/scripts/nest-run.sh`, pids recorded, a generated `run.kdl`), `celestina/scripts/fake-melibea.py`.

**Files:** Create `examples/fake_greetd.rs`, `examples/fake_logind.rs`,
`celestina/scripts/greeter-rehearsal.sh`.

`fake_greetd`: listens on the path in its first argument; accepts the password given in the file named
by its second argument (the script writes a random one there, mode 0600, and deletes it at exit);
answers `secret` then `success`/`auth_error`; appends one line per request to a report with the
response's length, never its value; on `start_session` writes the `cmd` to the report.
`greeter-rehearsal.sh` steps, each ending in a `grim` shot under the run directory:
G-1 empty; G-2 a typed password (`wtype`) shows twelve dots; G-3 wrong password → refused line, report
shows `cancel_session`; G-4 second wrong one → faillock hint and countdown; G-5 Tab to "Apagar", Enter
once → armed, fake logind recorded nothing; Enter again → `PowerOff false` recorded; G-6 right password
→ report shows `start_session ["niri-session"]`, the greeter exits 0 and the nest ends; G-7 with
`GREETD_SOCK` unset → the fatal line. The nest uses a copy of the kiosk profile whose
`spawn-at-startup` runs the built `celestina-greeter` from the shared target directory.

- [ ] Write the script and examples; `sh -n` and the `greeter_scripts.rs` test pass.
- [ ] Check no landing or smoke is running (`pgrep -af land-unit.py`, the nest lock), then run it once:
  `timeout -k 60 2700 env -i HOME="$HOME" PATH="$PATH" XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" WAYLAND_DISPLAY="$WAYLAND_DISPLAY" CELESTINA_DDC=0 CELESTINA_BACKLIGHT=0 sh celestina/scripts/greeter-rehearsal.sh`.
  Expected: exit 0, seven steps `ok`.
- [ ] The session itself compares the seven shots with the preview and fixes what differs. Copy two
  shots (empty, refused) to `celestina/docs/evidence/2026-12-01-cel-i-020-greeter/`. Commit.

### Task 9: production entries, documents, evidence

Model: intermediate.

**Files:** Modify `celestina/scripts/build-production.sh`, `verify-production.sh`,
`deploy-production.sh`, `status-production.sh`, `celestina/README.md`, `celestina/AGENTS.md`,
`celestina/VALIDATION.md`, `celestina/STATUS.md`; create
`celestina/docs/evidence/2026-12-01-cel-i-020-greeter.md`.

- Build: `-p celestina-greeter` in the release build (it may share the shell's `gl` feature set; it must
  not be added to the lock's separate invocation).
- Verify: `check_greeter_artifact`: the file exists and is executable; it holds none of the marks
  `fake_greetd`, `fake_logind`, `greeter-rehearsal`; `ldd` shows no `libpam`. The examples are built
  for the rehearsal only and are not beside the artifact list.
- Deploy/status: install `celestina-greeter` under the author's prefix like the lock's binaries (the
  system copy is the author's own step).
- `README.md`: section "The greeter": what it is, the output of `contrib/greetd/install.sh`, the switch,
  the way back, the TTY escape, "stop after one refused password if the dots do not appear as you type".
- `AGENTS.md` (shell): the greeter's copy file, no `unsafe`, its single `Command::new`.
- `VALIDATION.md`: `VAL-CEL-I-020-LIVE`, `-KEYMAP`, `-ROLLBACK` (spec §7).
- Evidence: commands, exits and limits; the preview link and its approval date (2026-12-01); what no
  agent could prove (spec §7, last paragraph).

- [ ] Edit; run in `celestina/`: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo +1.100.0 clippy --workspace
  --all-targets --locked -- -D warnings` (the CI's stable), `cargo test -p celestina-greeter --locked`,
  `cargo test --test greeter_scripts --test lock_scripts --locked`; in `celestina-rs/`: fmt, clippy,
  `cargo test -p celestina-greetd --locked`; at the root `bash scripts/check-architecture-contract.sh`.
  All exit 0. Commit.

### Task R: simplify and the final review

- [ ] In the session, no subagent: `/simplify` over the branch's code; `stop-slop` over the README
  section, the evidence and the comments.
- [ ] The final review (`U.R`): `/code-review` at high effort by a model other than the implementers',
  told the unit is sensitive and given the spec, this plan and the Review Focus list. At most three
  rounds; rounds two and three read only the previous round's fixes; after each, run only the tests of
  the fixes. After the last round, defects of the unit's goal are fixed and checked by the session;
  the rest go to `Follow-up` in the evidence.
- [ ] Report to the author: what ran, what did not, the three `VAL` rows, and ask for the landings in
  order.

### Task 10: `CEL-I-021` — the shell exports the backdrop (assembly, its own worktree)

Model: intermediate. Touches `celestina/src/lock/bundle.rs` (sensitive: three rounds at most) or,
preferably, a new small module beside the wallpaper code that calls the existing
`with_thumbnails(0, …)` + `celestina_lock_proto::bundle::encode` (`celestina/src/lock/bundle.rs:57,83`)
and `atomic_file::replace` to `/var/lib/celestina-greeter/backdrop/backdrop.clkb`.

- [ ] Tests first: `the_export_writes_a_bundle_the_greeter_decodes` (temp dir; decode with
  `FileMeta { size, seals_ok: true }` → the same blocks); `prior_failures_is_always_zero_in_the_export`;
  `a_missing_or_unwritable_directory_does_nothing_and_logs_once`; `the_file_is_group_readable`.
- [ ] Implement on the wallpaper duty's worker thread (no blocking IO on the UI thread), on wallpaper
  change and at start. The only wiring is the call site; say in the evidence which shared file it
  touched.
- [ ] fmt, clippy, the module's tests; one review round minimum, three at most; evidence; ask for the
  landing in the assembly queue.

## Rulings made at execution (2026-12-01)

The executing session settled these after the documents' review; the design stays the authority.

1. Registration is `GRT-1-A` (the coordinator's ids), not an active suite plan: see Task 0. It lists
   `celestina/target/release/celestina-greeter` in `artifact_paths` before the build produces it, so
   no other `celestina:` unit may land between `GRT-1-A` and `CEL-I-020`.
2. Every failed attempt clears the field, not only a refused password: `auth_error`, `error`, a
   broken socket and the deadline all emit `ClearField` (Review Focus 3).
3. The machine owns the 30 s reply deadline. The worker's read timeout is a longer backstop. One
   connection serves one attempt: after `cancel_session`, or any failure, the worker drops the
   stream, so a late reply cannot reach a later attempt; the machine ignores a `Greetd` input it is
   not waiting for.
4. A session file is used only when root owns it and neither its group nor others can write it.
5. The rehearsal's password is random and lives in a mode-0600 file the script deletes; the design's
   "fixed test password defined in the script" is the looser wording.
6. The source guard allows exactly one `Command::new`, the clock's (design §5.2); §6.1's wording
   without the exception is superseded by it.

## Model table (a heuristic estimate)

| Piece | Model | Reasoning | Why |
|---|---|---|---|
| 0 Registration | lightest | low | mechanical, a precedent to copy |
| 1 IPC codec | intermediate | medium | clear contract and tests |
| 2 Users and sessions | intermediate | medium | parsing with fixtures |
| 3 Machine | most capable | high | the security rules live here |
| 4 Hardening, reads, socket | most capable | high | secret handling, threads, hostile input |
| 5 View | intermediate | medium | a preview and an exemplar to follow |
| 6 App | most capable | high | focus, outputs, workers |
| 7 Guards, profile, wrapper | intermediate | medium | exemplars exist; fail-closed wrapper is small |
| 8 Rehearsal | most capable | high | nest rules, never the live session |
| 9 Production and documents | intermediate | medium | scripts with precedents |
| R Final review | a model other than the implementers' | high | sensitive: up to three rounds |
| 10 Backdrop export | intermediate | medium | small, existing codec |
