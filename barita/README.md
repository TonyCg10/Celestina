# Barita

The Celestina window of Calisto, the author's security centre. Eleven pages
show what Calisto knows: a summary, vulnerabilities, the antivirus, camera and microphone
use, application permissions, AUR approvals, which application connects
where, listening ports, the network blocks, what starts at boot, and what
changed since the last look.

Connections lists each application and the destinations it reached, by name
when the resolver knew one. A destination an application had not used before
is marked new until the author acknowledges it, and each application has its
own switch for Calisto's grouped notice. The page needs Calisto 0.4 with
`calistod` running; an older Calisto fills the other pages and says so on
this one.

Startup (Inicio) also acts on a unit: disable or mask it, stop it now as
well, or stop it until the next boot. Before anything changes, a dialog shows
what Calisto's dry run answered: the sockets and timers that would start the
unit again (each in the same change, on by default), what stops with it, what
can no longer start and what no longer starts at boot. Units Calisto protects
show why and offer no action. System units ask for the password in
Celestina's own window; user units do not. Every change leaves a notice with
Undo, and the unit's card keeps an Undo while the change holds. The actions
need Calisto 0.6; an older Calisto leaves the page read-only.

Antivirus has two tabs. The first starts a quick scan or a scan of one
folder, shows the running scan, the watched folders (add or remove one), the
age of ClamAV's signatures and the last scans. The second lists the files
Calisto set aside: a dialog gives one back to the place Calisto answers, never
over another file, and by default stops warning about that file while it does
not change. Barita never opens, moves or deletes a file itself, and Calisto
deletes nothing. The page needs Calisto 0.8 and ClamAV; without either it says
what is missing.

Connections and Blocks (Bloqueos) also block the network. An application's
card cuts its whole network and gives it back; each destination row blocks
that name or address for that application alone. A confirm dialog says what
the block reaches (a LAN device, every address the resolver gives the name,
and a warning when the application is a browser that may resolve names on its
own), then Celestina asks for the password. A new block is undone by itself
after 60 seconds unless the floating bar's Keep (or the shell notice's) is
pressed; the bar follows every page. Blocks lists the rules by application,
adds one by name or address (with or without subdomains), removes one at once
with the password, shows the changes undone lately with a way to apply them
again, and what is never blocked. Protected services and applications Calisto
knows only by their executable cannot be blocked. If anything goes wrong,
`sudo systemctl stop calistod` removes every block at once. The blocks need
Calisto 0.7 with `calistod` holding `CAP_NET_ADMIN`; without it the page says
what is missing.

Permissions is also an editor. Barita changes the Flatpak overrides of an
application, the global one, the leftovers of uninstalled applications and
the portal's screen-sharing grants, always through Calisto: a change shows
the lines it writes, a broad grant asks first, and every change leaves a
notice with Undo and a record in Calisto's journal (`calisto journal`,
`calisto undo`).

Permissions also lists the applications Calisto runs isolated, and isolates one
from the menu: the dialog shows the files Calisto's dry run would write. A
profile's editor sets network, sound, graphics, folders, portals and session-bus
names; removing a profile keeps its home. With Calisto 0.12 an application that needs X11 is
isolated with an X server of its own, and a profile chooses «Ventanas»: restricted Wayland or that
server; without `xwayland-satellite` the page says so, and an older Calisto keeps refusing X11. An AppImage's profile starts with
where it came from (signature, updates, previous version, content, antivirus),
and a download signed with another key waits for a review; installing, updating
and removing it belong to Malaquita. While panic mode is on every page says so;
its button lifts the profiles half only, and network blocks come back with
`calisto panic --off` in a terminal. Profiles need Calisto 0.9, AppImages
0.10.3. A row blocked by a rule that covers subdomains names the rule and leads
to it.

A Calisto older than 0.3 still fills every page; the editor is read-only and
says so.

Written in Rust on the suite's toolkit. See the
[design](../docs/superpowers/specs/2026-12-24-barita-design.md) and the
[plan](../docs/superpowers/plans/2026-12-24-barita-plan.md); Connections has
its own [plan](../docs/superpowers/plans/2026-12-24-barita-connections-plan.md),
and so does [Antivirus](../docs/superpowers/plans/2026-12-25-barita-antivirus-plan.md).

## Running

- `barita` connects to `$CALISTO_SOCKET`, or to `$XDG_RUNTIME_DIR/calisto.sock`.
- `barita --app calisto:NAME` (or `org.calisto.run.NAME`) opens Permissions on
  that profile.
- `barita --app KEY` opens Connections on the application with that key (the
  notice's `Ver` button runs it).
- `barita --area quarantine` opens Antivirus on the quarantine (the `Ver` of a
  detection's notice runs it).
- `barita --page NAME` opens a page (`aur` or a slug such as `connections`);
  `barita --pkg BASE` opens the review sheet of an AUR package that Calisto
  (0.4 or newer, protocol 4) stopped. A second launch hands the same place to
  the running window. The sheet approves or rejects through Calisto; a package
  with a serious finding needs its name typed, and one with more hosts than
  Calisto lists is approved only with `calisto aur approve` in a terminal.
- `BARITA_FAKE=1 barita` shows every page from sample data and changes
  nothing outside the process.

## Installing

`scripts/build-production.sh`, `scripts/verify-production.sh`, then
`scripts/deploy-production.sh`. Deploy installs `barita`, the desktop entry and
the icon. Calisto 0.3 must be installed and running to edit permissions.
