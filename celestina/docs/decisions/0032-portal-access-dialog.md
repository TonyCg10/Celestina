# ADR 0032: The shell serves the portal's access dialog behind the `access` duty

- **Date:** 2026-12-25
- **Status:** proposed
- **Relates to:** [0031](0031-keyring-prompter.md) (the keyring prompter, whose
  wiring this follows), [0021](0021-polkit-agent.md) (the polkit card's
  family), [0008](0008-claim-free-names-only.md) (names are claimed only when
  free)

## Context

`xdg-desktop-portal` asks a backend to show the permission dialog for camera,
screenshot, location, wallpaper and the rest (`org.freedesktop.impl.portal.Access`).
The only backend is gtk's, which names the app by its own text and stores "no"
for any response but 0. The author asked on 2026-12-25 for the shell to ask
with the polkit card's family (unit `CEL-I-071`, preview variant A approved the
same day; spec `docs/superpowers/specs/2026-12-25-celestina-portal-access-design.md`).

## Decision

1. **Leaves shared, states apart.** `PromptClock`, `PromptHost`, polkit's
   surface and input helpers and the non-dumpable window are reused.
   `AccessState` is its own type, as `KeyringState` is: one request, no
   secret, a deferred reply.
2. **Three prompts never hold the keyboard together.**
   `App::prompt_claims_keyboard` covers polkit, keyring and access; each
   host's `prompt_elsewhere` is true while either other card claims.
3. **A request that cannot be shown is an error, never a "no".** Every ending
   that is not the person's answer replies `org.freedesktop.DBus.Error.Failed`
   (spec §4.6), because the portal stores a refusal for any response code.
4. **Non-modal keeps the exclusive keyboard and its proof.** It only drops the
   scrim and uses a centred surface the card's size.
5. **The rollback is the author's.** The shell ships
   `celestina/contrib/xdg-desktop-portal/celestina-shell.portal` and installs
   nothing; the `portals.conf` line and the portal restart are the author's
   step after `VAL-CEL-I-071` (spec §4.8).
6. **The duty `access` is off by default** and fails closed (a value that is
   neither `"on"` nor `"off"` reads as off), until `VAL-CEL-I-071` passes
   (the author's answer of 2026-12-25). Off means no worker, no connection and
   no claim on `org.freedesktop.impl.portal.desktop.celestina-shell`.
7. **Only the owner of `org.freedesktop.portal.Desktop` is obeyed.** Any
   other caller gets `AccessDenied` and no card. The app's name comes only
   from a root-owned `.desktop`; the request's own labels and icon are never
   shown.

8. **The guard waits for quiet.** A key pressed inside the 400 ms guard is
   dropped and starts it again, at most 2 s after the keyboard came (the
   author's decision of 2026-12-25). Polkit's and the keyring's guard stays
   fixed: their cards take a password, which a stray key does not complete.

9. **A click needs a pointer that moved.** Either answer takes a click only
   when the pointer moved over the card after the guard and before the press
   (the author's decision of 2026-12-26, `CEL-I-072`). The first rule asked the
   pointer to leave the card and come back, and on screen the buttons looked
   dead. The compositor also tells a new place when the card moves under a
   pointer at rest, so one change alone does not count (two in a row do, which
   a hand cannot tell apart), and a change of the outputs or of the card's
   size starts the count again.

## Residual

- An unsandboxed client with `zwlr_virtual_pointer_v1` or
  `zwp_virtual_keyboard_v1` can still act on the card, as on polkit's
  (spec §4.5). Clients on niri's security-context socket get neither (spec
  fact F8). The card's guard, proof and pointer-movement rule stop what a client
  without those protocols could do.
- The guard absorbs a burst, not every stray press: one that comes after a
  400 ms pause, or 2 s after the keyboard came, counts. Clicks inside the
  guard are dropped and do not restart it.
- A pointer at rest since the card appeared answers nothing until it moves
  over the card, and nothing on screen says so; the keyboard answers
  meanwhile. Any two changes of place count, a nudge of the desk included,
  and a pointer already moving over the card as the guard ends answers with
  its first click. Two warps of the pointer by the compositor in a row, with no
  change of the outputs between them, count as well.
- A host app's id is the one xdp reads from its systemd scope, which the app
  can name itself: a host process can ask under another app's id and show
  that app's verified name.
- A host process that takes `org.freedesktop.portal.Desktop` is the owner the
  shell obeys and can raise cards.

Neither of the last two gives a host process more than it already has: it
can already write the PermissionStore itself.

## Consequences

- The access sources and guards belong among the sensitive paths of
  `docs/standards/verification.md` and `scripts/landing-tiers.toml`, and the
  `access` smoke phase among the blocking ones, as the keyring's.
- `src/access/duty.rs` is the third copy of the duty lifecycle beside
  `src/polkit/duty.rs` and `src/keyring/duty.rs`; they differ only in their
  worker and state types. Extracting one generic duty touches the two landed
  security paths, so it is left to a unit of its own.
- Unseen until the author's live check: the card drawn by niri, a real
  xdg-desktop-portal asking (no nest ran), a non-modal screenshot request,
  `choices` (no caller known).

## Revisit when

- A caller other than xdp's owner gets a card shown or an answer.
- An ending that is not a person's answer stores a refusal.
- With the duty off the shell holds the backend's name.
- A client grants without the person's press.
