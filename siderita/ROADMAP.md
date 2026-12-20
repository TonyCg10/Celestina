# Siderita implementation roadmap

- **Status:** idle
- **Active implementation checkpoint:** none
- **Related author validation:** `VAL-SID-G7`, `VAL-SID-04`, `VAL-SID-07`,
  `VAL-SID-11`, `VAL-SID-15`, `VAL-SID-17` and `VAL-SID-U1` in [VALIDATION.md](VALIDATION.md);
  none of them blocks implementation

`SID-M1` remains the next settled checkpoint after `SID-G7` and `SID-A1`, and
has no active execution plan; the roadmap is idle until a checkpoint is
opened.

## SID-H1 — Hardening after the monorepo audit (closed 2026-11-25)

The falsifiable problem, reproduced by the audit: a crafted archive whose
symlinks chain outward writes outside the folder the person chose; a copy
that loses a same-name race deletes the other writer's file; a move across
filesystems removes the source before its copy is durable; a restore from a
volume Trash ignores relative `Path=` records; and quitting kills write
workers mid-file. Undo, the Trash verbs and the device listings also block the
Qt thread.

The boundary is each promise's owner: `siderita-archive` for containment,
`siderita-ops` for the loss-free verbs, the controller for job lifecycle and
threading. The tangible outcome is the same verbs, with every reproduced
failure pinned by a regression test and no blocking work left on the Qt
thread.

The checkpoint closed on 2026-11-25; the next one is not opened. The plan is
[Hardening after the monorepo audit](docs/plans/archive/2026-09-26-hardening.md):
`SID-H1-A` (archive containment), `SID-H1-B` (loss-free verbs), `SID-H1-C`
(lifecycle, threading, the shared owners, documentation and accessibility)
and `SID-H1-D` (local Trash dates, waiting on a shared local-time owner),
which was never started and moved to the status's planned implementation
debt when the plan closed; the later rows, `SID-H1-E` to `SID-H1-U`, are the
corrections the landings and the author's reports found, the status trim
and this archive.
The findings are in
[the Siderita audit record](../docs/evidence/2026-09-26-monorepo-audit-siderita.md).

## SID-G7 — Shared reading surface in both text panes

The falsifiable problem the author demonstrated: Siderita opens text in two
places — the embedded Grafita editor and the quick look's text pane — and
neither gives a reader a line to refer to, a scroll position drawn by the suite,
or the text size they chose in Grafita. The quick look additionally reached for
raw `QtQuick.Controls` `ScrollView` and `TextArea`, which the architecture
baseline carries as debt.

The boundary is `grafita-core` for every document rule and Siderita's own `src/`
for the Qt marshalling, exactly as each host already adapts `DocumentSession`.
The tangible outcome is two text surfaces that number their lines, scroll with
the shared bar, report the caret's line and character column, honour the stored
text size, and retire two raw-control baseline rows instead of adding any.

The plan is
[Shared reading surface](docs/plans/archive/2026-08-04-shared-reading-surface.md).
It excludes a settings surface, any preference Siderita owns for itself, and the
components themselves, which are `STYLE-G7`'s.

## SID-A1 — Compressing and extracting archives

The falsifiable problem: Siderita could not open a `.zip` or make one. Every
other verb it owns is loss-free and cancellable, and the two archive verbs a
file manager is expected to have were simply absent, so the person left the
application to run `tar` by hand.

The boundary is a new pure crate, `siderita-archive`, beside `siderita-ops` and
holding the same guarantees: nothing existing is overwritten, nothing partial is
left claiming to be complete, and — the rule only an archive needs — no member
may be written outside the folder the person chose. The containers are pure
Rust, so an extraction never spawns a process and never depends on a tool being
installed. The tangible outcome is an extract verb and a compress verb on the entry
menu, running on the same progress surface and Cancel button a paste uses.

The plan is
[Compressing and extracting archives](docs/plans/archive/2026-08-18-archive-compression.md).
It excludes browsing inside an archive, encrypted or split containers, `.rar`
and `.7z`, and single-file `.gz`/`.xz`/`.zst`.

## SID-A2 — After the archive verbs

Everything in this checkpoint came from the author running the archive verbs on
their own session. The falsifiable problems were: a delete on another disk was
copying every byte to the home Trash instead of using that volume's own; the
sidebar lit two rows at once; a folded section forgot itself on every launch;
the unsaved-changes question was text over a scrim with nothing behind it; and
every file that was not a folder or media drew one generic page, including the
ones that carry their own picture.

The boundary is `siderita-ops` for the Trash rules, a new `siderita-embedded`
for reading an image out of a program, a song, a package or a book, and
Siderita's own `src/` and `qml/` for what the folder draws. The tangible outcome
is a delete that stays on its disk and is recoverable from there, one marked
sidebar row, folds that persist, a legible guard dialog, and a folder whose
files are told apart by family, by language and by the picture inside them.

The plan is
[After the archive verbs](docs/plans/archive/2026-08-19-after-the-archive-verbs.md).
It excludes reading a Windows executable for anything but its icon, and the
author's own pass on the live session, which is `VAL-SID-08`.

## SID-A3 — Pausing a job, and the register that belongs to the process

The author found the operations dock scoped to the tab that started a job — a
copy launched in one tab looked finished the moment they switched to another,
though it was still writing — and asked for a pause button the two prior
attempts at this surface had not offered.

Pausing rides on the cancellation token every write verb already holds and
already asks at each safe point, so `celestina-core` gained
`pause`/`resume`/`is_paused` and a blocking `is_cancelled` rather than a second
token threaded through two crates. The job register moved from each tab's
controller to one shared by the process. The tangible outcome is a job visible
and controllable from any tab, and Pausar/Reanudar next to Cancelar.

The plan is
[Pause and global scope](docs/plans/archive/2026-08-19-pause-and-global-scope.md).
It excludes pausing a delegated RAR/7z extraction, whose writer is another
process, and the author's own pass, which is `VAL-SID-09`.

## SID-A4 — What the window costs, and what it shows

The author asked for a performance audit. It measured rather than guessed, and
found two things worth fixing: a folder being written to spent 124 ms of CPU per
change even when nothing visible had changed — `beginResetModel` drops every
delegate — and resolving a launcher's icon cost 165 `stat` calls per cell with
no cache. Scanning and projecting were never the problem: 41.9 ms for 50 000
entries.

Checking the result turned up the rest: `Ctrl+V` did nothing in grid mode, the
crumbs named the previous folder, the heading needed three states rather than
two, and the content box agreed with neither the sidebar nor the info box about
where the window's edge is.

The plan is
[What the window costs, and what it shows](docs/plans/archive/2026-08-20-what-the-window-costs-and-shows.md).
It excludes publishing row patches from Rust, and the author's own pass, which
is `VAL-SID-10`.

## SID-B1 — The bottom bar stops repeating the ring

The author showed a copy and an extraction: each is announced twice, once by
its ring and once by a strip across the bottom bar that looks like a search
field. Reading the code found why the strip could not simply be deleted —
`status_text` carries a running job, an activity with no knowable end, an
outcome that has already happened, and two standing facts about the folder, all
through one property. It also found that the unmount line is never cleared and
that `volume_busy` is published and read by nothing, so unmounting a disk has
no indicator of its own at all.

This checkpoint separates them by what they are: rings keep the jobs, a
self-retiring notice takes the rest, and the heading keeps what is simply true
of the folder — which it already renders. The bar those four pills took becomes
one capsule of three icons on the left, and the whole width to its right
belongs to a single transient column.

The author then named a second one in the same area: scrolling had a detent to
show the big heading and another to take it away, and each consumed the gesture
that crossed it, so the listing needed a second scroll to catch up. The heading
becomes one continuous travel that the same gesture moves along.

The plan is
[Bottom chrome and the notice stack](docs/plans/archive/2026-09-22-bottom-chrome-and-notices.md),
delivered as `1.6.0` after four rounds of the author testing the heading on the
real session.
It excludes the portal picker's own chrome, and the author's own pass, which is
`VAL-SID-15`.

## SID-U1 — closed 2026-09-25

The falsifiable problem was that the properties dialog showed a folder's size
as one number from a hand-rolled sum that counted every name of a hard-linked
file, and the quick look showed a folder as an icon and a word, while Hematita
already answered the better question — what fills this folder — with a
scanned tree, a size-ordered list and a treemap.

The boundary is `hematita-core::usage` for the walk, the tree, the mount
boundaries and the projection, the shared `CelestinaTreemap` and
`CelestinaUsageList` for the anatomy, and Siderita's own hub, session and
composition for the rest; `usage::remove` is never linked. The delivered
result is the release binary built, verified and deployed to the author's
prefix at `1.7.0`:

- `SID-U1-A` added `SideritaUsage` (`src/usage.rs`), which scans on a
  `siderita-usage` thread with coalesced progress and generation-checked
  results, and `UsageSession` (`src/usage_session.rs`), which owns the
  current scan, drilling, going up and the projection, unit-tested on real
  temporary folders. `FolderUsage.qml` composes the shared treemap and usage
  list in both `PropertiesDialog.qml` and `QuickLookView.qml`: crumbs,
  totals, drilling without a second scan, Ctrl+Enter or «Ir a la carpeta» to
  go there in Siderita, and «Abrir en Hematita» to hand the folder over.
  `properties::directory_size` and `prop_size_cancel` are gone; a folder's
  size now counts a hard link once, as `du` does.

Residuals, recorded in [STATUS.md](STATUS.md): `bytesText` in
`FolderUsage.qml` is a third copy of the byte formatter, pending a shared
one; `setsid -f` fails asynchronously: a program missing behind an existing entry is not detected, only a missing entry is; after a properties takeover the quick look shows the glyph until
its entry changes; Space on a focused crumb or footer button presses it
rather than closing the quick look, by design. The plan is
[Folder usage](docs/plans/archive/2026-09-25-folder-usage.md) and the
implementation exit is
[its production completion](docs/evidence/2026-09-25-folder-usage-production-completion.md).
`VAL-SID-U1` stays pending in the author's lane and did not block this
closure.

## SID-U1-B — closed 2026-09-25

The final review of the folder-usage work, run on the deployed 1.7.0, found
four defects: «Abrir en Hematita» sent the hub's current path, which stays
empty until the tree lands, so it always failed while a folder was being
analysed; Up on the first row, Down on the last and Enter on an empty list
escaped the section and stepped or closed the quick look; after a properties
takeover the quick look kept the glyph until its entry changed; and the
non-folder hint of the quick look was a bare literal. `SID-U1-B` hands over
the scanned root until the tree lands, hides the footer while an analysis
has failed, stops every arrow and Enter the list and the map leave
unaccepted inside the section, takes the hub back in the quick look when it
becomes free, and wraps the hint in `qsTr()` — the [folder usage fixes
evidence](docs/evidence/2026-09-25-folder-usage-fixes.md), deployed as
`1.7.1`, in its own archived
[plan](docs/plans/archive/2026-09-25-folder-usage-fixes.md). `VAL-SID-U1`
gains the steps that check it.

## SID-U1-C — closed 2026-09-25

The author saw the occupation section on 1.7.1 and asked for a distinct
colour per entry and clean corners. `celestina-style` 1.9.1 fixed the corner
geometry of the shared list and map and added `CelestinaTheme.usagePalette`;
`SID-U1-C` maps each row to `p0`..`p5` by size rank, so a row and its tile
share one tone, keeping the faint tone for rows with unreadable folders and
for the merged remainder — the [folder usage tones
evidence](docs/evidence/2026-09-25-folder-usage-tones.md), deployed as
`1.7.2`, in its own archived
[plan](docs/plans/archive/2026-09-25-folder-usage-tones.md). `VAL-SID-U1`
gains the step that checks it.

## SID-M1 — Parent portal pickers on Wayland

## Hypothesis and tangible outcome

Importing the portal's `wayland:` parent handle through a bounded
`xdg-foreign` adapter will make each picker a transient child of its requester
without coupling the portal contract to QML ids or blocking D-Bus. The tangible
outcome is an inspectable picker lifecycle that accepts valid handles, degrades
on invalid/unsupported ones and still answers every request.

## Scope

- Parse and validate the portal parent handle without trusting arbitrary input.
- Add the smallest Qt/Wayland seam required to import the foreign parent and
  apply it before the picker maps.
- Preserve concurrent picker requests, cancellation and reply delivery.
- Degrade to the current free-floating picker when the protocol or handle is
  unavailable; never fail the file request solely because parenting failed.
- Add focused parser/lifecycle tests and update the portal contract/status.

## Exclusions

- Changing portal routing or the author's `portals.conf`.
- Installing/activating the backend during verification.
- Redesigning picker browsing, adding file operations or moving it into the main
  window.
- Manual requester/Wayland acceptance, tracked as `VAL-SID-04`.

## Build order

| Unit | Status | Dependency | Implementation result | Agent evidence |
|---|---|---|---|---|
| SID-M1-A | planned | none | Typed bounded parser and invalid-handle fallbacks | Focused Rust/C++ tests |
| SID-M1-B | planned | SID-M1-A | Minimal imported-parent lifecycle wired before map | Qt lifecycle test where headless support permits |
| SID-M1-C | planned | SID-M1-B | Portal remains compatible and the author's binary carries the verified bytes | `scripts/complete-production.sh` |

## Implementation exit

Close `SID-M1` when valid/invalid/unsupported handle paths are covered, portal
requests still answer and `scripts/complete-production.sh` builds, verifies and
deploys those exact bytes so the author's normal binary needs no rebuild. Do not
keep the checkpoint open for the real Wayland parent-child observation; that
result belongs to `VAL-SID-04`.

## Closed evidence

CP0-CP7, including both content integrations, are preserved in the
[roadmap history](docs/history/roadmap-through-2026-08-03.md).
