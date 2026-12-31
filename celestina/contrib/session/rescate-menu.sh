#!/usr/bin/bash
# The rescue session's menu: why it runs, and one key for each way out. Every
# action returns here. It never reads a password: sudo asks for its own.
#
# The variables below default to the real commands; the tests override them.
set -u

case $0 in
*/*) here=${0%/*} ;;
*) here=. ;;
esac
# Half installed: a shell is better than a terminal that closes.
[ -r "$here/locale/menu-es.sh" ] || exec "${SHELL:-/bin/sh}"
. "$here/locale/menu-es.sh"

runtime=${XDG_RUNTIME_DIR:-}
state=${XDG_STATE_HOME:-$HOME/.local/state}/celestina
fork=${CELESTINA_NIRI:-$HOME/.local/lib/celestina/niri}
previous=${PREVIOUS_NIRI:-$HOME/.local/lib/celestina/niri.prev}
stock=${STOCK_NIRI:-/usr/bin/niri}
pacman_log=${PACMAN_LOG:-/var/log/pacman.log}
pacman_cache=${PACMAN_CACHE:-/var/cache/pacman/pkg}
shelly_log=${SHELLY_LOG:-/var/log/shelly.log}
pacman=${PACMAN:-/usr/bin/pacman}
sudo=${SUDO:-/usr/bin/sudo}
journalctl=${JOURNALCTL:-/usr/bin/journalctl}
systemctl=${SYSTEMCTL:-/usr/bin/systemctl}
rebuild=${REBUILD:-}
shown=15
offered=5

blue=$'\e[1;34m' dim=$'\e[90m' red=$'\e[31m' yellow=$'\e[33m'
green=$'\e[32m' bold=$'\e[1m' plain=$'\e[0m'

reason=
previous_reason=
if [ -n "$runtime" ] && [ -r "$runtime/celestina-rescate.motivo" ]; then
    { IFS= read -r reason; IFS= read -r previous_reason; } <"$runtime/celestina-rescate.motivo"
fi
error_line=
case $reason in
"code "*) error_line=$("$journalctl" --user -u niri.service -b -o cat 2>/dev/null |
    grep -E 'error while loading|panicked' | tail -n 1) ;;
esac

clear_screen() {
    printf '\e[2J\e[3J\e[H'
}

# Ctrl+C stops what an action runs, never the menu. A handler, not an ignored
# signal, so that the commands it starts can still be stopped.
trap : INT

# One key, no Enter. The menu ends when its input does.
key=
ask_key() {
    while :; do
        IFS= read -rsn1 key && break
        # Over 128 is a signal, not the end of the input.
        [ $? -gt 128 ] || exit 0
    done
    # An arrow or Delete arrives as several characters: none of them is a choice.
    if [ "$key" = $'\e' ]; then
        drain
        key=
    fi
}

# Forgets what was typed and not yet read.
drain() {
    while IFS= read -rsn1 -t 0.05 _; do :; done
}

# Keys pressed while a command ran answer no question.
drain_typed() {
    [ -t 0 ] && drain
}

pause() {
    drain_typed
    printf '\n%s' "$press_key"
    ask_key
}

# Why the first option is not offered; empty when it is.
previous_off() {
    if [ ! -e "$previous" ] || [ "$previous" -ef "$fork" ]; then
        printf '%s' "$off_no_copy"
    elif [ -n "$previous_reason" ]; then
        printf '%s' "$off_failed"
    fi
}

header() {
    printf '%s%s%s\n\n' "$bold" "$title" "$plain"
    case $reason in
    "code "*)
        local code=${reason#code } format=$failed_only_fmt
        code=${code%% *}
        if [ -n "$previous_reason" ]; then
            format=$failed_fmt
        elif [ ! -e "$previous" ]; then
            format=$failed_no_copy_fmt
        fi
        # The format is the resource's own.
        # shellcheck disable=SC2059
        printf "$format\\n" "$red" "$code" "$plain"
        [ -n "$error_line" ] && printf '%s%s%s\n' "$dim" "$error_line" "$plain"
        ;;
    requested) printf '%s\n' "$asked" ;;
    asked-previous) printf '%s\n' "$asked_previous" ;;
    *) printf '%s\n' "$unknown" ;;
    esac
    printf '\n'
}

# option NUMBER NAME HELP [WHY_OFF]
option() {
    if [ -n "${4:-}" ]; then
        printf '%s  %s  %s  (%s)%s\n' "$dim" "$1" "$2" "$4" "$plain"
    else
        printf '  %s%s%s  %s\n' "$blue" "$1" "$plain" "$2"
    fi
    printf '%s     %s%s\n' "$dim" "$3" "$plain"
}

menu() {
    clear_screen
    header
    option 1 "$opt1" "$help1" "$(previous_off)"
    option 2 "$opt2" "$help2"
    option 3 "$opt3" "$help3"
    option 4 "$opt4" "$help4"
    option 5 "$opt5" "$help5"
    option 6 "$opt6" "$help6"
    printf '\n%s%s%s\n\n%s' "$dim" "$way_out" "$plain" "$choose"
}

go_back() {
    [ -z "$(previous_off)" ] || return 0
    mkdir -p -- "$state" && : >"$state/celestina-anterior" || return 0
    "$stock" msg action quit --skip-confirmation 2>/dev/null && return 0
    # A quit that works ends in an error too: niri stops before it answers, and
    # this terminal dies with it during the wait. Only a niri that still answers
    # did not quit.
    sleep "${QUIT_WAIT:-3}"
    "$stock" msg version >/dev/null 2>&1 || return 0
    rm -f -- "$state/celestina-anterior"
    printf '\n%s\n' "$quit_failed"
    pause
}

rebuild_niri() {
    clear_screen
    if [ -n "$rebuild" ]; then
        "$rebuild"
    else
        sh "$HOME/CODIGO/NIRI-MELIBEA/scripts/install.sh"
    fi && rm -f -- "$state/celestina-anterior"
    pause
}

# The transactions of pacman's log that upgraded something, newest first: a
# `@ timestamp count` line, then `name old new` for each package. A transaction
# that upgraded and never completed, with none completed after it, is a lone
# `!`.
upgrades() {
    awk -v offered="$offered" '
        / \[ALPM\] transaction started$/ { n = 0 }
        / \[ALPM\] upgraded / {
            old = $5; sub(/^\(/, "", old); new = $7; sub(/\)$/, "", new)
            line[++n] = $4 " " old " " new; when = substr($1, 2, length($1) - 2); open = 1
        }
        / \[ALPM\] transaction completed$/ {
            if (n) {
                total++; size[total] = n; date[total] = when
                for (i = 1; i <= n; i++) keep[total, i] = line[i]
            }
            n = 0; open = 0
        }
        END {
            if (open) print "!"
            for (t = total; t > 0 && t > total - offered; t--) {
                print "@ " date[t] " " size[t]
                for (i = 1; i <= size[t]; i++) print keep[t, i]
            }
        }
    ' "$pacman_log" 2>/dev/null
}

# 2026-12-16T14:56:30-0500 -> 16-12-2026 14:56
day() {
    printf '%s' "${1:8:2}-${1:5:2}-${1:0:4} ${1:11:5}"
}

# The cached package file of NAME at VERSION. A file name ends in the
# architecture, which has no dash.
cached() {
    local prefix=$pacman_cache/$1-$2- file
    for file in "$prefix"*.pkg.tar.zst; do
        [ -e "$file" ] || continue
        case ${file#"$prefix"} in
        *-*) continue ;;
        esac
        printf '%s' "$file"
        return 0
    done
    return 1
}

# Lists the last upgrades and takes one.
undo() {
    clear_screen
    printf '%s%s%s\n\n' "$bold" "$opt3" "$plain"
    local rows=() starts=() row at count name rest format index
    mapfile -t rows < <(upgrades)
    if [ "${rows[0]:-}" = '!' ]; then
        printf '%s\n' "$cut_short"
        pause
        return
    fi
    for index in "${!rows[@]}"; do
        [ "${rows[index]:0:1}" = @ ] && starts+=("$index")
    done
    if [ "${#starts[@]}" -eq 0 ]; then
        printf '%s\n' "$no_update"
        pause
        return
    fi
    index=0
    for row in "${starts[@]}"; do
        read -r _ at count <<<"${rows[row]}"
        read -r name rest <<<"${rows[row + 1]}"
        index=$((index + 1))
        format=$entry_fmt
        [ "$count" -eq 1 ] && format=$entry_one_fmt
        # The format is the resource's own.
        # shellcheck disable=SC2059
        printf "  $format" "$blue$index$plain" "$(day "$at")" "$count" "$name"
    done
    # Its log carries no package names: say so rather than guess.
    read -r _ at _ <<<"${rows[0]}"
    if [ -e "$shelly_log" ] &&
        [ "$(stat -c %Y -- "$shelly_log")" -gt "$(date -d "$at" +%s)" ]; then
        printf '\n%s%s%s\n' "$yellow" "$shelly_used" "$plain"
    fi
    # shellcheck disable=SC2059
    printf "\n$pick" "$index"
    ask_key
    case $key in
    [1-9]) [ "$key" -le "$index" ] || return 0 ;;
    *) return 0 ;;
    esac
    row=${starts[key - 1]}
    read -r _ at count <<<"${rows[row]}"
    undo_one "$at" "${rows[@]:row+1:count}"
}

# undo_one TIMESTAMP `name old new`...
undo_one() {
    local at=$1 line name old new file installed glibc= missing= moved= format
    local files=() index=0
    shift
    clear_screen
    printf '%s%s%s\n' "$bold" "$opt3" "$plain"
    format=$header_fmt
    [ "$#" -eq 1 ] && format=$header_one_fmt
    # shellcheck disable=SC2059
    printf "$format" "$(day "$at")" "$#"
    for line in "$@"; do
        read -r name old new <<<"$line"
        index=$((index + 1))
        [ "$index" -le "$shown" ] &&
            printf '  %-16s %s  →  %s%s%s\n' "$name" "$new" "$green" "$old" "$plain"
        [ "$name" = glibc ] && glibc=1
        # Only what is still as that upgrade left it goes back.
        installed=$("$pacman" -Q "$name" 2>/dev/null)
        installed=${installed#* }
        # shellcheck disable=SC2059
        if [ -z "$installed" ]; then
            moved+=$(printf "$gone_fmt" "$name")$'\n'
        elif [ "$installed" != "$new" ]; then
            moved+=$(printf "$moved_fmt" "$name" "$installed")$'\n'
        fi
        if file=$(cached "$name" "$old"); then
            files+=("$file")
        else
            # shellcheck disable=SC2059
            missing+=$(printf "$missing_fmt" "$name" "$old")$'\n'
        fi
    done
    # shellcheck disable=SC2059
    [ "$#" -gt "$shown" ] && printf "$more_fmt" "$(($# - shown))"
    printf '\n'
    if [ -n "$moved$missing" ]; then
        printf '%s%s%s' "$red" "$(printf '%s' "$moved$missing" | head -n "$shown")" "$plain"
        printf '\n%s\n\n%s\n' "$nothing_undone" "$snapshots"
        pause
        return
    fi
    printf '%s\n' "$from_cache"
    [ -n "$glibc" ] && printf '%s%s%s\n' "$yellow" "$has_glibc" "$plain"
    printf '%s\n%s\n\n%s' "$comes_back" "$keep_open" "$continue_ask"
    drain_typed
    ask_key
    [ "$key" = s ] || return 0
    printf '\n'
    "$sudo" "$pacman" -U "${files[@]}"
    pause
}

show_log() {
    "$journalctl" --user -u niri.service -b
}

terminal() {
    clear_screen
    "${SHELL:-/bin/sh}"
}

restart() {
    printf '\n%s' "$reboot_ask"
    drain_typed
    ask_key
    [ "$key" = s ] && "$systemctl" reboot
}

while :; do
    menu
    ask_key
    case $key in
    1) go_back ;;
    2) rebuild_niri ;;
    3) undo ;;
    4) show_log ;;
    5) terminal ;;
    6) restart ;;
    esac
done
