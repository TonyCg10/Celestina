# Malaquita

The suite's software store and update centre. One window finds and installs
packages from the official repositories, the AUR and Flathub, shows what is
installed, updates the whole system with honest progress, and cleans what the
system piles up. It replaces Shelly and the shell's terminal update. It is also the door for AppImage files:
Calisto reads, isolates, updates and removes them; Malaquita asks and shows.

Five pages: Explorar, Instalados, Actualizaciones, Mantenimiento and
Historial, with the search in the top bar. An application found in several
origins is one card with an origin selector.

Privileged work runs in `malaquita-helper`, a one-shot `pkexec` helper
installed as a local pacman package (`malaquita-helper/packaging`), one polkit
action per operation. AUR packages are built by paru in Calisto's sandbox and
approved without a terminal, in Barita, through Calisto.

Written in Rust on the suite's toolkit. See the
[design](../docs/superpowers/specs/2026-12-24-malaquita-design.md) and the
[plan](../docs/superpowers/plans/2026-12-25-malaquita-plan.md).

## What an application leaves behind

Removing an application opens a page, not a dialog: the folders it created or
is named after, why each one is listed, and its size. Only what is marked goes
to the Trash, and it can be restored from there. Mantenimiento lists what
applications already removed left, and the card of an installed one shows what
it has created. What Calisto observes (protocol 12, Calisto 0.13 or later) is
the strong evidence; without it only names match, and the page says so.

The rules are prudent on purpose:

- documents, shared folders, the suite's own and folders holding a program on
  `PATH` are never offered;
- a folder another installed application writes or claims, or one whose writer
  cannot be told, is shown and cannot be marked;
- a match only `pacman.log` or a file name in the autostart, unit, desktop
  entry or `~/.local/bin` roots supports is never marked;
- nothing is marked or moved while the package or Flatpak list cannot be read,
  and each folder is checked again just before it moves.

## Running

- An AppImage that needs X11 is installed, with an X server of its own, from Calisto 0.12 with
  `xwayland-satellite`; otherwise the sheet says what is missing.
- `malaquita [--page <explorar|instalados|actualizaciones|mantenimiento|historial>] [--search TEXT] [--install FILE.AppImage]`.
- `MALAQUITA_FAKE=1 malaquita` shows every page from sample data and changes
  nothing outside the process.

## Installing

`scripts/build-production.sh`, `scripts/verify-production.sh`, then
`scripts/deploy-production.sh` (the window and `paru-sudo` under `~/.local`).
The helper and the policy are the author's:
`cd malaquita-helper/packaging && makepkg -si`. Without them the window shows
everything and each privileged button names the missing step.
