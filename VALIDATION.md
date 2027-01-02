# Author validation — suite

This queue contains only checks that require the author's session, perception,
hardware, or decision. It contains no implementation work and never blocks a
`ROADMAP.md` milestone from closing.

## States

- `pending`: the author has not run the check.
- `passed`: the result satisfies the contract, with date and evidence.
- `failed`: the result violates the contract and links a new remediation unit.
- `deferred`: the check is outside the active queue because a deliberate
  precondition is absent; it returns to pending when available.
- `obsolete`: a linked decision replaced the contract.

A failure does not become a code task list here. The original implementation
remains historical and remediation is planned as a new unit.

## Active queue

### VAL-CLIP-1-1 — The clipboard outlives the application

- **Status:** pending
- **Related implementation:** CLIP-1
- **Requires:** the shell installed from CLIP-1, restarted
- **Procedure:** copy text in Grafita, close Grafita, paste in another application without opening the history; repeat with a file copied in Siderita and an image copied in Fluorita
- **Pass condition:** each pastes, without touching the history
- **Result:** not run
- **Evidence:** not yet written

### VAL-CLIP-1-2 — X applications keep the clipboard

- **Status:** pending
- **Related implementation:** CLIP-1
- **Requires:** the satellite fork built and installed, and a new login
- **Procedure:** copy in a Wayland application, then in an X application select some text and close that application; paste in another X application
- **Pass condition:** the copied content pastes in X and Wayland applications without choosing it again in the history
- **Result:** not run
- **Evidence:** not yet written

### VAL-CLIP-1-3 — Paste in the shell's password cards

- **Status:** pending
- **Related implementation:** CLIP-1
- **Requires:** the shell installed from CLIP-1, restarted
- **Procedure:** copy a word and press Ctrl+V in the polkit card (`pkexec true`), a keyring prompt, the Island's Wi-Fi password, hidden network and a Bluetooth PIN; press Escape instead of Enter
- **Pass condition:** each field shows one dot per character and no `v`
- **Result:** not run
- **Evidence:** not yet written

### VAL-CLIP-1-4 — Paste in the applications' password fields

- **Status:** pending
- **Related implementation:** CLIP-1
- **Requires:** the applications installed from CLIP-1, reopened
- **Procedure:** Ctrl+V in Cuprita's Wi-Fi password, a protected PDF in Calcita, a protected archive in Siderita and Berilo's safety sheet
- **Pass condition:** each field takes the text
- **Result:** not run
- **Evidence:** not yet written

### VAL-CLIP-1-5 — Paste on the lock screen

- **Status:** pending
- **Related implementation:** CLIP-1
- **Requires:** the shell installed from CLIP-1, restarted
- **Procedure:** copy the login password, lock, press Ctrl+V then Enter; then lock again with an image on the clipboard and press Ctrl+V
- **Pass condition:** the first unlocks; with an image the field stays empty and typing still works
- **Result:** not run
- **Evidence:** not yet written

### VAL-GOV-1 — Navigation and terminology

- **Status:** pending
- **Related implementation:** GOV-1
- **Requires:** implemented governance migration with green automated checks
- **Procedure:** ask an agent unfamiliar with the migration to locate the rules,
  active implementation work, author-only checks, commit unit, and production
  artifact command for one project; then assess whether the English repository
  terminology is coherent while the agent communicates with the author in
  Spanish.
- **Pass condition:** the agent finds that context without a provider-specific
  file or earlier conversation and does not confuse implementation with author
  validation.
- **Result:** not run
- **Evidence:** none

### VAL-LBL-1 — Icon labels in the installed apps

- **Status:** pending
- **Related implementation:** LBL-1
- **Requires:** LBL-1 landed and Cuprita and Hematita installed from it
- **Procedure:** in your session, rest the pointer on an icon control of
  Cuprita (Bluetooth, «Desconectar») and of Hematita (Procesos, «Matar el
  proceso» with no process picked); sweep along Hematita's storage toolbar;
  reach Servicios' buttons with Tab; press, scroll and open a menu while a label
  shows.
- **Pass condition:** each label names the control under it after about half a
  second, the switched-off one says why, the sweep moves one label without
  waiting, Tab shows it at once, and a press, a scroll or a menu hides it; the
  label never takes a click or a key.
- **Result:** not run
- **Evidence:** [LBL-1](docs/evidence/2026-12-14-lbl-1.md)

### VAL-ANIM-1 — The suite's motion in the installed apps

- **Status:** pending
- **Related implementation:** ANIM-1
- **Requires:** ANIM-1 landed and the eight apps installed from it
- **Procedure:** in your session, walk the approved animations preview
  (linked from `docs/evidence/2026-12-19-anim-1.md`) against the apps: hover
  and press buttons and rows, open and close menus and dialogs, change
  sections, scroll Siderita's listing under its heading, open and close its
  search, open a job card, open and step through pictures in Fluorita, and
  watch Hematita's graphs and Magnetita's media progress.
- **Pass condition:** each site moves as its row of the preview says, nothing
  slides or scales that the preview does not show, content that only arrives
  appears at once, and Siderita items 38 to 41 behave as their proposal.
- **Result:** not run
- **Evidence:** none

### VAL-LIQ-1 — The liquid glass material on the shell and a window

- **Status:** pending
- **Related implementation:** LIQ-1, Melibea U12
- **Requires:** U12's niri installed, `include "celestina-material.kdl" optional=true` in
  `config.kdl`, the shell and Cuprita installed from LIQ-1, a new login
- **Procedure:** with your wallpaper, look at the bar, the Island panel, a
  menu, a notification, the launcher and Cuprita's window (sidebar and cards);
  then set a plain white wallpaper and look again; open a dialog in Cuprita.
- **Pass condition:** every surface is a clear liquid without a coloured tint,
  with a lit rim at its edge and a refracting band along it; Cuprita's cards
  sit on darker plates with a thin white edge; text is matte white and reads
  well on the white wallpaper (the liquid darkens it, still without a tint);
  blue shows only on switches, checks, slider fills and the focus ring; a
  dialog blurs the window under it and has the rim. `niri msg` reports no
  config error.
- **Result:** not run
- **Evidence:** [LIQ-1](docs/evidence/2026-12-20-liq-1.md)

### VAL-LIQ-2-1 — Every grey panel is a plate; the tray card sits on the liquid

- **Status:** pending
- **Related implementation:** LIQ-2
- **Requires:** LIQ-2 installed (apps and shell), U12's niri, a new login
- **Procedure:** open Siderita (side panel, info card), Hematita (storage, services,
  processes, performance), Magnetita (devices), Calcita and Grafita; open an app's menu
  under its row in the shell's tray overflow.
- **Pass condition:** the grey panels are dark plates with the wallpaper blurred strongly,
  not translucent grey; the tray menu's card has no grey fill, its rows sit on the liquid;
  dialogs and drop capsules over content stay filled; a file dragged over a Magnetita device
  card shows the accent fill and border.
- **Result:** not run
- **Evidence:** [LIQ-2](docs/evidence/2026-12-20-liq-2.md)

### VAL-LIQ-2-2 — The shell's liquid is set apart from the windows'

- **Status:** pending
- **Related implementation:** LIQ-2
- **Requires:** as VAL-LIQ-2-1
- **Procedure:** in Cuprita's `Material` page pick `"Shell"` in the liquid-target card and move
  the blur through its eight steps up to `"Opaco"`; then pick `"Ventanas"`.
- **Pass condition:** the bar, Island, menus and notices get frostier with each step and
  `"Opaco"` is near opaque, while app windows do not change; `"Ventanas"` shows the windows'
  own values and editing them leaves the shell alone.
- **Result:** not run
- **Evidence:** [LIQ-2](docs/evidence/2026-12-20-liq-2.md)

### VAL-LIQ-2-3 — The weight control's marker moves with the control

- **Status:** pending
- **Related implementation:** LIQ-2
- **Requires:** as VAL-LIQ-2-1
- **Procedure:** in Cuprita's `Material` page scroll up and down with the wheel and by drag.
- **Pass condition:** the chosen segment's marker of the `"Letra"` weight control stays in
  its segment while scrolling, never lagging then sliding.
- **Result:** not run
- **Evidence:** [LIQ-2](docs/evidence/2026-12-20-liq-2.md)

### VAL-LIQ-3-1 — Hematita's rows follow the plate

- **Status:** pending
- **Related implementation:** LIQ-3
- **Requires:** LIQ-3 installed
- **Procedure:** open Hematita's performance page, hover and select rows of the resource
  list; open the process table and the storage analysis duplicates.
- **Pass condition:** the hovered and selected row corners match the sidebar's rows and sit
  concentric in the plate, not sharper than it.
- **Result:** not run
- **Evidence:** [LIQ-3](docs/evidence/2026-12-20-liq-3.md)

### VAL-LIQ-4-1 — The capsules' edge is smooth on a light wallpaper

- **Status:** pending
- **Related implementation:** LIQ-4
- **Requires:** LIQ-4 installed (shell restarted), a white or light wallpaper
- **Procedure:** look at the bar's capsules and the Island at rest and while it opens.
- **Pass condition:** no grey stair-steps outside the capsules' lit rim; the rim reads as one
  smooth line.
- **Result:** not run
- **Evidence:** [LIQ-4](docs/evidence/2026-12-20-liq-4.md)

### VAL-LIQ-5-1 — No blurred rectangle when a shell surface opens

- **Status:** pending
- **Related implementation:** LIQ-5
- **Requires:** LIQ-5 installed, shell restarted, U12's niri
- **Procedure:** open a menu with a sub-menu, a notification and the launcher.
- **Pass condition:** no blurred rectangle shows at a corner of the screen before or while the
  surface appears; the surface's own blur is unchanged.
- **Result:** not run
- **Evidence:** [LIQ-5](docs/evidence/2026-12-20-liq-5.md)

### VAL-LIQ-6-1 — The capsules' edge has no visible teeth

- **Status:** pending
- **Related implementation:** LIQ-6
- **Requires:** LIQ-6 installed, shell restarted, a white or light wallpaper
- **Procedure:** look at the bar's capsules (left, centre, right) and the Island at rest.
- **Pass condition:** the edge reads as a smooth curve at normal viewing distance; no grey
  stair-steps or white dots along the corners.
- **Result:** not run
- **Evidence:** [LIQ-6](docs/evidence/2026-12-20-liq-6.md)

### VAL-LIQ-6-2 — The side list keeps the window margin

- **Status:** pending
- **Related implementation:** LIQ-6
- **Requires:** LIQ-6 installed
- **Procedure:** open Hematita, Cuprita and Magnetita next to Siderita; resize to the narrow
  rail layout.
- **Pass condition:** the side list's plate sits 16 px off the window's left and bottom edges,
  as Siderita's side panel; icons and titles fit in both layouts; Magnetita's foot plate lines up
  under the list.
- **Result:** not run
- **Evidence:** [LIQ-6](docs/evidence/2026-12-20-liq-6.md)

### VAL-LIQ-3 — Polkit and keyring dialogs in the liquid material

- **Status:** pending
- **Related implementation:** LIQ-1
- **Requires:** as VAL-LIQ-1
- **Procedure:** trigger a polkit prompt (for example `pkexec true`) and a
  keyring unlock prompt; type a wrong password once, then the right one.
- **Pass condition:** both dialogs read well on your wallpaper and on a white
  one, the field, the error and the buttons are legible, and they behave as
  before.
- **Result:** not run
- **Evidence:** [LIQ-1](docs/evidence/2026-12-20-liq-1.md)

### VAL-BT-1 — Bluetooth asks and files in the Island

- **Status:** pending
- **Related implementation:** BT-1
- **Requires:** the deployed shell and Cuprita after BT-1; blueman stopped
  (`systemctl --user stop app-blueman@autostart.service`), then the shell
  restarted; a phone
- **Procedure:** (1) Pair the phone from the phone with Cuprita closed.
  (2) Send a photo from the phone; accept. (3) Send another; reject. (4) Send
  a large file and cancel it on the phone midway; send it again and press
  `"Cancelar"` in the sheet. (5) Lock the session and send a photo; unlock.
  (6) Open the network sheet and send a photo. (7) Pair a device from Cuprita.
  (8) Send a photo and leave it unanswered for a minute
- **Pass condition:** (1) the sheet opens by itself with the code;
  saying it matches pairs. (2) The bar shows the name and a ring;
  `"Archivo recibido"` appears; the photo is in `~/Descargas`. (3) Nothing is
  written. (4) A notice names the file that did not arrive after the
  phone's cancel, none after yours; no partial file in `~/Descargas` or `~/.cache/obexd`. (5) Nothing
  over the lock; after unlock `"Mientras estaba bloqueado"`. (6) The Bluetooth
  piece pulses; the step shows when the network sheet closes. (7) The code
  shows in the sheet, not in Cuprita's window. (8) The step goes at 50 s and
  nothing is written, also not in `~/.cache/obexd`
- **Result:** partial, 2026-12-26, with the S25 Ultra and blueman stopped. The
  author said `"todo funciona"` after being given (1), (2), (3) and the phone's
  cancel of (4). Read on the system afterwards: the phone paired, bonded and
  connected, no blueman process, `~/.cache/obexd` and `~/Descargas` empty.
  Not recorded as run: `"Cancelar"` in the sheet of (4), (5), (6), (7) and (8);
  the row stays pending for them. The shell was not restarted after blueman
  stopped: it already held obexd's agent
- **Evidence:** [BT-1](docs/evidence/2026-12-25-bt-1.md)

### VAL-COH-1 — Density applies live

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** Cuprita and two other suite apps installed from COH-1 and open
- **Procedure:** in Cuprita pick each of the three steps of `"Densidad"`
- **Pass condition:** the open apps change at once; nothing is cut; icons and switches keep their size
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-2 — Roundness agrees everywhere

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** as VAL-COH-1
- **Procedure:** pick each of the three steps of `"Redondez"`; open a menu in an app
- **Pass condition:** windows, plates, rows, menus and the compositor's window corner agree
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-3 — `"Normal"` with `"Actual"` keeps the old sizes

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** as VAL-COH-1
- **Procedure:** pick `"Normal"` and `"Actual"` and look at the apps and the shell
- **Pass condition:** sizes are the same as before COH-1, except for the changes the plan states (window margin 12, menu rows 36)
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-4 — Largest text with the roomiest density

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** the COH-1 apps installed
- **Procedure:** set the largest text and `"Amplia"`, make each app's window small
- **Pass condition:** text wraps or ends in an ellipsis; nothing overflows or is clipped
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-5 — Light and dark accents stay readable

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** as VAL-COH-1
- **Procedure:** pick the white accent, then a dark one; look at a selection, move focus with Tab, find a link, drag a slider and hover a filled button
- **Pass condition:** selection, focus ring, link, slider knob and hover all read
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-6 — Berilo, Siderita, Pirita and Turmalina

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** the four apps installed from COH-1
- **Procedure:** compare each app with the approved previews
- **Pass condition:** they match the previews
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-7 — The other apps

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** Calcita, Malaquita, Fluorita, Magnetita, Grafita, Hematita and Selenita installed from COH-1
- **Procedure:** compare each app with the approved previews
- **Pass condition:** they match the previews
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-8 — Barita

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** Barita installed from COH-1
- **Procedure:** compare every page with the approved previews
- **Pass condition:** it matches the previews
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-9 — The shell follows density

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** the COH-1 shell running
- **Procedure:** in each density open menus, the Island, its sheets, a notification and the launcher
- **Pass condition:** density applies to them; the bar and the capsules do not change
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-10 — The lock follows the look

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** the COH-1 lock installed
- **Procedure:** lock with each density, with the white accent and with the largest text; type a wrong password, then the right one
- **Pass condition:** the lock follows the look; the wrong password is refused and the right one opens as before
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-11 — Deleting asks first

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** the COH-1 apps installed
- **Procedure:** delete or forget something in each app that can
- **Pass condition:** each one asks, with the focus on `"Cancelar"`
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-12 — Closing with unsaved changes

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** Grafita and Calcita installed from COH-1
- **Procedure:** change a document and close the window, in each app
- **Pass condition:** `"Descartar"` sits alone at the left and `"Guardar"` has the focus
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-13 — Ctrl+F

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** the COH-1 apps installed
- **Procedure:** press Ctrl+F in each app with search
- **Pass condition:** the field in the title band takes the focus
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-14 — Sharing the screen asks

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** Selenita installed from COH-1 as the portal's chooser, two or more monitors
- **Procedure:** share the screen from a browser: cancel once, press `Esc` once, then choose a monitor
- **Pass condition:** nothing is shared until `"Compartir"`; the shared monitor is the chosen one
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-15 — Portal dialogs over a Flatpak app

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** Siderita installed from COH-1 as the portal's file chooser, a Flatpak app
- **Procedure:** save a file through a dialog with options and a filter; use `"Abrir con…"`
- **Pass condition:** the options and the filter return to the app; the dialog sits over its parent
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-16 — The greeter

- **Status:** pending
- **Related implementation:** COH-1
- **Requires:** the COH-1 greeter installed
- **Procedure:** look at the greeter at the next login
- **Pass condition:** it looks unchanged
- **Result:** not run
- **Evidence:** [COH-1](docs/evidence/2026-12-26-coh-1.md)

### VAL-COH-17 — Wide pages

- **Status:** pending
- **Related implementation:** COH-2
- **Requires:** the apps installed from COH-2, reopened
- **Procedure:** Cuprita, Barita, Malaquita and Berilo settings maximised, then narrow
- **Pass condition:** columns appear and go; no empty side
- **Result:** not run
- **Evidence:** not yet written

### VAL-COH-18 — Card gaps and plates

- **Status:** pending
- **Related implementation:** COH-2
- **Requires:** the apps installed from COH-2, reopened
- **Procedure:** Magnetita with the phone; Pirita import
- **Pass condition:** same gap between all cards; lists and thread on a plate
- **Result:** not run
- **Evidence:** not yet written

### VAL-COH-19 — Start screens

- **Status:** pending
- **Related implementation:** COH-2
- **Requires:** the apps installed from COH-2, reopened
- **Procedure:** Grafita and Calcita with nothing open; Turmalina with no device
- **Pass condition:** same centred screen; recents open
- **Result:** not run
- **Evidence:** not yet written

### VAL-COH-20 — Game rows

- **Status:** pending
- **Related implementation:** COH-2
- **Requires:** the apps installed from COH-2, reopened
- **Procedure:** Pirita bottle and library
- **Pass condition:** tall rows with cover; large executable icons
- **Result:** not run
- **Evidence:** not yet written

### VAL-COH-21 — Title bars

- **Status:** pending
- **Related implementation:** COH-2
- **Requires:** the apps installed from COH-2, reopened
- **Procedure:** title bars of every app
- **Pass condition:** 8 between controls, one height, clear of the corner
- **Result:** not run
- **Evidence:** not yet written

## Closed results

No suite-level author validation has been closed under this system yet.

### VAL-COH-22 — Malaquita in a wide window

- **Status:** pending
- **Related implementation:** COH-3
- **Requires:** Malaquita installed from COH-3, reopened
- **Procedure:** open an application's card, Explore and the updates page, maximised and narrow
- **Pass condition:** cards side by side; one summary card on top of updates; search field and content end on one line; no empty icon tiles; featured cards on plates; Pirita library hover keeps its cover and words inside
- **Result:** not run
- **Evidence:** not yet written

### VAL-COH-23 — Floating glass and middle click

- **Status:** pending
- **Related implementation:** COH-4
- **Requires:** Siderita and Fluorita installed from COH-4, reopened
- **Procedure:** in Siderita, look at the floating view capsule over a full folder; middle click a sidebar place and then a tab
- **Pass condition:** nothing reads sharp through the capsule; the place opens in a tab behind; the tab closes
- **Result:** not run
- **Evidence:** not yet written

### VAL-COH-24 — Aligned row badges

- **Status:** pending
- **Related implementation:** COH-5
- **Requires:** Malaquita, Barita, Turmalina and Pirita installed from COH-5, reopened
- **Procedure:** open Malaquita's updates and leftovers, Barita's block rules and watched folders, a Turmalina device page and a Pirita program with its own settings, wide and narrow
- **Pass condition:** badges line up in each list; the updates summary shows three separate blocks; nothing is clipped
- **Result:** not run
- **Evidence:** not yet written

### VAL-LIQ-7 — No dark line around growing glass

- **Status:** pending
- **Related implementation:** LIQ-7
- **Requires:** the shell installed from LIQ-7, restarted
- **Procedure:** over a light wallpaper, open and close a bar menu, the clock, the launcher, the window overview, the volume display, a notice and the keymap corner
- **Pass condition:** no dark line outside the light edge at any moment, no gap without glass inside it
- **Result:** not run
- **Evidence:** not yet written
