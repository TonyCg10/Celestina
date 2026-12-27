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

## VAL-BAR-14 — The scan tab and a quick scan

- **Status:** passed
- **Related implementation:** `BAR-4`, plan
  `docs/superpowers/plans/2026-12-25-barita-antivirus-plan.md`
- **Requires:** the landed `barita` deployed, Calisto 0.8 installed and `calisto-session` restarted, `clamav` installed with signatures
- **Procedure:** open Antivirus; open the list of what the quick scan reads (the arrow beside Examinar); press Examinar, and stop a second one with Detener; make the window as small as it goes
- **Pass condition:** the page matches the approved preview of 2026-12-24 (`CODIGO/docs/planes/2026-12-24-calisto-f8-preview-artefactos/`); the running card moves and ends as a row of the history; the stopped one says so; no text is cut and the side list shows every page
- **Result:** passed, 2026-12-26, by the author with Calisto 0.9.0: a quick scan
  of 8630 files ended with nothing found and a second one was stopped, both read
  in Calisto's scan history afterwards; the author confirmed the whole row,
  with the list of what the scan reads, the smallest window and the preview
- **Evidence:** [BAR-4](../docs/evidence/2026-12-25-bar-4.md), "The author's validation"

## VAL-BAR-15 — A detection reaches the quarantine

- **Status:** passed
- **Related implementation:** `BAR-4`
- **Requires:** as VAL-BAR-14, and the shell restarted after the landing
- **Procedure:** save the EICAR test file (harmless, from eicar.org) in `~/Descargas`; press Ver on the notice, once with Barita closed and once with it open on another page
- **Pass condition:** the file leaves `~/Descargas`; the notice names it; Barita opens on Cuarentena with the file listed, marked as a test file; Resumen has its row and the side list its number
- **Result:** passed, 2026-12-26, by the author with Calisto 0.9.0: the EICAR
  file left `~/Descargas` in under a minute and is in quarantine as `q-000002`;
  the author confirmed the whole row, with Ver while Barita was open on another
  page
- **Evidence:** [BAR-4](../docs/evidence/2026-12-25-bar-4.md), "The author's validation"

## VAL-BAR-16 — Give a file back, undo, and drop the exemption

- **Status:** passed
- **Related implementation:** `BAR-4`
- **Requires:** VAL-BAR-15 done
- **Procedure:** press the button that gives the file back and confirm with the switch on; press Deshacer; give it back again; remove the exemption from its list; then repeat with the switch off, and once with another file of the same name in `~/Descargas`
- **Pass condition:** the dialog shows where the file goes; it returns with the same bytes and no new notice while exempt; Deshacer takes it back to quarantine; without the exemption it is caught again; the other file is never overwritten and the dialog warns that this one comes back under another name
- **Result:** passed, 2026-12-26, by the author with Calisto 0.9.0: the file was
  given back, undone, given back without the exemption and caught again, and
  given back beside a file of the same name, which stayed as it was; the dialog
  warned of it and the exemption was removed at the end
- **Evidence:** [BAR-4](../docs/evidence/2026-12-25-bar-4.md), "The author's validation"

## VAL-BAR-17 — Add and remove a watched folder

- **Status:** passed
- **Related implementation:** `BAR-4`
- **Requires:** as VAL-BAR-14
- **Procedure:** press the button that adds a folder, choose a folder in the system's dialog, then remove it with its ×; undo each from its notice
- **Pass condition:** the folder appears with its count and disappears; each undo puts the list back; `calisto` agrees
- **Result:** passed, 2026-12-26, by the author with Calisto 0.9.0: a watched
  folder was added and removed and the list was left with the default folders;
  the author said the row passes, with Deshacer after each step
- **Evidence:** [BAR-4](../docs/evidence/2026-12-25-bar-4.md), "The author's validation"

## VAL-BAR-18 — Block a destination and keep it

- **Status:** passed
- **Related implementation:** `BAR-5`, plan
  `docs/superpowers/plans/2026-12-26-barita-network-blocks-plan.md`
- **Requires:** the landed `barita` deployed, Calisto 0.7 or newer installed with `calistod` holding `CAP_NET_ADMIN` and `calisto-session` restarted; an application opened from Celestina's launcher that reaches a test site
- **Procedure:** in Conexiones open that application, press the block button on one destination row, read the dialog, press Bloquear and give the password; move to another page while the bar counts; press Mantener; reload the site in the application; then `calisto net`
- **Pass condition:** the dialog matches the approved preview of 2026-12-25 (`CODIGO/docs/planes/2026-12-25-calisto-f7-preview-artefactos/`); the bar follows to the other page and counts down from 1:00; after Mantener the row is struck with «bloqueado» and its attempts; the site fails at once (no long wait) while other sites work; no shell notice appears while Barita holds the change; `calisto net` lists the rule
- **Result:** run by the author on 2026-12-26
- **Evidence:** [BAR-6](../docs/evidence/2026-12-26-bar-6.md), "The author's validation of BAR-5": Berilo and `example.org`: the dialog, the bar, `"Mantener"`; the site fails and the other sites work; Calisto lists 4 addresses

## VAL-BAR-19 — A block undoes itself, and Deshacer ya

- **Status:** pending
- **Related implementation:** `BAR-5`
- **Requires:** as VAL-BAR-18
- **Procedure:** press Cortar su red on the application's Red card and give the password; let the 60 seconds pass without answering; then cut it again and press Deshacer ya; then block from a terminal with `calisto net block APP` and do not answer it, with Barita open on Bloqueos
- **Pass condition:** after 60 s the notice says it undid itself and the application has its network again; Deshacer ya gives it back at once; the terminal's window shows in Barita's bar without Mantener and the shell notice offers Mantener; «Deshechos hace poco» lists both with «Volver a aplicar»
- **Result:** run by the author on 2026-12-26
- **Evidence:** passed: the block ended at 60 s exactly and the network came back; `"Cortar su red"` with `"Deshacer ya"`. Not tried: a block from a terminal with Barita open and the shell notice for it

## VAL-BAR-20 — The Bloqueos page and the rule editor

- **Status:** passed
- **Related implementation:** `BAR-5`
- **Requires:** VAL-BAR-18 done
- **Procedure:** open Bloqueos (Ctrl+8); press Nueva regla, choose an application, Un destino, write a test domain with «Y sus subdominios», Bloquear and Mantener; search for it; remove a rule with its × and press Deshacer on the notice; open «Lo que nunca se bloquea»; press Ver sus conexiones; make the window as small as it goes
- **Pass condition:** the page matches the preview; the new rule shows «y subdominios» and blocks a subdomain too; the × asks for the password, acts at once with no countdown, and Deshacer opens a new 60 s window; Resumen has the Bloqueos row; the side list shows every page, Cambios with no shortcut; no text is cut
- **Result:** run by the author on 2026-12-26
- **Evidence:** [BAR-6](../docs/evidence/2026-12-26-bar-6.md), "The author's validation of BAR-5": a rule with subdomains from `"Nueva regla"`, the ×, `"Deshacer"` and the smallest window: all good

## VAL-BAR-21 — What cannot be blocked, and calistod stopped

- **Status:** passed
- **Related implementation:** `BAR-5`
- **Requires:** as VAL-BAR-18
- **Procedure:** in Conexiones open NetworkManager and an application started from a terminal (known by its executable); then `sudo systemctl stop calistod` and look at Bloqueos and Conexiones; then `sudo systemctl start calistod`
- **Pass condition:** NetworkManager says «Protegida» and has no block button; the terminal application says it cannot be blocked and points to the launcher; with `calistod` stopped Bloqueos says no block is active and shows the start command, every site works, and the kept rules come back after the start without a window
- **Result:** run by the author on 2026-12-26 with Calisto 0.10.3
- **Evidence:** [BAR-6](../docs/evidence/2026-12-26-bar-6.md), "The author's validation of BAR-5": NetworkManager is protected, `curl` cannot be blocked, with `calistod` stopped nothing is blocked and everything opens. With Calisto 0.10.2 the kept rule came back with no addresses and cut nothing (a Calisto defect, fixed in `2c3644f`); with 0.10.3 it comes back by itself: 4 addresses, 5 attempts rejected 7 s after the restart

## VAL-BAR-22 — Isolate an application from the menu, change it and remove the profile

- **Status:** passed
- **Related implementation:** `BAR-6`
- **Requires:** the landed `barita` deployed, Calisto 0.10.3 or newer installed and `calisto-session` restarted; a Wayland application from the menu that may be left without its usual data
- **Procedure:** in Permisos press the row that isolates an application, at the end of the profiles group, search for it, press `"Siguiente"`, read the files the dialog lists, press `"Aislar"`; open the application from the menu; turn `"Red"` on and undo from the notice; add a folder, click inside the path field before pressing its add button; `"Buscar sus carpetas de siempre"`; then `"Quitar perfil"`
- **Pass condition:** the dialogs match the preview of 2026-12-25; the listed files are the ones Calisto writes; the application opens with an empty home; a click inside a field adds nothing; `calisto perfil` agrees; removing leaves the application as before and keeps its home
- **Result:** run by the author on 2026-12-26 with GIMP and Calisto 0.10.4
- **Evidence:** [BAR-7](../docs/evidence/2026-12-26-bar-7.md), "The author's validation of BAR-6": with 0.10.3 GIMP closed at start, a Calisto defect fixed in 0.10.4; then an empty start, `"Red"` undone, the music folder added once, the proposals read, `"Quitar perfil"`; `calisto perfil` agrees and the home is kept

## VAL-BAR-23 — Panic mode, a refused launch and keyboard only

- **Status:** passed
- **Related implementation:** `BAR-6`
- **Requires:** the landed `barita` deployed, Calisto 0.10.3 or newer installed and `calisto-session` restarted; VAL-BAR-22 done with a profile present
- **Procedure:** run `calisto panic`; look at several pages; press the button of the strip and read the notice; write an unknown key in the profile file and open the application, then press `"Ver en Barita"` on the notice; repeat part of VAL-BAR-22 with the keyboard only and in a 640×420 window
- **Pass condition:** the strip shows on every page and leaves with the button; the notice says network blocks come back only with `calisto panic --off`; the broken profile says its error and Barita opens on it; every control is reachable and visible
- **Result:** run by the author on 2026-12-26
- **Evidence:** [BAR-7](../docs/evidence/2026-12-26-bar-7.md), "The author's validation of BAR-6": the strip shows while only the profiles half is lifted (the password of `calisto panic` cancelled) and leaves with its button; the whole panic mode shows the switched-off board instead, whose advice BAR-7 corrects; the broken profile refuses to start and its notice opens Barita on it; keyboard only in the smallest window

## VAL-BAR-24 — The sample Obsidian AppImage and its profile

- **Status:** passed
- **Related implementation:** `BAR-6`
- **Requires:** the landed `barita` deployed, Calisto 0.10.3 or newer installed and `calisto-session` restarted; the sample `/home/toni/CODIGO/spikes/calisto-f5b/muestras/Obsidian-1.16.2.AppImage`
- **Procedure:** `calisto appimage instalar /home/toni/CODIGO/spikes/calisto-f5b/muestras/Obsidian-1.16.2.AppImage`, granting nothing; in Permisos open its profile; read `"Origen"`, the banners and the proposals; grant GPU and `"Red"`; open it from the menu; press `"Quitar perfil"`; then `calisto appimage quitar` with its name
- **Pass condition:** the block matches the preview of 2026-12-26 with only what Calisto knows; the just-installed and the Electron notes show; proposals grant nothing by themselves; `"Su programa"` cannot be removed; `"Quitar perfil"` sends you to Malaquita and removes nothing
- **Result:** run by the author on 2026-12-26
- **Evidence:** [BAR-7](../docs/evidence/2026-12-26-bar-7.md), "The author's validation of BAR-6": installed granting nothing; the block, the notes and the proposals; GPU and `"Red"` granted, it opened isolated; `"Quitar perfil"` leads to Malaquita; removed with `calisto appimage quitar`

## VAL-BAR-25 — Review a changed signing key

- **Status:** pending
- **Related implementation:** `BAR-6`
- **Requires:** the landed `barita` deployed, Calisto 0.10.3 or newer installed and `calisto-session` restarted; an installed AppImage whose update arrives signed with another key, or unsigned after a signed one (none of the three samples is known to do this: it needs a re-signed test file)
- **Procedure:** open its profile, press `"Revisar"`, read both fingerprints; press `"Seguir con la de siempre"`; open it again, type the name and accept
- **Pass condition:** nothing is installed without the typed name; the unsigned dialog says Calisto forgets the pinned key; after accepting, the new version is the one installed
- **Result:** not run by hand
- **Evidence:** no re-signed test file exists

## VAL-BAR-26 — A row blocked by a rule with subdomains

- **Status:** passed
- **Related implementation:** `BAR-6`
- **Requires:** the landed `barita` deployed, Calisto 0.10.3 or newer installed and `calisto-session` restarted; the Calisto of VAL-BAR-18 with a rule for `example.org` and its subdomains on Berilo
- **Procedure:** in Conexiones open Berilo at the opening size (1000×680), at 1280×800 and at 640×420; read the second line of a covered row; press its arrow
- **Pass condition:** the row says `"Por example.org y subdominios"` and whether it is cut at each size is noted; the arrow opens Bloqueos on the rule, highlighted a moment; nothing is removed and no password is asked
- **Result:** run by the author on 2026-12-26
- **Evidence:** [BAR-7](../docs/evidence/2026-12-26-bar-7.md), "The author's validation of BAR-6": the row, its arrow and a small window; the width at which the line is cut was not written down

## VAL-BAR-27 — The way back from the whole panic mode

- **Status:** passed
- **Related implementation:** `BAR-7`
- **Requires:** the landed `barita` deployed
- **Procedure:** run `calisto panic` with the password; look at Barita; press `"Copiar orden"`, paste in a terminal and run it
- **Pass condition:** the board matches variant A of the preview of 2026-12-26; the pasted text is `calisto panic --off`; the pages come back by themselves
- **Result:** run by the author on 2026-12-26 with Calisto 0.10.4
- **Evidence:** [BAR-7](../docs/evidence/2026-12-26-bar-7.md), "Validation": the author saw the board, copied the command and ran it, and the pages came back; afterwards neither the switch nor the profiles' flag was left and `calistod` was running

## VAL-BAR-28 — What an isolated application was handed

- **Status:** pending
- **Related implementation:** `BAR-8`
- **Requires:** the landed `barita` deployed, Calisto 0.11.2 or later installed and `calisto-session` restarted, an isolated application that opens files
- **Procedure:** in the application, choose a folder and a file; open its editor in Barita; withdraw the file with the application running; close and open the application and look for the file; press `"Retirar todas"`; look at the section in the smallest window
- **Pass condition:** the section matches variant A of the preview of 2026-12-26 and names both; the file leaves the list and the application cannot open it again; its notice fits whole; another application that was handed the same file keeps it; `calisto perfil ver` agrees
- **Result:** run by the author on 2026-12-26 with Calisto 0.11.1 and 0.11.2
- **Evidence:** [BAR-8](../docs/evidence/2026-12-26-bar-8.md), "Validation". Passed: one file and all of them withdrawn, refused afterwards, kept by the other application, the smallest window. Not tried: a folder, which needs an isolated application that asks for one with the system's chooser

## VAL-BAR-29 — An X server of its own

- **Status:** pending
- **Related implementation:** `BAR-9`
- **Requires:** the landed `barita` deployed, Calisto 0.12.0 or later installed and `calisto-session` restarted,
  `xwayland-satellite` and `Xwayland` installed
- **Procedure:** isolate Audacity from Permisos and open it from the menu; isolate Decent Sampler and Ryujinx; try
  menus, resizing, copy and paste, drag and drop and the scale of the real screen; in Audacity's editor switch
  «Ventanas» to Wayland and back, press «Deshacer», look at the smallest window, and remove the profile
- **Pass condition:** the row, the list and the confirm match variant A of the preview of 2026-12-26; each
  application opens with its own X11 and shows no other application's windows; the switch holds from the next
  opening; undo restores it
- **Result:** run by the author on 2026-12-27 with Calisto 0.12.0
- **Evidence:** passed: Audacity and Decent Sampler isolated; Decent Sampler opens with `"X11 propio"`. Seen: Decent Sampler left on Wayland runs with no window while Barita lists it as open. Not reported: Ryujinx's window, copy and paste, drag and drop, the screen scale, undo, the smallest window and removing a profile
