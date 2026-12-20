#!/bin/sh
# Prints the commands that install the Celestina greeter, switch greetd to it
# and go back (greeter design §8). It only PRINTS. It runs nothing, needs no
# root and changes nothing: the author reads the commands and runs them himself.
# It uses shell built-ins only (`printf`, `cd`, `pwd`, `test`), so it does not
# even start another program.
#
# Usage: install.sh [RELEASE_DIR [NIRI_CONFIG]]
#   RELEASE_DIR  where `cargo build --release` put the binaries
#                (default: <repo>/celestina/target/release)
#   NIRI_CONFIG  the niri config whose `output` blocks the greeter's profile
#                takes (default: $HOME/.config/niri/config.kdl)
set -eu

# Where this file is, without `dirname`: <repo>/celestina/contrib/greetd.
case $0 in
*/*) here=${0%/*} ;;
*) here=. ;;
esac
repo=$(cd "$here/../../.." && pwd)

release=${1:-$repo/celestina/target/release}
niri_config=${2:-${HOME:-}/.config/niri/config.kdl}
user=${USER:-${LOGNAME:-}}

if [ -z "$user" ] || [ -z "${HOME:-}" ]; then
    printf '%s\n' 'install.sh: USER (or LOGNAME) and HOME must be set' >&2
    exit 2
fi
# The printed lines single-quote the paths, so a quote in one cannot be printed.
for value in "$repo" "$release" "$niri_config" "$user"; do
    case $value in
    *"'"*)
        printf '%s\n' 'install.sh: a single quote in a path or a name is not supported' >&2
        exit 2
        ;;
    esac
done

contrib=$repo/celestina/contrib/greetd
style=$repo/celestina-style
profile=/etc/greetd/celestina-greeter.kdl
fonts=/usr/local/share/celestina/fonts
icons=/usr/local/share/celestina/icons
state=/var/lib/celestina-greeter

# One line, no single quote: it is printed between single quotes. It reads
# the niri config twice. The first pass measures every top-level
# `output "..." { ... }` block by the pixels of its `mode` and notes whether
# one already says `focus-at-startup`. The second copies those blocks, nested
# braces and all, and nothing else, and, unless one already says it, adds
# `focus-at-startup;` after the opening brace of the largest (ties to the name
# that sorts first): the output the greeter puts its card on (greeter design
# section 5.2), so niri starts with that output focused and the pointer on it,
# and the card has the keyboard before any click. A block without a `mode`
# counts as no pixels; with none measured, no block gets it. It matches the
# greeter only when every connected output has its `mode` written.
awk_program='FNR == 1 { pass++; inb = 0; n = 0; if (pass == 2 && !has) { for (i = 1; i <= blocks; i++) { if (px[i] > 0 && (px[i] > bpx || (px[i] == bpx && nm[i] < bnm))) { best = i; bpx = px[i]; bnm = nm[i] } } } } /^[ \t]*output[ \t]+"/ && !inb { inb = 1; depth = 0; seen = 0; n++; if (pass == 1) { blocks = n; s = $0; sub(/^[ \t]*output[ \t]+"/, "", s); sub(/".*/, "", s); nm[n] = s } } inb { l = $0; sub(/\/\/.*/, "", l); o = gsub(/[{]/, "{", l); c = gsub(/[}]/, "}", l); if (pass == 1) { if (match(l, /(^|[ \t;{])mode[ \t]+(custom=[a-z]+[ \t]+)?"[0-9]+x[0-9]+/)) { m = substr(l, RSTART, RLENGTH); sub(/.*"/, "", m); split(m, wh, "x"); px[n] = wh[1] * wh[2] } if (l ~ /(^|[ \t;{])focus-at-startup/) { has = 1 } } else { if (n == best && o > 0 && !seen) { sub(/[{]/, "{ focus-at-startup;") } print } depth += o - c; if (o > 0) { seen = 1 } if (seen && depth <= 0) { inb = 0 } }'

say() {
    printf '%s\n' "$1"
}

say "# Celestina greeter: install, switch, way back. Read it, then run it yourself."
say "# Nothing below has been run. Built files come from: $release"
say ""
say "# 1. The files the install needs must exist (each line prints MISSING or stays quiet)."
say "for f in '$release/celestina-greeter' '$contrib/celestina-greeter-session' '$contrib/celestina-greeter.kdl' '$style/fonts/Geist-Variable.ttf' '$style/icons/arrow-right.svg' '$style/icons/circle-alert.svg' '$style/icons/moon.svg' '$style/icons/power.svg' '$style/icons/rotate-ccw.svg' '$niri_config'; do [ -f \"\$f\" ] || echo \"MISSING: \$f\"; done"
say ""
say "# 2. The program and the wrapper."
say "# The new program needs the font of step 3, by name: run both steps, or the login screen does not start."
say "sudo install -m 0755 -o root -g root '$release/celestina-greeter' /usr/local/bin/celestina-greeter"
say "sudo install -m 0755 -o root -g root '$contrib/celestina-greeter-session' /usr/local/bin/celestina-greeter-session"
say ""
say "# 3. The font and the five icons the screen draws."
say "sudo install -d -m 0755 -o root -g root /usr/local/share/celestina $fonts $icons"
say "sudo install -m 0644 -o root -g root '$style/fonts/Geist-Variable.ttf' $fonts/Geist-Variable.ttf"
for icon in arrow-right circle-alert moon power rotate-ccw; do
    say "sudo install -m 0644 -o root -g root '$style/icons/$icon.svg' $icons/$icon.svg"
done
say ""
say "# 4. The compositor profile, then your output blocks appended to it (the largest output"
say "#    gets focus-at-startup), then a parse check."
say "sudo install -d -m 0755 -o root -g root /etc/greetd"
say "sudo install -m 0644 -o root -g root '$contrib/celestina-greeter.kdl' $profile"
printf "awk '%s' '%s' '%s' | sudo tee -a %s >/dev/null\n" "$awk_program" "$niri_config" "$niri_config" "$profile"
say "niri validate -c $profile"
say ""
say "# 5. The greeter's state directory and the backdrop directory the shell writes."
say "sudo install -d -m 0755 -o greeter -g greeter $state"
say "sudo install -d -m 2750 -o $user -g greeter $state/backdrop"
say "# An install made before CEL-I-021 has the directory at 0750: make it setgid so the shell can write the backdrop."
say "sudo chmod 2750 $state/backdrop"
say ""
say "# 6. The switch. WARNING: restarting greetd ends the graphical session."
say "#    Close your work first. Have step 7 ready: a TTY is Ctrl+Alt+F2."
say "#    In /etc/greetd/config.toml change the one command line of [default_session] to:"
say "#      command = \"/usr/local/bin/celestina-greeter-session\""
say "#    and keep greetd's own text login commented beside it, as the way back:"
say "#      # command = \"/usr/bin/agreety --cmd niri-session\""
say "#    A copy of the whole file is at $contrib/config.toml.example."
say "sudoedit /etc/greetd/config.toml"
say "sudo systemctl restart greetd"
say ""
say "# 7. The way back, from any TTY (Ctrl+Alt+F2 works: greetd owns VT 1 only)."
say "#    Put greetd's own text login in /etc/greetd/config.toml (comment the Celestina line):"
say "#      command = \"/usr/bin/agreety --cmd niri-session\""
say "sudoedit /etc/greetd/config.toml"
say "sudo systemctl restart greetd"
say "# agreety comes with greetd (package greetd-agreety): it asks for a name and a password and starts niri."
say ""
say "# 8. Once: greetd waits for plymouth to let go of the screen. Without it, on a cold boot"
say "#    greetd can start while plymouth still holds the display, and the greeter's niri"
say "#    fails to take it (EBUSY) and shows nothing. Takes effect at the next boot."
say "sudo install -d -m 0755 -o root -g root /etc/systemd/system/greetd.service.d"
say "printf '[Unit]\\nAfter=plymouth-quit.service\\n' | sudo tee /etc/systemd/system/greetd.service.d/after-plymouth.conf >/dev/null"
say "sudo systemctl daemon-reload"
