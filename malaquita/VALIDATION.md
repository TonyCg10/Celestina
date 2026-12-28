# Author validation — Malaquita

This queue contains no implementation work and never blocks `ROADMAP.md`.
Rows are run after the author lands `MAL-1`, builds the helper package
(`cd malaquita-helper/packaging && makepkg -si`), runs `scripts/deploy-production.sh`
and installs Calisto's window-approval release.

## VAL-MAL-1 — Install and remove a repository application

- **Status:** pending
- **Related implementation:** `MAL-1`, plan
  `docs/superpowers/plans/2026-12-25-malaquita-plan.md`
- **Requires:** the landed `malaquita`, the helper package and the shell's polkit agent running
- **Procedure:** install a repository application from its card, then remove it
- **Pass condition:** the application installs with one password and the panel's progress matches pacman; removal showed the list and size first; `pacman.log` shows both
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-2 — Install and remove a Flatpak application

- **Status:** pending
- **Related implementation:** `MAL-1`, plan
  `docs/superpowers/plans/2026-12-25-malaquita-plan.md`
- **Requires:** the landed `malaquita`, the helper package and the shell's polkit agent running
- **Procedure:** install an application whose only origin is Flathub, then remove it
- **Pass condition:** it installs without a password for the user installation and appears in Instalados; removal is clean
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-3 — Approve an AUR package in the window

- **Status:** pending
- **Related implementation:** `MAL-1`, plan
  `docs/superpowers/plans/2026-12-25-malaquita-plan.md`
- **Requires:** the landed `malaquita`, the helper package and the shell's polkit agent running
- **Procedure:** install an AUR package for the first time; when the panel stops on the review, open it in Barita, approve it and watch the install continue
- **Pass condition:** one password for the whole AUR operation; the review opens on the right package; no terminal appears
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-4 — A serious warning needs the typed name

- **Status:** pending
- **Related implementation:** `MAL-1`, plan
  `docs/superpowers/plans/2026-12-25-malaquita-plan.md`
- **Requires:** the landed `malaquita`, the helper package and the shell's polkit agent running
- **Procedure:** review an AUR package with a serious warning (or edit a test PKGBUILD); try to approve without the name, then with it
- **Pass condition:** Aprobar stays disabled until the package name is typed; a package edited after the review is refused as changed
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-5 — Update everything, with a reboot notice

- **Status:** pending
- **Related implementation:** `MAL-1`, plan
  `docs/superpowers/plans/2026-12-25-malaquita-plan.md`
- **Requires:** the landed `malaquita`, the helper package and the shell's polkit agent running
- **Procedure:** with updates pending including a kernel, run Actualizar todo
- **Pass condition:** system first, then AUR with its own password; the reboot notice appears; Arch news newer than the last upgrade is listed
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-6 — A refused AUR build stops on the review

- **Status:** pending
- **Related implementation:** `MAL-1`, plan
  `docs/superpowers/plans/2026-12-25-malaquita-plan.md`
- **Requires:** the landed `malaquita`, the helper package and the shell's polkit agent running
- **Procedure:** install an AUR package whose review is rejected in Barita
- **Pass condition:** the operation ends cancelled and nothing is installed; closing the window mid-operation asks first
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-7 — Cleanup frees what it said

- **Status:** pending
- **Related implementation:** `MAL-1`, plan
  `docs/superpowers/plans/2026-12-25-malaquita-plan.md`
- **Requires:** the landed `malaquita`, the helper package and the shell's polkit agent running
- **Procedure:** run Limpiar seleccionado with the default rows
- **Pass condition:** the confirm dialog lists items and total; after cleanup `du` of the pacman and paru caches matches the promised savings
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-8 — The shell opens Malaquita

- **Status:** pending
- **Related implementation:** `MAL-1`, plan
  `docs/superpowers/plans/2026-12-25-malaquita-plan.md`
- **Requires:** the landed `malaquita`, the helper package and the shell's polkit agent running
- **Procedure:** use the session menu's update action
- **Pass condition:** Malaquita opens (or rises) on Actualizaciones instead of a terminal; with `malaquita` off the search path the old terminal update still runs
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-9 — An AppImage installs from the file manager

- **Status:** pending
- **Related implementation:** `MAL-2`, plan
  `docs/superpowers/plans/2026-12-26-malaquita-appimage-plan.md`
- **Requires:** the landed and deployed `malaquita` and Calisto 0.11 or later running
- **Procedure:** double click `Obsidian-1.16.2.AppImage` (samples in `CODIGO/spikes/calisto-f5b/muestras`), check nothing, press «Instalar»
- **Pass condition:** the sheet opens in Malaquita with no permission checked; the panel shows the phases; Obsidian appears in the menu and opens isolated
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-10 — An AppImage installs from the button

- **Status:** pending
- **Related implementation:** `MAL-2`, plan
  `docs/superpowers/plans/2026-12-26-malaquita-appimage-plan.md`
- **Requires:** the landed and deployed `malaquita` and Calisto 0.11 or later running
- **Procedure:** in Instalados press «Instalar un AppImage…», pick `krita-5.3.5-x86_64.AppImage`, then install
- **Pass condition:** the same sheet and the row appears under the «AppImage» filter
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-11 — An AppImage updates and goes back

- **Status:** pending
- **Related implementation:** `MAL-2`, plan
  `docs/superpowers/plans/2026-12-26-malaquita-appimage-plan.md`
- **Requires:** the landed and deployed `malaquita` and Calisto 0.11 or later running
- **Procedure:** in Actualizaciones update Krita, then «Volver a la anterior» on its card
- **Pass condition:** the group counts it, the update applies and the previous version returns
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-12 — An AppImage is removed

- **Status:** pending
- **Related implementation:** `MAL-2`, plan
  `docs/superpowers/plans/2026-12-26-malaquita-appimage-plan.md`
- **Requires:** the landed and deployed `malaquita` and Calisto 0.11 or later running
- **Procedure:** «Quitar» on the card and confirm
- **Pass condition:** the menu entry and the program go, the `.AppImage` file is in the trash and the profile folder stays
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-13 — A refusal is said

- **Status:** pending
- **Related implementation:** `MAL-2`, plan
  `docs/superpowers/plans/2026-12-26-malaquita-appimage-plan.md`
- **Requires:** the landed and deployed `malaquita` and Calisto 0.11 or later running
- **Procedure:** stop Calisto, open a file and Actualizaciones
- **Pass condition:** Malaquita says Calisto does not answer and the other groups stay as they were
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-14 — An AppImage that needs X11

- **Status:** pending
- **Related implementation:** `BAR-9`, plan of the CALISTO repository
  `docs/superpowers/plans/2026-12-26-calisto-x11-plan.md`
- **Requires:** the landed and deployed `malaquita`, Calisto 0.12.0 or later running, `xwayland-satellite`
- **Procedure:** open with Malaquita an AppImage that needs X11, install it and open it from the menu
- **Pass condition:** the sheet has the «Ventanas» fact «X11 propio» and offers «Instalar»; the application opens
- **Result:** run by the author on 2026-12-27 with Calisto 0.12.1
- **Evidence:** passed: LMMS 1.2.2 installed with `"X11 propio"` and opened. Before Calisto 0.12.1 it was not judged as needing X11

## VAL-MAL-15 — Removing an application lists and trashes what it leaves

- **Status:** pending
- **Related implementation:** `MAL-3`, plan
  `CODIGO/docs/planes/2026-12-27-malaquita-restos-plan.md`
- **Requires:** the landed and deployed `malaquita` and Calisto 0.13 or later running
- **Procedure:** install an application from the repositories, run it once, then remove it from Instalados and press the button that removes and moves to the Trash
- **Pass condition:** the page lists its folders with a reason and a size before anything happens; only the marked ones are in the Trash and «Restaurar de la papelera» brings them back
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-16 — What is not safe is not offered or not marked

- **Status:** pending
- **Related implementation:** `MAL-3`, plan
  `CODIGO/docs/planes/2026-12-27-malaquita-restos-plan.md`
- **Requires:** the landed and deployed `malaquita` and Calisto 0.13 or later running
- **Procedure:** remove an application that shares a folder with another installed one, and open the page of one with documents
- **Pass condition:** shared and document folders have no checkbox to tick; name-only matches come unmarked
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-17 — Leftovers of applications already removed

- **Status:** pending
- **Related implementation:** `MAL-3`, plan
  `CODIGO/docs/planes/2026-12-27-malaquita-restos-plan.md`
- **Requires:** the landed and deployed `malaquita` and Calisto 0.13 or later running
- **Procedure:** open Mantenimiento after removing an application with «Solo quitar la app»
- **Pass condition:** its folders appear under `Restos de apps quitadas`; unticking one survives leaving and coming back to the section
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-18 — An AppImage is removed with its permissions and its home

- **Status:** pending
- **Related implementation:** `MAL-3`, plan
  `CODIGO/docs/planes/2026-12-27-malaquita-restos-plan.md`
- **Requires:** the landed and deployed `malaquita` and Calisto 0.13 or later running
- **Procedure:** give an AppImage a file from the portal, then remove it with its home marked
- **Pass condition:** the page lists the file and keeps it; its permissions are withdrawn and the home goes to the Trash
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-19 — Without Calisto only names are offered

- **Status:** pending
- **Related implementation:** `MAL-3`, plan
  `CODIGO/docs/planes/2026-12-27-malaquita-restos-plan.md`
- **Requires:** the landed and deployed `malaquita` and Calisto 0.13 or later running
- **Procedure:** stop Calisto and open the removal page of an installed application
- **Pass condition:** the page says Calisto does not answer and what it shows instead; nothing observed only by name comes marked without a reason
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

## VAL-MAL-20 — Cards, maintenance margins and installed icons

- **Status:** pending
- **Related implementation:** `MAL-4`
- **Requires:** the landed and deployed `malaquita`
- **Procedure:** open Explorar, Mantenimiento and Instalados.
- **Pass condition:** the chips of the featured cards keep a margin below; in
  Mantenimiento the total, the headings, the footer and the folder button line
  up with the rows; applications in Instalados show their icons.
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed

