# Celestina decisions

Accepted shell decisions and their falsifiers live here, one record each. ADR
0001 to 0009 are the decisions of the CEL-1 design's §10; ADR 0010 to 0015 are
the decisions of the parity program's §10; ADR 0016 is the one of the
CEL-2-K design's §9; ADR 0017 to 0019 close the connectivity unit's
decisions D1 to D4 (CEL-2-F); ADR 0020 records the decisions of CEL-2-J's
plan; ADR 0021 is the polkit agent's (CEL-2-I) and ADR 0022 records the session
lock's decisions H-1 to H-18 (CEL-2-H); both numbers are provisional until
landing; ADR 0029 records the secret path of the network and Bluetooth design
(`CEL-I-024`), its number provisional too; a session writes them `proposed`,
and the author sets them `accepted`.
Open questions belong to the
[discussion queue](../discussions/README.md).

| ADR | Status | Decision |
|---|---|---|
| [0001](0001-pure-rust-shell-on-wayland.md) | accepted | A pure Rust shell on Wayland, for niri only |
| [0002](0002-halted-qt-shell-is-history.md) | superseded | The halted Qt shell is history at `celestina-qt/`; salvage is by copy (superseded by 0023) |
| [0003](0003-no-dock.md) | accepted | No dock (amended 2026-11-28 and 2026-11-29: the corner and then the shelf of minimized windows are not one; 2026-12-27: nor are the windows kept in the Island) |
| [0004](0004-femtovg-behind-a-painter.md) | accepted | femtovg behind a Painter contract |
| [0005](0005-cosmic-text-only-text-stack.md) | accepted | cosmic-text is the only text stack |
| [0006](0006-tokens-are-data.md) | accepted | Tokens are data |
| [0007](0007-focus-policy.md) | accepted | No keyboard at rest, on demand for a page, exclusive for the launcher |
| [0008](0008-claim-free-names-only.md) | accepted | Claim well-known names only when free |
| [0009](0009-one-process-one-loop.md) | accepted | One process, one loop, worker threads |
| [0010](0010-parity-program-in-thirteen-units.md) | accepted | The parity program is delivered in thirteen units, A to M |
| [0011](0011-duties-switched-on-one-by-one.md) | accepted | Duties are switched on one by one, off while Noctalia holds them |
| [0012](0012-bar-one-surface-per-output.md) | accepted | The bar is one surface per output with the Island in the centre zone |
| [0013](0013-everything-is-a-piece.md) | accepted | Everything the bar holds is a piece behind one contract |
| [0014](0014-lock-and-polkit-carry-over.md) | accepted | Lock and polkit carry ADR 0004 and 0005 over, with their own review |
| [0015](0015-clock-rests-at-minutes.md) | accepted | The clock rests at minutes; seconds run only while the Island is open |
| [0016](0016-weather-is-the-only-network-and-manual.md) | proposed | The weather is the only network use and its location is manual (Decision 3 amended 2026-11-25: a location alone starts the weather worker) |
| [0017](0017-connectivity-popups-are-island-pages.md) | proposed | A connectivity piece opens an Island page, not a popup surface |
| [0018](0018-connectivity-reads-state-and-offers-a-closed-action-list.md) | proposed | Connectivity state is read, and the shell sends only a closed list of actions (the action list amended by 0029) |
| [0019](0019-connectivity-secrets-never-pass-through-the-shell.md) | superseded | No secret passes through the shell (superseded by 0029; its journal rule stays there) |
| [0020](0020-phone-and-bubbles.md) | accepted | Phone and bubbles: Melibea v1 by default with a per-action v2 hint, an absent socket is a state, one selector for the bubbles (amended 2026-11-28: the corner replaces the bar piece; 2026-11-29: the shelf replaces the corner; superseded in that by 0034) |
| [0021](0021-polkit-agent.md) | proposed | The shell is the session's polkit agent behind the `polkit` duty, on by default since 0026 (number provisional) |
| [0022](0022-session-lock.md) | proposed | The session lock is three processes, locked on every failure, with the PAM verdict as its only way out; on by default since 0026 (number provisional) |
| [0023](0023-qt-shell-retired.md) | accepted | The Qt shell is retired and removed from the tree; supersedes 0002 (number provisional) |
| [0024](0024-cutover-defaults.md) | accepted | The cutover's defaults: every shipped duty on, the clipboard failing closed, a protected start quiet, no `bar` duty (the lock and polkit defaults amended by 0026) |
| [0025](0025-caffeine-inhibits-idle-only.md) | accepted | Caffeine inhibits idling only; a suspend asked for by hand goes through |
| [0026](0026-lock-and-polkit-on-by-default.md) | proposed | The lock and the polkit agent are on by default and fail closed; amends 0024, 0021 and 0022 on the default |
| [0027](0027-window-capture.md) | accepted | The mini mission control captures each window once per opening; reverses the 2026-10-17 decision against per-window capture for that menu only; amended by 0028 for the shelf only |
| [0028](0028-shelf-pictures.md) | proposed | The shelf of minimized windows keeps one still picture of each window, asked once while listed; amends 0027 for the shelf only; amended by 0034 |
| [0029](0029-connectivity-secrets-travel-beside-the-action.md) | proposed | A Wi-Fi password travels inline beside a checked action, with no secret agent; the action list grows; supersedes 0019 and amends 0018 (number provisional) |
| [0030](0030-menu-pictures-outlive-their-menu.md) | proposed | The last picture of each window outlives its menu and stands in at the next opening until the new one comes; amends 0027 on release |
| [0031](0031-keyring-prompter.md) | proposed | The shell serves the keyring daemon's prompter behind the `keyring` duty, off by default; only the daemon's owner is obeyed (number provisional) |
| [0032](0032-portal-access-dialog.md) | proposed | The shell serves the portal's access dialog behind the `access` duty, off by default; a request that cannot be shown is an error, never a stored no |
| [0033](0033-networkmanager-secrets-are-asked-by-the-shells-agent.md) | proposed | The shell is NetworkManager's secret agent behind the `nm_secrets` duty, off by default; it stores nothing and the same profile is updated; amends 0029 |
| [0034](0034-kept-windows-live-in-the-island.md) | proposed | Minimized windows live in the Island as a numbered stack that opens their thumbnails; the left shelf and the drop zone are retired; amends 0003, 0020 and 0028 (number provisional) |

New records use the suite [decision template](../../../docs/templates/decision.md).
