#!/bin/sh

set -eu

# Copied from celestina-qt/scripts/dev-session.sh at
# c7fb0b5d8a48ace14d3f7e1184aa4f780d90f413 (salvage by copy, AGENTS.md
# "Halted projects"), adapted for the Rust shell: the nest runs the
# `celestina` binary itself instead of the halted shell's `dev-restart.sh`
# (there is no `--restart`; quit the shell with `celestina quit` from
# `--shell` and start it again with `niri msg action spawn`), `--binary`
# names the binary, `--once` runs it once and closes the nest (the smoke's
# mode), and the strength-override strip follows this profile's one layer
# rule.
#
# dev-session.sh — a nested niri in a window, to look at Celestina without
# touching the session you are looking at it from.
#
#   dev-session.sh              start the nest and run the shell inside it
#   dev-session.sh --own-bus    the same, on a session bus of the nest's own
#   dev-session.sh --shell      open a shell attached to the running nest
#   dev-session.sh --once PREFIX ... -- ARGS
#                               run the shell once with ARGS, its stdout,
#                               stderr and exit status written to
#                               PREFIX.out, PREFIX.err and PREFIX.status,
#                               then close the nest
#   --probe SCRIPT              with --once: run SCRIPT inside the nest beside
#                               the shell (same bus and display), its output
#                               and status in PREFIX.probe and
#                               PREFIX.probe.status
#
# The nest reproduces the author's own working monitor by default: its window
# is placed fullscreen on `DP-1`, the 3840x2160 output, and the nested `winit`
# output is given scale 1.5, the factor that monitor really runs at. `--scale`
# and `--monitor` change or disable both halves for a deliberate second case.
#
# What this does NOT do: it never passes `--session` to niri (which would
# import this nest's environment into systemd and D-Bus globally), never reads
# or writes the author's niri configuration, and never activates anything on
# the live session.

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
# shellcheck source=scripts/nest-run.sh
. "$here/nest-run.sh"
project_root=$(CDPATH= cd -- "$here/.." && pwd)
# CELESTINA_NEST_CONFIG names a different profile, for comparing compositor
# behaviour without editing the reference one.
config=${CELESTINA_NEST_CONFIG:-$here/dev-session.kdl}
runtime=${XDG_RUNTIME_DIR:-/tmp}
env_file=$runtime/celestina-dev-session.env

# The author's 4K monitor and the factor it really runs at.
scale=1.5
monitor=DP-1
# Whether the nest gets a session bus of its own. By default it shares the
# desktop's, which is what makes the tray and the shell's own name behave as
# they really do; the cost is every well-known name the live session already
# owns (a shell that finds `org.celestina.Shell` taken exits at once). On its
# own bus the nested shell claims its names unopposed, and nothing on the
# desktop's bus is touched.
own_bus=no
binary=$project_root/target/release/celestina
once=
probe=

usage() {
    echo "usage: dev-session.sh [--shell]" >&2
    echo "                      [--own-bus] [--binary PATH] [--once PREFIX [--probe SCRIPT]]" >&2
    echo "                      [--scale FACTOR] [--monitor NAME|none]" >&2
    echo "                      [-- shell arguments...]" >&2
}

mode=start
case "${1:-}" in
    --shell) mode=shell; shift ;;
esac

while [ "$#" -gt 0 ]; do
    case "$1" in
        --scale) [ "$#" -ge 2 ] || { usage; exit 2; }; scale=$2; shift 2 ;;
        --monitor) [ "$#" -ge 2 ] || { usage; exit 2; }; monitor=$2; shift 2 ;;
        --binary) [ "$#" -ge 2 ] || { usage; exit 2; }; binary=$2; shift 2 ;;
        --probe) [ "$#" -ge 2 ] || { usage; exit 2; }; probe=$2; shift 2 ;;
        --once) [ "$#" -ge 2 ] || { usage; exit 2; }; once=$2; shift 2 ;;
        --own-bus) own_bus=yes; shift ;;
        --help|-h) usage; exit 0 ;;
        --) shift; break ;;
        -*) usage; exit 2 ;;
        *) break ;;
    esac
done

case "$scale" in
    ''|*[!0-9.]*|*.*.*) echo "dev-session: --scale wants a number" >&2; exit 2 ;;
esac

# The recorded environment of a running nest, or a refusal: a stale env file
# from a nest that has exited would otherwise point a shell at a socket
# nobody is listening on.
load_nest() {
    if [ ! -f "$env_file" ]; then
        echo "dev-session: no nested session is recorded at $env_file" >&2
        echo "  start one first with: dev-session.sh" >&2
        exit 1
    fi

    # shellcheck source=/dev/null
    . "$env_file"

    if [ -z "${WAYLAND_DISPLAY:-}" ] || [ -z "${NIRI_SOCKET:-}" ]; then
        echo "dev-session: the recorded session is incomplete; remove $env_file" >&2
        exit 1
    fi

    if [ ! -S "$NIRI_SOCKET" ]; then
        echo "dev-session: the recorded nest is gone (no socket at $NIRI_SOCKET)" >&2
        echo "  it exited without cleaning up; start a new one with: dev-session.sh" >&2
        exit 1
    fi

    # A nest on its own bus recorded that address; a nest sharing the
    # desktop's records the value the caller already has.
    export WAYLAND_DISPLAY NIRI_SOCKET
    [ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ] && export DBUS_SESSION_BUS_ADDRESS
}

if [ "$mode" = shell ]; then
    load_nest
    echo ">> ${SHELL:-/bin/sh} attached to the nest on $WAYLAND_DISPLAY" >&2
    exec "${SHELL:-/bin/sh}"
fi

# ── start ────────────────────────────────────────────────────────────────────

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "dev-session: WAYLAND_DISPLAY is empty; a nested niri needs a host" >&2
    echo "  compositor to open its window in" >&2
    exit 1
fi

if [ ! -x "$binary" ]; then
    echo "dev-session: $binary is not an executable; build it with" >&2
    echo "  (cd celestina && cargo build --release --locked)" >&2
    exit 1
fi

# A run with --once is not the long-lived nest: it records nothing, so it
# can run beside one.
if [ -z "$once" ] && [ -f "$env_file" ]; then
    recorded_socket=$(sed -n 's/^NIRI_SOCKET=//p' "$env_file")
    if [ -n "$recorded_socket" ] && [ -S "$recorded_socket" ]; then
        echo "dev-session: a nest is already running on that record." >&2
        echo "  attach to it with: dev-session.sh --shell" >&2
        exit 1
    fi
    rm -f "$env_file"
fi

# The configuration niri is actually given: the profile with the nested
# output's scale substituted. niri reads no environment, so a scale the
# caller chooses has to reach it as bytes. A `--once` run keeps it beside its
# output.
generated_config=${once:-$runtime/celestina-dev-session}.kdl

# `awk` rather than a blind `sed` on `scale`, because the paper monitors
# declare one too and only the `winit` block is ours to change.
awk -v factor="$scale" '
    /^output "winit"/ { inside = 1 }
    inside && /^[[:space:]]*scale / { sub(/scale .*/, "scale " factor) }
    inside && /^}/ { inside = 0 }
    { print }
' "$config" > "$generated_config"

if ! grep -q "scale $scale" "$generated_config"; then
    echo "dev-session: could not set the nested output's scale to $scale" >&2
    exit 1
fi

# Where the nest's own window goes on the live session: fullscreen on the
# real 4K output, so a scale of 1.5 divides the geometry the way that monitor
# really does. The placement runs against the *host* socket, captured here
# before niri replaces it for its children, and touches only a `niri` window
# that was not already open.
place_nest_window() {
    host_socket=${NIRI_SOCKET:-}
    before=$(niri msg -j windows 2>/dev/null || echo '[]')

    (
        if [ -n "$host_socket" ]; then
            NIRI_SOCKET=$host_socket
            export NIRI_SOCKET
        fi
        attempt=0
        while [ "$attempt" -lt 100 ]; do
            attempt=$((attempt + 1))
            sleep 0.2
            id=$(niri msg -j windows 2>/dev/null | python3 -c '
import json, sys

before = {w["id"] for w in json.loads(sys.argv[1])}
fresh = [w["id"] for w in json.load(sys.stdin)
         if w.get("app_id") == "niri" and w["id"] not in before]
print(fresh[0] if fresh else "")
' "$before" 2>/dev/null) || continue
            [ -n "$id" ] || continue
            niri msg action move-window-to-monitor --id "$id" "$monitor" \
                >/dev/null 2>&1 || true
            niri msg action fullscreen-window --id "$id" >/dev/null 2>&1 || true
            exit 0
        done
        echo "dev-session: the nest window never appeared; it was left where" >&2
        echo "  the host put it" >&2
    ) &
}

if [ "$monitor" != "none" ]; then
    if niri msg -j outputs 2>/dev/null | grep -q "\"$monitor\""; then
        echo ">> the nest window goes fullscreen on $monitor at scale $scale" >&2
        place_nest_window
    else
        echo "dev-session: the host session has no output named $monitor;" >&2
        echo "  the nest window is left where the host puts it" >&2
    fi
fi

# A nest may run a different niri than the session. CELESTINA_NEST_NIRI names
# one outright; otherwise the patched build is preferred when it is there.
niri_binary=${CELESTINA_NEST_NIRI:-}
if [ -z "$niri_binary" ]; then
    patched=${CELESTINA_NIRI_PREFIX:-$HOME/.local/lib/celestina}/niri
    if [ -x "$patched" ]; then
        niri_binary=$patched
    else
        niri_binary=niri
    fi
fi

# niri exports `WAYLAND_DISPLAY` and `NIRI_SOCKET` into whatever it starts,
# so the nest's own child is what records them (the long-lived nest) or runs
# the shell once and closes the nest (`--once`).
if [ -n "$once" ]; then
    probe_start=
    probe_wait=
    if [ -n "$probe" ]; then
        probe_start="
        '$probe' > '$once.probe' 2>&1 &
        probe_pid=\$!"
        probe_wait="
        probe_status=0
        wait \"\$probe_pid\" || probe_status=\$?
        printf '%s\n' \"\$probe_status\" > '$once.probe.status'"
    fi
    inside="$probe_start
        '$binary' \"\$@\" > '$once.out' 2> '$once.err'
        printf '%s\n' \"\$?\" > '$once.status'$probe_wait
        exec '$niri_binary' msg action quit --skip-confirmation
    "
else
    inside="
        printf 'WAYLAND_DISPLAY=%s\nNIRI_SOCKET=%s\nDBUS_SESSION_BUS_ADDRESS=%s\n' \
            \"\$WAYLAND_DISPLAY\" \"\$NIRI_SOCKET\" \
            \"\$DBUS_SESSION_BUS_ADDRESS\" > '$env_file'
        exec '$binary' \"\$@\"
    "
    trap 'rm -f "$env_file"' EXIT INT TERM
fi

# The host withholds frame callbacks from a window it does not show (niri
# sends one about every second instead of every refresh), and with the
# default swap interval the nest's winit backend then blocks in eglSwapBuffers
# on every redraw: a nest behind another window serves its clients about once
# a second, their start-up runs late and a short-lived surface never gets its
# configure. A `--once` nest (the smoke, the lock rehearsal, the probes) is
# never watched, so it presents with Mesa's `vblank_mode=0` (driconf: swap
# interval 0, exported to niri before the exec below), and only niri's own
# presentation changes: this `environment` block gives every program the nest
# starts, the shell under test first, the caller's value back. The
# interactive nest is shown fullscreen, where the host never throttles it,
# and is left alone: unthrottled, a nest redraws as fast as it can whenever a
# client animates.
if [ -n "$once" ]; then
    case ${vblank_mode-} in
        '' | *[!0-9]*) child_vblank=null ;;
        *) child_vblank="\"$vblank_mode\"" ;;
    esac
    printf '\nenvironment {\n    vblank_mode %s\n}\n' "$child_vblank" >> "$generated_config"
fi

# A per-layer blur strength, the shelf's falloff and its direction (CEL-D-031),
# the `minimize-shelf` block that makes the U06 fork report the left strip and
# the drop zone that makes the M13 fork report a window's move are the things a
# profile may carry that an older or a stock niri rejects, and a rejected
# profile is a nest that does not start. The generated profile is offered to
# the very binary that will run it and, while it is refused, the strip drops
# one group and offers it again, in this order: the `falloff-from` line inside
# the shelf's layer rule and the top-level `minimize-shelf` block (stage
# `shelf`), the falloff lines inside the shelf's rule and the top-level
# `minimize-drop-zone` block (`falloff`), the strength lines inside the
# shelf's rule (`shelf-strength`), the strength lines inside the shell's rule
# (`strength`). The rest is kept, so a binary that lacks only U06 keeps the
# falloff, the drop zone and every strength. Each stage prints its own name
# when it dropped something, for the notices below.
strip_stage() {
    python3 - "$generated_config" "$1" <<'STRIP'
import re, sys

path, stage = sys.argv[1], sys.argv[2]
text = open(path).read()
shelf = 'match namespace="^celestina-shelf$"'
shell = 'match namespace="^celestina-(panel|overlay|toasts)$"'

# Only inside a rule: the global `blur` block names the very same words and
# every niri accepts them there. A rule ends at the first `}` that starts a
# line. Returns the text and how many lines went.
def strip_rule(text, marker, words):
    at = text.find(marker)
    if at < 0:
        return text, 0
    end = text.find("\n}", at)
    end = len(text) if end < 0 else end
    head, rule, tail = text[:at], text[at:end], text[end:]
    value = r'[ \t]+(?:[0-9.]+|"[a-z-]+")'
    pattern = r"^[ \t]*(" + "|".join(words) + r")" + value + r"[ \t]*\n"
    rule, count = re.subn(pattern, "", rule, flags=re.M)
    return head + rule + tail, count

# A whole top-level block, from its line to the `}` that closes it at the
# start of a line. Returns the text and how many blocks went.
def strip_block(text, name):
    block = re.search(r"^" + name + r"[ \t]*\{.*?^\}[ \t]*\n?", text,
                      flags=re.M | re.S)
    if not block:
        return text, 0
    return text[:block.start()] + text[block.end():], 1

if stage == "shelf":
    text, lines = strip_rule(text, shelf, ["falloff-from"])
    text, blocks = strip_block(text, "minimize-shelf")
    count = lines + blocks
elif stage == "falloff":
    text, lines = strip_rule(text, shelf, ["falloff-inner", "falloff-outer"])
    text, blocks = strip_block(text, "minimize-drop-zone")
    count = lines + blocks
elif stage == "shelf-strength":
    text, count = strip_rule(text, shelf, ["noise", "saturation"])
elif stage == "strength":
    text, count = strip_rule(text, shell, ["passes", "offset", "noise", "saturation"])
else:
    sys.exit("dev-session: no strip stage " + stage)

open(path, "w").write(text)
if count:
    print(stage)
STRIP
}
if ! "$niri_binary" validate -c "$generated_config" >/dev/null 2>&1; then
    dropped=
    if command -v python3 >/dev/null 2>&1; then
        for stage in shelf falloff shelf-strength strength; do
            done_stage=$(strip_stage "$stage")
            dropped="$dropped $done_stage"
            if "$niri_binary" validate -c "$generated_config" >/dev/null 2>&1; then
                break
            fi
        done
    fi
    if ! "$niri_binary" validate -c "$generated_config" >/dev/null 2>&1; then
        echo "dev-session: $niri_binary refuses $generated_config:" >&2
        "$niri_binary" validate -c "$generated_config" >&2 || true
        exit 1
    fi
    case " $dropped " in
        *" shelf "*)
            echo ">> this niri has no minimize shelf (U06): the shelf stays hidden until the corner is touched, its blur is a quarter disc at the corner and a dropped window lands at the configured anchor" >&2
            ;;
    esac
    case " $dropped " in
        *" falloff "*)
            echo ">> this niri has no blur falloff or drop zone; the shelf's blur has a hard edge and no drag is reported" >&2
            ;;
    esac
    case " $dropped " in
        *" shelf-strength "*)
            echo ">> this niri still refused the profile: the shelf's strength lines" >&2
            echo "   were dropped, its glass keeps the global one" >&2
            ;;
    esac
    case " $dropped " in
        *" strength "*)
            echo ">> this niri has no per-layer blur strength; the shell's glass" >&2
            echo "   keeps the global one" >&2
            ;;
    esac
fi

# A nest never drives the host's hardware. The nested shell has the host's
# I2C buses and its backlight in reach whatever compositor it draws on, and
# since the cutover (CEL-2-M) the OSD duty is on and the default layout
# places the `brightness` piece, so a nest whose `shell.json` does not say
# `"osd": "off"` (the interactive nest reads the author's real one, or none)
# would run a real `ddcutil detect` and one `getvcp` per monitor at start, and
# a `setvcp` at the first wheel step over the piece: on the monitors of the
# session the nest is watched from, beside whatever `ddcutil` that session
# runs (two at once on one bus lost the GPU twice in the halted shell). The
# backlight worker would likewise open and poll the host's
# `/sys/class/backlight` and run `brightnessctl` on its panel. So every nest,
# interactive or `--once`, starts the shell with `CELESTINA_DDC=0` and
# `CELESTINA_BACKLIGHT=0`, which forbid every `ddcutil` call and every
# backlight read and write, unless the caller chose a value itself: a caller
# that wants either inside a nest says `=1` and owns it. niri hands its
# environment to what it starts, so the export reaches the shell through
# either launch below.
ddc_pinned=no
backlight_pinned=no
backdrop_pinned=no
restore_pinned=no
updates_pinned=no
palette_pinned=no
[ -n "${CELESTINA_DDC:-}" ] || ddc_pinned=yes
[ -n "${CELESTINA_BACKLIGHT:-}" ] || backlight_pinned=yes
# The shell exports the wallpaper's blurred thumbnails for the greeter to
# `/var/lib/celestina-greeter/backdrop` (CEL-I-021), an absolute path: a nest
# run as the author would replace the real file with one block for its own
# output. `CELESTINA_GREETER_BACKDROP=0` forbids the export, pinned like the
# two above.
[ -n "${CELESTINA_GREETER_BACKDROP:-}" ] || backdrop_pinned=yes
# The session restore (CEL-I-046) keeps `$XDG_STATE_HOME/celestina/session.json`
# and a first-start marker in `$XDG_RUNTIME_DIR`, the real ones in a nest. The
# nest's own `$NIRI_SOCKET` makes it a first start: it would start the real
# session's applications inside the nest, replace the file with the nest's
# windows, and replace the marker, so the real shell's next restart would
# restore again. `CELESTINA_SESSION_RESTORE=0` starts no restore worker at
# all, pinned like the three above.
[ -n "${CELESTINA_SESSION_RESTORE:-}" ] || restore_pinned=yes
# The updates worker (CEL-I-043) runs `checkupdates`, which goes to the
# network, and `paru -Qua` two minutes after the start; a nest or a smoke
# never does. `CELESTINA_UPDATES=0` starts no updates worker, pinned like the
# four above (the author's decision of 2026-12-04).
[ -n "${CELESTINA_UPDATES:-}" ] || updates_pinned=yes
# The shell writes its wallpaper tones to `$XDG_STATE_HOME/celestina/palette.toml`
# (IDN-5) and removes the file on exit, the real one in a nest: a nest would
# replace the live session's tones with its own output's and then leave the
# live session with none. `CELESTINA_PALETTE=0` forbids writing and removing
# the file, pinned like the five above.
[ -n "${CELESTINA_PALETTE:-}" ] || palette_pinned=yes
: "${CELESTINA_DDC:=0}" "${CELESTINA_BACKLIGHT:=0}" "${CELESTINA_GREETER_BACKDROP:=0}"
: "${CELESTINA_SESSION_RESTORE:=0}" "${CELESTINA_UPDATES:=0}" "${CELESTINA_PALETTE:=0}"
export CELESTINA_DDC CELESTINA_BACKLIGHT CELESTINA_GREETER_BACKDROP CELESTINA_SESSION_RESTORE \
    CELESTINA_UPDATES CELESTINA_PALETTE

# One notice for a switch of the nest: `$1` its name, `$2` its value, `$3`
# whether the script pinned it, `$4` what the nest never does when it is
# pinned and `$5` what it may do when the caller's value is kept.
say_nest_switch() {
    if [ "$3" = yes ]; then
        echo ">> $1=0 in the nest: it never $4 (start it with $1=1 to allow it)" >&2
    else
        echo ">> $1=$2 kept from the caller: unless it is 0 or false the nest may $5" >&2
    fi
}

echo ">> nested niri ($niri_binary): $config" >&2
if [ -z "$once" ]; then
    # Takes no lock (an interactive nest may stay open for hours and must
    # never block a landing), but says so when a measuring run holds it.
    nest_lock_notice
    echo ">> the shell runs inside it; Ctrl-C here stops the whole nest" >&2
    # The interactive nest inherits the real XDG_CONFIG_HOME and
    # XDG_STATE_HOME. Since the cutover (CEL-2-M) a missing `shell.json`
    # means every shipped duty on, the clipboard (which records into the
    # real state home) and, since CEL-2-M-LOCK-POLKIT, the lock and the
    # polkit agent included (the nest reaches the host's system bus unless
    # the caller points DBUS_SYSTEM_BUS_ADDRESS elsewhere), so say so once;
    # nothing is written. DDC, the backlight, the greeter's backdrop, the
    # session restore, the updates worker and the palette file are the
    # exceptions, pinned off above, and the notices say which they are.
    if [ ! -f "${XDG_CONFIG_HOME:-$HOME/.config}/celestina/shell.json" ]; then
        echo ">> no celestina/shell.json in ${XDG_CONFIG_HOME:-$HOME/.config}: every shipped duty will be on in the nest, the lock and the polkit agent included (write a shell.json naming what you want off)" >&2
    fi
    say_nest_switch CELESTINA_DDC "$CELESTINA_DDC" "$ddc_pinned" \
        "runs ddcutil on this session's monitors" \
        "run ddcutil on this session's monitors"
    say_nest_switch CELESTINA_BACKLIGHT "$CELESTINA_BACKLIGHT" "$backlight_pinned" \
        "reads or writes this session's backlight" \
        "read and write this session's backlight"
    say_nest_switch CELESTINA_GREETER_BACKDROP "$CELESTINA_GREETER_BACKDROP" "$backdrop_pinned" \
        "writes the greeter's backdrop file" \
        "write the greeter's backdrop file"
    say_nest_switch CELESTINA_SESSION_RESTORE "$CELESTINA_SESSION_RESTORE" "$restore_pinned" \
        "restores or records this session's applications" \
        "restore and record this session's applications"
    say_nest_switch CELESTINA_UPDATES "$CELESTINA_UPDATES" "$updates_pinned" \
        "runs checkupdates and paru on this host" \
        "run checkupdates and paru on this host"
    say_nest_switch CELESTINA_PALETTE "$CELESTINA_PALETTE" "$palette_pinned" \
        "writes or removes this session's palette file" \
        "write and remove this session's palette file"
fi

# The `--once` nest presents without waiting for the host (the `environment`
# block above says why and gives the value back to what the nest starts).
if [ -n "$once" ]; then
    vblank_mode=0
    export vblank_mode
fi

# The `$0` of the command niri runs is `celestina-dev-session` on purpose: it
# lands in the nest niri's own command line, which the session-lock client's
# connection guard reads (`/proc/<pid>/cmdline`, ADR 0022 A4) to accept a
# rehearsal only against a nest started here. Do not rename it without
# changing `celestina_wayland::lock::NEST_MARKER`.
if [ "$own_bus" = yes ]; then
    exec dbus-run-session -- \
        "$niri_binary" -c "$generated_config" -- /bin/sh -c "$inside" celestina-dev-session "$@"
fi
exec "$niri_binary" -c "$generated_config" -- /bin/sh -c "$inside" celestina-dev-session "$@"
