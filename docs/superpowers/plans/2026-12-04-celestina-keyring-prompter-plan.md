# CEL-I-047 · The keyring prompt — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use
> `- [ ]`. Read the root `AGENTS.md`, `celestina/AGENTS.md`, `docs/standards/verification.md`, the
> spec's CEL-I-047 section and "Constraints", and the polkit design
> (`docs/superpowers/specs/2026-10-17-celestina-polkit-agent-design.md`, sections 5 and 6) first.
> **Large unit, security path: its own session, up to three review rounds with another model.**
> No per-chunk reviewer: the session reads each diff; the final review is the gate.

**Goal:** when `gnome-keyring-daemon` needs a password or a confirmation, the shell asks with its
own card (the polkit card's look) instead of `gcr-prompter`, and hands the password back through
gcr's secret exchange; with the shell gone, D-Bus starts `gcr-prompter` as today.

**Architecture:** the pure crate gets `celestina_shell::keyring`: the `sx-aes-1` secret exchange
(Diffie–Hellman on the 1536-bit IKE group, HKDF-SHA256, AES-128-CBC) and the prompter protocol as a
bus-free state machine. The shell gets a session-bus worker (`src/providers/keyring/`) that owns
`org.gnome.keyring.SystemPrompter`, reads its connection by header as the polkit agent does
(`src/providers/polkit/agent.rs:1-32`), obeys only the owner of `org.gnome.keyring`, and seals the
password on its own thread. The loop gets `src/keyring/` (state and card view): a dimmed overlay on
every output, a card with exclusive keyboard, the keyboard proof and guard window of
`PromptClock`, the secret moved and never copied, nothing shown while the session is locked.

**Tech stack:** Rust; zbus 5 blocking API (no object server); `celestina-ui` `Secret`/`SecretField`;
`celestina-paint`; RustCrypto `aes` 0.9.3, `cbc` 0.2.1, `hkdf` 0.13.0, `sha2` 0.11.0,
`crypto-bigint` 0.7.11, `base64` 0.22.1, `getrandom` 0.4.3, `zeroize` 1.9.

**Spec:** `docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md`, section "CEL-I-047 —
the keyring prompt" (approved by the author on 2026-12-04). **Approved preview:**
`/home/toni/CODIGO/previews/2026-12-04-tercera-ola/template.html` section 2 (`keyCard`,
template.html:461-481; CSS `.dim` 132, `.card` 133-137, `.pr` 141, `.fail` 142, `.wn` 143, `.btns`
144, `.field` 147-150, `.chk` 152-156, `.btn` 119-123), published privately as
https://claude.ai/artifact/EJvocnJtAKDQt8CwA4urBc. **Protocol source:** gcr 3.41.2
(`https://download.gnome.org/sources/gcr/3.41/gcr-3.41.2.tar.xz`, sha256
`bad10f3c553a0e1854649ab59c5b2434da22ca1a54ae6138f1f53961567e1ab7`, the host's `gcr` 3.41.2 and
the version `gnome-keyring-daemon` 51.1 links, `libgcr-base-3.so.1`) and gnome-keyring 51.1
(`gnome-keyring-51.1.tar.xz`, sha256
`dfe7adc5876ef0670e7eba2907799bdbb8875ce58bb4208e1a52169bd16a47ca`). Every `file:line` below in
`gcr/`, `egg/`, `ui/` is gcr's; `daemon/` and `pkcs11/` are gnome-keyring's.

## Global Constraints

- Size: **large**, security path (`docs/standards/verification.md`, "Sensitive paths": it touches
  `crates/celestina-ui/src/secret.rs`, `src/polkit/`, `celestina/scripts/`, `celestina/tests/`).
  Landing tier: **critical** (full smoke). Kind `milestone` (MINOR bump by the landing). Review:
  up to **three** rounds with another model.
- Session: `scripts/worktree.sh open celestina CEL-I-047`; declare the ledger row in
  `celestina/docs/plans/active/2026-11-25-cel-tracks.md` first (status `in progress`); commit on
  the unit branch with `celestina-maintenance:` subjects; the landing applies the real kind; land
  with `python3 scripts/land-unit.py unit/celestina/CEL-I-047 --kind milestone` from the canonical
  checkout **only on the author's word in chat**; never two landings or smokes at once (`pgrep -af
  'land-unit.py unit'`), `timeout -k 60 2700` around a smoke.
- Fast checks: `python3 scripts/session-checks.py celestina` from the session worktree's root (fmt,
  clippy `--workspace --all-targets --locked -D warnings`, tests). Plus `bash
  scripts/check-architecture-contract.sh`. Narrow runs: `cd celestina && cargo test --locked -p
  celestina-shell keyring::`, `cargo test --locked -p celestina keyring`.
- Test safety: never run `celestina` or `celestina-lock` against the live session; never touch the
  real keyring (`~/.local/share/keyrings`), the real session bus's `org.gnome.keyring*` names, or
  `/etc`. Bus tests use `crate::tray::test_bus::PrivateBus` (no service directory, so nothing is
  activated). The end-to-end test runs its own `gnome-keyring-daemon` with `env_clear`, a temporary
  `HOME`, `XDG_DATA_HOME`, `XDG_RUNTIME_DIR` and `--control-directory` (recipe checked read-only on
  2026-12-04: the daemon owned `org.gnome.keyring` on the private bus as `:1.0`, and the real
  `login.keyring` was untouched).
- Copy: Spanish only in `src/copy.rs`; repository text English; the card's own words below; dark
  scheme only; no tooltips.
- Dependencies (`docs/standards/rust-cpp-qt-qml.md:80`, "every dependency has a local
  justification"): each new line in a `Cargo.toml` carries its comment. All are MIT/Apache-2.0.
  `aes` 0.9.3, `cbc` 0.2.1, `sha2` 0.11.0 are already in `calcita/Cargo.lock` and
  `celestina-rs/Cargo.lock`; `getrandom` 0.4.3 and `zeroize` 1.9.0 are in `celestina/Cargo.lock`;
  `base64` 0.22.1 is in `siderita/Cargo.lock` and `celestina-rs/Cargo.lock`; new to the monorepo:
  `crypto-bigint` 0.7.11 (MSRV 1.87, deps `cpubits`, `ctutils`, `num-traits`; features `zeroize`
  only), `hkdf` 0.13.0 and `hmac` 0.13.0. The toolchain is 1.97.1; `aes` 0.9.3 needs 1.89. Both
  lockfiles change (`celestina-shell` is a member of `celestina-rs` and a path dependency of
  `celestina`): commit both.
- `unsafe` stays forbidden; no production `unwrap`/`expect`/`panic!`; bus input is hostile and
  bounded.
- Fallback: with the duty off or the shell gone, the shell holds no name and D-Bus activation
  starts `/usr/lib/gcr-prompter` (`org.gnome.keyring.SystemPrompter.service`).

## The protocol, fixed from gcr 3.41.2

**Names** (`gcr/gcr-dbus-constants.h:29-55`): bus name `org.gnome.keyring.SystemPrompter`; prompter
object `/org/gnome/keyring/Prompter`; interface `org.gnome.keyring.internal.Prompter`; methods
`BeginPrompting`, `PerformPrompt`, `StopPrompting`; callback interface
`org.gnome.keyring.internal.Prompter.Callback` with `PromptReady`, `PromptDone`; prompt types
`password`, `confirm`; replies `""` (none), `yes`, `no`. The client's callback objects are
`/org/gnome/keyring/Prompt/p<N>` (`gcr/gcr-system-prompt.c:406-411`).

**Signatures** (`gcr/org.gnome.keyring.Prompter.xml:25-83`): `BeginPrompting(o callback)`,
`PerformPrompt(o callback, s type, a{sv} properties, s exchange)`, `StopPrompting(o callback)`,
all returning `()`; on the client: `PromptReady(s reply, a{sv} properties, s exchange)`,
`PromptDone()`.

**The prompter's rules** (`gcr/gcr-system-prompter.c`), which the shell keeps:

- A prompt session is keyed by (sender unique name, callback path) (765-766).
  `BeginPrompting` twice for the same key → `org.freedesktop.DBus.Error.Failed` "Already begun
  prompting for this prompt callback" (772-778); otherwise reply `()` at once, watch the sender's
  name, queue the session (780-792).
- Single mode: one active session at a time; the next waits until the active one stops (668-670;
  `ui/gcr-prompter-tool.c:222-223` builds the prompter `GCR_SYSTEM_PROMPTER_SINGLE`).
- Activating a session sends `PromptReady("", {}, begin())` to its callback (662-686, 620-660:
  `begin()` while nothing was received yet, 633-638). Outgoing calls use `NoAutoStart` (541, 560,
  653).
- `PerformPrompt` for a session that is not active → `Failed` "Not begun prompting for this prompt
  callback"; while one is already being answered → `Failed` "Already performing a prompt for this
  prompt callback" (888-900). Then, in this order: merge the properties (909), feed the exchange
  string (a bad one → `org.freedesktop.DBus.Error.InvalidArgs` "Invalid secret exchange received",
  913-919), dispatch the type (`confirm`, `password`, else `InvalidArgs` "Invalid type argument",
  923-943), reply `()` (945).
- A password answer → `PromptReady("yes", changed, send(secret))`; a cancel → `"no"` (818-823). A
  confirm → `"yes"` or `"no"` with `send(NULL)` (850-863). An empty password is a `yes` with an
  empty secret.
- `StopPrompting` → close the prompt, call `PromptDone()`, reply `()`, activate the next
  (948-966, 477-573). Closing the prompt window does the same (`on_prompt_close`, 148-154).
- The caller's name vanishing → drop its sessions **without** `PromptDone` (732-753). A
  `PromptReady` that returns an error → drop that session without `PromptDone` and activate the
  next (598-611).
- The properties sent back in `PromptReady` are the ones the prompt changed (`prompt_build_properties`,
  424-475): types only `s`, `i`, `b`.

**Properties** (`gcr/gcr-prompt.c:105-231`): `title` s, `message` s, `description` s, `warning` s,
`password-new` b, `password-strength` i (read-only, the prompter's answer: 0 empty, 1 otherwise,
as `ui/gcr-prompt-dialog.c:748-754`), `choice-label` s (non-empty → show a checkbox),
`choice-chosen` b, `caller-window` s (ignored: an X11 id or an xdg-foreign handle), `continue-label`
s (default `_("Continue")`), `cancel-label` s (default `_("Cancel")`). The client sends only the
properties changed since its last `PerformPrompt` (`gcr/gcr-system-prompt.c:1203-1211` and the
dirty table at 200-290); the construct-time defaults are dirty on the first call
(`gcr/gcr-system-prompt.c:573-581` overrides the interface's `G_PARAM_CONSTRUCT` properties), so the
first `PerformPrompt` normally carries `continue-label` and `cancel-label` in gcr's locale. A `NULL`
string travels as `""` (`gcr/gcr-system-prompt.c:227`): empty means absent. The state persists
across the `PerformPrompt`s of one session.

**What the daemon sends** (gnome-keyring 51.1): unlock of the login keyring
(`pkcs11/wrap-layer/gkm-wrap-prompt.c:529-539`), of another keyring with the choice label
(553-564), a wrong password as `warning` "The unlock password was incorrect" (684); a new keyring
with `password-new` (`daemon/dbus/gkd-secret-create.c:84-86`), then, for an empty one, a `confirm`
"Store passwords unencrypted?" (94-96); a password change (`daemon/dbus/gkd-secret-change.c:90-152`,
warning "The original password was incorrect" at 152). Prompts open with `timeout-seconds -1`
(`gkm-wrap-prompt.c:911`): the daemon waits for `PromptReady` without a limit. The daemon's prompts
use its one shared session connection (`daemon/dbus/gkd-dbus.c:70`, `g_bus_get_sync`), the one that
owns `org.gnome.keyring` (`gkd-dbus.c:42`), so their sender is that name's owner. In the author's
locale (`es_US.UTF-8`) the daemon's title, message, description, `Unlock` and `Continue` are
translated, but its choice label ("Automatically unlock this keyring whenever I’m logged in") has
no Spanish translation in `gnome-keyring.mo`: the card shows the shell's own label for the choice.

**`sx-aes-1`** (`gcr/gcr-secret-exchange.h:35`, `gcr/gcr-secret-exchange.c:62-70, 565-570`):

- Text: a GLib key file with one group `[sx-aes-1]`; `begin()` writes `public=<base64>` only
  (258-297); `send()` always writes `public`, and with a secret also `secret=<base64>` then
  `iv=<base64>` (512-555, 470-494). The output starts `[sx-aes-1]\n` and each line ends `\n`
  (`g_strchug`, 285, 544). Base64 is standard with padding (`g_base64_encode`, 93-102).
- `receive()` parses, makes the key pair if none (415-420), derives the key **once** per object
  (424-427), and decrypts only when a `secret` key is present (429-430).
- Group: `ietf-ike-grp-modp-1536` (`egg/egg-dh.c:55-64, 181-185`), RFC 3526's 1536-bit MODP prime,
  generator 2. Private key: random, `bits = 1536`, then the bit 1535 cleared, so `0 < x < 2^1535`
  (`egg/egg-dh.c:262-305`). Public key `2^x mod p`.
- Integers on the wire are unsigned big-endian with **no leading zero bytes**
  (`GCRYMPI_FMT_USG`, `gcr/gcr-secret-exchange.c:580-598`). The shared secret `y^x mod p` is
  written the same way, so it is 191 bytes or shorter about once in 256 exchanges
  (`egg/egg-dh.c:307-351`, 328-333); the KDF input is that minimal encoding, not a 192-byte one
  (checked against the host's gcr, vector KAT-2 below).
- Key: HKDF-SHA256 with no salt (32 zero bytes, `egg/egg-hkdf.c:65-69`), empty info, 16 bytes out
  (`gcr/gcr-secret-exchange.c:660-696`).
- Cipher: AES-128-CBC, a random 16-byte IV per message (698-761, 728-731), PKCS#7 padding to 16
  bytes, which always adds 1 to 16 bytes (`egg/egg-padding.c:240-253`, used at 742-743).
  Decryption requires a 16-byte IV and a length that is a multiple of 16 (786-794). gcr does not
  check the peer's public value; the shell does (`2 <= y <= p - 2`).

## Known-answer vectors

Made on 2026-12-04 with the host's own gcr 3.41.2 through `gi.repository.Gcr` 3
(`Gcr.SecretExchange`, no bus involved) and cross-checked with Python's `cryptography` 51.0.1
(script in the appendix). The shell's side holds the fixed private key; gcr played the peer.

- **Private key** `x` (hex, big-endian):
  `154434197601b92ef9994f7c39e53d8562d31accc49bd2f54ab1dff20e709d5b6137d877b6ce1a59bf8bf3b53306192c89a2cc62b1de376cb12560a978868e55f2c6ad9aa44286a136bcda4123018d048f2737d989f75bd8c8a2ca118e1d5f9aa70925ddb5962b458d52cde0298319c72c61bdb237011145b1cc4d30b3962a6c45dfef711a707cdbb8075526275ec45244f38db593fbd069f1f9dc91799e394dc6b737f95e1dfefadac91f97986dcfe22da2dfbd871dee1a4cf6819b651a4124`
- **Our `begin()`**: `"[sx-aes-1]\npublic=BGJqnvkYWEuJt5ciLDLCN3Nvfmsv2xHs8H3m3FOQtvA1wb9XO0fIj/+gfrfJOwomZ6W5j8PEUt4wEMMeEyfqv6R9ZQOwIZhWUbiEDaX2bHC8lZEZuy+jVF1NwXxejaRKgRXhCR+3vzNW2xXaOFThcPvxq2N4UHL+U1ZwfcXtBEWy8wqvAXAu/fC3mu7yR0ZB2k6P/AuhxOA+nlVRoQSU8nXWaoJ8MUkUDvylDfjBSYHOj2T6hZEL7N3tH7kBJD5R\n"`
- **KAT-1** (gcr's `send` of the UTF-8 bytes `70 c3 a4 73 73 77 c3 b6 72 64`, 192-byte shared
  secret; key `134e83cd6a100fec85ee76b24d445e1d`):
  `"[sx-aes-1]\npublic=49QlXsgRfVHeHv0sNb4pcBqGO1FQdGE6Re4RfVyNcc6yh4rfp+8cQruZIpfr2nO9CGrkmpW6tp5RaFxTGARceeNB4A/YoMzYCUymdfluTOHLSxOyT+lI6iuMWqvFe1XpWeE1P+a7dT8MLQp5cWQjTvOAOwU4GKmhs9XpX6wURsv0Q5vLdoX9ohbyiE1YCsK4SfWULCazsbE5DPywGKlEmwsZzGx+bZ8BmbDbsfJ5Xz1/MsA5exB37+rCfakrn/WG\nsecret=v0jPWLssLkga+jccRceMRw==\niv=hZkj+19fBnogUwHdUgy9MQ==\n"`
- **KAT-2** (gcr's `send` of `pw`, 191-byte shared secret; key `f13f0ac7ebfe5253699ca0554a4277b5`;
  a 192-byte padded input would give `e30cb2cb50a30def56f8411be4844d16`, which does not open it):
  `"[sx-aes-1]\npublic=i97wpmgoF9guBnBTKR88EoBU3baL8OBcIsiW/6/HMpKUdGm//x8dNSiOcqZM9JgfkosEB5xt+eEg3AWEQaSWVlN+nkHfIKQyiDEWF1HH9yaL/xFUDYMBANQ6QvAPlgmGcl+hO5Hszh4jR9fWl1khktzhly7r1+rC8xTcdbYOpnXSQ9EzYUmNJCn5HWocGajKqImCjLkGcz3bE9SrZKuAm+Y+VhimKLe0Qqgpgh3LYMuxLFdNT/93ZNy24nQfVslT\nsecret=bssmDb7Oh3zr7M8706MJ7A==\niv=J1abkTuGTOMom5qe9B+S5A==\n"`
- **KAT-3** (our `seal` of `hunter2` after receiving KAT-1's public, IV `000102…0f`), which gcr's
  `receive` accepted: `"[sx-aes-1]\npublic=<our begin() public>\nsecret=9h66wrBfKh3ZWXTjGTzc1g==\niv=AAECAwQFBgcICQoLDA0ODw==\n"`.

## Decisions taken in this plan (for the author to check)

1. **Share the leaves, not polkit's state machine.** Reused as they are: `celestina_ui::{Secret,
   SecretField}`, `crate::polkit::dumpable::DumpableWindow::process()` (one process-wide counter,
   `src/polkit/dumpable.rs:110-127`, so the two prompts cannot restore the flag under each other),
   `celestina_shell::polkit::PromptClock` (keyboard proof 500 ms, guard 400 ms, loss grace 2 s,
   idle 120 s), `crate::polkit::{PromptHost, state::{Ctx, InputOutcome}}`,
   `crate::polkit::view::{CARD_W, LOCK_GLYPH, SECRET_DOT, dim}`, `display_text::sanitise_display`,
   `bus_signal::name_owner_change`. Not merged: `PolkitState` (1,084 lines, 1,914 lines of tests)
   is bound to one request, a PAM helper thread, attempts and a cool-down; the keyring has a
   session of several prompts driven by the daemon, two fields, a checkbox, a confirm type, and
   waits under a lock instead of ending. A generic secret card would mean refactoring polkit inside
   a security unit for about 150 lines of shared surface code. Revisit when the third prompt
   arrives (the spec's pending "unlock an encrypted disk with the keyring card").
2. **Polkit and keyring never hold the keyboard together.** `PromptHost` gains
   `fn prompt_elsewhere(&self) -> bool`; polkit's `pump` waits (as for `Promotion::Later`) while
   it is true, and the keyring shows nothing while polkit's card is up. Every
   `polkit_claims_keyboard()` gate in `app.rs` becomes `prompt_claims_keyboard()`.
3. **The checkbox label is the shell's** (`"Desbloquear automáticamente al iniciar sesión"`, the
   preview's): shown when the daemon sends a non-empty `choice-label`; the daemon's own label has
   no Spanish translation. **A password prompt's `warning` shows the shell's phrase**
   (`"Contraseña incorrecta. Escríbela de nuevo."`, the preview's); both daemon warnings on
   password prompts mean a wrong password (`gkm-wrap-prompt.c:684`, `gkd-secret-change.c:152`). A
   confirm prompt's warning shows the daemon's text. Title, message and description are the
   daemon's; button labels are the daemon's when it sends them (in practice `Desbloquear`,
   `Continuar`, `Cancelar` from its locale), else the shell's defaults.
4. **The card shows `message` and `description` both** (message in body text, description in
   secondary text), where the preview drew one line.
5. **Escape:** while asking → reply `no`; while checking (the answer is with the daemon) → stop the
   session (`PromptDone`), as closing gcr's dialog does.
6. **Locked session:** a card that is up when the lock is requested is taken down and its typed
   text wiped, with no reply; the session waits (the daemon waits without limit) and the card comes
   back after `Unlocked`. Lock state comes from the lock child's status lines
   (`StatusLine::Requested`/`Locked` → locked, `Unlocked` → open), fail-closed from `Requested`.
7. **A prompt that cannot take the keyboard** (proof, loss grace, idle, unmapped) is answered `no`
   and written to the journal at `warn`; no notice (a notice would be new copy not in the preview).
8. **Duty `keyring`** in `shell.json`, failing closed like `polkit` (a value that is not `"on"` or
   `"off"` reads as off), **default off** until VAL-CEL-I-047 passes, as `lock` and `polkit` were
   until CEL-2-M-LOCK-POLKIT; the author writes `"keyring": "on"` to try it.
9. **Only the owner of `org.gnome.keyring` is obeyed.** Other callers of the prompter interface get
   `org.freedesktop.DBus.Error.AccessDenied` at once (a fast failure, not a hang); other members
   are dropped unanswered (polkit N-13). Name: `RequestName` with no flags (queued, never
   replaceable): while a running `gcr-prompter` holds it, the shell waits in the queue and takes it
   when `gcr-prompter` exits (it quits after 10 s idle, `ui/gcr-prompter-tool.c:36`).
10. **Sensitive paths grow**: `celestina/src/keyring/`, `celestina/src/providers/keyring/`,
    `celestina-rs/crates/celestina-shell/src/keyring.rs`, `celestina-rs/crates/celestina-shell/src/keyring/`,
    `celestina/tests/keyring_*.rs` join `docs/standards/verification.md` "Sensitive paths" and
    `scripts/landing-tiers.toml` `sensitive` (a rule change: the author's approval of this plan
    covers it).
11. **Checkbox geometry:** box `checkboxIndicatorSize` 18 from the tokens, radius `radius.xs` 3
    (the preview approximated 5), gap `spacing.sm` 8 (the preview had 10), check glyph `check` 14.

## Questions only the author can answer

- **Q1 — other callers (GPG).** `/usr/bin/pinentry` picks `pinentry-gnome3` on this host, which
  asks through the same `org.gnome.keyring.SystemPrompter`. With decision 9 a GPG passphrase prompt
  fails while the duty is on (no gcr fallback: the shell holds the name). Keep the spec's rule
  (refuse), or also serve `pinentry-gnome3`, identified by its executable? This plan refuses.
- **Q2 — duty default** off (decision 8) or on?
- **Q3 — the confirm card** ("Store passwords unencrypted?", after an empty new password) was not
  in the preview: it is the approved card without fields (header, message, description, choice if
  any, buttons). Accept, or preview it first?

## Review Focus

1. **The secret on the wrong path:** the password must leave the loop only by move (`Reply` into
   the worker's command channel), never in `crate::message::Message`, never in a log, and be wiped
   after sealing. Tests: chunk 3 `the_sealing_buffer_is_wiped_after_the_call`, chunk 6
   `keyring_guards.rs` (`no_secret_in_message_bus_or_command`, `no_format_of_the_secret`).
2. **A caller that is not the daemon** (pinentry, a hostile client, the daemon restarted under a
   new unique name, a forged `NameOwnerChanged`): refused before the body is read, and a new owner
   drops the old owner's sessions. Tests: chunk 2 `a_caller_that_is_not_the_owner_is_refused`,
   `a_new_owner_drops_the_old_owners_sessions`; chunk 3 `a_forged_owner_change_is_ignored`.
3. **Interop with the real daemon:** a wrong DH encoding fails one exchange in 256. Tests: chunk 1
   KAT-1/2/3; chunk 3 `gnome_keyring_daemon_creates_and_unlocks_through_the_shell`.
4. **The lock and the other prompt:** a keyring prompt arriving while locked or while polkit's card
   is up waits, and returns afterwards. Tests: chunk 5 `nothing_is_shown_while_locked`,
   `a_card_up_at_lock_is_taken_down_wiped_and_shown_again_after`,
   `waits_while_polkit_holds_the_keyboard`; polkit `a_waiting_request_is_not_shown_while_another_prompt_holds_the_keyboard`.
5. **The daemon gone mid-prompt** (crash, logout): the card disappears and the typed text is wiped,
   no call goes out. Tests: chunk 2 `a_vanished_caller_ends_without_done`; chunk 3
   `the_card_goes_when_the_daemon_quits`.

## Chunks, order and models

An estimate by heuristic, not a measurement.

| Chunk | Depends on | Model | Reasoning | Why |
|---|---|---|---|---|
| CEL-I-047.1 · `sx-aes-1` exchange (pure) and its dependencies | — | most capable (Opus) | high | cryptography and interop |
| CEL-I-047.2 · prompter protocol state machine (pure) | .1 | most capable (Opus) | high | access policy, protocol order |
| CEL-I-047.3 · session-bus worker and the real-daemon test | .2 | most capable (Opus) | high | threads, D-Bus, sealing the secret |
| CEL-I-047.4 · toolkit leaves (`Secret`, `Role::Warning`, checkbox metrics) | — | intermediate (Sonnet) | medium | small, guarded, exact |
| CEL-I-047.5 · loop state, card view and copy | .2, .4 | most capable (Opus) | high | keyboard proof, wipe and lock rules |
| CEL-I-047.6 · wiring, duty, smoke phase, guards, documents | .3, .5 | intermediate (Sonnet) | medium | follows polkit's wiring site by site |
| CEL-I-047.R · final review | all | different from the implementers (Fable; Sonnet if Fable is unavailable) | high | `/code-review`, up to three rounds |

.1 and .4 run in parallel; .3 and .5 run in parallel after .2 (disjoint files). Code-writing
subagents work in their own worktrees and never share a file. Before the review: `/simplify` on the
code in the session, `stop-slop` on the documents.

---

### Task 1 (CEL-I-047.1): the `sx-aes-1` exchange

**Files:**
- Create: `celestina-rs/crates/celestina-shell/src/keyring.rs` (module root: the protocol's names as
  constants) and `celestina-rs/crates/celestina-shell/src/keyring/exchange.rs`; register `pub mod
  keyring;` in `celestina-rs/crates/celestina-shell/src/lib.rs:84` (alphabetical).
- Modify: `celestina-rs/crates/celestina-shell/Cargo.toml` (deps with comments),
  `celestina/Cargo.lock`, `celestina-rs/Cargo.lock`.
- Test: in-module `#[cfg(test)] mod tests` of `exchange.rs`.

**Interfaces:**
- Produces (`celestina_shell::keyring`): `PROMPTER_NAME`, `KEYRING_NAME = "org.gnome.keyring"`,
  `PROMPTER_PATH`, `PROMPTER_INTERFACE`, `CALLBACK_INTERFACE`, `BEGIN`, `PERFORM`, `STOP`, `READY`,
  `DONE`, `CALLBACK_PREFIX = "/org/gnome/keyring/Prompt/"`, `ERROR_FAILED`, `ERROR_INVALID_ARGS`,
  `ERROR_ACCESS_DENIED` (the exact strings of "The protocol" above).
- Produces (`celestina_shell::keyring::exchange`):
  - `pub const PROTOCOL: &str = "sx-aes-1"; pub const MAX_EXCHANGE_BYTES: usize = 8192;`
  - `pub struct SecretExchange` (private key and derived key zeroized on drop; `Debug` prints no
    key material; no `Clone`)
  - `pub fn generate() -> Result<SecretExchange, ExchangeError>` (private key from
    `getrandom::fill`, 192 bytes, bit 1535 and above cleared, retried while zero)
  - `pub fn from_private_key(x: &[u8; 192]) -> Result<SecretExchange, ExchangeError>`
    (`#[doc(hidden)]`, for the known answers and the prompter's tests)
  - `pub fn begin(&self) -> String` → `"[sx-aes-1]\npublic=<b64>\n"`
  - `pub fn receive(&mut self, text: &str) -> Result<(), ExchangeError>`: bounded parse; the first
    `public` derives the key; a later different `public` → `PeerKeyChanged`; a `secret` the peer
    sends is never decrypted (the daemon has no reason to send one)
  - `pub fn seal(&self, secret: &[u8], iv: [u8; 16]) -> Result<String, ExchangeError>` →
    `public`, `secret`, `iv` in that order; padding done in one `Zeroizing<Vec<u8>>` allocated at
    `secret.len() + 16`
  - `pub fn reply_without_secret(&self) -> Result<String, ExchangeError>` → `public` only, and
    `NoKey` before a key exists (gcr refuses too, `gcr-secret-exchange.c:522-526`)
  - `#[cfg(test)] fn open(&self, text: &str) -> Result<Zeroizing<Vec<u8>>, ExchangeError>` (the
    inverse, for the vectors only)
  - `pub enum ExchangeError { TooLong, NotKeyFile, WrongProtocol, MissingPublic, BadBase64,
    BadPeerKey, PeerKeyChanged, NoKey, BadIv, BadCipherLength, BadPadding, Random }` with `Display`
    naming the case only.

**Dependencies** (in `celestina-shell/Cargo.toml`, one comment each): `crypto-bigint = { version =
"0.7.11", default-features = false, features = ["zeroize"] }` (constant-time modular exponentiation
of the 1536-bit group: the private exponent must not leak through timing), `aes = { version =
"0.9.3", features = ["zeroize"] }`, `cbc = "0.2.1"` (AES-128-CBC with `cipher`'s PKCS#7),
`hkdf = "0.13.0"`, `sha2 = "0.11.0"`, `base64 = "0.22.1"`, `getrandom = "0.4.3"`. The exponent:
`U1536` with `crypto_bigint::modular::{MontyParams, MontyForm}` (`MontyParams::new_vartime` on the
public odd prime, `MontyForm::pow` constant-time in the exponent); confirm the exact names on
docs.rs for 0.7.11 before writing. Encoding out: `to_be_bytes` then strip leading zero bytes.

**Parsing rules** (GKeyFile subset): input at most `MAX_EXCHANGE_BYTES`; lines split on `\n`
(a trailing `\r` stripped); blank lines and lines starting with `#` skipped; exactly one group
header, `[sx-aes-1]`, before any key; `key=value` split at the first `=`, key and value trimmed of
spaces; a repeated key is an error; unknown keys ignored. `public` decodes to 1..=192 bytes,
`2 <= y <= p - 2`; `iv` exactly 16 bytes; `secret` a non-zero multiple of 16 bytes.

- [ ] **Step 1: Write the failing tests** with the vectors of "Known-answer vectors":
  `the_known_private_key_gives_the_known_begin` (exact string),
  `opens_gcrs_reply_with_a_full_length_shared_secret` (KAT-1 → the 10 bytes),
  `opens_gcrs_reply_whose_shared_secret_has_a_leading_zero` (KAT-2 → `b"pw"`),
  `the_key_comes_from_the_minimal_encoding` (KAT-2's key is `f13f0ac7…`, never `e30cb2cb…`; expose a
  `#[cfg(test)] fn key_bytes(&self)`),
  `seals_what_gcr_reads` (receive KAT-1, `seal(b"hunter2", [0,1,…,15])` == KAT-3 exactly),
  `a_sealed_secret_opens_to_itself` (round trip, lengths 0, 1, 15, 16, 17, 510),
  `padding_always_adds_a_block_to_aligned_input` (16 bytes → 32 bytes of `secret`),
  `begin_has_no_leading_zero_byte` (100 generated keys),
  `refuses_peer_keys_out_of_range` (0, 1, p−1, p, 193 bytes, empty → `BadPeerKey`),
  `refuses_malformed_text` (no header, `[sx-aes-2]`, key before header, missing `public`, bad
  base64, 8193 bytes, repeated key → each its error),
  `refuses_a_bad_iv_or_cipher_length` (via `open`), `a_changed_peer_key_is_refused`,
  `reply_without_secret_needs_a_key`, `debug_shows_no_key_material` (`format!("{x:?}")` holds none
  of the key's hex).
- [ ] **Step 2:** `cd celestina && cargo test --locked -p celestina-shell keyring::exchange` → FAIL
  (module missing). After adding the dependencies, run `cargo check -p celestina-shell` once
  without `--locked` in both `celestina/` and `celestina-rs/` to update the two lockfiles; check
  with `git diff --stat` that only the new crates were added; use `--locked` from then on.
- [ ] **Step 3:** implement.
- [ ] **Step 4:** same command → PASS; `cd celestina-rs && cargo test --locked -p celestina-shell
  keyring::exchange` → PASS.
- [ ] **Step 5:** commit `celestina-maintenance: Add gcr's secret exchange to the shell's domain`.

### Task 2 (CEL-I-047.2): the prompter protocol, without a bus

**Files:**
- Create: `celestina-rs/crates/celestina-shell/src/keyring/prompter.rs` (tests in-module).

**Interfaces:**
- Consumes: Task 1's `SecretExchange`, `ExchangeError`, the name constants;
  `crate::display_text::{sanitise_display, Limit}`.
- Produces (`celestina_shell::keyring::prompter`):
  - `pub struct Callback { pub sender: String, pub path: String }` (`Clone, Debug, PartialEq, Eq,
    Hash`)
  - `pub struct SessionId(u64)` (`Copy, Debug, PartialEq, Eq, Hash`), never reused within a
    `Prompter`
  - `pub enum PromptKind { Password, Confirm }`
  - `pub enum Prop { Str(String), Bool(bool), Int(i32) }`
  - `pub struct PromptText { pub title: String, pub message: String, pub description: String,
    pub warning: String, pub choice_offered: bool, pub choice_chosen: bool, pub password_new: bool,
    pub continue_label: String, pub cancel_label: String }` (sanitised; `""` = absent)
  - `pub enum Event { Show { session: SessionId, kind: PromptKind, text: PromptText }, Hide {
    session: SessionId } }`
  - `pub enum Incoming<'a> { Begin { path: &'a str }, Perform { path: &'a str, kind: &'a str,
    properties: Vec<(&'a str, Prop)>, exchange: &'a str }, Stop { path: &'a str } }`
  - `pub enum CallReply { Ok, AccessDenied, Failed(&'static str), InvalidArgs(&'static str) }`
  - `pub enum ReadyReply { None, Yes, No }` with `pub fn as_str(self) -> &'static str` (`""`,
    `"yes"`, `"no"`)
  - `pub enum Outgoing { Ready { callback: Callback, reply: ReadyReply, properties: Vec<(&'static
    str, Prop)>, exchange: String }, Done { callback: Callback } }`
  - `pub struct Step { pub reply: CallReply, pub outgoing: Vec<Outgoing>, pub events: Vec<Event> }`
  - `pub enum Answer<'a> { Password { secret: &'a [u8], choice: Option<bool> }, Confirm { choice:
    Option<bool> }, Cancel, Dismiss }`
  - `pub type KeySource = Box<dyn FnMut() -> Result<SecretExchange, ExchangeError> + Send>;`
    `pub type IvSource = Box<dyn FnMut() -> Result<[u8; 16], ExchangeError> + Send>;`
  - `pub struct Prompter` with `pub fn new(keys: KeySource, ivs: IvSource) -> Prompter`,
    `pub fn set_owner(&mut self, owner: Option<&str>) -> Step`,
    `pub fn call(&mut self, sender: &str, call: Incoming<'_>) -> Step`,
    `pub fn vanished(&mut self, name: &str) -> Step`,
    `pub fn ready_failed(&mut self, callback: &Callback) -> Step`,
    `pub fn answer(&mut self, session: SessionId, answer: Answer<'_>) -> Step`,
    `pub fn senders(&self) -> Vec<String>` (the names to watch).
  - `pub const MAX_SESSIONS: usize = 8;` limits: title `Limit::new(120, 512)`, message
    `Limit::new(300, 1024)`, description `Limit::new(600, 2048)`, warning `Limit::new(200, 512)`,
    labels `Limit::new(40, 256)`.

**Rules** (each from "The protocol"): sender ≠ owner (or no owner) → `AccessDenied` and no other
effect. `Begin`: path must start with `CALLBACK_PREFIX` and be at most 255 bytes, else `InvalidArgs`;
duplicate → `Failed`; `MAX_SESSIONS` reached → `Failed("Too many prompts")`; else `Ok`, queued, and
if none is active the session activates: a fresh `SecretExchange` from `keys` and `Ready { None,
[], begin() }`. `Perform` order and errors as gcr's; a known property of the wrong type is ignored,
an unknown one ignored; strings sanitised and stored (`""` clears); `continue-label` and
`cancel-label` lose GTK mnemonic underscores (`_X` → `X`, `__` → `_`); success → `Event::Show`.
`Answer::Password` → `Ready { Yes, [("choice-chosen", Bool) if offered, ("password-strength",
Int(0|1))], seal(secret, ivs()) }`; a seal or IV error → `Ready { No, [], reply_without_secret }`;
`Confirm` → `Ready { Yes, [choice-chosen if offered], reply_without_secret }`; `Cancel` → `Ready {
No, [], reply_without_secret }`; `Dismiss` → `Done`, `Hide`, next activates. An answer for a session
that is not the active one, or not being answered, does nothing. `Stop` → `Hide` (if shown),
`Done`, `Ok`, next activates; an unknown callback → `Ok` only. `vanished` and `ready_failed` → drop
without `Done`, `Hide`, next. `set_owner` to a different name drops every session of another sender
without `Done`.

- [ ] **Step 1: failing tests** (a fixed key source from Task 1's `from_private_key`, a fixed IV):
  `a_caller_that_is_not_the_owner_is_refused` (no outgoing, no event, the queue unchanged),
  `nothing_is_obeyed_before_the_owner_is_known`, `begin_replies_at_once_and_sends_ready_with_the_public_key`,
  `a_second_begin_for_the_same_callback_fails`, `a_callback_path_outside_the_prefix_is_refused`,
  `only_one_session_is_active_and_the_next_waits`, `perform_before_ready_or_twice_fails`
  (both gcr texts), `a_bad_exchange_is_invalid_args`, `an_unknown_type_is_invalid_args`,
  `properties_persist_across_performs_and_empty_clears`, `wrong_typed_properties_are_ignored`,
  `long_or_hostile_text_is_sanitised` (bidi controls, 10 KiB),
  `mnemonic_underscores_are_removed`, `a_password_answer_sends_yes_strength_and_a_sealed_secret`
  (open the `exchange` with Task 1's `open` on the peer side: build the peer as a second
  `SecretExchange`),
  `an_empty_password_is_yes_with_strength_zero`, `the_choice_is_sent_only_when_offered`,
  `cancel_sends_no_without_a_secret`, `dismiss_sends_done_and_activates_the_next`,
  `stop_hides_sends_done_and_activates_the_next`, `a_vanished_caller_ends_without_done`,
  `a_failed_ready_ends_without_done`, `a_new_owner_drops_the_old_owners_sessions`,
  `an_answer_for_a_stale_session_does_nothing`, `the_ninth_session_fails`.
- [ ] **Step 2:** `cd celestina && cargo test --locked -p celestina-shell keyring::prompter` → FAIL.
- [ ] **Step 3:** implement.
- [ ] **Step 4:** → PASS (and in `celestina-rs/`).
- [ ] **Step 5:** commit `celestina-maintenance: Add the keyring prompter's protocol to the shell's domain`.

### Task 3 (CEL-I-047.3): the session-bus worker

**Files:**
- Create: `celestina/src/providers/keyring/mod.rs` (`KeyringWorker`, `KeyringBus`, `Command`,
  `Status`, constants), `celestina/src/providers/keyring/bus.rs` (the bus thread and its reader),
  `celestina/src/providers/keyring/tests.rs` (`#[cfg(test)] mod tests;`), and register `pub mod
  keyring;` in `celestina/src/providers/mod.rs`.

**Interfaces:**
- Consumes: Task 2's `Prompter` and types; `crate::bus_signal::{name_owner_change, BUS_DRIVER}`;
  `celestina_ui::Secret` (Task 4's `Secret::write_to`).
- Produces (`crate::providers::keyring`):
  - `pub enum KeyringBus { Session, Address(String) }` (as `src/providers/notifications.rs:177`)
  - `pub enum Reply { Password { secret: Secret, choice: Option<bool> }, Confirm { choice:
    Option<bool> }, Cancel, Dismiss }` (no `Debug` of the secret; a hand-written `Debug` that names
    the variant only)
  - `pub enum Status { Owned, Queued, Unavailable(String), Lost }` (logged once each on change, as
    `PolkitEvent::log`)
  - `pub enum KeyringEvent { Prompt(celestina_shell::keyring::prompter::Event), Status(Status) }`
  - `pub struct KeyringWorker` with `pub fn spawn(bus: KeyringBus, publish: impl Fn(KeyringEvent)
    -> bool + Send + 'static, shutdown: &Arc<AtomicBool>) -> io::Result<KeyringWorker>`,
    `pub fn answer(&self, session: SessionId, reply: Reply)` (moves the reply into a bounded
    `sync_channel`; a full or closed channel drops it, and the `Secret` is wiped by its `Drop`),
    `pub fn retire(self) -> Reaper` (closes the connection, joins on a reaper as
    `PolkitAgent::retire`).
  - `pub const CALL_TIMEOUT: Duration = Duration::from_secs(10);`, `READ_AHEAD: usize = 64`.

**The thread** (mirror `agent.rs:217-341` and `:428-480`): connect (`Builder::session()` or the
address), create the `MessageIterator` **before** any call, add the match rule for
`NameOwnerChanged` from the driver, start the reader thread (`keyring-read`), then `GetNameOwner
(org.gnome.keyring)` → `set_owner`, then `RequestName(org.gnome.keyring.SystemPrompter, 0)` →
`Owned` (primary) or `Queued` (`InQueue`; `NameAcquired` from the driver later → `Owned`).
The reader keeps only: driver `NameOwnerChanged` broadcasts (for `org.gnome.keyring` and for the
prompter's current senders), driver `NameAcquired`/`NameLost` addressed to this connection, method
returns and errors whose `reply_serial` is one of ours, and method calls on `PROMPTER_PATH` +
`PROMPTER_INTERFACE`; everything else is dropped. For a call: sender ≠ cached owner →
`AccessDenied` before the body is read; else deserialise (`(o)`, `(osa{sv}s)`), turn `a{sv}` into
`Prop`s (`s`, `b`, `i` only), `Prompter::call`, reply. Outgoing `Ready`/`Done` are sent with zbus 5's
message builder (`Message::method_call(path, member)`, `destination`, `interface`,
`with_flags(Flags::NoAutoStart)`), not waited for: the serial goes into a pending table; an error
reply → `ready_failed`; no answer in `CALL_TIMEOUT` → `ready_failed`. A `Reply::Password` is written
with `secret.write_to(&mut buf)` into one `Zeroizing<Vec<u8>>` of capacity `MAX_SECRET_BYTES`, the
`Prompter::answer` call borrows `&buf`, then `buf` and the `Secret` drop (wiped). `NameLost` →
`Lost`, every session dropped (`Hide`), the thread ends.

- [ ] **Step 1: failing tests** on `PrivateBus` (`crate::tray::test_bus`), a fake daemon that owns
  `org.gnome.keyring` and exports `/org/gnome/keyring/Prompt/p0` by reading its own stream (as
  `src/providers/polkit/testing.rs` does):
  `the_worker_owns_the_prompter_name`, `it_waits_in_the_queue_while_another_holds_the_name_and_takes_it_after`,
  `a_stranger_gets_access_denied_and_no_ready`, `a_forged_owner_change_is_ignored` (a signal sent
  by a client, not the driver),
  `begin_then_ready_reaches_the_callback_with_no_auto_start`,
  `perform_publishes_show_with_the_sanitised_text`,
  `a_password_reply_reaches_the_daemon_sealed` (the fake daemon holds a `SecretExchange`, opens it),
  `the_sealing_buffer_is_wiped_after_the_call` (a test hook observes the buffer zeroed),
  `stop_sends_done_and_publishes_hide`, `the_card_goes_when_the_daemon_quits` (fake daemon
  disconnects → `Hide`, no outgoing call),
  `a_ready_that_fails_ends_the_session`, `retire_releases_the_name` (a second worker gets it).
- [ ] **Step 2: the real-daemon test** `gnome_keyring_daemon_creates_and_unlocks_through_the_shell`
  in `tests.rs`, skipped with a notice when `gnome-keyring-daemon`, `secret-tool` or `dbus-daemon`
  is missing: `PrivateBus::start("keyring-e2e")`; a temporary dir with `home/`, `data/`, `run/`
  (0700), `ctl/` (0700); spawn `gnome-keyring-daemon --foreground --components=secrets
  --control-directory=<ctl>` with `env_clear()` and only `PATH=/usr/bin`, `HOME`, `XDG_DATA_HOME`,
  `XDG_RUNTIME_DIR`, `DBUS_SESSION_BUS_ADDRESS=<private>`; a `KeyringWorker` on
  `KeyringBus::Address`, its events answered by a scripted loop (password `"kat-pass-1"` for the
  `password-new` prompt; for the unlock prompt first `"wrong"`, then, on the `Show` whose `warning`
  is non-empty, `"kat-pass-1"`). Steps: `secret-tool store --label=t k v` (stdin `x`) succeeds after
  the create prompt; lock the collection (`org.freedesktop.Secret.Service.Lock` on
  `/org/freedesktop/secrets/collection/login` from the test's own zbus connection); `secret-tool
  lookup k v` prints `x` after the wrong-then-right unlock. Assert the property names the daemon
  sent (record them in the evidence) and that the daemon's data dir is inside the temporary dir.
  Kill the daemon and the bus at the end (by the recorded pid).
- [ ] **Step 3:** implement. **Step 4:** `cd celestina && cargo test --locked -p celestina
  providers::keyring` → PASS.
- [ ] **Step 5:** commit `celestina-maintenance: Add the keyring prompter's bus worker`.

### Task 4 (CEL-I-047.4): toolkit leaves

**Files:**
- Modify: `celestina/crates/celestina-ui/src/secret.rs` (two methods and their tests),
  `celestina/crates/celestina-paint/src/theme.rs` (`Role::Warning` → `scheme.warning`, with its
  place in `Role::ALL` and the colour match; `checkbox_indicator_size:
  control::CHECKBOX_INDICATOR_SIZE` beside `linear_track_height` at :335; `radius_xs: radius::XS`
  beside `radius_sm` at :312). If a sibling unit of the third wave landed `Role::Warning` first,
  reuse it.

**Interfaces:**
- Produces: `impl Secret { pub fn write_to(&self, out: &mut impl std::io::Write) ->
  std::io::Result<()>` (one `write_all` of the content, no newline) `; pub fn same_as(&self, other:
  &Secret) -> bool` (constant time over the longer length: compare lengths and fold every byte with
  XOR, no early return) `}`; `Role::Warning`; `Theme::checkbox_indicator_size: f32` (18),
  `Theme::radius_xs: f32` (3).

- [ ] **Step 1: failing tests:** `write_to_writes_the_content_without_a_newline`,
  `same_as_is_true_only_for_equal_content` (empty/empty true, `a`/`b`, `ab`/`a`),
  `the_warning_role_is_the_tokens` (`#f7b27f`), `the_checkbox_and_xs_radius_are_the_tokens`.
- [ ] **Step 2:** `cd celestina && cargo test --locked -p celestina-ui secret` and `-p
  celestina-paint theme` → FAIL. **Step 3:** implement. **Step 4:** → PASS, and `cargo test
  --locked -p celestina --test polkit_guards` still passes (N-5 forbids nothing these use).
- [ ] **Step 5:** commit `celestina-maintenance: Add the secret comparison and the warning role the keyring card needs`.

### Task 5 (CEL-I-047.5): the loop's state and the card

**Files:**
- Create: `celestina/src/keyring/mod.rs` (`KeyringPort`, `NAMESPACE`, re-exports),
  `celestina/src/keyring/state.rs` (`KeyringState`), `celestina/src/keyring/view.rs` (card),
  `celestina/src/keyring/state/tests.rs`; register `pub mod keyring;` in `celestina/src/lib.rs`.
- Modify: `celestina/src/copy.rs` (a "Keyring prompt" section), `celestina/src/polkit/mod.rs:234`
  (`PromptHost::prompt_elsewhere`, default `false`), `celestina/src/polkit/state.rs:577-600`
  (`pump` returns early, with `retry_at` set from `retry_instant`, while `host.prompt_elsewhere()`),
  `celestina/src/polkit/state/tests.rs` (the test below and the fake host's new method).

**Interfaces:**
- Consumes: Task 2's `Event`, `PromptKind`, `PromptText`, `SessionId`; Task 3's `Reply`; Task 4's
  `Secret::same_as`, `Role::Warning`, theme fields; `PromptClock`, `DumpableWindow`, `PromptHost`,
  `Ctx`, `InputOutcome`, `MAP_TIMEOUT` (`src/polkit/state.rs:65`).
- Produces:
  - `pub trait KeyringPort { fn answer(&self, session: SessionId, reply: Reply); fn retire(self:
    Box<Self>) -> Reaper; }` (implemented for `KeyringWorker` in Task 6)
  - `pub const NAMESPACE: &str = "celestina-keyring-prompt";`
  - `KeyringState` with the same surface API as `PolkitState` so `app.rs` mirrors it:
    `new(port: Box<dyn KeyringPort>, origin: Instant, theme: Theme, reduced: bool) -> Self`,
    `set_dumpable(DumpableWindow)`, `set_locked(&mut self, locked: bool, ctx: &Ctx<'_>, host: &mut
    dyn PromptHost)`, `on_event(&mut self, ev: Event, ctx, host)`, `output_added`,
    `output_removed`, `input(surface, ev, now) -> InputOutcome`, `tick(now)`, `needs_settle(now)`,
    `settle(ctx, host)`, `next_wake(now)`, `frame(cx, painter) -> bool`, `owns(surface)`,
    `keyboard_claimed()`, `card_surface()`, `set_appearance(theme, reduced)`, `shut_down(now,
    host)`.
  - view: `pub struct CardModel<'a>` and `pub fn card_surface(theme, size, model) -> View`; keys
    `keyring-card`, `keyring-field-1`, `keyring-field-2`, `keyring-choice`, `keyring-continue`,
    `keyring-cancel`.

**Copy** (`src/copy.rs`, product copy, Spanish): `KEYRING_PASSWORD_LABEL = "Contraseña"`,
`KEYRING_CONFIRM_LABEL = "Confirmar contraseña"`, `KEYRING_CHECKING = "Comprobando…"`,
`KEYRING_WRONG = "Contraseña incorrecta. Escríbela de nuevo."`, `KEYRING_MISMATCH = "Las
contraseñas no coinciden"`, `KEYRING_UNENCRYPTED = "Sin contraseña, el llavero queda sin cifrar"`,
`KEYRING_CHOICE = "Desbloquear automáticamente al iniciar sesión"`, `KEYRING_UNLOCK =
"Desbloquear"`, `KEYRING_CREATE = "Crear"`, `KEYRING_CONTINUE = "Continuar"`, `KEYRING_CANCEL =
"Cancelar"`, `KEYRING_TITLE_UNLOCK = "Desbloquear llavero"`, `KEYRING_TITLE_NEW = "Llavero nuevo"`,
`KEYRING_CHOICE_ON = "marcada"`, `KEYRING_CHOICE_OFF = "sin marcar"`. Where a string equals an
existing constant, define it as that constant (`KEYRING_WRONG = STEP_WRONG_SECRET`,
`KEYRING_CHECKING = POLKIT_CHECKING`, `KEYRING_CANCEL = POLKIT_CANCEL`, `KEYRING_PASSWORD_LABEL =
POLKIT_PASSWORD_PROMPT`).

**The card** (preview `keyCard`; polkit's card at `src/polkit/view.rs` for the shared metrics):
dim `Role::Scrim` on every output; card `CARD_W` 440, haze `radius_lg` 20, padding `spacing.lg`
16, gap `spacing.md` 12. Header: `LOCK_GLYPH` 28 tinted `Accent`, title `type_scale.title` 17
semibold centred (daemon's title; if empty, `KEYRING_TITLE_NEW` for `password-new`,
`KEYRING_TITLE_UNLOCK` for another password prompt, nothing for confirm). Message `body` 13
`TextHi`; description `row_secondary` 12 `TextLo` (both wrapped at `CARD_W - 2 * lg`, absent when
empty). Password kinds: label (`KEYRING_PASSWORD_LABEL`, or `KEYRING_CHECKING` while checking) 13
`TextLo`, field 1 (height `top_bar` 48, radius 24, `ControlFill`, one `SECRET_DOT` 8 per character
up to 20); for `password-new` a second label `KEYRING_CONFIRM_LABEL` and field 2. The line under
the fields, first that holds: `password-new` and field 2 not empty and `!same_as` →
`KEYRING_MISMATCH` 12 `Danger`; `password-new` and both empty → `KEYRING_UNENCRYPTED` 12 `Warning`;
daemon warning on a password prompt → `KEYRING_WRONG` 12 `Danger`; daemon warning on a confirm
prompt → that text 12 `Danger`. Choice (when offered): a row, gap `spacing.sm`, box
`checkbox_indicator_size` 18 radius `radius_xs`, off `ControlFill` with a 1 px `ControlHover`
inset, on `Accent` with `check` 14 tinted `AccentInk`, label `KEYRING_CHOICE` 13 `TextHi`.
Buttons right-aligned, gap `spacing.sm`: cancel (daemon's `cancel-label` or `KEYRING_CANCEL`,
`ControlFill`/`TextHi`), continue (daemon's `continue-label` or `KEYRING_CREATE` /
`KEYRING_UNLOCK` / `KEYRING_CONTINUE` by kind; `Accent`/`AccentInk` when ready, else
`ControlFill`/`TextFaint`). Ready: asking and (`password-new` → `same_as`; other password → field 1
not empty; confirm → always). While checking both buttons are off except that Escape still works.
Focus ring as polkit's (`focus_ring`, `FOCUS_WIDTH`), radius 24 on fields, `radius_xs` on the box,
`radius_button` on buttons.

**Rules:** `Show` while locked, while `host.prompt_elsewhere()`, or with no output → kept pending,
nothing mapped. Otherwise map as `PolkitState::activate` (`src/polkit/state.rs:602-660`): close the
other keyboard surfaces, card `Exclusive` on the focused output, dims `None` elsewhere,
`dumpable.open()`, a fresh `PromptClock`. A `Show` for the session whose card is up (a retry after
a wrong password) updates the card in place: fields wiped, phase asking, a fresh `PromptClock`
marked committed and entered now (the guard window applies again). Keys as polkit's (`key`,
`newer`, `discard`, `:799-877`): serial newer than the enter and `accepts_key`; Tab and Shift+Tab
cycle field 1 → field 2 → choice → continue → cancel (absent parts skipped); Space on the choice
toggles it; Enter in field 1 of `password-new` moves to field 2; Enter in the last field, or
Enter/Space on continue, submits; Enter/Space on cancel and Escape answer `Reply::Cancel` while
asking and `Reply::Dismiss` while checking. Submit moves field 1's `Secret` into `Reply::Password`
with `std::mem::replace` (field 2 cleared by `clear()`), phase checking. Clicks: fields focus,
choice toggles, buttons act, anything else nothing. `PromptClock::due` or `MAP_TIMEOUT` → `Cancel`
(or `Dismiss` while checking), card retired, `tracing::warn!` with the ending. `Hide` → retire.
`set_locked(true)` with a card up → retire it without a reply and keep its `Show` pending;
`set_locked(false)` → `settle`. Retire = wipe both secrets, `dumpable.close()`, surfaces to garbage.

- [ ] **Step 1: failing tests** (`state/tests.rs`, a fake `KeyringPort` that records replies, a
  fake `PromptHost`, the fixture style of `src/polkit/state/tests.rs`):
  `a_show_maps_a_card_with_exclusive_keyboard_and_dims_elsewhere`,
  `keys_before_the_enter_or_inside_the_guard_are_dropped`,
  `the_password_is_moved_not_copied` (the field is empty after submit; the port got one `Password`),
  `continue_is_off_until_something_is_typed`, `new_password_needs_both_fields_equal`,
  `mismatch_shows_the_red_line_and_both_empty_shows_the_warning_line`,
  `a_daemon_warning_on_a_password_prompt_shows_the_shells_phrase`,
  `the_choice_is_offered_only_with_a_label_and_toggles_with_space`,
  `the_reply_carries_the_choice`, `escape_while_asking_cancels`, `escape_while_checking_dismisses`,
  `a_retry_updates_the_card_in_place_and_wipes_the_fields`, `confirm_has_no_field`,
  `nothing_is_shown_while_locked`, `a_card_up_at_lock_is_taken_down_wiped_and_shown_again_after`,
  `waits_while_polkit_holds_the_keyboard`, `an_unproven_keyboard_answers_cancel`,
  `losing_the_keyboard_wipes_and_returns_inside_the_grace`, `hide_wipes_and_destroys`,
  `the_dumpable_window_is_open_only_while_a_card_is_up`, `daemon_labels_win_and_defaults_fill_in`;
  view tests: `the_card_text_is_the_daemons_and_the_shells_labels_and_nothing_else`,
  `one_dot_per_character_and_no_glyph`, `the_lines_use_danger_and_warning_roles`.
  In `src/polkit/state/tests.rs`:
  `a_waiting_request_is_not_shown_while_another_prompt_holds_the_keyboard` (host says
  `prompt_elsewhere` → no surface; then false and `settle` → shown).
- [ ] **Step 2:** `cd celestina && cargo test --locked -p celestina keyring::` and `polkit::state`
  → FAIL. **Step 3:** implement. **Step 4:** → PASS; all of `polkit::` still passes.
- [ ] **Step 5:** commit `celestina-maintenance: Add the keyring card and its state`.

### Task 6 (CEL-I-047.6): wiring, duty, smoke phase, guards and documents

**Files:**
- Modify: `celestina-rs/crates/celestina-shell/src/settings.rs` (`Duties::keyring` after `idle`,
  `#[serde(deserialize_with = "lenient_duty")]`, default off per decision 8, its doc comment; the
  lists of the settings tests at :1424, :1433-1446, :1702 and a pair like :1524-1526);
  `celestina/src/test_support.rs:39` (quiet has it off).
- Create: `celestina/src/keyring/duty.rs` (`KeyringDuty`: `apply(want, theme, reduced, now, host)
  -> Change`, `state()`, `state_mut()`, `note_output`, `forget_output`, a `KeyringLauncher` seam as
  `src/polkit/duty.rs` with `SystemKeyringLauncher` spawning `KeyringWorker` on
  `KeyringBus::Session` and setting `DumpableWindow::process()`; `impl KeyringPort for
  KeyringWorker`).
- Modify: `celestina/src/message.rs:113-129` (`Keyring(crate::providers::keyring::KeyringEvent)`,
  `KeyringApply`, `KeyringSettle`, each documented "never a secret"); `celestina/src/main.rs:233-250`
  (the launcher slot and the start message when the duty is on); `celestina/src/app.rs`: field
  `keyring` beside `polkit` (:909, :1034), `with_keyring` (:1071-1076), the duty change (:1304),
  `prompt_claims_keyboard()` replacing `polkit_claims_keyboard()` at :2360, :2368, :2418, :2432,
  :2493, :2506, :2531, :2601, :2760, :2770, :3108, :3644, :3945, `PolkitHost` gains
  `prompt_elsewhere: bool` (:4225, set to the other prompt's claim in each `*_run`), `keyring_run`,
  `keyring_apply`, `arm_keyring_timer`, `post_keyring_settle`, `keyring_input` beside :4303-4415,
  outputs (:4423, :4449, :4488), frame (:4607-4625), input routing (:4821), appearance (:4985),
  the three messages (beside :5127-5141), and in `Message::Lock` (:5142) `StatusLine::Requested |
  Locked` → `set_locked(true)`, `Unlocked` → `set_locked(false)`.
- Create: `celestina/scripts/smoke/keyring.sh` (`# smoke-paths: celestina/src/keyring/`; a nested
  run `dev-session.sh --own-bus --monitor none` with `duties keyring` on, `--exit-after 5`: exit 0,
  no `panicked`, log `keyring: the prompter owns org.gnome.keyring.SystemPrompter` or `keyring:
  queued for the prompter name`, never a prompt shown), add `keyring` to `phases` in
  `celestina/scripts/smoke.sh:83` (before `polkit`) and to the `duties()` list of
  `celestina/scripts/smoke/common.sh:70`.
- Create: `celestina/tests/keyring_guards.rs` (style of `tests/lock_guards.rs`, through
  `test_gates::without_test_blocks`): `no_unsafe_unwrap_expect_or_panic_in_production` (over
  `src/keyring/`, `src/providers/keyring/`, `celestina-shell/src/keyring*`),
  `no_interface_attribute_and_no_object_server`, `no_secret_in_message_bus_or_command` (`Secret`,
  `Reply` absent from `src/message.rs`, `src/bus.rs`, `src/command.rs`),
  `no_format_of_the_secret` (lines naming `secret` in `src/keyring/state.rs` and
  `src/providers/keyring/bus.rs` hold no `format!`, `{:?}`, `tracing::`, `clone`, `to_vec`),
  `the_namespace_is_written_once`, `outgoing_calls_never_auto_start`.
- Modify: `docs/standards/verification.md` "Sensitive paths" and `scripts/landing-tiers.toml`
  `sensitive` (decision 10); check `python3 scripts/test-land-unit.py` still passes (it keeps the
  two equal).
- Create: `celestina/docs/decisions/0031-keyring-prompter.md` (decisions 1, 2, 8, 9, Q1's answer,
  the crates), `celestina/docs/evidence/2026-12-0X-cel-i-047-keyring-prompter.md`.
- Modify: `celestina/README.md` (the prompt in the feature list and the duty),
  `celestina/STATUS.md`, `celestina/VALIDATION.md` (row below), the ledger row (below).

- [ ] **Step 1: failing tests:** `tests/duty_files.rs` (fails until `common.sh` names `keyring`),
  settings `keyring_fails_closed_and_defaults_off`, app tests
  `prompt_claims_keyboard_covers_both_prompts`, `a_lock_line_reaches_the_keyring_state`
  (`StatusLine::Requested` locks, `Unlocked` opens), and `tests/keyring_guards.rs`.
- [ ] **Step 2:** fail. **Step 3:** implement. **Step 4:** `python3 scripts/session-checks.py
  celestina` → pass; `bash scripts/check-architecture-contract.sh` → pass (it runs
  `scripts/check-smoke-paths.py`, which needs `src/keyring/` claimed: the new phase does);
  `celestina/scripts/smoke.sh --list` shows `keyring`.
- [ ] **Step 5: one optional nest** (only if the author asks before landing): `dev-session.sh
  --own-bus` with the duty on and a `gnome-keyring-daemon` started on the nest's bus with a
  temporary `HOME` as in Task 3, `secret-tool store` to raise the create card; one capture to
  `docs/evidence/`. Otherwise the author sees the card live (VAL).
- [ ] **Step 6:** `/simplify` on the code, `stop-slop` on the documents; commit
  `celestina-maintenance: Wire the keyring prompt into the shell`. Measure the diff (`git diff
  --numstat origin/main...`) for the evidence's scope line.
- **Exit:** review rounds (`CEL-I-047.R`, `/code-review`, up to three, another model); fix what is
  a defect of the unit after the last round; land on the author's word; the landing runs the full
  smoke (critical tier).

**Ledger row** (`celestina/docs/plans/active/2026-11-25-cel-tracks.md`, written at landing as
CEL-I-041 and CEL-D-040 were), Intended change: "Add the keyring prompt: the shell owns
`org.gnome.keyring.SystemPrompter` on the session bus and serves gcr's prompter protocol to
`gnome-keyring-daemon` with the polkit card's look (a second field for a new keyring, the
auto-unlock checkbox, the mismatch, unencrypted and wrong-password lines), sends the password
sealed with gcr's secret exchange (`sx-aes-1`: Diffie–Hellman on the 1536-bit IKE group,
HKDF-SHA256, AES-128-CBC), obeys only the owner of `org.gnome.keyring`, shows nothing while the
session is locked and never with the polkit card; duty `keyring`, off by default; with the shell
gone D-Bus starts `gcr-prompter` as before (the author's request of 2026-12-04; third-wave preview,
keyring card, approved 2026-12-04; design
`docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md`; plan
`docs/superpowers/plans/2026-12-04-celestina-keyring-prompter-plan.md`)". VAL column:
`VAL-CEL-I-047`.

**VALIDATION.md row:**

```markdown
## VAL-CEL-I-047 — The keyring asks with the shell's card

- **Status:** pending
- **Related implementation:** CEL-I-047 (the shell serves gcr's prompter protocol)
- **Requires:** the deployed shell after the landing of CEL-I-047, `"keyring": "on"` under
  `duties` in `shell.json` (read live), `seahorse` for steps 3 and 4
- **Procedure:** (1) `secret-tool lock --collection=login`, then `secret-tool lookup` any
  attribute (or open an application that reads a stored password). (2) At the card, type a wrong
  password, Enter; then the right one. (3) In Seahorse create a new keyring: type two different
  passwords, then the same one twice, then Create. (4) Lock that keyring, start unlocking it, and
  before typing lock the session (`Mod+L` or the session menu); unlock the session. (5) Switch the
  duty off and repeat (1)
- **Pass condition:** (1) the shell's card appears (not GTK's), dimming every monitor, and takes
  the keyboard without a click. (2) one dot per character; the wrong one empties the field and
  shows the red line; the right one closes the card and the lookup answers. (3) two fields; the
  red mismatch line and Create off while they differ; the keyring is created. (4) the card goes
  away under the lock and comes back after unlocking, empty; the keyring unlocks. (5) GTK's
  `gcr-prompter` dialog appears, as before
- **Result:** not run
- **Evidence:** none
```

## What stays unseen before the author's live check

The card drawn by niri (blur, exclusive keyboard on the real outputs), the interplay with the
author's own login keyring and applications, a running `gcr-prompter` handing the name over, GPG's
`pinentry-gnome3` (Q1), and the daemon's real Spanish strings on the card. The headless real-daemon
test proves the protocol and the cryptography, not the look.

## Appendix: regenerating the vectors

Run with the host's `python-gobject`, `gcr` 3 and `python-cryptography`, from a directory of its
own, as `python3 -I gen.py` (no bus, no keyring):

```python
import base64, hashlib, hmac, re
import gi; gi.require_version('Gcr', '3'); from gi.repository import Gcr
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
P = int("FFFFFFFFFFFFFFFFC90FDAA22168C234C4C6628B80DC1CD129024E088A67CC74020BBEA63B139B22514A08798E3404DD"
        "EF9519B3CD3A431B302B0A6DF25F14374FE1356D6D51C245E485B576625E7EC6F44C42E9A637ED6B0BFF5CB6F406B7ED"
        "EE386BFB5A899FA5AE9F24117C4B1FE649286651ECE45B3DC2007CB8A163BF0598DA48361C55D39A69163FA8FD24CF5F"
        "83655D23DCA3AD961C62F356208552BB9ED529077096966D670C354E4ABC9804F1746C08CA237327FFFFFFFFFFFFFFFF", 16)
be = lambda n: n.to_bytes((n.bit_length() + 7) // 8, "big")
def hkdf16(ikm):
    prk = hmac.new(b"\0" * 32, ikm, hashlib.sha256).digest()
    return hmac.new(prk, b"\x01", hashlib.sha256).digest()[:16]
seed = b"".join(hashlib.sha256(b"celestina-keyring-kat-x-%d" % i).digest() for i in range(6))
x = int.from_bytes(seed, "big") & ((1 << 1535) - 1)
mine = "[sx-aes-1]\npublic=%s\n" % base64.b64encode(be(pow(2, x, P))).decode()
def gcr_reply(secret):          # gcr receives our public key and sends `secret`
    g = Gcr.SecretExchange.new(None); assert g.receive(mine)
    return g, g.send(secret.decode(), len(secret))
def key_of(reply):
    f = dict(re.findall(r"^(\w+)=(.*)$", reply, re.M))
    return hkdf16(be(pow(int.from_bytes(base64.b64decode(f["public"]), "big"), x, P))), f
# KAT-1: gcr_reply("pässwörd".encode()); KAT-2: repeat gcr_reply(b"pw") until the shared
# secret is shorter than 192 bytes; open each with AES-CBC under key_of(reply) and strip PKCS#7.
# KAT-3: encrypt b"hunter2" + PKCS#7 under KAT-1's key with IV bytes(range(16)); gcr's receive
# (the KAT-1 object) accepts it.
```

Each run gives new KAT-1/2 strings (gcr's key is random); the ones above are the recorded ones.
