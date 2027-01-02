# Author validation — Berilo

This queue contains no implementation work and never blocks `ROADMAP.md`.
Every row needs the installed `berilo` (`complete-production.sh`), the suite's
`rbw` under `/usr/lib/berilo/` and `berilo-pinentry` under `/usr/bin/`, and
the real session. Nobody but the author runs Berilo against the session.

## Active queue

### VAL-BER-1-1 — First run and import

- **Status:** pending
- **Related implementation:** BER-1
- **Requires:** Zen and Floorp profiles present, Berilo never started
- **Procedure:** start Berilo; on the import card choose «Importar»; close and
  start it again.
- **Pass condition:** Zen's pinned tabs, spaces and bookmarks are in Trabajo,
  Floorp's in Personal; nothing from history, passwords or cookies; the second
  start restores the same tabs and spaces.
- **Result:** not run
- **Evidence:** [BER-1](../docs/evidence/2026-12-20-ber-1.md)

### VAL-BER-1-2 — Work sites

- **Status:** pending
- **Related implementation:** BER-1
- **Requires:** VAL-BER-1-1; camera and microphone
- **Procedure:** in Trabajo, sign in and use GitHub, Figma, Linear and Canva;
  join a Meet call with camera, then share a window and stop the share from
  the address bar.
- **Pass condition:** every site renders and works as in Zen; the permission
  sheets name the right site; Meet shows the shared window to the other side
  and the share mark leaves the tab when it stops.
- **Result:** not run
- **Evidence:** [BER-1](../docs/evidence/2026-12-20-ber-1.md)

### VAL-BER-1-3 — Personal sites

- **Status:** pending
- **Related implementation:** BER-1
- **Requires:** VAL-BER-1-1
- **Procedure:** in Personal, play YouTube Music in its space, sign in to the
  bank and the clinic, browse and buy nothing on Amazon.
- **Pass condition:** music plays and keeps playing with the space in the
  background; the bank and the clinic sign in; Amazon renders; Trabajo stays
  signed out of all of them.
- **Result:** not run
- **Evidence:** [BER-1](../docs/evidence/2026-12-20-ber-1.md)

### VAL-BER-1-4 — Vault fill and lock

- **Status:** pending
- **Related implementation:** BER-1
- **Requires:** VAL-BER-1-1; the Bitwarden account set up in the settings page (vault section)
- **Procedure:** on a login page press the key in the address bar, unlock in
  the suite's dialog, fill an account; copy a password; lock the session with
  the shell and come back.
- **Pass condition:** only the site's accounts are listed; the fill lands in
  the form; the copy is gone from the clipboard after 30 s; after the session
  lock the key shows the vault locked.
- **Result:** not run
- **Evidence:** [BER-1](../docs/evidence/2026-12-20-ber-1.md)

### VAL-BER-1-5 — Downloads, blocker, clipboard, sleep and compact mode

- **Status:** pending
- **Related implementation:** BER-1
- **Requires:** VAL-BER-1-1
- **Procedure:** download a PDF and an archive; open a shortened link with
  ads; paste a screenshot into a Linear issue; leave a space alone past the
  sleep time; switch to compact mode and back.
- **Pass condition:** downloads land in Descargas and the PDF opens in
  Calcita; the shield counts and the page is clean; the image pastes; the
  sleeping tabs wake on click with their scroll; compact mode hides the
  sidebar and shows it on the edge.
- **Result:** not run
- **Evidence:** [BER-1](../docs/evidence/2026-12-20-ber-1.md)

### VAL-BER-1-6 — DevTools

- **Status:** deferred
- **Related implementation:** BER-1
- **Requires:** the author's decision on DevTools (CEF's off-screen DevTools
  never paints)
- **Procedure:** open DevTools on a page; inspect an element; read the
  console.
- **Pass condition:** DevTools opens beside the page and works.
- **Result:** not run
- **Evidence:** [BER-1](../docs/evidence/2026-12-20-ber-1.md)

### VAL-BER-2-1 — Dragging the sidebar

- **Status:** pending
- **Related implementation:** BER-2
- **Requires:** VAL-BER-1-1
- **Procedure:** drag the sidebar's edge wider and narrower; keep going
  below its minimum and let go; drag the rail's edge out and in; double
  click the edge; press Ctrl+Alt+S from the full sidebar and from the rail;
  in compact mode drag the overlay's edge out.
- **Pass condition:** the width follows the pointer between 240 and 420 px
  and the cursor is a resize arrow; past 60 px below 240 the sidebar dims and
  letting go leaves the icon column; out more than 40 px reopens the full
  sidebar at its last width; in more than 24 px hides it; the double click
  gives 276 px; Ctrl+Alt+S returns to the mode it left; the pill shows on
  hover and brighter while dragging; mode changes animate in 250 ms; the
  width, the mode and the last mode survive a restart.
- **Result:** not run
- **Evidence:** [BER-2](../docs/evidence/2026-12-24-ber-2.md)

### VAL-BER-2-2 — The icon column

- **Status:** pending
- **Related implementation:** BER-2
- **Requires:** VAL-BER-2-1
- **Procedure:** in the icon column hover each tile and wait; hover a tab;
  middle click a tab; press Ctrl+L and then Esc; open the shield; click the
  space chip; open the profile menu.
- **Pass condition:** each tile's name appears to its right, centred; a hovered
  tab shows its ×, a playing, slept or crashed one its mark; the address card
  floats 520 px wide beside the column with its suggestions, key and shield;
  the panels and menus open beside the column, not over it.
- **Result:** not run
- **Evidence:** [BER-2](../docs/evidence/2026-12-24-ber-2.md)

### VAL-BER-2-3 — The address row at every width

- **Status:** pending
- **Related implementation:** BER-2
- **Requires:** VAL-BER-1-1
- **Procedure:** at 240, 276 and 420 px open a page with a long host, an
  empty tab and the settings page.
- **Pass condition:** the key and the shield stay inside the field; the
  placeholder and the title are cut with an ellipsis; a long subdomain is cut from the left with an ellipsis, the registrable
  domain is never cut, and a domain too wide for the row takes a second line.
- **Result:** not run
- **Evidence:** [BER-2](../docs/evidence/2026-12-24-ber-2.md)

### VAL-BER-3-1 — Pages draw and fill the window

- **Status:** pending
- **Related implementation:** BER-3
- **Requires:** VAL-BER-1-1
- **Procedure:** open Berilo, load `https://example.org`, then open Ajustes,
  then resize the window.
- **Pass condition:** the page fills the plate beside the sidebar and follows
  the resize; Ajustes fills the same plate; the sidebar runs the window's full
  height, with no line between it and the plate.
- **Result:** not run
- **Evidence:** [BER-3](../docs/evidence/2026-12-24-ber-3.md)

### VAL-BER-3-2 — Menus, plus and history buttons

- **Status:** pending
- **Related implementation:** BER-3
- **Requires:** VAL-BER-3-1
- **Procedure:** open the space menu and the profile menu over the sidebar;
  hover the "+" at the bottom; in a new tab look at Back and Forward, follow a
  link, then go back.
- **Pass condition:** each menu is a frosted card: the sidebar under it is
  blurred, not readable; the hover circle is centred on the "+"; Back and
  Forward are dimmed until there is somewhere to go, Back lights after the
  link and Forward after going back.
- **Result:** not run
- **Evidence:** [BER-3](../docs/evidence/2026-12-24-ber-3.md)

### VAL-BER-3-3 — Page icons on tabs

- **Status:** pending
- **Related implementation:** BER-3
- **Requires:** VAL-BER-3-1
- **Procedure:** open a few sites in new tabs, pin one, switch to the icon
  column.
- **Pass condition:** each tab row shows the site's icon (16 px, rounded) in
  place of the globe once the page loaded; the pin and the column's tile show
  it at 20 px; a site without an icon keeps the globe.
- **Result:** not run
- **Evidence:** [BER-3](../docs/evidence/2026-12-24-ber-3.md)

### VAL-BER-4-1 — YouTube loads and shows its icon

- **Status:** pending
- **Related implementation:** BER-4
- **Requires:** VAL-BER-3-1
- **Procedure:** open `https://www.youtube.com` in a new tab and wait for it
  to load; open two more sites with icons.
- **Pass condition:** YouTube shows its videos, not the grey skeleton, and the
  tab has no red crash mark; each tab shows its site's icon in place of the
  globe.
- **Result:** not run
- **Evidence:** [BER-4](../docs/evidence/2026-12-24-ber-4.md)

### VAL-BER-4-2 — Wheel scrolling

- **Status:** pending
- **Related implementation:** BER-4
- **Requires:** VAL-BER-3-1
- **Procedure:** on a long page turn the wheel one notch, then spin it fast;
  scroll with the touchpad.
- **Pass condition:** one notch moves about three rows, as in the other apps
  of the suite; a fast spin goes further each notch; the touchpad follows the
  fingers as before.
- **Result:** not run
- **Evidence:** [BER-4](../docs/evidence/2026-12-24-ber-4.md)

### VAL-BER-4-3 — Space name and profile colour

- **Status:** pending
- **Related implementation:** BER-4
- **Requires:** VAL-BER-3-1
- **Procedure:** start Berilo on the `personal` profile.
- **Pass condition:** the space header reads `"Predeterminado"`; the dot by the
  profile name is green, not white.
- **Result:** not run
- **Evidence:** [BER-4](../docs/evidence/2026-12-24-ber-4.md)

### VAL-BER-6-1 — The home page

- **Status:** pending
- **Related implementation:** BER-6
- **Requires:** VAL-BER-3-1
- **Procedure:** press Ctrl+T; compare with the approved preview
  `/home/toni/CODIGO/previews/2026-12-24-berilo-inicio/index.html` (page A).
- **Pass condition:** the page is dark, not white; the search field is focused
  and typing shows the suggestions under it; up to eight sites show with their
  letter, none of them pinned; the tab reads `"Inicio"` with the house glyph.
- **Result:** not run
- **Evidence:** [BER-6](../docs/evidence/2026-12-24-ber-6.md)

### VAL-BER-6-2 — Home button and Alt+Home

- **Status:** pending
- **Related implementation:** BER-6
- **Requires:** VAL-BER-6-1
- **Procedure:** on a web page press the house button after Reload, then Back;
  press Alt+Home; switch to the icon column and to compact mode and repeat.
- **Pass condition:** home shows with the field focused; Back returns to the
  page; the button sits under Reload in the column and in the compact overlay's
  top row; its label reads `"Inicio · Alt+Inicio"`.
- **Result:** not run
- **Evidence:** [BER-6](../docs/evidence/2026-12-24-ber-6.md)

### VAL-BER-34-1 — The page menu's keys
- **Status:** pending
- **Related implementation:** BER-34
- **Requires:** BER-34 landed and Berilo restarted
- **Procedure:** follow a link, press Alt+Left, then Alt+Right, then Ctrl+R, with the focus on the page and again in the address field; then repeat inside a glance (Alt+click a link).
- **Pass condition:** back, forward and reload happen and the reload button turns; in a glance they act on the glance and the tab under it does not move.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-02-ber-34.md)

### VAL-BER-6-3 — Removing and restoring sites

- **Status:** pending
- **Related implementation:** BER-6
- **Requires:** VAL-BER-6-1
- **Procedure:** hover a site and press its ×; press the notice's undo; remove
  two sites, restart Berilo, then press `"Restablecer"` in Ajustes → General.
- **Pass condition:** the site leaves and the next one fills its place; undo
  brings it back; the removals survive the restart; the restore row brings
  them all back and is dimmed when nothing is removed.
- **Result:** not run
- **Evidence:** [BER-6](../docs/evidence/2026-12-24-ber-6.md)

### VAL-BER-6-4 — Keys on the sites

- **Status:** pending
- **Related implementation:** BER-6
- **Requires:** VAL-BER-6-1
- **Procedure:** from the field press Tab, then the arrows, Delete and Enter;
  middle click a site.
- **Pass condition:** the focus ring moves over the grid; Delete removes the
  focused site; Enter opens it in this tab; the middle click opens it in a new
  tab.
- **Result:** not run
- **Evidence:** [BER-6](../docs/evidence/2026-12-24-ber-6.md)

## VAL-BER-FIT-2 — Berilo's dialogs stay inside their card

- **Status:** pending
- **Related implementation:** `FIT-2`
- **Requires:** none
- **Procedure:** open Berilo's welcome dialog, the space dialog and the install-package sheet at a small and a large window
- **Pass condition:** each dialog's content stays inside its card (540, 440 and the sheet width); the settings page does not pass the window at 720 px wide; the sidebar's bottom-left button clears the corner at radius 48
- **Result:** not run by hand
- **Evidence:** a screenshot of what is off, with the window size

### VAL-BER-5-1 — Every profile in the picker

- **Status:** pending
- **Related implementation:** BER-5
- **Requires:** VAL-BER-3-1
- **Procedure:** open the profile chip's picker.
- **Pass condition:** both imported profiles, Trabajo and Personal, are listed with their colours;
  the window's own has the check mark.
- **Result:** not run
- **Evidence:** [BER-5](../docs/evidence/2026-12-24-ber-5.md)

### VAL-BER-5-2 — Switch the window's profile

- **Status:** pending
- **Related implementation:** BER-5
- **Requires:** VAL-BER-5-1
- **Procedure:** pick the other profile in the picker; browse a signed-in site; pick the first
  profile again.
- **Pass condition:** the sidebar shows the other profile's spaces, tabs and pins; its sites keep
  their own sign-ins (the first profile's cookies do not show); coming back restores the space and
  tab that were in front.
- **Result:** not run
- **Evidence:** [BER-5](../docs/evidence/2026-12-24-ber-5.md)

### VAL-BER-5-3 — A second window

- **Status:** pending
- **Related implementation:** BER-5
- **Requires:** VAL-BER-5-1
- **Procedure:** in the picker, press the window button of the other profile; click, type and
  scroll in the new window's page; close the main window, then the second one.
- **Pass condition:** a second Berilo window opens on that profile, its page draws and answers the
  pointer, keys and wheel; closing the main window leaves the second one running; closing the last
  window ends Berilo. Known limit: the pointer's shape over a page of the second window may stay the
  arrow.
- **Result:** not run
- **Evidence:** [BER-5](../docs/evidence/2026-12-24-ber-5.md)

### VAL-BER-5-4 — Create and edit a profile

- **Status:** pending
- **Related implementation:** BER-5
- **Requires:** VAL-BER-5-1
- **Procedure:** in the picker choose `"Nuevo perfil"`, create one named `Pruebas`; then with Tab
  reach the pencil of a row and rename it, change its colour.
- **Pass condition:** the dialog matches the approved preview (1A, 3A); the window switches to the
  new profile with one space `"Predeterminado"`; an empty or repeated name keeps the dialog open
  with its error; the new name and colour show in the picker and on the profile's dot.
- **Result:** not run
- **Evidence:** [BER-5](../docs/evidence/2026-12-24-ber-5.md)

### VAL-BER-5-5 — Delete a profile

- **Status:** pending
- **Related implementation:** BER-5
- **Requires:** VAL-BER-5-4
- **Procedure:** switch away from `Pruebas`, open its pencil, delete it and confirm.
- **Pass condition:** the delete button is off with its reason while the profile is open in a
  window; the confirm starts on the cancel button; after the delete `~/.local/share/berilo/perfiles/pruebas`
  and `~/.local/share/berilo/cef/pruebas` are gone and the picker no longer lists it; downloads and
  the vault are untouched.
- **Result:** not run
- **Evidence:** [BER-5](../docs/evidence/2026-12-24-ber-5.md)

### VAL-BER-7-1 — Profiles kept apart in one window

- **Status:** pending
- **Related implementation:** BER-7
- **Requires:** two profiles
- **Procedure:** in profile A visit two sites; switch the same window to
  profile B from the picker; look at Inicio, type in the address bar, open
  the downloads panel; switch back to A.
- **Pass condition:** B's Inicio and suggestions show none of A's sites, its
  tabs show no icon of A's, its downloads panel lists only B's; back in A,
  its sites are there again.
- **Result:** not run
- **Evidence:** [BER-7](../docs/evidence/2026-12-25-ber-7.md)

### VAL-BER-7-2 — Notice at the lower right

- **Status:** pending
- **Related implementation:** BER-7
- **Requires:** VAL-BER-6-1
- **Procedure:** remove a site from Inicio with its ×; then remove another and
  press the notice's ×; then another, keep the pointer on the notice for
  10 s and move it away.
- **Pass condition:** the notice shows at the lower right on the window's
  glass, not over the sidebar; a press on it or on its × closes it and the site
  stays removed; under the pointer it stays, and it goes 5 s after the pointer
  leaves; `"Deshacer"` brings the site back.
- **Result:** not run
- **Evidence:** [BER-7](../docs/evidence/2026-12-25-ber-7.md)

### VAL-BER-7-3 — Berilo's panels on the suite's glass

- **Status:** pending
- **Related implementation:** BER-7
- **Requires:** a white page in the front tab
- **Procedure:** open the profile picker, the spaces list, the address
  suggestions and the downloads panel over a white page.
- **Pass condition:** each shows the dark tinted glass of Siderita's in-window
  cards, the page blurred behind and its text readable, not a whitish frost.
- **Result:** not run
- **Evidence:** [BER-7](../docs/evidence/2026-12-25-ber-7.md)

### VAL-BER-7-4 — Turning off the home sites

- **Status:** pending
- **Related implementation:** BER-7
- **Requires:** VAL-BER-6-1
- **Procedure:** in the settings, General, the home group: clear the
  check that shows the most visited sites; open a new tab; switch profile; set
  it again.
- **Pass condition:** with the check clear, Inicio shows the search field alone
  and `"Restablecer"` is dimmed; the other profile keeps its own choice; with it
  set the sites come back.
- **Result:** not run
- **Evidence:** [BER-7](../docs/evidence/2026-12-25-ber-7.md)

### VAL-BER-7-5 — Dialog name field and home icon

- **Status:** pending
- **Related implementation:** BER-7
- **Requires:** none
- **Procedure:** open `"Nuevo perfil"` and click inside the name field; on a tab
  with a site's icon press the home button.
- **Pass condition:** the dialog stays open with the caret in the field; the tab
  shows the house, not the site's icon.
- **Result:** not run
- **Evidence:** [BER-7](../docs/evidence/2026-12-25-ber-7.md)
### VAL-BER-8-1 — YouTube without ads

- **Status:** pending
- **Related implementation:** BER-8
- **Requires:** VAL-BER-4-1
- **Procedure:** start Berilo once and wait a minute (the new lists download
  at start); restart it; open three YouTube videos and let each play a minute.
- **Pass condition:** no ad before or during the videos and no ad slots in the
  page, as with uBlock Origin in the other browser; videos play.
- **Result:** not run
- **Evidence:** [BER-8](../docs/evidence/2026-12-25-ber-8.md)

### VAL-BER-8-2 — News banners as with uBlock Origin

- **Status:** pending
- **Related implementation:** BER-8
- **Requires:** VAL-BER-8-1
- **Procedure:** open two news sites the author reads, in Berilo and in the
  browser with uBlock Origin's default lists, side by side.
- **Pass condition:** Berilo shows no banner, ad slot or cookie overlay that
  uBlock Origin hides; the pages do not break.
- **Result:** not run
- **Evidence:** [BER-8](../docs/evidence/2026-12-25-ber-8.md)

### VAL-BER-8-3 — Shield off and on

- **Status:** pending
- **Related implementation:** BER-8
- **Requires:** VAL-BER-8-1
- **Procedure:** on a YouTube video, switch the shield off; reload; switch it
  on again; reload.
- **Pass condition:** with the shield off ads show; with it on they are gone
  again; the page reloads once per switch, not over and over.
- **Result:** not run
- **Evidence:** [BER-8](../docs/evidence/2026-12-25-ber-8.md)

### VAL-BER-9-1 — Import from Floorp 12

- **Status:** pending
- **Related implementation:** BER-9
- **Requires:** Floorp 12 installed (Flatpak) with workspaces
- **Procedure:** in the settings, Import, bring in Floorp.
- **Pass condition:** the Personal profile gains one space per Floorp workspace,
  named and ordered as in Floorp, each with its tabs; Floorp is untouched.
- **Result:** not run
- **Evidence:** [BER-9](../docs/evidence/2026-12-25-ber-9.md)

### VAL-BER-10-1 — Menus on the suite's glass

- **Status:** pending
- **Related implementation:** BER-10
- **Requires:** Berilo restarted after the landing
- **Procedure:** open the space list, the profile list, the shield, a space's and a tab's right-click menu; close each with a click on the page; from the space list edit a space that is not the shown one.
- **Pass condition:** all have the suite's liquid glass; each closes on the click; the other space's dialog opens.
- **Result:** not run
- **Evidence:** [BER-10](../docs/evidence/2026-12-25-ber-10.md)

### VAL-BER-10-2 — Page menu

- **Status:** pending
- **Related implementation:** BER-10
- **Requires:** Berilo restarted after the landing
- **Procedure:** right-click a link, an image, a selected text, a text field and an empty place of a page; use copy link, search, save image, copy image, cut, paste, open in another space and in another profile.
- **Pass condition:** each menu holds the rows that fit; each action does what its row says, in the right space and profile.
- **Result:** not run
- **Evidence:** [BER-10](../docs/evidence/2026-12-25-ber-10.md)

### VAL-BER-10-3 — Middle click

- **Status:** pending
- **Related implementation:** BER-10
- **Requires:** Berilo restarted after the landing
- **Procedure:** middle-click three links of a page.
- **Pass condition:** three tabs open right after the page's own, loaded, without leaving the page.
- **Result:** not run
- **Evidence:** [BER-10](../docs/evidence/2026-12-25-ber-10.md)

### VAL-BER-10-4 — Tab list

- **Status:** pending
- **Related implementation:** BER-10
- **Requires:** a space with more tabs than fit
- **Procedure:** drag a tab up and down, and a space chip sideways; turn the wheel over the list.
- **Pass condition:** the row stays under the pointer without jumps and its neighbours make room; each notch moves one tab, the list follows the shown one, and it stops at the ends.
- **Result:** not run
- **Evidence:** [BER-10](../docs/evidence/2026-12-25-ber-10.md)

### VAL-BER-10-5 — Sleeping tabs

- **Status:** pending
- **Related implementation:** BER-10
- **Requires:** Berilo restarted after the landing
- **Procedure:** put a space to sleep, close and open Berilo; move between two spaces several times.
- **Pass condition:** sleeping tabs keep their icon, dimmed, also after the restart; no tab falls asleep because of the changes.
- **Result:** not run
- **Evidence:** [BER-10](../docs/evidence/2026-12-25-ber-10.md)

### VAL-BER-10-6 — Secure DNS

- **Status:** pending
- **Related implementation:** BER-10
- **Requires:** Berilo restarted after the landing
- **Procedure:** open dramaday.me with the setting on Cloudflare; choose Off in Settings, General, and open a site; choose Cloudflare again.
- **Pass condition:** dramaday.me loads; every choice keeps the browser working without a restart.
- **Result:** not run
- **Evidence:** [BER-10](../docs/evidence/2026-12-25-ber-10.md)

### VAL-BER-10-7 — Automatic dark

- **Status:** pending
- **Related implementation:** BER-10
- **Requires:** automatic dark on
- **Procedure:** open opensubtitles.org and a site with a dark theme of its own; switch dark off for the first from the shield.
- **Pass condition:** the first turns dark, the second keeps its own theme, and the switch brings the original back.
- **Result:** not run
- **Evidence:** [BER-10](../docs/evidence/2026-12-25-ber-10.md)

### VAL-BER-11-1 — Settings page

- **Status:** pending
- **Related implementation:** BER-11
- **Requires:** Berilo restarted after the landing
- **Procedure:** open Settings; walk the fourteen sections; search for a word of a row, with and without its accents; change the side of the bar, the density and the page zoom in Appearance.
- **Pass condition:** every row shows in its section and in the search; each change shows at once in every open window; the counter of lowered protections is right and its button restores them.
- **Result:** partial, 2026-12-26: the author was given the walk through Settings and the search,
  and reported Berilo's settings working, without a result per step
- **Evidence:** [BER-11](../docs/evidence/2026-12-26-ber-11.md)

### VAL-BER-11-2 — Asking before lowering

- **Status:** pending
- **Related implementation:** BER-11
- **Requires:** Berilo restarted after the landing
- **Procedure:** in Privacy set secure DNS off, with the mouse and then with the keyboard; cancel once, accept once; close and start Berilo.
- **Pass condition:** nothing changes before the answer; Enter never accepts; the accepted value is there after the restart and the row says what it exposes.
- **Result:** partial, 2026-12-26: the author was given secure DNS off, which must ask first,
  and reported Berilo's settings working, without a result per step
- **Evidence:** [BER-11](../docs/evidence/2026-12-26-ber-11.md)

### VAL-BER-11-3 — Tabs and downloads

- **Status:** pending
- **Related implementation:** BER-11
- **Requires:** Berilo restarted after the landing
- **Procedure:** set sleeping tabs to the shortest time and leave a tab with a half-written form and another without; choose another downloads folder and save a file.
- **Pass condition:** the plain tab sleeps, the one with the form does not; the file is in the chosen folder.
- **Result:** not run
- **Evidence:** [BER-11](../docs/evidence/2026-12-26-ber-11.md)

### VAL-BER-11-4 — Site permissions

- **Status:** pending
- **Related implementation:** BER-11
- **Requires:** Berilo restarted after the landing
- **Procedure:** allow the clipboard once on a site that reads it; join a call with camera and microphone; then remove the site's row in Permissions.
- **Pass condition:** one read only for the first; the tab, the rail and the address bar say what is recording and stop when it ends; the removed site asks again.
- **Result:** not run
- **Evidence:** [BER-11](../docs/evidence/2026-12-26-ber-11.md)

### VAL-BER-11-5 — Certificates

- **Status:** pending
- **Related implementation:** BER-11
- **Requires:** Berilo restarted after the landing
- **Procedure:** open a device of the local network with its own certificate, with the setting on local and memory on a week; restart; put memory back to the tab.
- **Pass condition:** the bar stays red, the second start does not ask, the vault does not fill there, and after the last change it asks again.
- **Result:** not run
- **Evidence:** [BER-11](../docs/evidence/2026-12-26-ber-11.md)

### VAL-BER-11-6 — Blocker

- **Status:** pending
- **Related implementation:** BER-11
- **Requires:** Berilo restarted after the landing
- **Procedure:** turn the blocker off and on; add an own list and an own rule; press the button that updates the lists.
- **Pass condition:** ads come and go on reload; the shield says it is off; the own rule blocks; the row says when the lists were updated.
- **Result:** not run
- **Evidence:** [BER-11](../docs/evidence/2026-12-26-ber-11.md)

### VAL-BER-11-7 — History, site data and copies

- **Status:** pending
- **Related implementation:** BER-11
- **Requires:** Berilo restarted after the landing
- **Procedure:** clear the last hour; clear one site; export the settings, change several, import the copy; reset to factory.
- **Pass condition:** only what was asked goes; the import names what it lowers and every address it brings before it applies; the reset keeps permissions and site data.
- **Result:** not run
- **Evidence:** [BER-11](../docs/evidence/2026-12-26-ber-11.md)

### VAL-BER-11-8 — Clearing at exit

- **Status:** pending
- **Related implementation:** BER-11
- **Requires:** Berilo restarted after the landing
- **Procedure:** set clearing at exit, sign in to a site, close Berilo and start it.
- **Pass condition:** the site asks to sign in again; tabs, spaces, bookmarks and the vault's account stay.
- **Result:** not run
- **Evidence:** [BER-11](../docs/evidence/2026-12-26-ber-11.md)

### VAL-BER-11-9 — Vault

- **Status:** pending
- **Related implementation:** BER-11
- **Requires:** Berilo restarted after the landing
- **Procedure:** with the real vault: lock on sleep off and on around a suspend; a copy cleared after 10 seconds; confirm at every fill; name another server and then the old one.
- **Pass condition:** each does what its row says; naming another server locks the vault and nothing else happens until the account is disconnected; the old name opens it again.
- **Result:** not run
- **Evidence:** [BER-11](../docs/evidence/2026-12-26-ber-11.md)

### VAL-BER-11-10 — Keyboard shortcuts

- **Status:** pending
- **Related implementation:** BER-11
- **Requires:** Berilo restarted after the landing
- **Procedure:** record new keys for the new tab; try Ctrl+V, a plain letter and keys another action has; press Escape while recording; reset the row.
- **Pass condition:** the new keys work in every window and in every label; the refused ones say why; Escape cancels; the factory keys come back.
- **Result:** not run
- **Evidence:** [BER-11](../docs/evidence/2026-12-26-ber-11.md)

### VAL-BER-12-1 — Sheets under the address bar

- **Status:** pending
- **Related implementation:** BER-12
- **Requires:** Berilo restarted after the landing
- **Procedure:** open the vault panel from its key, then visit a site that asks for a permission. BER-13 keeps the bar to one line, so the two-line case no longer exists.
- **Pass condition:** the panel and the sheet start under the bar and the whole domain stays in sight.
- **Result:** not run
- **Evidence:** [BER-12](../docs/evidence/2026-12-26-ber-12.md)

### VAL-BER-13-1 — A narrow sidebar, the icon column and a one-line address

- **Status:** pending
- **Related implementation:** BER-13
- **Requires:** Berilo restarted after the landing; more than five spaces
- **Procedure:** drag the sidebar to its narrowest and open a long domain; then switch to the icon column and move through its tabs with the keyboard.
- **Pass condition:** downloads and settings stay whole in the bottom row, the rest of the spaces sit behind «+N», and the focus ring of a tab tile shows its four sides. The address stays on one line: a domain that does not fit hides the vault key first, and only then loses its start, behind «…».
- **Result:** not run
- **Evidence:** [BER-13](../docs/evidence/2026-12-26-ber-13.md)

### VAL-BER-14-1 — No cross on the icon column's tabs, and a page's lists show

- **Status:** pending
- **Related implementation:** BER-14
- **Requires:** Berilo restarted after the landing
- **Procedure:** in the icon column, rest the pointer on a tab; then middle-click it. Open a page with a drop-down list (a birth-date form), open it, scroll it and pick an entry.
- **Pass condition:** no close button appears over the icon, and the middle click closes the tab. The list shows where it opened, scrolls, and takes the picked entry.
- **Result:** not run
- **Evidence:** [BER-14](../docs/evidence/2026-12-26-ber-14.md)

### VAL-BER-15-1 — A video takes the screen and Escape gives it back

- **Status:** pending
- **Related implementation:** BER-15
- **Requires:** Berilo restarted after the landing
- **Procedure:** open a YouTube video, press its full screen button, wait, then press Escape. Repeat in a second window.
- **Pass condition:** the video fills the screen with nothing around it; a capsule at the top names the site for some three seconds; Escape returns to the window with the column or sidebar.
- **Result:** not run
- **Evidence:** [BER-15](../docs/evidence/2026-12-26-ber-15.md)

### VAL-BER-15-2 — A hovered link and a tooltip

- **Status:** pending
- **Related implementation:** BER-15
- **Requires:** Berilo restarted after the landing
- **Procedure:** rest the pointer on a link, then on the bottom left corner of the page; rest it on something with a tooltip.
- **Pass condition:** a capsule at the bottom left shows the address with the domain in bold and moves right when the pointer is where it sits; the tooltip shows under the pointer after half a second and never over the sidebar.
- **Result:** not run
- **Evidence:** [BER-15](../docs/evidence/2026-12-26-ber-15.md)

### VAL-BER-15-3 — The icon column's frame

- **Status:** pending
- **Related implementation:** BER-15
- **Requires:** Berilo restarted after the landing
- **Procedure:** switch to the icon column; use every control of the top bar with the pointer and with the keyboard; open the space selector, the shield, the downloads and type in the address.
- **Pass condition:** a top bar as thick as the column joins it with a curved corner; nothing covers the page; the menu and every panel hang under the bar; the other two sidebar modes look as before.
- **Result:** not run
- **Evidence:** [BER-15](../docs/evidence/2026-12-26-ber-15.md)

### VAL-BER-15-4 — The loading line

- **Status:** pending
- **Related implementation:** BER-15
- **Requires:** Berilo restarted after the landing
- **Procedure:** load a slow page in each sidebar mode, and with reduced motion.
- **Pass condition:** a thin accent line along the top of the page fills and goes when the load ends; with reduced motion it jumps without gliding.
- **Result:** not run
- **Evidence:** [BER-15](../docs/evidence/2026-12-26-ber-15.md)

### VAL-BER-15-5 — Dragging inside a page

- **Status:** pending
- **Related implementation:** BER-15
- **Requires:** Berilo restarted after the landing
- **Procedure:** drag a card in Linear or GitHub, drop it, then start another and press Escape.
- **Pass condition:** the card's picture follows the pointer inside the page, the drop moves the card and Escape leaves it where it was.
- **Result:** not run
- **Evidence:** [BER-15](../docs/evidence/2026-12-26-ber-15.md)

### VAL-BER-15-6 — A file from Siderita into a page

- **Status:** pending
- **Related implementation:** BER-15
- **Requires:** Berilo restarted after the landing
- **Procedure:** drag a file from Siderita onto GitHub's attachment box, then onto a page that takes no files, also in full screen and in a second window.
- **Pass condition:** the box takes the file; where nothing takes it, no tab opens and nothing navigates.
- **Result:** not run
- **Evidence:** [BER-15](../docs/evidence/2026-12-26-ber-15.md)

### VAL-BER-15-7 — Glance by link and by selection

- **Status:** pending
- **Related implementation:** BER-15
- **Requires:** Berilo restarted after the landing
- **Procedure:** Alt+click a link; press Escape. Select a word, Alt+click an empty part of the page; press F6 and then Enter on the card's open-as-tab button (or click it). Also use the glance search row of the page menu.
- **Pass condition:** a card opens over the page with its domain shown, Escape, × and the dimmed surround close it, the button turns it into a tab, and nothing keeps playing after closing.
- **Result:** not run
- **Evidence:** [BER-15](../docs/evidence/2026-12-26-ber-15.md)

### VAL-BER-15-8 — A site dimmed from the shield, and the setting

- **Status:** pending
- **Related implementation:** BER-15
- **Requires:** Berilo restarted after the landing
- **Procedure:** on a light page open the shield and pick `"Atenuado"`, then `"Original"`; in Ajustes set `"Modo oscuro"` to `"Atenuado"` and visit a light page and a dark one.
- **Pass condition:** the page darkens evenly under Berilo's own chrome and returns; with the setting, the light page is dimmed and the dark one keeps its theme.
- **Result:** not run
- **Evidence:** [BER-15](../docs/evidence/2026-12-26-ber-15.md)

### VAL-BER-16-1 — The per-site dark choices, seen and taken back

- **Status:** pending
- **Related implementation:** BER-16
- **Requires:** Berilo restarted after the landing
- **Procedure:** on a page open the shield and pick `"Atenuado"`; open it again and pick the follow-the-setting row above the three. Pick `"Original"` on one site and `"Oscuro"` on another, then in Ajustes > Apariencia open `"Modo oscuro por sitio"` and press `"Quitar"` on one.
- **Pass condition:** the check follows the choice and the follow row, while unchecked, ends with what the setting would give and its label is never cut; the page returns to the setting; the sheet lists both sites with their choice and the removed one goes.
- **Result:** not run
- **Evidence:** [BER-16](../docs/evidence/2026-12-27-ber-16.md)

### VAL-BER-17-1 — The frame at its three thicknesses

- **Status:** pending
- **Related implementation:** BER-17
- **Requires:** Berilo restarted after the landing
- **Procedure:** restart Berilo in the icon column; in Ajustes > Apariencia set `"Grosor de la barra"` to `"Fina"`, `"Media"` and `"Ancha"`; change Cuprita's roundness.
- **Pass condition:** the bar and the column are 48, 56 and 64 px; the address field and every button and tile share one size; corners follow the roundness; nothing is clipped, and sheets and panels hang under the bar.
- **Result:** not run
- **Evidence:** [BER-17](../docs/evidence/2026-12-27-ber-17.md)

### VAL-BER-17-2 — Hover on every element, and the separators

- **Status:** pending
- **Related implementation:** BER-17
- **Requires:** Berilo restarted after the landing
- **Procedure:** move the pointer over the space selector, each bar button, the profile, a pin, a tab and the new tab tile.
- **Pass condition:** every one shows the same wash and fades; a line with an icon starts each block of the column, none before the first or before the new tab tile.
- **Result:** not run
- **Evidence:** [BER-17](../docs/evidence/2026-12-27-ber-17.md)

### VAL-BER-17-3 — The person's own order

- **Status:** pending
- **Related implementation:** BER-17
- **Requires:** Berilo restarted after the landing
- **Procedure:** in Ajustes > Apariencia open `"Orden de las barras"`, move items of both lists with the pointer and with the keyboard, move the downloads before the address and open its panel; restart Berilo.
- **Pass condition:** the bar and the column follow at once, the focus stays on the moved row's button, the panel hangs under its button and the order survives the restart.
- **Result:** not run
- **Evidence:** [BER-17](../docs/evidence/2026-12-27-ber-17.md)

## VAL-BER-18-1 — A cancelled vault connect leaves nothing

- **Status:** pending
- **Related implementation:** BER-18
- **Requires:** the deployed Berilo after the landing, restarted; an account
  left as connected by the old fault is disconnected once first; the current
  `berilo-pinentry` under `/usr/bin/`
- **Procedure:** in the vault page of the settings, connect, then cancel the
  password window with its button; connect again and press Escape; connect
  again and close Berilo with the window open, then start it; last, connect
  and give the password.
- **Pass condition:** after each of the first three the page offers to connect;
  after the last it says connected.
- **Result:** not run
- **Evidence:** [BER-18](../docs/evidence/2026-12-28-ber-18.md)

## VAL-BER-20-1 — The password window's buttons answer the pointer

- **Status:** pending
- **Related implementation:** BER-20
- **Requires:** the landing, then the new `berilo-pinentry` installed under
  `/usr/bin/`
- **Procedure:** open the password window from the vault; click its cancel
  button; open it again, give the password and click its main button.
- **Pass condition:** each click closes the window; after the second the vault
  is open.
- **Result:** not run
- **Evidence:** [BER-20](../docs/evidence/2026-12-28-ber-20.md)

## VAL-BER-20-2 — A new device connects to Bitwarden's cloud

- **Status:** pending
- **Related implementation:** BER-20
- **Requires:** the landing; the account's personal API key, from the web
  vault's security settings
- **Procedure:** in the vault page of the settings connect the account; give
  the master password, then the API key id and secret when asked, then the
  master password again.
- **Pass condition:** the page says connected and the vault panel lists a
  site's accounts.
- **Result:** not run
- **Evidence:** [BER-20](../docs/evidence/2026-12-28-ber-20.md)

BER-19 install order, before its rows: the new `rbw` first
(`berilo/rbw/build.sh <out>`, then
`sudo install -Dm755 <out>/rbw <out>/rbw-agent -t /usr/lib/berilo/`), then the
landing and its deploy, then the new pinentry, which the deploy does not put in
`/usr/bin`: from the repository root,
`sudo install -Dm755 celestina/target/release/berilo-pinentry /usr/bin/berilo-pinentry`.

## VAL-BER-19-1 — Editing keeps passkey and attachment

- **Status:** pending
- **Related implementation:** BER-19
- **Requires:** BER-19 landed; a scratch login on the real account with a passkey, an attachment, a favourite and a custom field
- **Procedure:** in the menu, edit its name and password and save; open it in the Bitwarden web vault.
- **Pass condition:** the name and password changed; passkey, attachment, favourite and custom field are still there.
- **Result:** not run
- **Evidence:** [BER-19](../docs/evidence/2026-12-28-ber-19.md)

## VAL-BER-19-2 — The own password

- **Status:** pending
- **Related implementation:** BER-19
- **Requires:** BER-19 landed; the new `rbw` and `berilo-pinentry` installed
- **Procedure:** in the vault page of the settings, with the vault open, create the own password; close Berilo, start it, unlock from the key; lock, then type a wrong one five times.
- **Pass condition:** after the restart the own password opens the vault; the fifth wrong try deletes it, says so and asks for the master password.
- **Result:** not run
- **Evidence:** [BER-19](../docs/evidence/2026-12-28-ber-19.md)

## VAL-BER-19-3 — Site icons on and off

- **Status:** pending
- **Related implementation:** BER-19
- **Requires:** BER-19 landed
- **Procedure:** open the menu's list; switch the site icons off in the vault page of the settings and open it again; switch them on.
- **Pass condition:** rows show site icons when on and the type glyph when off.
- **Result:** not run
- **Evidence:** [BER-19](../docs/evidence/2026-12-28-ber-19.md)

## VAL-BER-19-4 — Trash and restore

- **Status:** pending
- **Related implementation:** BER-19
- **Requires:** BER-19 landed; a scratch item
- **Procedure:** send it to the trash from its detail, then restore it from the trash tab.
- **Pass condition:** it asks before trashing, leaves the list, shows in the trash and comes back whole.
- **Result:** not run
- **Evidence:** [BER-19](../docs/evidence/2026-12-28-ber-19.md)

## VAL-BER-19-5 — Create each type

- **Status:** pending
- **Related implementation:** BER-19
- **Requires:** BER-19 landed
- **Procedure:** with the new-item button, create a login, a note, a card and an identity with scratch values; read them in the web vault.
- **Pass condition:** the four exist with the values typed.
- **Result:** not run
- **Evidence:** [BER-19](../docs/evidence/2026-12-28-ber-19.md)

## VAL-BER-19-6 — One-time code fill

- **Status:** pending
- **Related implementation:** BER-19
- **Requires:** BER-19 landed; a site with a one-time code field and its login holding the code
- **Procedure:** on that field open the menu, open the item and press the fill button of its one-time code row.
- **Pass condition:** the first time it names the item and the host; the code lands in the field and the menu closes.
- **Result:** not run
- **Evidence:** [BER-19](../docs/evidence/2026-12-28-ber-19.md)

## VAL-BER-19-7 — Reload turns while loading

- **Status:** pending
- **Related implementation:** BER-19
- **Requires:** BER-19 landed
- **Procedure:** reload a slow page; repeat with the system's reduced motion on.
- **Pass condition:** the reload glyph turns while the page loads and rests after; with reduced motion it stays still.
- **Result:** not run
- **Evidence:** [BER-19](../docs/evidence/2026-12-28-ber-19.md)

## VAL-BER-19-8 — Plain separators in the icon column

- **Status:** pending
- **Related implementation:** BER-19
- **Requires:** BER-19 landed; the icon column
- **Procedure:** look at the column between its blocks.
- **Pass condition:** each separator is a plain hairline, with no icon.
- **Result:** not run
- **Evidence:** [BER-19](../docs/evidence/2026-12-28-ber-19.md)

## VAL-BER-19-9 — The menu in both frames

- **Status:** pending
- **Related implementation:** BER-19
- **Requires:** BER-19 landed
- **Procedure:** open the menu from the key with the icon column, then with the full sidebar and its top bar; at a small window too.
- **Pass condition:** it hangs under the key, stays inside the window and its list scrolls.
- **Result:** not run
- **Evidence:** [BER-19](../docs/evidence/2026-12-28-ber-19.md)

## VAL-BER-22-1 — The account list under a field

- **Status:** pending
- **Related implementation:** BER-22
- **Requires:** BER-22 landed and Berilo restarted
- **Procedure:** open a login page you have an account for and click the user field; move with ↓ and press Enter; open it again and press Escape, then type a character.
- **Pass condition:** the list hangs under the field, the chosen account is filled at once (VAL-BER-24 changed the default), and Escape or typing closes it.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-22-2 — A two-step login

- **Status:** pending
- **Related implementation:** BER-22
- **Requires:** BER-22 landed and Berilo restarted
- **Procedure:** on a site that asks the user name first, click that field and pick the account; then click the password field of the next step.
- **Pass condition:** only the user name is filled in the first step, and the second step lists the account again.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-22-3 — A one-time code

- **Status:** pending
- **Related implementation:** BER-22
- **Requires:** BER-22 landed and Berilo restarted
- **Procedure:** click the code field of a site whose item has a code.
- **Pass condition:** the row shows the name, the code and the seconds left, and picking it fills the code.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-22-4 — The list while sharing the screen

- **Status:** pending
- **Related implementation:** BER-22
- **Requires:** BER-22 landed and Berilo restarted
- **Procedure:** share the screen from a page and click a login field in another tab.
- **Pass condition:** the card says `"Oculto mientras compartes pantalla"` and shows no name.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-22-5 — Glance

- **Status:** pending
- **Related implementation:** BER-22
- **Requires:** BER-22 landed and Berilo restarted
- **Procedure:** Alt+click a link; then select a word and Alt+click an empty part of the page. Play a video inside the card.
- **Pass condition:** the page behind is blurred and sunk, the side buttons close or open as a tab, and the video plays without dropped frames.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-22-6 — The finder

- **Status:** pending
- **Related implementation:** BER-22
- **Requires:** BER-22 landed and Berilo restarted
- **Procedure:** press Ctrl+K and double click the empty part of the tab list; type and press Enter, then Alt+Enter.
- **Pass condition:** the card opens with the most visited sites, Enter opens a new tab and Alt+Enter a glance.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-22-7 — The tab preview

- **Status:** pending
- **Related implementation:** BER-22
- **Requires:** BER-22 landed and Berilo restarted
- **Procedure:** rest the pointer on tabs, pins and tiles: a loaded one, a sleeping one, a login page.
- **Pass condition:** loaded and sleeping tabs show their picture, the login page shows none, and a press or a scroll removes the card.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-22-8 — The image viewer sizes

- **Status:** pending
- **Related implementation:** BER-22
- **Requires:** BER-22 landed and Berilo restarted
- **Procedure:** rest the pointer on a thumbnail and press `+` and `−`; restart Berilo; then type `+` in a text field of the page.
- **Pass condition:** the picture steps between three sizes with its name on the badge, the size is kept, and the field receives the `+`.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-25-1 — Nothing lights up under the pointer

- **Status:** pending
- **Related implementation:** BER-25
- **Requires:** BER-25 landed and Berilo restarted
- **Procedure:** press Ctrl+K and move the pointer all around the card; open a link in a glance (Alt and click) and do the same beside it.
- **Pass condition:** the page behind keeps its darkness wherever the pointer is, and a click there still closes the card.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-24-1 — Every page of the vault menu scrolls

- **Status:** pending
- **Related implementation:** BER-24
- **Requires:** BER-24 landed and Berilo restarted
- **Procedure:** open the vault menu; turn the wheel over the list, over an item with many fields, over its form, over the generator and over the trash; look at the foot of an item's page.
- **Pass condition:** each page scrolls to its last line, and the item's buttons stay in the foot while its body moves.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-24-2 — The menu looks like the settings

- **Status:** pending
- **Related implementation:** BER-24
- **Requires:** BER-24 landed and Berilo restarted
- **Procedure:** open Berilo's settings and, in another window, the vault menu, side by side; click a field of the form; pick a tile of the generator; open the menu and the account list over a playing video.
- **Pass condition:** controls, text and spacing match; the focused field draws no square around it; the selected tile has the thinner outline; the glass blurs the video and it plays without dropped frames.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-24-3 — The length of a phrase

- **Status:** pending
- **Related implementation:** BER-24
- **Requires:** BER-24 landed and Berilo restarted
- **Procedure:** in the generator choose a phrase and move its length from end to end; copy one.
- **Pass condition:** the count of words follows the slider, the phrase stays inside its box and the copy is the phrase shown.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-24-4 — Both kinds of user name

- **Status:** pending
- **Related implementation:** BER-24
- **Requires:** BER-24 landed and Berilo restarted
- **Procedure:** in the generator make a user name of words and one from an e-mail address, and use each in a new item.
- **Pass condition:** each has its own shape, and the item gets the one shown.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-24-5 — A fill asks nothing

- **Status:** pending
- **Related implementation:** BER-24
- **Requires:** BER-24 landed and Berilo restarted
- **Procedure:** on a site never filled before, pick its account from the list under the field and, after a reload, from the vault menu.
- **Pass condition:** the fields are filled on the first click with no question; an account of another site still asks.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-24-6 — The site's logo in the account list

- **Status:** pending
- **Related implementation:** BER-24
- **Requires:** BER-24 landed and Berilo restarted
- **Procedure:** click the user field of a site whose tab shows an icon, with the vault icons off and then on.
- **Pass condition:** each account of the site shows its logo in both cases, never a letter while the tab has an icon.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-24-7 — The offer after a sign-up

- **Status:** pending
- **Related implementation:** BER-24
- **Requires:** BER-24 landed and Berilo restarted
- **Procedure:** make a test account on a site with the vault open, and another with it locked; also send a sign-up the site refuses.
- **Pass condition:** the card comes up at the top right only after the form is gone, saves on one click and says so; the locked vault asks to unlock first and then saves; the refused one shows no card; the item has the site, the user and a password that signs in.
- **Result:** not run
- **Evidence:** none yet

## VAL-BER-24-8 — Never on this site

- **Status:** pending
- **Related implementation:** BER-24
- **Requires:** BER-24 landed and Berilo restarted
- **Procedure:** on the card choose the line that never asks again; sign up on that site once more; then empty the list in the vault settings.
- **Pass condition:** the second sign-up shows no card, the settings row counts one site, and after emptying it counts none and its button is dimmed.
- **Result:** not run
- **Evidence:** none yet

## Closed results

None yet.

## VAL-BER-21-1 — The key answers anywhere
- **Status:** pending
- **Related implementation:** BER-21
- **Requires:** BER-21 landed and Berilo restarted
- **Procedure:** press the key on a page without a login form, on a new tab and on the settings page.
- **Pass condition:** the vault menu opens each time.
- **Result:** not run
- **Evidence:** [BER-21](../docs/evidence/2026-12-28-ber-21.md)

## VAL-BER-26-1 — A sign-in that offers an account no longer closes Berilo
- **Status:** pending
- **Related implementation:** BER-26
- **Requires:** BER-26 landed and Berilo restarted
- **Procedure:** repeat the sign-in that closed the browser; then use a "Sign in with Google" button on another site.
- **Pass condition:** Berilo stays open, and the button still signs in through its window or redirect.
- **Result:** not run
- **Evidence:** [BER-26](../docs/evidence/2026-12-31-ber-26.md)

## VAL-BER-27-1 — A sign-in in a pop-up finishes
- **Status:** pending
- **Related implementation:** BER-27
- **Requires:** BER-27 landed and Berilo restarted
- **Procedure:** sign in to Canva with Google.
- **Pass condition:** the pop-up closes by itself and Canva shows the account.
- **Result:** not run
- **Evidence:** [BER-27](../docs/evidence/2026-12-31-ber-27.md)

## VAL-BER-27-2 — A page opens the file chooser
- **Status:** pending
- **Related implementation:** BER-27
- **Requires:** BER-27 landed and Berilo restarted
- **Procedure:** on a site with an upload button, press it and pick a file.
- **Pass condition:** the system chooser opens and the page gets the file.
- **Result:** not run
- **Evidence:** [BER-27](../docs/evidence/2026-12-31-ber-27.md)

## VAL-BER-27-3 — The side buttons work on the home page
- **Status:** pending
- **Related implementation:** BER-27
- **Requires:** BER-27 landed and Berilo restarted
- **Procedure:** go from a site to the home page and press the mouse back button.
- **Pass condition:** the site comes back.
- **Result:** not run
- **Evidence:** [BER-27](../docs/evidence/2026-12-31-ber-27.md)

## VAL-BER-27-4 — An enlarged image has no tooltip over it
- **Status:** pending
- **Related implementation:** BER-27
- **Requires:** BER-27 landed and Berilo restarted
- **Procedure:** rest the pointer on a thumbnail that has a file name as title.
- **Pass condition:** only the large image and its size badge show.
- **Result:** not run
- **Evidence:** [BER-27](../docs/evidence/2026-12-31-ber-27.md)

## VAL-BER-28-1 — The enlarged image takes any size
- **Status:** pending
- **Related implementation:** BER-28
- **Requires:** BER-28 landed and Berilo restarted
- **Procedure:** rest the pointer on a thumbnail; press plus and minus, then turn the wheel with Ctrl; close and open another.
- **Pass condition:** the image grows and shrinks in small steps, the page neither zooms nor scrolls, and the next image opens at the last size.
- **Result:** not run
- **Evidence:** [BER-28](../docs/evidence/2026-12-31-ber-28.md)

## VAL-BER-29-1 — The zoom finds the largest of the page's own sizes
- **Status:** pending
- **Related implementation:** BER-29
- **Requires:** BER-29 landed and Berilo restarted
- **Procedure:** on a page whose images carry `srcset`, rest the pointer on one shown small.
- **Pass condition:** the picture opens at once and then turns sharper, up to the chosen size.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-29.md)

## VAL-BER-29-2 — A thumbnail shows the photo of the page it links to
- **Status:** pending
- **Related implementation:** BER-29
- **Requires:** BER-29 landed and Berilo restarted
- **Procedure:** rest the pointer on a thumbnail that links to a photo's page of the same site, not to an image file.
- **Pass condition:** the picture turns into the large photo of that page, never into a logo or another picture.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-29.md)

## VAL-BER-29-3 — The zoom finds originals on X or Reddit
- **Status:** pending
- **Related implementation:** BER-29
- **Requires:** BER-29 landed and Berilo restarted
- **Procedure:** rest the pointer on a photo in a timeline of X or a post list of Reddit.
- **Pass condition:** the picture turns sharper than the one in the list, and it is the same photo.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-29.md)

## VAL-BER-29-4 — A small image stays at its real size
- **Status:** pending
- **Related implementation:** BER-29
- **Requires:** BER-29 landed and Berilo restarted
- **Procedure:** rest the pointer on a small icon or image that has no larger copy.
- **Pass condition:** the picture is not stretched and its badge names the real size in place of a percentage.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-29.md)

## VAL-BER-29-5 — The two switches stop the search and the linked page
- **Status:** pending
- **Related implementation:** BER-29
- **Requires:** BER-29 landed and Berilo restarted
- **Procedure:** in the settings, beside the image viewer, turn off the switch for the linked page and repeat VAL-BER-29-2; then turn off the switch that looks for the original and repeat VAL-BER-29-1.
- **Pass condition:** after each change, without reloading the page, the next rest shows no sharper picture.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-29.md)

## VAL-BER-30-1 — Video keys change speed and position
- **Status:** pending
- **Related implementation:** BER-30
- **Requires:** BER-30 landed and Berilo restarted
- **Procedure:** open a page with a video, click outside any text field and press the speed, back and forward keys.
- **Pass condition:** speed changes in 0.25 steps and a capsule over the video says it; in a search box the same keys type letters.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-30.md)

## VAL-BER-30-2 — The video keys are set in the settings
- **Status:** pending
- **Related implementation:** BER-30
- **Requires:** BER-30 landed and Berilo restarted
- **Procedure:** in the settings, turn the video keys off, then on; record another key and change the seconds forward.
- **Pass condition:** off, the page gets the key; the recorded key and the seconds apply without restarting.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-30.md)

## VAL-BER-30-3 — Pin, copy and save in the image zoom
- **Status:** pending
- **Related implementation:** BER-30
- **Requires:** BER-30 landed and Berilo restarted
- **Procedure:** rest on a picture, press F, then C, then G, then Esc.
- **Pass condition:** F pins with buttons, C copies the picture, G saves it to Descargas and Esc closes.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-30.md)

## VAL-BER-30-4 — Videos and GIFs enlarge
- **Status:** pending
- **Related implementation:** BER-30
- **Requires:** BER-30 landed and Berilo restarted
- **Procedure:** rest on a small video and on a GIF in a list.
- **Pass condition:** each is larger, the video muted and looping; C copies the address; a video with no file has Guardar dimmed with the reason.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-30.md)

## VAL-BER-30-5 — A page's images are downloaded together
- **Status:** pending
- **Related implementation:** BER-30
- **Requires:** BER-30 landed and Berilo restarted
- **Procedure:** on a page with many photos open the page menu, the images row, drop one and press Descargar.
- **Pass condition:** only the chosen ones land in Descargas/<site>; the progress bar moves and Abrir carpeta opens the folder; nothing downloads before the press.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-30.md)

## VAL-BER-31-1 — Cookie notices are rejected
- **Status:** pending
- **Related implementation:** BER-31
- **Requires:** BER-31 landed and Berilo restarted
- **Procedure:** open three sites with a consent notice and look at the shield; on one of them use the card button that leaves the site to you, then reload.
- **Pass condition:** the notice closes without accepting; the shield says what came of it; an orange dot and one capsule appear only when the site stored acceptance; nothing is touched on a site left to you.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-31.md)

## VAL-BER-31-2 — Reading mode
- **Status:** pending
- **Related implementation:** BER-31
- **Requires:** BER-31 landed and Berilo restarted
- **Procedure:** on a news article press the book button or Ctrl+Alt+R, change the appearance, press Esc.
- **Pass condition:** the article is drawn over the page with the chosen look, kept after a restart; leaving shows the page as it was.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-31.md)

## VAL-BER-31-3 — SponsorBlock skips sponsored parts
- **Status:** pending
- **Related implementation:** BER-31
- **Requires:** BER-31 landed and Berilo restarted
- **Procedure:** turn it on in `Ajustes`, play a YouTube video with a sponsor segment, press `Deshacer` once.
- **Pass condition:** the part is skipped and the capsule offers `Deshacer`; with the switch off nothing is skipped.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-31.md)

## VAL-BER-31-4 — Mouse gestures
- **Status:** pending
- **Related implementation:** BER-31
- **Requires:** BER-31 landed and Berilo restarted
- **Procedure:** hold the right button and draw left, right, up then down, down, and down then right; then right-click without moving.
- **Pass condition:** back, forward, reload, new tab and close tab, with the trail and its name; a plain right-click opens the menu on release.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-31.md)

## VAL-BER-31-5 — Full-page capture
- **Status:** pending
- **Related implementation:** BER-31
- **Requires:** BER-31 landed and Berilo restarted
- **Procedure:** on a long page open the page menu and take the full-page capture, at your usual scale; try one with a full-window hero.
- **Pass condition:** Selenita opens the PNG with the whole page painted; the view returns to its size and scroll; the card says so when the page grew.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-31.md)

## VAL-BER-32-1 — A page and a link reach the phone
- **Status:** pending
- **Related implementation:** BER-32
- **Requires:** BER-32 landed and Berilo restarted; Magnetita daemon restarted, a phone paired
- **Procedure:** with a phone connected, use the page menu and a link menu row that sends to the phone; disconnect it and open the menus again.
- **Pass condition:** the address is on the phone's clipboard; with no phone Berilo says so and sends nothing.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-32.md)

## VAL-BER-32-2 — An image reaches the phone
- **Status:** pending
- **Related implementation:** BER-32
- **Requires:** BER-32 landed and Berilo restarted; Magnetita daemon restarted, a phone paired
- **Procedure:** use an image's menu row that sends it to the phone, accept it there, then close Berilo.
- **Pass condition:** the picture arrives whole and `~/.cache/berilo/telefono/` is empty.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-32.md)

## VAL-BER-32-3 — The floating video from Berilo
- **Status:** pending
- **Related implementation:** BER-32
- **Requires:** BER-32 landed and Berilo restarted
- **Procedure:** on a playing video press `"Ventana flotante"`, move and resize the window, use its controls, bring it back from the address bar button; repeat from the menu row.
- **Pass condition:** the video plays in the small window over other apps and returns to the page still playing.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-32.md)

## VAL-BER-32-4 — A site's own button and a video in a frame
- **Status:** pending
- **Related implementation:** BER-32
- **Requires:** BER-32 landed and Berilo restarted
- **Procedure:** use a site's own picture in picture button, then float a video embedded from another site; lock the session while one floats.
- **Pass condition:** both float and return; the lock covers the window.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-32.md)

## VAL-BER-32-5 — Translation models are asked for first
- **Status:** pending
- **Related implementation:** BER-32
- **Requires:** BER-32 landed and Berilo restarted
- **Procedure:** open a page in English, press the translate button, refuse, press again and accept.
- **Pass condition:** nothing is downloaded before you accept; the card shows the size and progress; a cancelled download leaves nothing.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-32.md)

## VAL-BER-32-6 — A page is translated on this machine
- **Status:** pending
- **Related implementation:** BER-32
- **Requires:** BER-32 landed and Berilo restarted
- **Procedure:** translate a long page with forms and links, press `"Ver original"`, set `"Traducir siempre"` and reload.
- **Pass condition:** the text changes in place with the layout kept, fields keep what you typed, the original comes back, the rule translates by itself.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-32.md)

## VAL-BER-32-7 — Translation with no network
- **Status:** pending
- **Related implementation:** BER-32
- **Requires:** BER-32 landed and Berilo restarted
- **Procedure:** with the models present, disconnect the network and translate a page already loaded.
- **Pass condition:** the page is translated.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-32.md)

## VAL-BER-32-8 — The translation settings
- **Status:** pending
- **Related implementation:** BER-32
- **Requires:** BER-32 landed and Berilo restarted
- **Procedure:** in General, turn the offer off and on, change the target language, remove a rule and delete a downloaded model.
- **Pass condition:** pages follow each change and the model is asked for again when needed.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-01-ber-32.md)

## VAL-BER-33-1 — Importing again adds only what is new
- **Status:** pending
- **Related implementation:** BER-33
- **Requires:** BER-33 landed and Berilo restarted
- **Procedure:** import from the settings, count the pins, tabs and bookmarks, add one pinned tab in Floorp, close Floorp and import again.
- **Pass condition:** only the new pin appears; no space, tab or bookmark is repeated.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-02-ber-33.md)

## VAL-BER-35-1 — No line beside the page
- **Status:** pending
- **Related implementation:** BER-35
- **Requires:** BER-35 landed and Berilo restarted
- **Procedure:** look at the page's edge with the icon column, the full sidebar and compact mode, each with the sidebar left and right.
- **Pass condition:** no coloured line beside the page; the profile's dot keeps its colour.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-02-ber-35.md)

## VAL-BER-36-1 — Turning pages with > and <
- **Status:** pending
- **Related implementation:** BER-36
- **Requires:** BER-36 landed and Berilo restarted
- **Procedure:** on a forum, a shop listing and a search result with a pager, hold the right button and draw `>`, then `<`; then on a page with no pager.
- **Pass condition:** the next and previous page open; after `>` three times, Back returns one page at a time; without a pager the capsule says none was found and nothing is clicked.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-02-ber-36.md)

## VAL-BER-36-2 — A small picture waits for its large one
- **Status:** pending
- **Related implementation:** BER-36
- **Requires:** BER-36 landed and Berilo restarted
- **Procedure:** with a large zoom size set, rest the pointer on thumbnails that link to larger pictures.
- **Pass condition:** a spinner shows and then the large picture; the small one never flashes first.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-02-ber-36.md)

## VAL-BER-36-3 — Pausing the zoom
- **Status:** pending
- **Related implementation:** BER-36
- **Requires:** BER-36 landed and Berilo restarted
- **Procedure:** press Ctrl+Alt+I, rest on a picture, press it again and rest once more, without reloading.
- **Pass condition:** paused, nothing opens; resumed, the zoom opens again; the capsule says each.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-02-ber-36.md)

## VAL-BER-38-1 — Asking which paginator
- **Status:** pending
- **Related implementation:** BER-38
- **Requires:** BER-38 landed and Berilo restarted
- **Procedure:** on a page with two paginators, draw `>`; pick with a click, then repeat on another such page and pick with a digit; try Esc.
- **Pass condition:** each control has a numbered frame and the page is not dimmed; the click or digit turns that one; Esc removes the frames and nothing is pressed.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-02-ber-38.md)

## VAL-BER-38-2 — The pick is remembered
- **Status:** pending
- **Related implementation:** BER-38
- **Requires:** BER-38 landed and Berilo restarted
- **Procedure:** after picking, go to another page of the same list and draw `>` and `<`.
- **Pass condition:** the same paginator turns without asking; on the first page `<` says there is no previous page instead of pressing another.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-02-ber-38.md)

## VAL-BER-38-3 — Forgetting the pick
- **Status:** pending
- **Related implementation:** BER-38
- **Requires:** BER-38 landed and Berilo restarted
- **Procedure:** forget from the page menu, draw `>` again; then forget everything from Settings.
- **Pass condition:** after each, Berilo asks again; the menu row and the Settings note show only while something is remembered.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-02-ber-38.md)

## VAL-BER-38-4 — Loading more
- **Status:** pending
- **Related implementation:** BER-38
- **Requires:** BER-38 landed and Berilo restarted
- **Procedure:** on a list with a "load more" button, hold the right button and draw `v`; then on a page without one, and draw `←` and `→` short and curved.
- **Pass condition:** the button is pressed and the capsule says so; without one it says none was found; curved `←` and `→` still go back and forward.
- **Result:** not run
- **Evidence:** [evidence](../docs/evidence/2027-01-02-ber-38.md)
