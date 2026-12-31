#!/bin/sh
# Prints the commands that install the session fallback and undo it. It only
# PRINTS: it runs nothing, needs no root and changes nothing.
#
# Usage: install.sh
set -eu

case $0 in
*/*) here=${0%/*} ;;
*) here=. ;;
esac
contrib=$(cd "$here" && pwd)
home=${HOME:?install.sh: HOME must be set}

# The printed lines single-quote the paths, so a quote in one cannot be printed.
for value in "$contrib" "$home"; do
    case $value in
    *"'"*)
        printf '%s\n' 'install.sh: a single quote in a path is not supported' >&2
        exit 2
        ;;
    esac
done

lib=$home/.local/lib/celestina
dropins=$home/.config/systemd/user/niri.service.d

say() {
    printf '%s\n' "$1"
}

say "# Session fallback: read it, then run it yourself, with your work saved."
say ""
say "# 1. The supervisor, the rescue profile and its menu."
say "install -D -m 0755 '$contrib/celestina-niri-session' '$lib/celestina-niri-session'"
say "install -D -m 0644 '$contrib/rescate.kdl' '$lib/rescate.kdl'"
say "install -D -m 0755 '$contrib/rescate-menu.sh' '$lib/rescate-menu.sh'"
say "install -D -m 0644 '$contrib/locale/menu-es.sh' '$lib/locale/menu-es.sh'"
say "/usr/bin/niri validate -c '$lib/rescate.kdl'"
say ""
say "# 2. The rescue session of the greeter and the pacman hook."
say "sudo install -D -m 0755 -o root -g root '$contrib/celestina-rescate' /usr/local/bin/celestina-rescate"
say "sudo install -D -m 0644 -o root -g root '$contrib/rescate.desktop' /usr/share/wayland-sessions/rescate.desktop"
say "sudo install -D -m 0644 -o root -g root '$contrib/95-celestina-libdisplay-info.hook' /etc/pacman.d/hooks/95-celestina-libdisplay-info.hook"
say ""
say "# 3. Last, the switch. The drop-in in place is kept as override.conf.bak."
say "if [ -f '$dropins/override.conf' ] && ! grep -q celestina-niri-session '$dropins/override.conf'; then cp --update=none '$dropins/override.conf' '$dropins/override.conf.bak'; fi"
say "test -x '$lib/celestina-niri-session' && install -D -m 0644 '$contrib/niri.service.override.conf' '$dropins/override.conf'"
say "systemctl --user daemon-reload"
say ""
say "# The way back, from any TTY (Ctrl+Alt+F2). Without a .bak, remove override.conf."
say "#   cp '$dropins/override.conf.bak' '$dropins/override.conf'"
say "#   systemctl --user daemon-reload"
say "#   sudo rm /usr/local/bin/celestina-rescate /usr/share/wayland-sessions/rescate.desktop /etc/pacman.d/hooks/95-celestina-libdisplay-info.hook"
