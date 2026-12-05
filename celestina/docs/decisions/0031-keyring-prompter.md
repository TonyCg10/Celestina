# ADR 0031: The shell serves the keyring's prompter behind the `keyring` duty

- **Date:** 2026-12-04
- **Status:** proposed
- **Relates to:** [0021](0021-polkit-agent.md) (the polkit agent, whose card
  the keyring's follows), [0008](0008-claim-free-names-only.md) (names are
  claimed only when free)

## Context

`gnome-keyring-daemon` asks for its passwords through the session bus: it
calls `org.gnome.keyring.SystemPrompter`, which D-Bus normally starts as
`gcr-prompter`, a GTK dialog. The author asked on 2026-12-04 for the shell to
draw that prompt with the polkit card's look (unit `CEL-I-047`; third-wave
preview, keyring card, approved the same day). The protocol is gcr 3.41.2's:
the daemon calls `BeginPrompting`, `PerformPrompt` and `StopPrompting` on the
prompter; the prompter calls `PromptReady` and `PromptDone` back on the
daemon's callback object and seals the password with the `sx-aes-1` exchange
(Diffie-Hellman on the 1536-bit IKE group, HKDF-SHA256, AES-128-CBC).

## Decision

1. **Leaves shared, state machines apart.** The keyring reuses the secret
   field, the non-dumpable window, the keyboard proof clock and the prompt
   host of polkit's prompt. It does not merge with `PolkitState`: that one is
   bound to a request, a PAM helper and attempts, while a keyring session has
   several prompts driven by the daemon, two fields and a checkbox.
2. **The two prompts never hold the keyboard together.** `PromptHost` gains
   `prompt_elsewhere`; each prompt waits while the other's card is up, and
   every gate that asked whether a polkit prompt held the keyboard asks
   whether either does (`prompt_claims_keyboard`).
3. **The duty `keyring` is off by default** and fails closed (a value that is
   neither `"on"` nor `"off"` reads as off), until `VAL-CEL-I-047` passes, as
   `lock` and `polkit` were until ADR 0026. Off means no connection and no
   claim on the name: D-Bus starts `gcr-prompter` as before.
4. **Only the owner of `org.gnome.keyring` is obeyed.** The shell asks for the
   prompter's name with no flags (queued, never replaceable): while a running
   `gcr-prompter` holds it the shell waits, and it takes the name when that
   one quits. Any other caller gets `AccessDenied` at once. The pinentry of
   GPG is refused (the author, 2026-12-04).
5. **The password is moved, never copied.** The card owns the typed secrets;
   submit moves the first into the reply; the bus thread writes it into one
   zeroed buffer and seals it. Neither `Message`, the bus module nor the
   command surface names a secret type (`tests/keyring_guards.rs`).
6. **A locked session shows no card.** The card is taken down without an
   answer when the lock is requested, and comes back, empty, after the unlock.
7. **Outgoing calls never start a service** (`NoAutoStart`): the calls go to
   the daemon that called, never to a name D-Bus could start.
8. **The properties of `PromptReady` are variants inside variants.** gcr's
   prompter wraps each property value in a variant inside the `v` of the
   `a{sv}` and its client unwraps twice, so a once-wrapped `password-strength`
   reads as 0 and the daemon asks "store passwords unencrypted?" even after a
   non-empty new password. The worker wraps twice (found by the real-daemon test of
   `CEL-I-047.3`; the plan's protocol text does not say it). `PerformPrompt`
   from the daemon is wrapped once.

## Crates

The exchange adds `crypto-bigint` (the group's modular exponentiation in
constant time), `hkdf`, `sha2`, `aes` and `cbc` to the shell crate; `getrandom`
was already there. Each carries the comment in `Cargo.toml` that says what it
is for.

## Consequences

- The keyring's sources and guards belong among the sensitive paths of
  `docs/standards/verification.md` and `scripts/landing-tiers.toml`, so a
  landing that touches them runs the critical tier; a suite unit of its own
  adds them, because a `celestina:` landing cannot change suite files.
- Unseen until the author's live check: the card drawn by niri, a running
  `gcr-prompter` handing the name over, the pinentry (refused), and the
  daemon's own strings on the card.

## Revisit when

- A caller other than the daemon's owner gets a prompt shown or an answer.
- The password appears in a log, a message or a copy.
- With the duty off the shell holds the prompter's name.
- A third prompt (an encrypted disk's unlock, say) arrives: the card then
  deserves a shared component with polkit's.
