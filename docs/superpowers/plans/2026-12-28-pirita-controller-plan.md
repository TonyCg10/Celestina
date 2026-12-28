# PIR-13 — controller mode per game (plan and design)

Request (author, 2026-12-28): choose Turmalina's Xbox mode per game from Pirita, without turning it on globally. Preview, variant A, approved on 2026-12-28: `/home/toni/CODIGO/previews/2026-12-28-pirita-mando/index.html`.

One delivery, one landing, unit PIR-13, ledger `docs/plans/active/2026-11-25-cel-tracks-docs.md`. Starts after PIR-12 is on `main`: rebase this branch first.

## Decisions

- Values: `Turmalina` (default, nothing changes), `Xbox`, `DualSense`. Inherited from the environment like any other setting; native programs have it too.
- The change lasts as long as the watcher asks for it. `turmalinad` owns the undo: a lease tied to the caller's bus name, dropped on release or when the name leaves the bus. The stored global value is never written.
- Two games: the newest lease wins; when it ends, the previous one applies, then the stored value.
- Turmalina absent or no DualSense: the game starts as today. No message while starting.
- Without isolation a game may see both pads (known limit of Xbox mode). No gyro, touchpad or adaptive triggers in Xbox mode.

## Chunks

| Chunk | What | Model, effort | Why |
|---|---|---|---|
| PIR-13.1 | Turmalina lease | Sonnet 5.6, medium | bus lifecycle, small |
| PIR-13.2 | Pirita setting and watcher | Sonnet 5.6, medium | follows existing setting pattern |
| PIR-13.R | final review | Opus 5.6, medium | cross-process state that must be undone |

## PIR-13.1 Turmalina

- `turmalinad/src/bus.rs`, interface `org.celestina.Peripherals1`: `lease_xbox(device: &str, on: bool)` and `release_xbox(device: &str)`; the holder is the message sender's unique name. Watch `NameOwnerChanged` for holders.
- New `turmalinad/src/xbox/lease.rs`: pure ordered list of (holder, on) per device; `effective(stored) -> bool`. The gamepad applies `effective` instead of the stored value; a `set xbox_mode` by the person while leased updates the stored value only.
- `turmalina-client/src/proxy.rs`: the two calls.
- Tests: order of two holders; release restores stored; holder leaving the bus releases; bus round trip.

## PIR-13.2 Pirita

- `pirita-core/src/settings.rs`: `ControllerMode { Turmalina, Xbox, DualSense }`, `BaseSettings.controller` (default `Turmalina`), `Field::Controller`. Old files load unchanged.
- `pirita-io`: new `controller.rs`: `hold(mode) -> Option<Hold>`: snapshot, first connected device with the Xbox capability, lease, wait up to 3 s until the snapshot shows the asked state. Any failure returns `None` and logs. `Hold` keeps its bus connection and releases on drop.
- `pirita/run`: hold before the sandbox is built (the sandbox hides the DualSense only if the virtual pad exists then), keep it until the game ends. Both Windows and native branches.
- Window: row `"Mando"` in `"Lanzamiento"` of the program page and the environment page, menu with the values of the preview and their second lines; detail `"Propio · se activa al jugar y vuelve a como estaba al cerrar"` when own; `"No disponible: Turmalina no está en marcha o no hay un DualSense conectado"` when there is nothing to lease. The snapshot is read off the UI thread.
- Tests: inheritance; menu texts; unavailable detail; hold with a fake bus; `check_fit` cases already covering both pages.

## Closing

`cargo fmt`, `python3 scripts/session-checks.py pirita` and `turmalina`, `/simplify`, evidence, final review, validation rows (`Xbox` in a Windows game and in a native one, `DualSense` with Turmalina's Xbox mode on, killing the watcher restores the pad). No smoke. After landing `turmalinad` must be restarted; say how.
