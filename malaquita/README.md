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
