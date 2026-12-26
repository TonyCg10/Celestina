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
