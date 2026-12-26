# ADR 0033: NetworkManager's secrets are asked by the shell's agent

- **Date:** 2026-12-25
- **Status:** proposed
- **Amends:** [ADR 0029](0029-connectivity-secrets-travel-beside-the-action.md):
  decision 1 (the shell registers no secret agent), decision 8 (a changed
  password joins as a new profile) and its first Alternative.
- **Relates to:** [0031](0031-keyring-prompter.md) and
  [0032](0032-portal-access-dialog.md) (the card's family and its wiring)

## Context

ADR 0029 left the shell without a NetworkManager secret agent because the
author had no use for one. On 2026-12-25 the author asked for the suite to
replace the GTK dialogs of other programs, `nm-applet`'s password dialog among
them, so that `nm-applet` can leave the session (unit `CEL-I-072`, preview
variant A approved the same day; spec
`docs/superpowers/specs/2026-12-25-celestina-nm-secrets-design.md`).

NetworkManager asks a registered agent when a stored secret fails, when a
profile stores none, and when a VPN server wants another step. It asks at any
time, for any connection.

## Decision

1. **The shell is the session's secret agent.** On the system bus it serves
   `/org/freedesktop/NetworkManager/SecretAgent` and registers with VPN hints.
   It obeys only the unique owner of `org.freedesktop.NetworkManager`; any
   other caller gets `PermissionDenied` and no card.
2. **The shell stores nothing.** `SaveSecrets` and `DeleteSecrets` get an empty
   reply. A secret whose flags keep it out of the profile is asked every time.
   This answers ADR 0029's question of where an agent would store secrets.
3. **The same profile is updated.** NetworkManager keeps the secret it gets in
   the profile it asked for. While the agent is registered, a saved row of the
   Network sheet joins plainly and never replaces its profile (`rejoin`), so
   the profile's own settings survive a changed password. With the duty off or
   the registration refused, ADR 0029's decision 8 stands.
4. **An unsaved network's first password stays in the sheet's step** (ADR 0029
   decisions 3 and 4). If it is wrong, NetworkManager asks the agent.
5. **The secret moves once.** From the card's field into a `SecretReply` and
   into the one D-Bus reply. The type has no `Debug`, `Display`, `Clone` or
   `Serialize` and its module writes no journal line;
   `celestina/tests/nm_secret_guard.rs` reads it. Stored secrets that
   NetworkManager sends along are dropped unread, and a held request keeps its
   header without the body.
6. **A VPN is asked through its plugin, never by it.** The plugin's auth
   dialog runs only in external-UI mode, only when its `.name` file, its
   binary and every directory above them are root's and nobody else can write
   them, with a bare environment, no secret on its input, 5 s and 64 KiB. The
   shell draws the fields. A plugin without that mode gets `NoSecrets` and one
   notice.
7. **Four prompts never hold the keyboard together.**
   `App::prompt_claims_keyboard` covers polkit, keyring, access and this card.
8. **No card while locked.** A card up when the session locks is wiped and
   answered `UserCanceled`; a request while locked gets `NoSecrets`. One
   notice per connection follows the unlock.
9. **The person not answering is `UserCanceled`; the shell not able to ask is
   `NoSecrets`**, after which NetworkManager may ask another agent.
10. **The duty `nm_secrets` is off by default** and fails closed, until
    `VAL-CEL-I-072` passes. Off means no connection and no registration.

The journal rule of ADR 0029 (its decision 6) holds for all of this code.

## Residual

- `zbus` copies the secret into its message buffer, and the message that
  carried NetworkManager's request held the profile's stored secrets. Neither
  copy is the shell's to wipe (ADR 0029, Consequences).
- A process of the same user can register an agent of its own and
  NetworkManager may ask it first. The shell cannot prevent that, and the card
  does not claim to be the only one.
- A process of the same user that may activate connections can make a card
  appear. The queue, 6 cards a minute and the pause after 3 unanswered cards
  bound it. The answer goes to NetworkManager, never to that process.
- The VPN server's message and a plugin's field labels are foreign text. The
  card shows the message as a quote with its own label.
- A plugin that asks for something that is not a secret, or for more than four
  secrets, gets only the first four secrets.

- NetworkManager takes one agent of an identifier per user. An interactive nest
  (`scripts/dev-session.sh`) reads the real `shell.json` and reaches the real
  system bus: with the duty on it registers too, and whichever shell registers
  first gets the cards. The other tries again, 2 s to 60 s apart, and takes
  over once the first is gone.
- A process that a VPN plugin's dialog starts itself is not killed with it.

## Consequences

- `celestina/src/nm_secrets`, `celestina/src/providers/nm_agent`, the pure model
  and their guards join the sensitive and security paths.
- The gate of the access card (queue, rate, pause) is now
  `celestina_shell::prompt_gate`, shared by both cards.
- There is no smoke phase for this duty: a nest reaches the host's system bus,
  so the phase would register with the author's own NetworkManager.
- `src/nm_secrets/duty.rs` is the fourth copy of the duty lifecycle (ADR 0032,
  Consequences); one generic duty is still left to a unit of its own.
- `cuprita-core` follows a join for 10 minutes instead of 2, because a card may
  wait 2 minutes in the middle of one and a new profile is saved only when its
  follower sees the join work.
- `nm-applet` leaves the session by the author's hand after the validation.

## Revisit when

- A caller other than NetworkManager gets a card shown or an answer.
- A secret is found in a log line, a `Debug` output, an argument, an
  environment variable or a file.
- The author needs a VPN whose plugin has no external-UI mode, or secrets kept
  per user.
