# Author validation — Barita

This queue contains no implementation work and never blocks `ROADMAP.md`.
Rows are run after the author lands `BAR-1`.

## VAL-BAR-1 — Each page against the command line

- **Status:** pending
- **Related implementation:** `BAR-1`, plan
  `docs/superpowers/plans/2026-12-24-barita-plan.md`
- **Requires:** the landed `barita` deployed, with the installed Calisto 0.3 running and `barita` deployed
- **Procedure:** open each of the eight pages and run `calisto <area>` for the same area
- **Pass condition:** each page lists what the command lists: same rows, same counts, times in the session's time zone
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-BAR-2 — Change, undo and reset a permission, with Flatseal in between

- **Status:** pending
- **Related implementation:** `BAR-1`, plan
  `docs/superpowers/plans/2026-12-24-barita-plan.md`
- **Requires:** the landed `barita` deployed, with Flatseal installed
- **Procedure:** in Permisos, grant a permission to an application, undo it, grant it again and reset the application; between steps read the application in Flatseal, change one entry there, and come back to Barita
- **Pass condition:** Flatseal shows each change Barita made; Barita shows the change made in Flatseal; undo and reset return the file as it was
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-BAR-3 — Remove a leftover and undo

- **Status:** pending
- **Related implementation:** `BAR-1`, plan
  `docs/superpowers/plans/2026-12-24-barita-plan.md`
- **Requires:** the landed `barita` deployed, an override of an uninstalled application exists
- **Procedure:** in Permisos remove the entry under the group of uninstalled applications, then undo from the notice
- **Pass condition:** the group has one entry fewer after the removal and the same count after the undo, and the file is back
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-BAR-4 — Calisto stopped, then started, with the window open

- **Status:** pending
- **Related implementation:** `BAR-1`, plan
  `docs/superpowers/plans/2026-12-24-barita-plan.md`
- **Requires:** the landed `barita` deployed
- **Procedure:** with the window open on Permisos, stop `calisto-session`, wait, start it
- **Pass condition:** the window says Calisto is not running without showing stale pages, and recovers by itself; a dialog open during the stop closes with the failure line and sends nothing again
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-BAR-5 — Keyboard only

- **Status:** pending
- **Related implementation:** `BAR-1`, plan
  `docs/superpowers/plans/2026-12-24-barita-plan.md`
- **Requires:** the landed `barita` deployed
- **Procedure:** use the window with no pointer: side list, a table's titles, a toggle, a dialog, the notice's Undo
- **Pass condition:** every control is reached with Tab and works with Enter or Space, Escape closes a dialog and returns the focus, and the focus is always visible
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-BAR-6 — Small window and scale 1.5

- **Status:** pending
- **Related implementation:** `BAR-1`, plan
  `docs/superpowers/plans/2026-12-24-barita-plan.md`
- **Requires:** the landed `barita` deployed
- **Procedure:** shrink the window to its smallest size, then set the output scale to 1.5
- **Pass condition:** the side list becomes a rail under 720 px, Permisos shows one page per application, and nothing is cut or overlaps
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-BAR-7 — Connections against the preview

- **Status:** pending
- **Related implementation:** `BAR-2`, plan
  `docs/superpowers/plans/2026-12-24-barita-connections-plan.md`
- **Requires:** the landed `barita` deployed, Calisto 0.4 installed and `calistod` running
- **Procedure:** open Conexiones; choose a browser, a service and a program without a desktop entry; search a destination; turn one application's notices off and on; shrink the window under 720 px
- **Pass condition:** the page matches the approved preview of 2026-12-24 (`CODIGO/docs/planes/2026-12-24-calisto-f4-preview-artefactos/`): three groups, the learning line, the destinations with their reach and counts, the switch, and one page per application with a back button under 720 px
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-BAR-8 — The notice's Ver

- **Status:** pending
- **Related implementation:** `BAR-2`, plan
  `docs/superpowers/plans/2026-12-24-barita-connections-plan.md`
- **Requires:** the landed `barita` deployed, Calisto 0.4 installed and `calistod` running
- **Procedure:** after the learning period, let an application reach a destination it never used, and press the notice's `Ver`
- **Pass condition:** Barita opens, or comes forward, on that application; `Lo conozco` and `Los conozco todos` clear the new marks, and Deshacer brings them back
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-BAR-9 — Every port has an owner

- **Status:** pending
- **Related implementation:** `BAR-2`, plan
  `docs/superpowers/plans/2026-12-24-barita-connections-plan.md`
- **Requires:** the landed `barita` deployed, Calisto 0.4 installed and `calistod` running
- **Procedure:** open Puertos with `calistod` running, then stop `calistod` and look again
- **Pass condition:** with `calistod` no row says `Sin identificar`; without it the page is as before and nothing breaks
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-BAR-10 — Disable a system unit with its socket, and undo

- **Status:** pending
- **Related implementation:** `BAR-3`, plan
  `docs/superpowers/plans/2026-12-25-barita-unit-actions-plan.md`
- **Requires:** the landed `barita` deployed, Calisto 0.6 installed and `calisto-session` restarted
- **Procedure:** in Inicio choose `avahi-daemon.service`, press Desactivar, keep its socket and the stop switch on, read the dialog, confirm, enter the password in Celestina's window; then press Deshacer on the notice or on the card
- **Pass condition:** the dialog matches the approved preview of 2026-12-24 (`CODIGO/docs/planes/2026-12-24-calisto-f6-preview-artefactos/`); after confirming, `systemctl is-enabled avahi-daemon.service avahi-daemon.socket` says `disabled` and both are inactive; the row and the card say so; after undo both are enabled and running again
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-BAR-11 — Stop a user unit, and undo

- **Status:** pending
- **Related implementation:** `BAR-3`
- **Requires:** as VAL-BAR-10
- **Procedure:** choose a user unit that runs and that nothing important needs, press Detener hasta reiniciar and confirm; then Deshacer
- **Pass condition:** no password is asked; the dialog lists what stops with it; the unit stops, and starts again on undo
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-BAR-12 — Protected units are refused

- **Status:** pending
- **Related implementation:** `BAR-3`
- **Requires:** as VAL-BAR-10
- **Procedure:** choose `greetd.service`, then the system `dbus.socket`
- **Pass condition:** neither card offers Desactivar, Enmascarar or Detener; greetd says it is on Calisto's list, `dbus.socket` names the protected units that need it
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-BAR-13 — The password window, cancelled

- **Status:** pending
- **Related implementation:** `BAR-3`
- **Requires:** as VAL-BAR-10
- **Procedure:** start a change on a system unit, cancel Celestina's password window; then start another one and close Barita's wait dialog with Cancelar before answering the password window
- **Pass condition:** the first gives the notice that nothing changed and the unit is as before; in the second, the answer of the password window still ends in a notice, and the journal holds only what really happened
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed
