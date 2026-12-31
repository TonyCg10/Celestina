# Session fallback for the forked niri

Approved by the author on 2026-12-31. Unit `CEL-I-076`.

## Goal

A failure of the forked niri does not send the author back to the greeter with
no way in. Not goals: the greeter (already on `/usr/bin/niri` with `agreety`
behind it), the shell inside the rescue, older builds of the fork.

## Facts

- A bad `config.kdl` does not stop niri: it starts with the default config
  (`src/main.rs` of the fork).
- A missing soname, a panic or a GPU failure at start does, and nothing was
  behind it.
- `/usr/bin/niri` does not load the author's `config.kdl` (fork options).
- The fork's `libdisplay-info` crate stops before 0.5.

## Approaches

| | What | Covers | Misses |
|---|---|---|---|
| Probe, then exec | `niri --version` first | missing libraries | panic, GPU |
| **Supervisor (chosen)** | run the fork as a child, rescue on an early error | both | a live black screen |
| Failure marker | next login rescues | both | costs one failed login |

The supervisor is completed by a manual rescue (greeter entry and flag) for
what no automation sees.

## Design

- `celestina-niri-session` starts the fork in the foreground. It exits with the
  fork's status on success, on `TERM` or after 20 s; otherwise it writes why to
  `$XDG_RUNTIME_DIR/celestina-rescate.motivo` and execs `/usr/bin/niri
  --session -c rescate.kdl`, without `-c` when the profile is missing.
- The drop-in sets `NotifyAccess=all`: `READY=1` comes from the child.
- `rescate.kdl` uses stock options only; kitty shows the notice.
- `rescate.desktop` sorts after `niri.desktop`, which the greeter preselects.
- The hook aborts an upgrade whose `libdisplay-info` files are not `.so.4`.

## Extension, asked and approved on 2026-12-31

- Order: fork, then `niri.prev`, then rescue, with a 20 s failure window.
  `niri.prev` is a hard link the supervisor makes once the fork has lasted 10
  minutes (the author's choice after the review: a black screen cut short must
  not replace the good copy).
- On the previous copy a notification says so.
- The rescue opens a menu (approved preview, variant B, 2026-12-31): previous
  copy, rebuild, undo one of the last five `pacman.log` upgrades from the cache
  (the author's choice after the review; all or nothing, and only what is still
  as the upgrade left it),
  full error, terminal, reboot.
- The hook lists `Install` too: a new soname is new paths.

## Unverified

The hook against a real upgrade (no 0.5 exists to try) and the rescue on a real
TTY (the author's validation).
