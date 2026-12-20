# Celestina greeter — design

- **Date:** 2026-12-01
- **Units:** `CEL-I-020` (the greeter, a piece: new crates, nothing wired into the shell) and
  `CEL-I-021` (the assembly: the shell exports the backdrop the greeter reads)
- **Status:** approved by the author on 2026-12-01 ("Aprobado, fijos"). Lands in the repository as
  `docs/superpowers/specs/2026-12-01-celestina-greeter-design.md` through a documents unit of TRK-1.
- **Approved preview:** variant B ("Tarjeta"), approved by the author on 2026-12-01.
  <https://claude.ai/artifact/17w1EHPgW1XM5C23LzdSfT>; local copy
  `/home/toni/CODIGO/previews/2026-11-30-celestina-greeter/index.html`. It is the reference for the
  implementation and the final review.
- **Sensitive:** yes (passwords, PAM through greetd, new scripts under `celestina/scripts/`). Three
  review rounds at most, by a model other than the implementer.

## 1. Intent

The author still logs in through `noctalia-greeter-session`. He wants a login screen of the suite's
own, so that Noctalia can be removed. Done means: greetd starts a Celestina greeter, the author picks a
user, types the password, sees a clear message when it is wrong, and lands in the niri session; he can
suspend, reboot and power off from it; and he can go back to Noctalia by editing one line.

## 2. Goals, non-goals, anti-goals

Goals:

1. A separate binary, `celestina-greeter`, never part of the shell process.
2. Authentication only through greetd's IPC socket (`$GREETD_SOCK`). greetd runs PAM; the greeter
   never links `libpam`.
3. The approved look: variant B, the suite's tokens, dark only, no tooltips.
4. User choice when there is more than one human account; session choice when there is more than one
   session file. With one of each (today) neither selector is drawn.
5. Suspend, reboot, power off; power off and reboot ask for a second press.
6. Everything proven without the real greetd, `/etc` or the real VT: a fake greetd and a nested niri.
7. Exact switch-over and rollback instructions the author runs himself.

Non-goals (each is its own later unit if wanted): switching users from a running session; fingerprint,
smart card or any PAM prompt beyond one password; a keyboard-layout picker; avatars from
AccountsService (the card draws the user's initial); remembering the last session per user; AT-SPI.
The author archived these as not important on 2026-12-05: none is planned.

Anti-goals, any of which makes the unit a failure even if login works:

- a password in `argv`, the environment, a log line, a debug format or a core dump;
- a cancelled or abandoned prompt reaching PAM and counting in `pam_faillock`;
- a test, a rehearsal or a review step that talks to the real greetd, edits `/etc` or touches the VT;
- a failure mode that leaves the machine without a way to log in (see §9).

## 3. What exists today (checked 2026-11-30)

- greetd 0.10.3, `/etc/greetd/config.toml`: `vt = 1`, `command = "noctalia-greeter-session"`,
  `user = "greeter"` (uid 948, group `video`, home `/`). Noctalia ships its own wlroots compositor.
- `/etc/pam.d/greetd` includes `system-local-login`, so each refused password counts in
  `pam_faillock` (three in fifteen minutes lock the account for a while).
- One session file, `/usr/share/wayland-sessions/niri.desktop` (`Exec=niri-session`); one human
  account (`toni`, uid 1000; `UID_MIN 1000`, `UID_MAX 60000`).
- `niri` 26.04 is installed (the author's patched build); `cage` is not.
- `/home/toni` is `drwx--x---+`: the `greeter` user can read neither the wallpaper folder nor
  `~/.local/bin`, where the production entries install the suite's binaries.
- Three outputs: HDMI-A-1 1920x1080 scale 1, DP-1 3840x2160 scale 1.5 (2560x1440 logical), DP-2
  1920x1080 scale 1.
- The session lock paints on the CPU and its Wayland profile has no layer shell. The shell's toolkit
  (`celestina-wayland` with `gl`, `celestina-paint`, `celestina-ui`) has layer surfaces, the painter,
  the `Secret` buffer and `SecretField`.

## 4. Approaches

1. **niri with a private profile, the shell's GPU toolkit (chosen by the author, 2026-12-01).** greetd
   starts `niri -c <profile>`; the greeter is a layer-shell client on the overlay layer with exclusive
   keyboard. Same painter, icons and motion as the shell. Cost: the greeter links EGL. Accepted: it
   runs as the unprivileged `greeter` user and decides nothing; greetd decides.
2. niri with the lock's CPU painter. Smallest dependency closure, but the profile without `gl` has no
   layer shell (it would have to be written inside the lock's sensitive toolkit code), and the card,
   icons and motion would be drawn by hand. Rejected: more new security-adjacent code for a worse
   screen.
3. `cage`. Not installed, and the toolkit has no xdg toplevel. Rejected.

## 5. Parts

### 5.1 `celestina-rs/crates/celestina-greetd` (pure domain, no Wayland, no IO of its own)

- `ipc`: greetd's protocol. A frame is a native-endian `u32` length and that many bytes of JSON.
  Requests: `create_session {username}`, `post_auth_message_response {response}`,
  `start_session {cmd, env}`, `cancel_session`. Responses: `success`, `error {error_type,
  description}` (`auth_error` or `error`), `auth_message {auth_message_type, auth_message}`
  (`visible`, `secret`, `info`, `error`). A response frame over 64 KiB is refused before any
  allocation for it; an unknown `type` is a typed error, never a panic. `serde` and `serde_json`
  (both already in the workspace) decode responses and encode every request except one:
  `encode_secret_response(secret: &[u8], out: &mut Vec<u8>)` writes the
  `post_auth_message_response` frame by hand (JSON string escaping included) into a buffer the caller
  reserved and wipes, so the password is never copied into a `serde_json::Value` or a growing
  allocation.
- `machine`: the login state machine, pure: `handle(Input, now) -> Vec<Action>` and
  `scene(now) -> Scene`, the lock's pattern. States: `Idle`, `Submitting`, `Waiting {until}`,
  `Starting`, `Done`, `Fatal`. It never holds the password; `Action::SendSecret` tells the IO side to
  send what the field holds.
- `users`: human accounts from the text of `/etc/passwd`, `/etc/login.defs` and `/etc/shells`: uid in
  `UID_MIN..=UID_MAX`, a login shell listed in `/etc/shells`, never `nologin`/`false`. Display name is
  the first GECOS field, else the account name. Inputs are bounded (1 MiB, 256 accounts).
- `sessions`: `*.desktop` files of `/usr/share/wayland-sessions`: `Name`, `Exec`, `DesktopNames`,
  skipping `Hidden`/`NoDisplay`. `Exec` is split by the desktop-entry quoting rules into `argv`; an
  entry with a field code (`%f` and the like) or an unparsable `Exec` is skipped. The session's
  environment is `XDG_SESSION_TYPE=wayland`, `XDG_SESSION_DESKTOP` and `XDG_CURRENT_DESKTOP` from
  `DesktopNames`.
- Pacing reuses `celestina_lock_proto::backoff` unchanged (2, 4, 8, 16, 30 s after each counted
  refusal; 2 s without counting when the check itself failed).

### 5.2 `celestina/crates/celestina-greeter` (the binary)

- Wayland: `celestina_wayland::run` (profile `gl`). One layer surface per output, namespace
  `celestina-greeter`, layer `Overlay`, anchored to fill. The card sits on the **primary** output: the
  one with the most pixels (DP-1 today), ties broken by connector name. Only that surface asks for
  exclusive keyboard. The other outputs draw the backdrop, the scrim and the clock.
- Paint: `celestina-paint` and `celestina-ui`. The backdrop is painted by the greeter itself (§5.4),
  so the card is a tinted panel over it and needs no compositor blur.
- Password: `celestina_ui::Secret` and `SecretField`, unchanged. On submit the bytes go through
  `Secret::write_line_to` into a `Zeroizing` buffer, the frame is built by `encode_secret_response`,
  written to the socket and wiped. `celestina-ui/src/secret.rs` is not modified.
- IO: one worker thread owns the `UnixStream` to `$GREETD_SOCK`; it talks to the UI thread through the
  runtime's `Sender`. Reads have a 30 s deadline.
- Power: `org.freedesktop.login1.Manager` over `zbus` (blocking, system bus), on a worker:
  `CanSuspend`/`CanReboot`/`CanPowerOff` once at start (a button whose answer is not `yes` is not
  drawn), then `Suspend`/`Reboot`/`PowerOff` with `interactive = false`. This is the same recipe as
  `celestina/src/energy/logind.rs`, which lives in the product and carries the shell's lock proof for
  suspend; the greeter has no session to lock, so the two differ and the small call is written again
  rather than extracted (recorded here as the comparison the reuse rule asks for).
- Copy: Spanish, in `crates/celestina-greeter/src/copy.rs` under `language-contract: product-copy`,
  as the lock keeps its own. `celestina/src/copy.rs` is not touched.
- Clock: the lock gets its UTC offset from the shell, and the shell from `date +%z`. The greeter has
  no shell beside it, so it runs `/usr/bin/date +%z` itself at start and once an hour (daylight
  saving): the crate's single `Command::new` site, fixed absolute path and fixed arguments, pinned by
  the source guard. If it fails the clock is not drawn. `celestina-lock` is not a dependency (it would
  pull the CPU painter).
- Assets: `celestina-paint` finds fonts and icons in `<bin>/../share/celestina/{fonts,icons}`. The
  install copies `InterVariable.ttf` and the six icons the screen uses to
  `/usr/local/share/celestina/`; without them the greeter cannot start.

### 5.3 The login flow and its rules

1. At start: read users and sessions, select the remembered user. The last user is kept in
   `/var/lib/celestina-greeter/last-user` (the directory is `greeter:greeter 0755`, the file `0644`
   under a umask the greeter sets itself), written atomically, read bounded. Its content only selects
   an entry of the parsed account list: a name that is not in the list, or a missing or bad file,
   selects the first account. The `username` sent to greetd always comes from that list.
2. **Nothing reaches greetd until the user submits a non-empty password.** Only then:
   `create_session` → on `auth_message secret`, `post_auth_message_response`. This is the polkit
   agent's lazy rule (CEL-2-I-CANCEL): a screen left alone, a cleared field or Escape never start a PAM
   conversation.
   `create_session` may answer `success` at once (an account without a password): the machine goes
   straight to step 4.
3. `auth_message info`/`error`: shown as a line, answered with `post_auth_message_response` whose
   `response` is omitted (null), not an empty string. A second `secret`
   prompt, or a `visible` prompt: `cancel_session` and the message that the login asks for more than
   a password.
4. `success` → `start_session {cmd, env}` → `success` → write `last-user`, show "Entrando…", exit 0.
5. `error auth_error` → `cancel_session` (its own answer may be an `error`; that is tolerated), the field is cleared, `"Contraseña incorrecta"`, the wait
   from the backoff, and from the second counted refusal the faillock hint. While waiting the field
   refuses input and shows the countdown.
6. `error error`, a broken socket or a deadline: `cancel_session` when possible,
   `"No se ha podido comprobar la contraseña"`, a 2 s wait, not counted.
7. `$GREETD_SOCK` unset or unconnectable at start: `Fatal`. The screen says the greeter was not
   started by greetd; power buttons still work; no field is drawn.

### 5.4 Backdrop (the assembly, `CEL-I-021`)

The shell already builds, for the lock, a blurred thumbnail of each output's wallpaper and a frozen
codec for it (`celestina_lock_proto::bundle`, format version 1). `CEL-I-021` makes the shell also write
a bundle with the same thumbnails, atomically, to `/var/lib/celestina-greeter/backdrop/backdrop.clkb`
whenever the wallpaper changes and at start, **if that directory exists and is writable**; otherwise it
does nothing and logs once. The file's bundle is built with `prior_failures = 0` (the lock's count is
not published to the `greeter` group) and is written with `atomic_file::replace`, not
`replace_private`, so the group can read it. The greeter reads the file with `atomic_file::read_bounded`, decodes it with the existing
`decode` (called with `FileMeta { size, seals_ok: true }`, since a regular file carries no seals; it
never fails and degrades to nothing), uploads each block as a texture and draws it
"cover" with the lock's 60 % scrim. No file, or no block for an output: the token gradient
(`gradientStart`/`Mid`/`End`) under the same scrim. The `backdrop/` subdirectory is created by the author's install
commands (owner the author, group `greeter`, mode `0750`); the greeter cannot write there and the
shell cannot write `last-user`; with several human accounts the last shell
to write wins, which is recorded as a known limit.

`CEL-I-020` ships the reading side and the gradient; it is complete without `CEL-I-021`.

### 5.5 The compositor profile and the wrapper

- `celestina/contrib/greetd/celestina-greeter.kdl`: an empty `binds` block (niri's default binds are
  then gone; VT switching is built into niri and stays, which the way back needs), no hotkey overlay,
  `xwayland-satellite { off }`, animations off, `background-color "#050608"`, an empty `xkb` block
  (niri then takes the system keymap, as the author's session does), and
  `spawn-at-startup "/bin/sh" "-c" "/usr/local/bin/celestina-greeter; /usr/bin/niri msg action quit --skip-confirmation"`
  (absolute paths: greetd's `PATH` is not promised), and `numlock` in its `input { keyboard { } }`
  block (amended 2026-12-05 after `CEL-I-041`: the greeter's field types the keypad digits). When
  the greeter exits for any reason niri quits, greetd sees its child end and either starts the session
  (after a successful `start_session`) or starts the greeter again. Checked: `niri validate` accepts
  the profile.
- The profile needs the author's `output` blocks (mode, scale, position). The install instructions
  copy them from `~/.config/niri/config.kdl` with a one-line `awk`; the repository does not hold his
  monitor layout. Amended 2026-12-05 after `CEL-I-041`: the same `awk` adds `focus-at-startup;` to
  the block with the most mode pixels (ties to the name that sorts first, the greeter's own rule for
  its card), unless a block already says it. niri gives an `Exclusive` layer surface the keyboard
  only on the focused output and otherwise focuses the first output in sorted order at start, so
  without it the card could wait for a click.
- **The profile must not fail open.** A niri whose config does not parse starts with its default
  config, which binds keys that spawn a terminal: a shell as `greeter` at the login screen. So greetd
  does not start niri directly. It starts `celestina/contrib/greetd/celestina-greeter-session`, a
  POSIX script that runs `niri validate -c` on the profile and only then `exec`s niri; when validation
  fails it `exec`s `agreety --cmd niri-session` (greetd's own text login), which fails closed. A script
  test covers both branches with a stub `niri`.
- `celestina/contrib/greetd/config.toml.example`: the three lines greetd needs.

### 5.6 The screen (variant B; logical px, values from `tokens.toml`)

- Backdrop + scrim black 60 %.
- Clock at the top centre of every output: 34 px (`display`), date 17 px, `text`.
- Card, centred, 424 wide, padding 32, radius 20 (`lg`), fill `surface`, hairline `dividerStrong`,
  the token shadow: avatar 88 (initial on `accentSoft`), name 20/600, password field 360x52 pill with
  the round 38 px accent button at its end (dimmed until there is text), status lines under it.
- Power row, centred, 72 px from the bottom: three labelled capsules 38 high, `controlFill`:
  Suspender, Reiniciar, Apagar. A press on Reiniciar or Apagar arms it (danger fill, "Pulsa otra vez
  para apagar") for 5 s; a second press acts; anything else disarms.
- User selector (only with two or more accounts): the other accounts as capsules under the field; a
  press swaps the card's user and clears the field. Session selector (only with two or more
  sessions): a capsule in the power row naming the session; a press cycles.
- Keyboard: typing always goes to the field; Enter submits; Escape clears the field and disarms; Tab
  and Shift+Tab walk field → enter button → selectors → power capsules with the 2 px `focusRing`;
  Space or Enter activates the focused control. Caps Lock shows its line.
- States: empty, typing (one dot per character up to twenty since CEL-I-040; twelve fixed dots before, §11), checking (spinner, field refuses input),
  refused (field shakes once, 350 ms, the motion ladder's `slow`), waiting (countdown), entering (card
  fades), fatal. Reduced motion (`CELESTINA_REDUCED_MOTION`, as the shell reads it) drops the shake
  and the fade.
- After 60 s without input the screen fades to black (panel care); any key or pointer motion brings it
  back. The builder may reuse the lock's 30 s constant instead if the two should match.
- Limit of the preview: the HTML approximates the blur; the real backdrop is the lock's thumbnail
  upscaled.

## 6. Security rules (each has a test or a source guard)

1. No password in `argv`, env, logs or `Debug`: `Secret` has no `Debug`/`Display`; a source guard
   (the lock's `guards.rs` pattern) forbids formatting the secret, `unsafe`, `unwrap`/`expect`/`panic`
   in production code, `Command::new`, and any socket but the one to `$GREETD_SOCK` and the system bus.
2. Every buffer that held the password is `Zeroizing` and reserved once (no reallocation that leaves a
   copy behind); a test checks `encode_secret_response` does not grow its buffer.
3. The process sets itself non-dumpable and its core limit to zero at start (the verifier's
   `hardening.rs` recipe through `rustix`).
4. Lazy conversation (§5.3.2) and no automatic retry: one submit is one `create_session`. A test with
   the fake greetd counts the requests of an idle, a cleared and an escaped screen: zero.
5. greetd's text (`description`, `auth_message`) is hostile: bounded to 512 characters, control
   characters dropped, shown as plain text.
6. The session `argv` comes only from a root-owned session file; a test refuses a file that is not
   owned by root or is writable by others.
7. `last-user` and `backdrop.clkb` are read bounded and treated as hostile.
8. The greeter refuses to start with effective uid 0.
9. The field is wiped when the screen fades, when the surface loses keyboard focus and when the
   primary output goes away.
10. No test hook exists in the shipped binary: the fake greetd and the fake logind are example
    binaries, the test password lives in the rehearsal script, and `verify-production.sh` checks the
    artifact for their symbols as it does for the lock's probe.
11. The login screen's safety does not rest on the compositor profile parsing (§5.5).
12. `tests/closure.rs`: the dependency closure is pinned by an allow list, as for the lock; `libpam`
   and `image` are forbidden.

## 7. Verification

In the session (the fast lane, kept complete where it proves security):

- `celestina-rs`: fmt, clippy `-D warnings`, the tests of `celestina-greetd` (codec round trips,
  oversized and truncated frames, the machine's every transition, users/sessions parsing with hostile
  fixtures).
- `celestina`: fmt, clippy `--workspace --all-targets -D warnings`, the tests of `celestina-greeter`:
  the source guards, the closure, and the flow tests against an in-process fake greetd (a
  `UnixListener` in a temp dir that scripts each answer and records requests with the response field
  replaced by its length).
- One rehearsal, `celestina/scripts/greeter-rehearsal.sh`: a nested niri through
  `dev-session.sh --own-bus` with the kiosk profile, `GREETD_SOCK` pointing at the fake greetd example
  binary, a fake logind on the private bus, keys typed with `wtype`, `grim` shots of the states
  compared by eye with the preview. It holds the nest lock, never runs beside a smoke, and stops
  processes by recorded pid. The fake accepts one fixed test password defined in the script.
- No PAM is called anywhere in the tests, so nothing can count in faillock.

At landing: the ordinary build, verification and the single full smoke. `verify-production.sh` gains
the greeter's artifact check. The greeter is not part of the shell's smoke phases.

Author lane (`VALIDATION.md`, new rows, they do not block): `VAL-CEL-I-020-LIVE` (real greetd on VT 1:
login, wrong password once, the three power actions, all three monitors), `-KEYMAP` (the layout at the
greeter is the session's), `-ROLLBACK` (the Noctalia line restores the old greeter).

Not provable by an agent: niri as a DRM compositor under the `greeter` user, logind's polkit answer
for that user, and PAM itself.

## 8. Installation and the way back (the author runs these; the unit writes them into
`celestina/README.md`)

1. `sudo install`: `celestina-greeter` and `celestina-greeter-session` to `/usr/local/bin`, the font
   and icons to `/usr/local/share/celestina/`, the profile to `/etc/greetd/celestina-greeter.kdl`
   with his output blocks, then `niri validate -c` on it; create `/var/lib/celestina-greeter`
   (`greeter:greeter 0755`) and `/var/lib/celestina-greeter/backdrop` (`toni:greeter 0750`).
2. First try without touching greetd's default: from a spare VT,
   `sudo -u greeter` cannot own a seat, so the dry run is the rehearsal script; the live try is the
   switch itself, with step 4 ready.
3. Switch: in `/etc/greetd/config.toml` set
   `command = "/usr/local/bin/celestina-greeter-session"`, keeping the Noctalia line commented
   beside it; `sudo systemctl restart greetd` from a TTY (it ends the graphical session).
4. Way back: from any TTY (Ctrl+Alt+F2 works because greetd only owns VT 1), restore the Noctalia
   line and restart greetd. `noctalia-greeter-git` stays installed until the author removes it.

Since 2026-12-20 (`CEL-I-069`) the way back is greetd's own text login,
`command = "/usr/bin/agreety --cmd niri-session"`: the author removed Noctalia and its greeter that
day. Where this design says "the Noctalia line" or "restores Noctalia", read that command; the text
above stays as written on 2026-12-01.

`deploy-production.sh` keeps installing under the author's prefix; it does not write to `/usr/local`
or `/etc`. The exact commands, with real paths, are produced by the unit and checked by a script test
that only prints them.

## 9. Failure modes

| Failure | What happens |
|---|---|
| The greeter crashes or exits non-zero | niri quits, greetd restarts the greeter. |
| The greeter cannot draw (no GPU, no fonts) | Same loop; the author logs in on a TTY and restores Noctalia. The README says so first. |
| greetd socket missing | `Fatal` screen with power buttons. |
| Backdrop file missing or bad | Gradient. |
| logind refuses | The line "No se ha podido apagar/reiniciar/suspender"; nothing else changes. |
| The profile does not parse | The wrapper starts `agreety` instead (text login). |
| Fonts or icons missing | Restart loop; TTY and the Noctalia line. The install step checks they are there. |
| Wrong keymap | Out of the unit's control (niri reads the system keymap); the `-KEYMAP` row checks it, and the README says to stop after one refusal and use a TTY. |

## 10. Units

- A registration unit first, `suite-maintenance:` (the precedent is `3f37f329` for
  `celestina-lock-proto`): adds `celestina-rs/crates/celestina-greetd/` to the `celestina` project's
  `source_roots`, `commit_roots` and `production_inputs` in `docs/projects.toml`, the greeter to
  `artifact_paths`, the workspace member in `celestina-rs/Cargo.toml` and an empty crate skeleton. It
  touches the rules (`docs/projects.toml`), so it needs the author's own go-ahead to land.
- `CEL-I-020`, kind `milestone`, prefix `celestina:` — both crates, the profile and wrapper, the
  rehearsal, the README section, the production scripts.
- `CEL-I-021`, kind `milestone`, short — the shell writes `backdrop.clkb`. Queued for assembly.
- `CEL-TRACKS-DOCS-26` for this design and the plan.

## 11. Calls made by the designer, for the author to correct

- Labelled power capsules and the second press to power off or reboot (no tooltips exist).
- Card on the largest output only; the others show clock and backdrop.
- No avatar pictures yet; initial on an accent disc.
- 60 s fade to black.
- The greeter binary lives in `/usr/local/bin`, installed by hand, because the suite's prefix is
  inside a home the `greeter` user cannot enter.
- `niri msg … quit` in the profile instead of IPC code in the greeter.
- One `date +%z` spawn for the clock, as the shell does.
- `agreety` as the fallback when the profile is broken.
- Reduced motion comes only from `CELESTINA_REDUCED_MOTION` (the `greeter` user has no settings
  file); the author's own preference does not reach the login screen.

**The dots (decided by the author, 2026-12-01): fixed.** While the field has content it draws twelve
fixed dots, as the polkit prompt does (`FIELD_DOTS`), whatever the password's length;
`celestina-ui/src/secret.rs` is not changed. The preview was updated to match.
*Amended 2026-12-03 (CEL-I-040):* the author found the fixed dots confusing and chose one dot per
typed character, up to twenty, as the session lock draws; the dot gap is 4 px so twenty dots clear
the enter button.
