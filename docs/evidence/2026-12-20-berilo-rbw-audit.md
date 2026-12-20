# Berilo: audit of `rbw` 1.15.0

- **Date:** 2026-12-20
- **Scope:** step B of [`2026-12-20-berilo-plan.md`](../superpowers/plans/2026-12-20-berilo-plan.md), text only, no unit. Audit of `rbw` (code, cryptography, agent, socket, pinentry, licence, dependencies) as the vault back end of Berilo. Feeds [`2026-12-20-berilo-threat-model.md`](../superpowers/specs/2026-12-20-berilo-threat-model.md).
- **Environment:** the author's machine (CachyOS, kernel 7.3.9); session Fable 5.2, high reasoning; `rbw` not installed; nothing built or run.
- **Artifact:** `https://github.com/doy/rbw`, tag `1.15.0`, commit `e673049e1fe58a1d266ce64722ea467e2edb9c2a` (2025-12-30), cloned outside the repository. Packaged build: Arch `extra/rbw` 1.15.0-2 (CachyOS rebuild 1.15.0-2.1, built 2026-02-15).

## Procedure

| Step | What |
|---|---|
| Read in full | `cipherstring.rs`, `locked.rs`, `identity.rs`, `pinentry.rs`, `protocol.rs`, `dirs.rs`, `config.rs`, `db.rs`, `actions.rs`, `edit.rs`, all of `bin/rbw-agent/`, `bin/rbw/{main,actions,sock}.rs` |
| Read in part | `bin/rbw/commands.rs` (needle parsing, URI matching, `list`, `get`, `code`, `add`, agent start); `api.rs` (HTTP client, prelogin, login, sync, logging) |
| Packaging | Arch's `PKGBUILD`: `cargo fetch --locked`, `cargo build --frozen --release --all-features` |
| Dependencies | `Cargo.lock` of the tag (342 packages) matched by a script against RustSec `advisory-db` at `6fe4086e` (2026-12-20); `cargo audit` is not installed |
| Machine facts | `trust list`, `sysctl kernel.yama.ptrace_scope`, `lsblk`, `swapon`, `ulimit -l`, `pacman -Si rbw` |

## Result

### Verdict


`rbw`'s design fits Berilo: the key stays in a separate process, unlocking needs no network, and the
command line gives Berilo what it needs without a secret in an argument. Two things stop it from being
adopted as packaged:

1. The packaged binary freezes a TLS stack from 2025-12 with 2026 advisories, one of them reachable on
   this machine (F1).
2. Upstream has published nothing since 2025-12-30 (one commit after the tag, same day), so neither that
   nor F2 and F3 will be fixed by waiting.

Recommendation: the suite builds `rbw` from this tag with its own refreshed lockfile and two small
patches (F2, F3), installed under `/usr/lib/berilo/`. The other findings are handled by Berilo's own
rules in the threat model or accepted there as residual risk. The author decides (threat model, D1).

### Findings

Severity is for Berilo's use, not for `rbw` in general.

| Id | Severity | Finding | Where | Berilo's answer |
|---|---|---|---|---|
| F1 | High | Frozen TLS stack: `rustls` 0.23.35 and `rustls-webpki` 0.103.8. RUSTSEC-2026-0382: paths through distrusted emSign intermediates, whose private keys are public, are accepted when a trust anchor allows them; `emSign Root CA - G1` is an anchor in this machine's store (`ca-certificates-mozilla` 3.135-1.1). A network attacker could then pose as `identity.bitwarden.com` and `api.bitwarden.com`. Also RUSTSEC-2026-0285, -0346, -0348, -0349 (rustls) and -0049, -0098, -0099, -0104 (webpki) | `Cargo.lock`; `PKGBUILD` `--frozen` | Suite build with a refreshed lockfile (D1) |
| F2 | High | A type 2 cipher string without a MAC (`2.iv\|ct`) is accepted and decrypted with no authentication. AES-CBC is malleable: whoever controls the ciphertext and knows the first 16 bytes of a field can rewrite them through the IV. An item URI starts with a guessable `https://host`, so a hostile server, or a hostile edit of the cache file, can point a real item at another host | `cipherstring.rs` `CipherString::new` (2 or 3 parts), `decrypt_common_symmetric` (`if let Some(mac)`) | Patch: require the MAC. Plus first-fill confirmation per item and host (D2) |
| F3 | Medium | KDF parameters come from the server's prelogin answer with no floor (`NonZeroU32` only; Argon2 parameters through `unwrap()`). A hostile server can ask for one iteration at login and receive a master password hash that is cheap to brute force | `identity.rs` `Identity::new`; `actions.rs` `login` | Patch: refuse a KDF below Bitwarden's documented minimums. Login happens once |
| F4 | Medium | Organization keys are RSA-OAEP ciphertexts with no signature. The server knows the account's public key, so it can add a key it chose and then deliver whole items it controls (name, URI, user, password) | `actions.rs` `unlock`; `cipherstring.rs` `decrypt_locked_asymmetric`; `api.rs` `sync` | Not fixable in the client alone. First-fill confirmation (D2); residual |
| F5 | Medium | Fields are encrypted one by one under the same key with no binding to their place. Without a per-item key the server can swap ciphertexts between fields and items (a password shown as a name, the URI of one item on another) | `db.rs` `Entry`; `bin/rbw/commands.rs` `decrypt_*` | Panel never fetches anything named by vault data; first-fill confirmation (D2); residual |
| F6 | Medium | The agent socket has no authentication (no `SO_PEERCRED`, no token). Protection is the 0700 runtime directory. While unlocked, any process of the user can ask for the decryption of any cipher string of the cache file | `bin/rbw-agent/sock.rs`, `agent.rs` `handle_request` | Short lock timeout, lock on session lock and on exit; residual, stated |
| F7 | Medium | The pinentry program is a path read from `config.json` at every prompt. A process of the user can replace it and collect the master password. The same file sets the server URLs | `config.rs`; `bin/rbw-agent/actions.rs` `config_pinentry` | Berilo checks the profile's config before every unlock; residual, stated |
| F8 | Low | Only keys and the pinentry buffer live in locked, zeroized memory (`locked::Vec`, 4096 bytes). Decrypted fields are plain `String`s in the agent, in the socket's JSON and in the client; the API key secret is copied into a `String`. If `mlock` fails the agent prints one line and goes on | `locked.rs`; `bin/rbw-agent/actions.rs` `decrypt_cipher`, `api.rs` `register` | Berilo asks for one field at a time and holds it in its own locked buffer; residual inside `rbw` |
| F9 | Low | Text is written into the Assuan stream unescaped (`SETDESC {desc}`, `SETERROR {err}`), and the error text can come from the server | `pinentry.rs` `getpin` | `berilo-pinentry` never renders `rbw`'s text and serves one `GETPIN` per process |
| F10 | Low | The cache file is written in place with the default mode (`File::create`), not atomically (`XXX need to make this atomic`); it holds the access and refresh tokens in clear | `db.rs` `save`, `save_async` | Directory is 0700. Stolen disk: residual, stated |
| F11 | Low | `rbw get <uuid>` falls back to a search by name when no item has that id | `bin/rbw/commands.rs` `find_entry` | Berilo lists right before the fill and refuses an id that is no longer listed |
| F12 | Low | The agent always serves an SSH agent socket; a request there starts a master password prompt with the environment of the last client | `bin/rbw-agent/ssh_agent.rs`, `actions.rs` `get_ssh_public_keys` | `berilo-pinentry` refuses a prompt Berilo did not ask for |
| F13 | Low | Hostile data can panic a task (`ty[0] - b'0'` underflow in debug builds, a key shorter than 64 bytes, more than 4096 bytes into `locked::Vec`, `unwrap()` on Argon2 parameters). Each request runs in its own task, so one request dies, not the agent | `cipherstring.rs`, `locked.rs`, `identity.rs` | Every `rbw` call has a timeout and a typed failure |
| F14 | Low | `rbw list --raw` gives each item's URIs without their match type, so `never` and `exact` set in Bitwarden are lost | `bin/rbw/commands.rs` `DecryptedListCipher` | Berilo uses its own, stricter matching; noted |
| F15 | Info | Protocol version constant is `(major + minor + patch) * 1_000_000`; 1.15.0 and 2.14.0 collide | `protocol.rs` `VERSION` | Berilo checks `rbw --version` exactly |
| F16 | Info | Server answers that fail to parse are logged whole at `warn` into `~/.local/share/<profile>/agent.err`; a request line that fails to parse is echoed in the error | `api.rs`, `bin/rbw-agent/sock.rs` | No client secret in them; Berilo never sends `Encrypt` |
| F17 | Info | No certificate pinning; system roots through `rustls-native-certs` | `api.rs` `reqwest_client` | Usual for a client; stated |

Checked and found sound:

- Unlock is local. The master password goes pinentry → agent in a locked buffer, through the KDF with
  the parameters stored at login, to decrypt the protected key; a wrong password is told by the MAC.
  Nothing is sent. Only `login` and `register` send a credential.
- Key derivation matches Bitwarden's: PBKDF2-SHA256 or Argon2id (salt SHA-256 of the email), HKDF-SHA256
  expand to an encryption and a MAC key, AES-256-CBC with HMAC-SHA256 checked before decryption
  (`hmac::Mac::verify`, constant time), RSA-2048 OAEP-SHA1 for organization keys.
- The agent sets `PR_SET_DUMPABLE` to 0 (no ptrace by another process of the user, no core dump), keeps
  runtime, cache and data directories at 0700 and forces the mode on existing ones.
- Master password reprompt is enforced in the agent from its own sync, not from the cache file.
- `rbw unlocked` does not start the agent or a prompt. `rbw add` reads the password from standard input
  when it is not a terminal, so no editor and no temporary file. `rbw code` computes the one-time code
  inside the client; the seed does not leave `rbw`.
- `unsafe` only in `debugger.rs` (`prctl`, and `ptrace` and `setrlimit` on macOS); no switch that turns
  TLS verification off; `deny.toml` bans
  `openssl-sys`. RNG is `rand` 0.9 `rng()` for IVs and `OsRng` for RSA signing.

### Interface facts Berilo depends on

| Fact | Source |
|---|---|
| `RBW_PROFILE=x` moves config, cache, data and runtime to `rbw-x` directories; one agent per profile | `dirs.rs` `profile` |
| `RBW_AGENT` names the agent binary the client starts | `bin/rbw/commands.rs` `run_agent` |
| Every command but `unlocked`, `config` and `stop-agent` starts the agent and, when locked or logged out, a pinentry | `commands.rs` `unlock`, `ensure_agent` |
| Pinentry is run as `<pinentry> --timeout 0 [--ttyname T] [--display D] [--no-global-grab]`; it inherits the agent's environment plus the client's values of `WAYLAND_DISPLAY`, `XDG_SESSION_TYPE`, `DBUS_SESSION_BUS_ADDRESS`, `PINENTRY_USER_DATA` and eight more | `pinentry.rs`, `protocol.rs` `ENVIRONMENT_VARIABLES` |
| Assuan sent: `SETTITLE rbw`, `SETPROMPT`, `SETDESC`, optional `SETERROR`, `GETPIN`, then standard input closes. Expected: one `OK` per line plus the greeting, `D <percent-encoded>`, or `ERR 83886179` for cancel. Reply buffer 4096 bytes | `pinentry.rs` |
| Prompts: `Master Password` (login, unlock, reprompt), `API key client__id`, `API key client__secret`, and one per two-factor provider | `bin/rbw-agent/actions.rs` |
| `list --raw`: JSON array of `{id, name, user, folder, uris, type}` | `commands.rs` |
| `get <uuid> --field password` prints the password and a newline; `code <uuid>` prints the code | `commands.rs` `display_field`, `code` |
| `lock_timeout` counts from the last request that needed the key; default 3600 s; 0 is replaced by the default | `agent.rs`, `config.rs` |
| Features: `clipboard` (default) pulls `arboard`; without it the agent refuses `ClipboardStore` | `Cargo.toml` |

### Licence and dependencies

- `rbw`: MIT. `deny.toml` allows MIT, BSD-2-Clause, BSD-3-Clause, Apache-2.0, ISC, Unicode-3.0, MPL-2.0,
  Zlib, and OpenSSL for `ring`. Nothing there limits building or using it in the suite.
- Crypto: RustCrypto (`aes` 0.8.4, `cbc` 0.1.2, `hmac` 0.12.1, `sha2` 0.10.9, `sha1` 0.10.6, `pbkdf2`
  0.12.2, `hkdf` 0.12.4, `argon2` 0.5.3, `rsa` 0.9.9, `pkcs8` 0.10.2), `zeroize` 1.8.2, `region` 3.0.2
  for `mlock`; TLS `rustls` 0.23.35 with `ring` 0.17.14.
- Advisories that match the tag's lockfile on 2026-12-20: 36 over 18 crates.

| Crate (locked) | Advisories | Reach in `rbw` |
|---|---|---|
| `rustls` 0.23.35, `rustls-webpki` 0.103.8 | 9 (see F1) | Every connection to the server |
| `rsa` 0.9.9 | RUSTSEC-2023-0071 (Marvin timing) | Decryption of organization keys; local, no network oracle. Ignored upstream with that reason. No patched 0.9 |
| `crypto-bigint` 0.5.5 | RUSTSEC-2026-0387 (timing) | Under `rsa`; same reach. Patched only in 0.7 |
| `serde_json` 1.0.147 | RUSTSEC-2026-0649, -0650, -0659 | Parses server answers and the cache file, always into typed structures |
| `quinn-proto` 0.11.13, `quinn-udp` 0.5.14 | 9 | In the lock through `reqwest`; HTTP/3 is not enabled in the features `rbw` sets |
| `bytes` 1.11.0, `tokio` 1.48.0, `rustix` 1.1.3, `url` 2.5.7, `anyhow` 1.0.100, `rand` 0.8.5 and 0.9.2, `quick-xml` 0.37.5, `curve25519-dalek` 4.1.3 | 1–2 each | No path found from hostile input to the affected function; not proven absent |
| `daemonize` 0.5.0, `humantime` 2.3.0, `pin-utils` 0.1.0 | Unmaintained | — |

A refreshed lockfile clears all of them but `rsa`, `crypto-bigint` and the unmaintained three, as far as
semver-compatible releases exist; the build unit records what is left.

## Limits

- Nothing was installed, built or run. No fuzzing. The packaged binary was not inspected: its
  dependency versions follow from the `PKGBUILD`.
- Not read: `api.rs` request and response types, `pwgen.rs`, TOTP parsing, and the `edit`, `remove`,
  `generate` and `history` commands.
- Advisory text was read for the nine quoted by number in F1 and for `serde_json`, `rand`,
  `crypto-bigint`, `bytes` and `url`; the others by title only.
- Whether an attacker can obtain a valid chain under `emSign Root CA - G1` today rests on the advisory's
  statement that the intermediates' keys are public. It was not tested.
- Whether the author's Bitwarden account uses an encryption type `rbw` does not implement (type 7 or
  later fails closed with `UnimplementedCipherStringType`) is unknown until the first `rbw sync`.
- F2 to F5 describe what the code accepts. No attack was run.
