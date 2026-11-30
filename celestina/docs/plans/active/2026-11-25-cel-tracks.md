# CEL-TRACKS — The shell's standing design and improvement tracks

- **Opened:** 2026-11-25
- **Plan ID:** cel-tracks
- **Status:** active
- **Standing:** yes. Entries are added as the author proposes them, and the plan
  is not archived while the author keeps the tracks
- **Authorization:** the author approved
  [the standing-tracks design](../../../../docs/superpowers/specs/2026-11-24-celestina-standing-tracks-design.md)
  on 2026-11-24. The plan is opened by its first entry, `CEL-I-004`; its documents
  are committed by the suite plan
  [TRK-1](../../../../docs/plans/active/2026-11-25-cel-tracks-docs.md)
- **Scope:** celestina
- **Implementation checkpoint:** CEL-TRACKS
- **Author-validation checkpoint:** VAL-CEL-I-004 and each later entry's own row in [VALIDATION.md](../../../VALIDATION.md) (they do not block)

## Hypothesis

CEL-2 gave the shell every function the author needs, but its look and feel
are a base. Two tracks that never close can refine them one small unit at a
time:

- design (`CEL-D`): how the shell looks, moves and feels;
- improvements (`CEL-I`): small new functions of plugin size, and bugs.

Each unit is small enough for the author to try live the same day.

## Tangible outcome

Each entry lands as its own unit and, when it is visible or touchable, is
tried live by the author. A failed live check opens a corrective entry.

## Scope

- **Intake.** The author proposes an idea, a bug or a dislike in a sentence.
  Claude files it as an entry in the right track: design if it is how the
  shell looks or feels, improvements if it is something the shell does or
  fails to do.
- **Order.** Claude orders the entries by this rule:
  1. what breaks or blocks the author's live session;
  2. small and safe;
  3. large.

  Claude states the order in one line whenever it changes, and the author may
  correct it.
- **Units.** Each entry is one unit under the repository's rules. An entry that
  qualifies as a light unit (`docs/standards/verification.md`) uses the light
  lane ([ADR 0013](../../../../docs/decisions/0013-development-speed.md)).
- **Landings.** Claude asks the author to authorise the landings of the
  entries that are ready in batches, and each landing still needs that direct
  authorisation.
- **Documents.** Design notes and task plans live under `docs/superpowers/`
  and are committed by documents-only units of TRK-1.
- **Icons.** `celestina-style/icons/` is outside the `celestina:` commit roots,
  so a new icon lands in its own `celestina-style` unit.
- **Ids.** `CEL-D-NNN` and `CEL-I-NNN`. The kind is `milestone` for new
  behaviour, `maintenance` for polish without a behaviour change and `bug` for
  a fix.

## Exclusions

- New compositor features.
- Theming beyond the existing token schemes, in the first batch.
- Customize UI (a later entry).
- Any change that makes the bar or the Island slower to react, or regresses a
  CEL-2 live row.

## Build order

Current order (2026-11-25):

1. `CEL-I-004` (done);
2. `STYLE-ICONS-1`, then `CEL-I-006`, `CEL-D-001` and `CEL-D-006`;
3. `CEL-D-002` to `CEL-D-005`;
4. `CEL-I-003`.

`CEL-D-002` is the foundation of `CEL-D-003`, `CEL-D-005` and `CEL-I-003`.

## Implementation exit

Standing: the checkpoint stays open while the author keeps the tracks. Each
row closes on its own landing with its inventory and evidence.

## Change and commit ledger

| Unit | Commit prefix | Status | Files / areas | Diffstat | Intended change | Automated evidence | Author validation |
|---|---|---|---|---|---|---|---|
| CEL-I-004 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-004.numstat.tsv) | 28 files, +4409/-147 | Add the output and input device selector and per-application volume and mute to the volume popup ([design](../../../../docs/superpowers/specs/2026-11-25-celestina-cel-i-004-audio-design.md), [plan](../../../../docs/superpowers/plans/2026-11-25-celestina-cel-i-004-audio-plan.md)); needs `CUP-WPCTL-STATUS` of Cuprita; absorbs `CEL-I-005` | [evidence](../../evidence/2026-11-25-cel-i-004-audio.md) | VAL-CEL-I-004 |
| CEL-I-006 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-006.numstat.tsv) | 27 files, +1703/-57 | Add a Session piece at the end of the bar whose menu locks, suspends (lock and suspend), logs out, reboots and powers off, the last three asking first in an inline danger card (preview approved 2026-11-25, variant A) | [evidence](../../evidence/2026-11-25-cel-i-006-session-menu.md) | VAL-CEL-I-006 |
| CEL-D-001 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-001.numstat.tsv) | 21 files, +305/-174 | Show each Island tab as its page's icon instead of its title: nine equal pills, the open one in the accent fill with its icon in accent ink (preview approved 2026-11-25, variant A); needs `STYLE-ICONS-1` for `calendar` | [evidence](../../evidence/2026-11-25-cel-d-001-tab-icons.md) | VAL-CEL-D-001 |
| CEL-D-002 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-002.numstat.tsv) | 54 files, +5691/-322 | Add the capsule sheet: a bar capsule grows into the menu of the piece pressed (one open thing per output, OutBack morph, switching between the pieces of a capsule, the progressive blur where the sheet cuts the row, a spotlight under the open piece, scrolling), with the volume menu as its first content and its popup removed ([design](../../../../docs/superpowers/specs/2026-11-25-celestina-capsule-sheets-design.md), [plan](../../../../docs/superpowers/plans/2026-11-25-celestina-capsule-sheets-plan.md); preview approved 2026-11-25) | [evidence](../../evidence/2026-11-25-cel-d-002-capsule-sheets.md) | VAL-CEL-D-002 |
| CEL-D-003 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-003.numstat.tsv) | 60 files, +3133/-1713 | Replace the brightness and session popups and the Island pages the bar's pieces opened with capsule sheets; the level and session `xdg_popup` paths are removed, and the Island keeps its pages for `island open`, its tabs and notifications ([design](../../../../docs/superpowers/specs/2026-11-25-celestina-capsule-sheets-design.md), [plan](../../../../docs/superpowers/plans/2026-11-25-celestina-capsule-sheets-plan.md)) | [evidence](../../evidence/2026-11-25-cel-d-003-menus-as-sheets.md) | VAL-CEL-D-003 |
| CEL-D-004 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-004.numstat.tsv) | 18 files, +472/-40 | Add the date and the weather to the Island capsule beside the time, with the weather read whenever a location is set (ADR 0016 amended); a click on it opens the clock page, and the clock and weather pieces leave the default centre ([design](../../../../docs/superpowers/specs/2026-11-25-celestina-capsule-sheets-design.md), [plan](../../../../docs/superpowers/plans/2026-11-25-celestina-capsule-sheets-plan.md)) | [evidence](../../evidence/2026-11-25-cel-d-004-centre-capsule.md) | VAL-CEL-D-004 |
| CEL-D-005 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-005.numstat.tsv) | 28 files, +1277/-85 | Add the workspaces list sheet: one row per workspace with its windows' icons, the current one marked, a click focusing it; the wheel over the piece steps workspaces ([design](../../../../docs/superpowers/specs/2026-11-25-celestina-capsule-sheets-design.md), [plan](../../../../docs/superpowers/plans/2026-11-25-celestina-capsule-sheets-plan.md)) | [evidence](../../evidence/2026-11-25-cel-d-005-workspaces-list.md) | VAL-CEL-D-005 |
| CEL-I-003 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-003.numstat.tsv) | 18 files, +1527/-63 | Add the brightness of every monitor to the brightness popup when there are two or more: an All heading with the mean and a slider that sets every monitor with a reading, a divider, and one compact row per monitor with its model, slider and percent, the bar's own first (design §6.6; preview approved 2026-11-25, variant C) | [evidence](../../evidence/2026-11-25-cel-i-003-brightness.md) | VAL-CEL-I-003 |
| CEL-D-006 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-006.numstat.tsv) | 8 files, +209/-19 | Mute each application of the volume popup with a speaker button, struck through while muted, instead of an unlabelled switch, and dim the muted application's name (preview approved 2026-11-25, variant A) | [evidence](../../evidence/2026-11-25-cel-d-006-app-mute-button.md) | VAL-CEL-D-006 |
| CEL-I-007 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-007.numstat.tsv) | 9 files, +233/-27 | Fix the brightness rows jumping back after a drag: each row keeps the level the popup asked of it until its monitor reads that level back or one DDC settle passes, so the read-backs of the drag's earlier writes no longer show (the author's recording of 2026-11-25) | [evidence](../../evidence/2026-11-25-cel-i-007-brightness-hold.md) | VAL-CEL-I-007 |
| CEL-I-008 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-008.numstat.tsv) | 10 files, +311/-21 | Add the mouse wheel to every slider of the volume and brightness popups: one percent per notch, up raises, All moves every monitor with a reading, a slider with no level takes none (the author's request of 2026-11-25) | [evidence](../../evidence/2026-11-25-cel-i-008-slider-wheel.md) | VAL-CEL-I-008 |
| CEL-I-009 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-009.numstat.tsv) | 8 files, +197/-8 | Fix the single brightness slider jumping back after a drag (it holds its asked level like each monitor row) and the wheel over All not moving monitors whose levels round to the same mean | [evidence](../../evidence/2026-11-25-cel-i-009-brightness-gaps.md) | VAL-CEL-I-009 |
| CEL-D-007 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-007.numstat.tsv) | 16 files, +346/-149 | Replace the dimmed pieces around an open capsule sheet with full opacity and show a single pill on the open piece: its hover no longer overlaps the travelling indicator (the author's request of 2026-11-26; preview approved 2026-11-26, O1 and P1) | [evidence](../../evidence/2026-11-26-cel-d-007-focus-tweaks.md) | VAL-CEL-D-007 |
| CEL-D-008 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-008.numstat.tsv) | 55 files, +4399/-819 | Keep every piece of a capsule visible while its sheet is open: the capsule never narrows, the open piece leaves its slot without a gap and flies down as the menu's subtitle, which takes the piece's gestures; the sheet stops cutting the row (the painter keeps its blur) and the indicator pill goes (the author's request of 2026-11-26; whole-bar preview version 4 approved 2026-11-26) | [evidence](../../evidence/2026-11-26-cel-d-008-capsule-keeps-its-row.md) | VAL-CEL-D-008 |
| CEL-D-009 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-009.numstat.tsv) | 41 files, +1933/-863 | Replace the capsule sheet with a window of its own for each menu, as large as its content, grown out of its piece and lined up with its capsule's outer edge (the author's request of 2026-11-26; menu-window preview version 2 approved 2026-11-26) | [evidence](../../evidence/2026-11-26-cel-d-009-menu-windows.md) | VAL-CEL-D-009 |
| CEL-I-011 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-011.numstat.tsv) | 23 files, +1899/-178 | Fix tray icons that never resolved and tray menus that never opened | [evidence](../../evidence/2026-11-26-cel-i-011-tray-fixes.md) | VAL-CEL-I-011 |
| CEL-I-010 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-010.numstat.tsv) | 27 files, +862/-79 | Add removing any notification and clearing the whole list, and mark the history read when the page is seen (notifications preview variant A approved 2026-11-26) | [evidence](../../evidence/2026-11-26-cel-i-010-notifications.md) | VAL-CEL-I-010 |
| CEL-D-010 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-010.numstat.tsv) | 35 files, +1996/-1753 | Replace the menu window's fold and the open piece's flight with a close that blurs the window out towards its piece and a crossfade of the piece in the bar (the author's request of 2026-11-26; menu-close preview version 3 approved 2026-11-26) | [evidence](../../evidence/2026-11-26-cel-d-010-menu-close.md) | VAL-CEL-D-010 |
| CEL-I-012 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-012.numstat.tsv) | 63 files, +2944/-159 | Add the collapsible tray: a chevron at the tray's left end opens a 240 px window of the hidden apps, lined up with the right capsule's right edge, and every app's menu ends with an entry that hides it from the bar or shows it again (preview approved 2026-11-26, list G2; [design](../../../../docs/superpowers/specs/2026-11-26-celestina-notifications-tray-design.md), [plan](../../../../docs/superpowers/plans/2026-11-26-celestina-cel-i-012-plan.md)) | [evidence](../../evidence/2026-11-26-cel-i-012-collapsible-tray.md) | VAL-CEL-I-012 |
| CEL-I-013 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-013.numstat.tsv) | 16 files, +158/-9 | Fix the tray chevron's glyph off the centre of its plate and open its window centred under the chevron (the author's live test of 1.29.0 on 2026-11-26) | [evidence](../../evidence/2026-11-27-cel-i-013-chevron-fixes.md) | VAL-CEL-I-013 |
| CEL-I-014 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-014.numstat.tsv) | 19 files, +888/-26 | Add the launcher's quick clear: holding Backspace sweeps the query and empties it, a clear button sits in the field while it holds text, and Ctrl+Backspace and Ctrl+Delete delete a word in every field (preview approved 2026-11-26; [design](../../../../docs/superpowers/specs/2026-11-26-celestina-launcher-design.md), [plan](../../../../docs/superpowers/plans/2026-11-26-celestina-cel-i-014-plan.md)) | [evidence](../../evidence/2026-11-27-cel-i-014-quick-clear.md) | VAL-CEL-I-014 |
| CEL-I-015 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-015.numstat.tsv) | 23 files, +1558/-156 | Replace the launcher's search with one that reads the Spanish names and keywords of the desktop files, matches words in any order, a typo and Spanish category words, and ranks by how often and how recently each application is opened (preview approved 2026-11-26; [design](../../../../docs/superpowers/specs/2026-11-26-celestina-launcher-design.md), [plan](../../../../docs/superpowers/plans/2026-11-26-celestina-cel-i-015-plan.md)) | [evidence](../../evidence/2026-11-27-cel-i-015-search.md) | VAL-CEL-I-015 |
| CEL-I-016 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-016.numstat.tsv) | 21 files, +1445/-27 | Add the launcher's calculator: a typed expression shows its result as the first row, and Enter copies it to the clipboard and closes the launcher (preview approved 2026-11-26; [design](../../../../docs/superpowers/specs/2026-11-26-celestina-launcher-design.md), [plan](../../../../docs/superpowers/plans/2026-11-26-celestina-cel-i-016-plan.md)) | [evidence](../../evidence/2026-11-27-cel-i-016-calculator.md) | VAL-CEL-I-016 |
| CEL-I-017 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-017.numstat.tsv) | 18 files, +1186/-86 | Add scrolling to the launcher: every answer is listed instead of eight, the wheel scrolls the list, a keyboard move keeps the selected row in view, and a thin bar shows while it moves (preview approved 2026-11-26; [design](../../../../docs/superpowers/specs/2026-11-26-celestina-launcher-design.md), [plan](../../../../docs/superpowers/plans/2026-11-26-celestina-cel-i-017-plan.md)) | [evidence](../../evidence/2026-11-27-cel-i-017-scrolling.md) | VAL-CEL-I-017 |
| CEL-I-018 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-018.numstat.tsv) | 28 files, +705/-45 | Fix the missing key repeat: a held key repeats at the compositor's delay and rate in text fields, sliders, the launcher's rows and the menus' Up and Down, while keys that act on their press act once and the password fields of polkit and the lock do not repeat (found by `CEL-I-014` on 2026-11-27) | [evidence](../../evidence/2026-11-27-cel-i-018-key-repeat.md) | VAL-CEL-I-018 |
| CEL-D-011 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-011.numstat.tsv) | 41 files, +4986/-495 | Replace the banner cards with the Island growing into the notification and back, add the island position of the level display, and close a notification with a right click or the wheel (the author's request of 2026-11-26; Island notices preview variant A chosen 2026-11-26) | [evidence](../../evidence/2026-11-26-cel-d-011-island-notices.md) | VAL-CEL-D-011 |
| CEL-D-012 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-012.numstat.tsv) | 40 files, +2088/-130 | Add the launcher's tabs and grid: it opens on a Recents tab, offers All and a tab per group of applications, and shows any tab or search as a list or a six-column grid whose choice it remembers (preview approved 2026-11-26; [design](../../../../docs/superpowers/specs/2026-11-26-celestina-launcher-design.md), [plan](../../../../docs/superpowers/plans/2026-11-26-celestina-cel-d-012-plan.md)) | [evidence](../../evidence/2026-11-27-cel-d-012-tabs-grid.md) | VAL-CEL-D-012 |
| CEL-D-014 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-014.numstat.tsv) | 44 files, +2047/-1752 | Replace the open piece's lift and crossfade with the piece staying in its slot under the grey open pill at 80 % opacity, and give its gestures back to the piece (the author's request of 2026-11-27; menu drop preview version 3 approved 2026-11-27; [design](../../../../docs/superpowers/specs/2026-11-27-celestina-menu-drop-design.md), [plan](../../../../docs/superpowers/plans/2026-11-27-celestina-cel-d-014-plan.md)) | [evidence](../../evidence/2026-11-27-cel-d-014-piece-in-slot.md) | VAL-CEL-D-014 |
| CEL-D-015 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-015.numstat.tsv) | 21 files, +1254/-220 | Replace the switch between two menus of one capsule with one window that travels to the new menu's shape while its content changes, and open a menu on another capsule at once while the old one closes (the author's request of 2026-11-27; menu drop preview version 3 approved 2026-11-27; [design](../../../../docs/superpowers/specs/2026-11-27-celestina-menu-drop-design.md), [plan](../../../../docs/superpowers/plans/2026-11-27-celestina-cel-d-015-plan.md)) | [evidence](../../evidence/2026-11-27-cel-d-015-travelling-switch.md) | VAL-CEL-D-015 |
| CEL-D-013 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-013.numstat.tsv) | 52 files, +5218/-944 | Add the drop: a capsule menu window hangs from its piece as a round liquid drop on a thread that pinches off, opens into the window and goes back the same way, with the capsule, the drop and the window painted as one glass shape whose blur region follows it (the author's request of 2026-11-27; menu drop preview version 4, drop D1, approved 2026-11-27; [design](../../../../docs/superpowers/specs/2026-11-27-celestina-menu-drop-design.md), [plan](../../../../docs/superpowers/plans/2026-11-27-celestina-cel-d-013-plan.md)) | [evidence](../../evidence/2026-11-27-cel-d-013-drop.md) | VAL-CEL-D-013 |
| CEL-D-017 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-017.numstat.tsv) | 18 files, +542/-64 | Replace the menu window's alignment with its capsule's outer edge with a window that opens next to its piece (the author's request of 2026-11-27; menu placement preview rule B chosen 2026-11-27; [design](../../../../docs/superpowers/specs/2026-11-27-celestina-menu-drop-design.md), [plan](../../../../docs/superpowers/plans/2026-11-27-celestina-cel-d-017-plan.md)) | [evidence](../../evidence/2026-11-27-cel-d-017-menu-from-icon.md) | VAL-CEL-D-017 |
| CEL-D-016 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-016.numstat.tsv) | 69 files, +8808/-2283 | Replace the tray's app menu popups with capsule menu windows: a bar icon's menu comes out of its icon with the drop, a hidden app's menu unfolds as a card under its row while the other rows blur, submenus open inside the window and a tall menu scrolls (the author's request of 2026-11-27; la gota preview version 3 approved 2026-11-27; [design](../../../../docs/superpowers/specs/2026-11-27-celestina-menu-drop-design.md), [plan](../../../../docs/superpowers/plans/2026-11-27-celestina-cel-d-016-plan.md)) | [evidence](../../evidence/2026-11-27-cel-d-016-app-menus.md) | VAL-CEL-D-016 |
| CEL-D-018 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-018.numstat.tsv) | 16 files, +274/-4 | Add a spotlight on the wallpaper: the picture keeps its brightness in the bar's zone and dims to 30 % less between 52 and 200 px from the top, so the bar stands out (the author's request of 2026-11-28; bar presence preview version 6, variant W1 chosen 2026-11-28) | [evidence](../../evidence/2026-11-28-cel-d-018-wallpaper-spotlight.md) | VAL-CEL-D-018 |
| CEL-D-019 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-019.numstat.tsv) | 58 files, +5156/-613 | Replace the bar's bubbles with a corner of minimized windows: a concave scale in the bottom-left corner of every output opens into a blur-only radial with every window on one arc; a click restores, the wheel turns the arc, and a dragged window shows where it will land (Melibea M13; the author's request of 2026-11-27; drag-to-bubble preview version 9 approved 2026-11-28) | [evidence](../../evidence/2026-11-28-cel-d-019-corner-bubbles.md) | `VAL-CEL-D-019` |
| CEL-I-019 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-I-019.numstat.tsv) | 14 files, +284/-606 | Replace the launcher's hold-Backspace sweep with the plain key repeat, one character on the press and one on each repeat (the author's request of 2026-11-28; bar and workspaces preview version 1 approved 2026-11-28; [design](../../../../docs/superpowers/specs/2026-11-28-celestina-bar-and-workspaces-design.md), [plan](../../../../docs/superpowers/plans/2026-11-28-celestina-cel-i-019-plan.md)) | [evidence](../../evidence/2026-11-28-cel-i-019-plain-backspace.md) | VAL-CEL-I-019 |
| CEL-D-020 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-020.numstat.tsv) | 31 files, +1128/-60 | Replace each bar piece's hit area with a cell over the capsule's whole height and half the gap on each side, with a 32 px hover and open pill (the author's request of 2026-11-28; bar and workspaces preview version 1, H1 and the 32 px pill, approved 2026-11-28; [design](../../../../docs/superpowers/specs/2026-11-28-celestina-bar-and-workspaces-design.md), [plan](../../../../docs/superpowers/plans/2026-11-28-celestina-cel-d-020-plan.md)) | [evidence](../../evidence/2026-11-28-cel-d-020-hit-cells.md) | VAL-CEL-D-020 |
| CEL-D-021 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-021.numstat.tsv) | 36 files, +887/-92 | Replace the system load text with CPU and memory icons with meters and the connected Wi-Fi's signal bars with the wifi icon (the author's request of 2026-11-28; bar and workspaces preview version 1, S3 and N1, approved 2026-11-28; [design](../../../../docs/superpowers/specs/2026-11-28-celestina-bar-and-workspaces-design.md), [plan](../../../../docs/superpowers/plans/2026-11-28-celestina-cel-d-021-plan.md)) | [evidence](../../evidence/2026-11-28-cel-d-021-meters-wifi.md) | VAL-CEL-D-021 |
| CEL-D-024 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-024.numstat.tsv) | 19 files, +588/-301 | Fix the bar capsule growing half a device pixel while its menu is open: the menu glass reaches the renderer wound as the tree's rounded rects, so the half pixel inset of `CEL-D-013` goes, what hangs from a capsule is part of its outline and the capsule keeps its blur region (measured in the nest on 2026-11-29) | [evidence](../../evidence/2026-11-29-cel-d-024-capsule-growth.md) | VAL-CEL-D-024 |
| CEL-D-022 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-022.numstat.tsv) | 49 files, +3201/-105 | Add a mini mission control to the workspaces piece: a right click opens a menu window with this output's windows as icon and title tiles, one row per workspace, and a click on a tile focuses its window (the author's request of 2026-11-28; bar and workspaces preview version 1, M1, approved 2026-11-28; [design](../../../../docs/superpowers/specs/2026-11-28-celestina-bar-and-workspaces-design.md), [plan](../../../../docs/superpowers/plans/2026-11-28-celestina-cel-d-022-plan.md)) | [evidence](../../evidence/2026-11-28-cel-d-022-mission-control.md) | VAL-CEL-D-022 |
| CEL-D-025 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-025.numstat.tsv) | 15 files, +166/-6 | Fix the mission control's keyboard focus ring crossing a tile's caption: the ring goes around the whole tile (the author's request of 2026-11-29; focus on tiles preview, variant A, approved 2026-11-29) | [evidence](../../evidence/2026-11-29-cel-d-025-tile-focus-ring.md) | VAL-CEL-D-022 |
| CEL-D-026 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-026.numstat.tsv) | 10 files, +206/-6 | Fix the capsule menus not scrolling to the node the keyboard focuses: a menu taller than its window follows the focus (the author's request of 2026-11-29) | [evidence](../../evidence/2026-11-29-cel-d-026-menu-focus-scroll.md) | VAL-CEL-D-022 |
| CEL-D-023 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-023.numstat.tsv) | 43 files, +3957/-73 | Show a still picture of each window in the tiles of the mini mission control, taken once when the menu opens and kept only while it is on screen, from niri's per window capture; a tile without a picture keeps its icon (the author's request of 2026-11-28; bar and workspaces preview version 1, M1 with thumbnails, approved 2026-11-28; design and plan approved 2026-11-29; design `docs/superpowers/specs/2026-11-29-celestina-window-thumbnails-design.md`, plan `docs/superpowers/plans/2026-11-29-celestina-cel-d-023-plan.md`; [ADR 0027](../../decisions/0027-window-capture.md)) | [evidence](../../evidence/2026-11-29-cel-d-023-window-thumbnails.md) | VAL-CEL-D-023 |
| CEL-D-028 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-028.numstat.tsv) | 22 files, +866/-129 | Fix the tray menu cards: the other rows blur more the further they are from the open one, and in the hidden-apps window the card takes the window's height and the wheel scrolls the window before the app's menu (the author's request of 2026-11-29; blur and wheel preview version 2, curve D and wheel 1, approved 2026-11-29) | [evidence](../../evidence/2026-11-29-cel-d-028-tray-blur-wheel.md) | VAL-CEL-D-028 |
| CEL-D-030 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-030.numstat.tsv) | 23 files, +2854/-291 | Add the seams the shelf of minimized windows needs, with nothing visible: a picture drawn turned in perspective, an anchoring to the whole left edge, the bake of a window picture, a capture worker that serves the menu and the shelf without one cancelling the other, and niri's shelf event, drop-anchor actions and remembered tile sizes (the author's request of 2026-11-29; design `docs/superpowers/specs/2026-11-29-celestina-window-shelf-design.md` section 7, approved 2026-11-29; plan `docs/superpowers/plans/2026-11-29-celestina-cel-d-030-plan.md`) | [evidence](../../evidence/2026-11-29-cel-d-030-shelf-seams.md) | VAL-CEL-D-023 |
| CEL-D-029 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-029.numstat.tsv) | 12 files, +170/-14 | Fix the hidden-apps window leaving a row's menu card on screen until the next input when a second right click or the Menu key on that row folds it: the fold now asks for its frame (found by the nest check of CEL-D-028, 2026-11-29) | [evidence](../../evidence/2026-11-29-cel-d-029-tray-fold-repaint.md) | VAL-CEL-D-029 |
| CEL-D-027 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-027.numstat.tsv) | 63 files, +4495/-303 | Unfold a workspace in the workspaces list: a right click on a row widens the list and shows that workspace's windows as pictures arranged as macOS does, the other rows blurred by distance; the bar's surface grows while the list needs it (the author's request of 2026-11-29; workspace unfold preview version 3, approved 2026-11-29; [design](../../../../docs/superpowers/specs/2026-11-29-celestina-workspace-unfold-design.md), [plan](../../../../docs/superpowers/plans/2026-11-29-celestina-cel-d-027-plan.md)) | [evidence](../../evidence/2026-11-29-cel-d-027-workspace-unfold.md) | VAL-CEL-D-027 |
| CEL-D-031 | `celestina:` | done | [inventory](../../inventories/2026-11-25-cel-tracks/CEL-D-031.numstat.tsv) | 67 files, +9158/-4075 | Replace the corner of minimized windows with a shelf on the left edge of every output: one column of still pictures of the minimized windows turned in perspective, the newest on top, that hides behind the concave scale while a window covers its strip and comes back when the pointer reaches the corner, a window is dragged or a window is minimized; a click restores from the thumbnail (the author's request of 2026-11-29; visual organizer preview version 2, choices A1, P1 and F2, approved 2026-11-29; design `docs/superpowers/specs/2026-11-29-celestina-window-shelf-design.md`; plan `docs/superpowers/plans/2026-11-29-celestina-cel-d-031-plan.md`) | [evidence](../../evidence/2026-11-30-cel-d-031-window-shelf.md) | VAL-CEL-D-031 |

## Backlog

Entries that are not yet ledger rows, and entries recorded outside this
ledger.

- **Design (`CEL-D`):**
  - Tint the hover and press fills of the bar's pieces with the wallpaper's
    colours: the author's idea of 2026-11-25, to be a `CEL-D` entry after the
    capsule sheets (`CEL-D-002` to `CEL-D-005`).
- **Improvements (`CEL-I`):**
  - `CEL-I-001`: the lock and polkit default flip, landed as
    `CEL-2-M-LOCK-POLKIT` (1.15.0) in the
    [CEL-2 ledger](../archive/2026-10-16-cel-2-parity.md).
  - `CEL-I-002`: the smoke and CI hardening, landed as `SMOKE-REST`,
    `SMOKE-LOCK`, `OVERVIEW-SLOT-FLAKY`, `SMOKE-PHASES` and `SMOKE-ORDER` in
    the same ledger.
  - `CEL-I-005`: the device selector, merged into `CEL-I-004`.
  - `CEL-I-006`: the author asked for the session menu on 2026-11-25; it is a
    ledger row now.

This plan records intent; it grants no authority.
