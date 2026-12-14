#!/bin/sh
set -u

# Hematita smoke: the fast gate without a window.
#
#  1) The shared static check for the `x: x` auto-binding: an injected
#     property that shadows the id resolves to itself and stays undefined.
#     Legal for the engine and for qmllint, so it is caught by pattern.
#  2) A 10-second offscreen start: the binary must still be alive (timeout
#     answers 124) and the QML runtime must not report errors. Looking only
#     for TypeError/ReferenceError would let the worst case through — an
#     object that does not construct — so "Cannot create delegate" and its
#     relatives fail too.
#  3) The shape gate: with HEMATITA_SMOKE_SHAPE set the window prints the
#     first row's contract once the third revision has landed. An empty or
#     wrong line means the nested lists did not cross as the page expects,
#     which no error message would have said.
#  4) The section walk: with HEMATITA_SMOKE_SECTIONS set the window shows each
#     section one second apart and then stops. A `StackLayout` builds only the
#     page it shows, so without this a page that cannot construct at all is a
#     page (2) never looked at. The gate is that (2) still finds no errors once
#     all six pages have been up, which the ten seconds leave time for.
#  5) The sensors gate: once the walk reaches Sensores the window prints that
#     page's two counts. A page that constructed without error but published no
#     chip at all — the whole hwmon read having failed — is a working page
#     showing nothing, which no error message would have said, so both counts
#     must be above zero.
#  6) The services gate: once the walk reaches Servicios the window prints how
#     many units it shows and whether each bus answered. The system bus is
#     there in this run and must have answered with units; the session bus
#     deliberately points nowhere, so `false` for the user side is the expected
#     state the page has to render without error.
#  7) The storage gate: once the walk reaches Almacenamiento the window prints
#     how many mount locations it lists. `/` is readable in any session, so a
#     page that listed none means the mount table or the worker thread failed.
#     The run never scans: only the mount table, `statvfs` and one `read_dir`
#     per location are touched.
#  8) The start gate: a second, shorter run, started inside the scratch
#     folder, hands the relative argument `data`, without the walk; the
#     launch must make it absolute before browsing it. The window must land in
#     the storage section browsing that one folder ('hematita-start browsing
#     1'), and the hub must not have called it "not a folder".
#  9) The race gate: on a private session bus (dbus-run-session), two
#     launches start in the same instant. The name is claimed before any
#     window exists, so exactly one must still be alive at the end (124) and
#     the other must have handed off and left on its own with 0; both opening
#     is the duplicate window a double-pressed key binding used to leave.
#     The exit codes are read from the one line of that shape in the log, not
#     from its last line: a bus-activated service may still print after the
#     shell has, and GIO_USE_VFS=local keeps gvfs from being activated at all.
#     Skipped, and said so, where dbus-run-session is missing.
#
# This catches *startup* errors only. Keyboard, focus and accessibility need a
# real Wayland session.

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
bin=$root/target/release/hematita
scanner=$root/../../scripts/architecture_scanners.py
if [ "${1:-}" = "--binary" ]; then
    shift
    bin=${1:?--binary requires a path}
    shift
fi
if [ "$#" -ne 0 ]; then
    echo "usage: scripts/smoke.sh [--binary PATH]" >&2
    exit 2
fi

if ! autos=$(python3 "$scanner" qml-auto-bindings "$root/qml"); then
    echo "smoke: the auto-binding scanner could not complete" >&2
    exit 1
fi
if [ -n "$autos" ]; then
    echo "smoke: auto-binding 'x: x' (the property shadows the id):" >&2
    echo "$autos" >&2
    exit 1
fi

if [ ! -x "$bin" ]; then
    echo "smoke: the binary is missing: $bin" >&2
    exit 1
fi

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT HUP INT TERM
mkdir -p "$scratch/config" "$scratch/data" "$scratch/cache" \
    "$scratch/state" "$scratch/run"
chmod 0700 "$scratch/run"
log=$scratch/output.log

XDG_CONFIG_HOME=$scratch/config \
XDG_DATA_HOME=$scratch/data \
XDG_CACHE_HOME=$scratch/cache \
XDG_STATE_HOME=$scratch/state \
XDG_RUNTIME_DIR=$scratch/run \
DBUS_SESSION_BUS_ADDRESS=unix:path=$scratch/run/no-session-bus \
QT_QPA_PLATFORM=offscreen \
QT_ASSUME_STDERR_HAS_CONSOLE=1 \
HEMATITA_SMOKE_SHAPE=1 \
HEMATITA_SMOKE_SECTIONS=1 \
    timeout 10 "$bin" >"$log" 2>&1
rc=$?
if [ "$rc" -ne 124 ]; then
    echo "smoke: the binary exited on its own (rc=$rc); last lines:" >&2
    tail -20 "$log" >&2
    exit 1
fi

errors=$(grep -E 'TypeError|ReferenceError|SyntaxError|Cannot create delegate|Cannot set properties on|Cannot assign|Unable to assign|Type [A-Za-z_][A-Za-z0-9_]* unavailable|is not a type|Binding loop detected' "$log" || true)
if [ -n "$errors" ]; then
    echo "smoke: QML errors at startup:" >&2
    echo "$errors" | sort | uniq -c | sort -rn >&2
    exit 1
fi

shape=$(grep -E 'hematita-shape cpu 3 60$' "$log" | head -1 || true)
if [ -z "$shape" ]; then
    echo "smoke: the first row did not publish the CPU contract (expected 'hematita-shape cpu 3 60'); got: '$(grep -E 'hematita-shape' "$log" | head -1)'" >&2
    exit 1
fi

sensors=$(grep -E 'hematita-sensors [1-9][0-9]* [1-9][0-9]*$' "$log" | head -1 || true)
if [ -z "$sensors" ]; then
    echo "smoke: the Sensors page published no chips (expected 'hematita-sensors <chips> <channels>' with both above zero); got: '$(grep -E 'hematita-sensors' "$log" | head -1)'" >&2
    exit 1
fi

services=$(grep -E 'hematita-services [1-9][0-9]* true (true|false)$' "$log" | head -1 || true)
if [ -z "$services" ]; then
    echo "smoke: the Services page listed no system units (expected 'hematita-services <shown> true <true|false>'); got: '$(grep -E 'hematita-services' "$log" | head -1)'" >&2
    exit 1
fi

storage=$(grep -E 'hematita-storage [1-9][0-9]*$' "$log" | head -1 || true)
if [ -z "$storage" ]; then
    echo "smoke: the Storage page listed no locations (expected 'hematita-storage <locations>' above zero); got: '$(grep -E 'hematita-storage' "$log" | head -1)'" >&2
    exit 1
fi

start_log=$scratch/start.log
XDG_CONFIG_HOME=$scratch/config \
XDG_DATA_HOME=$scratch/data \
XDG_CACHE_HOME=$scratch/cache \
XDG_STATE_HOME=$scratch/state \
XDG_RUNTIME_DIR=$scratch/run \
DBUS_SESSION_BUS_ADDRESS=unix:path=$scratch/run/no-session-bus \
QT_QPA_PLATFORM=offscreen \
QT_ASSUME_STDERR_HAS_CONSOLE=1 \
HEMATITA_SMOKE_SHAPE=1 \
    sh -c 'cd "$1" && shift && exec "$@"' start "$scratch" timeout 5 "$bin" data >"$start_log" 2>&1
rc=$?
if [ "$rc" -ne 124 ]; then
    echo "smoke: the binary handed a folder exited on its own (rc=$rc); last lines:" >&2
    tail -20 "$start_log" >&2
    exit 1
fi
errors=$(grep -E 'TypeError|ReferenceError|SyntaxError|Cannot create delegate|Cannot set properties on|Cannot assign|Unable to assign|Type [A-Za-z_][A-Za-z0-9_]* unavailable|is not a type|Binding loop detected|not a folder, ignored' "$start_log" || true)
if [ -n "$errors" ]; then
    echo "smoke: errors with a folder argument:" >&2
    echo "$errors" | sort | uniq -c | sort -rn >&2
    exit 1
fi
start=$(grep -E 'hematita-start browsing 1$' "$start_log" | head -1 || true)
if [ -z "$start" ]; then
    echo "smoke: the folder argument did not land in the storage section (expected 'hematita-start browsing 1'); got: '$(grep -E 'hematita-start' "$start_log" | head -1)'" >&2
    exit 1
fi

race=skipped
if command -v dbus-run-session >/dev/null 2>&1; then
    race_log=$scratch/race.log
    XDG_CONFIG_HOME=$scratch/config \
    XDG_DATA_HOME=$scratch/data \
    XDG_CACHE_HOME=$scratch/cache \
    XDG_STATE_HOME=$scratch/state \
    XDG_RUNTIME_DIR=$scratch/run \
    QT_QPA_PLATFORM=offscreen \
    QT_ASSUME_STDERR_HAS_CONSOLE=1 \
    GIO_USE_VFS=local \
        dbus-run-session -- sh -c '
            timeout 8 "$1" >"$2/race-a.log" 2>&1 &
            a=$!
            timeout 8 "$1" >"$2/race-b.log" 2>&1 &
            b=$!
            wait "$a"
            ra=$?
            wait "$b"
            rb=$?
            echo "$ra $rb"' race "$bin" "$scratch" >"$race_log" 2>&1
    codes=$(grep -E '^[0-9]+ [0-9]+$' "$race_log" | tail -n 1)
    case $codes in
        "124 0" | "0 124") ;;
        *)
            echo "smoke: two launches on one bus did not end as one window (expected exit codes 124 and 0; got '$codes'); last lines:" >&2
            for f in "$scratch/race-a.log" "$scratch/race-b.log"; do tail -n 5 "$f" >&2; done
            exit 1
            ;;
    esac
    if grep -q -E 'cannot (claim|hand off)|no session bus' "$scratch/race-a.log" "$scratch/race-b.log"; then
        echo "smoke: a launch could not claim or hand off on the private bus:" >&2
        grep -E 'cannot (claim|hand off)|no session bus' "$scratch/race-a.log" "$scratch/race-b.log" >&2
        exit 1
    fi
    race="two launches on one bus ended as one window"
else
    race="race gate skipped (no dbus-run-session)"
fi

echo "smoke: OK — binary alive for 10 s, every section was shown, the first row published the CPU contract, the Sensors page published chips, the Services page listed system units, the Storage page listed locations, a folder argument landed in the storage section, $race, no QML errors, no auto-bindings"
