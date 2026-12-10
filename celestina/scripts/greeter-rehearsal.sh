#!/bin/sh
# greeter-rehearsal.sh: steps G-1 to G-7 of the login screen's rehearsal
# (greeter design section 7), in a nested niri and nowhere else.
#
#   greeter-rehearsal.sh [--bin-dir DIR] [--scale FACTOR] [--check]
#
#   --bin-dir   the cargo profile directory holding `celestina-greeter`,
#               `examples/greeter_fake_greetd` and `examples/greeter_fake_logind`
#               (default: `debug` under the `target-dir` of the checkout's
#               `.cargo/config.toml`, or `target/debug`). Nothing is built here:
#                 cargo build -p celestina-greeter --locked
#                 cargo build -p celestina-greeter --examples --locked
#   --scale     the scale of the nest's one output (default 1.5, as the lock
#               rehearsal's nests)
#   --check     run the refusals, print the plan and stop: nothing is started
#
# What runs, and against what:
#
#   - The real `celestina-greeter` binary, started by the nest's niri from a
#     copy of the kiosk profile (`contrib/greetd/celestina-greeter.kdl`) whose
#     one `spawn-at-startup` line is replaced by this run's.
#   - A fake greetd (`examples/fake_greetd.rs`) on a socket inside the run
#     directory. It accepts one random password this script writes to a 0600
#     file and deletes when it ends, and starts nothing.
#   - A fake logind (`examples/fake_logind.rs`) on a private bus daemon whose
#     socket is inside the run directory. It answers the `Can*` probes with
#     `yes` and only writes the actions down.
#
# The greeter powers the machine off through the system bus and step G-5
# presses the power-off capsule twice, so the run is built around four rules:
#
#   1. The greeter gets its bus and its greetd socket on its own command line
#      and from nowhere else: `env -i ... DBUS_SYSTEM_BUS_ADDRESS=<the private
#      bus> GREETD_SOCK=<the fake's socket> celestina-greeter`. Both variables
#      are removed from this script's own environment first and are never
#      exported, so nothing can inherit them, and the bus address is checked
#      to lie inside the run directory before anything uses it.
#   2. No key is typed before the fake logind's report shows this greeter's
#      three `Can*` calls (the proof that the greeter talks to the fake). They
#      are waited for 20 s; without them the run stops with the nest torn
#      down. The helpers that type refuse to run until that proof exists.
#   3. Keys and captures go to the nest only: every `wtype` and `grim` runs
#      through one helper that takes the nest's display as an argument,
#      refuses the caller's display and an empty one, and checks that the
#      display's listener is the niri this run started. The passwords reach
#      `wtype` on its standard input, never as an argument, and are never
#      printed.
#   4. Processes are stopped by the pid their launcher recorded, after
#      checking the pid is still that program; never by name. The compositor
#      is only ever asked anything through `NIRI_SOCKET` of the nest. A trap
#      tears everything down on any exit.
#
# The nest is `dev-session.sh --own-bus --monitor none --once` under the
# host-wide nest lock (`nest-run.sh`), with `CELESTINA_DDC=0` and
# `CELESTINA_BACKLIGHT=0`, as the lock rehearsal's. `dev-session.sh` starts
# this same file twice inside it: as the "binary" (`--nest-hold`, which keeps
# the nest open) and as the "probe" (no argument, which drives the steps).
#
# The steps (login nest: G-1 to G-6; a second nest without the socket: G-7).
# Each ends in a capture `G-n.png` in the run directory and prints `G-n ok`
# or `G-n FAIL: why`; the first failure ends the run with a non-zero status.
#
#   G-1  the screen at rest: the greeter runs, saw the socket, has a
#        `celestina-greeter` layer surface; nothing reached the fake greetd
#   G-2  a password typed, not submitted: still nothing reached the fake
#        greetd and the capture changed (twelve dots, by eye)
#   G-3  Enter: `create_session`, a response of the typed length,
#        `cancel_session`, in that order and nothing else (the refused line,
#        by eye)
#   G-4  a second wrong one after the 2 s wait: the same three requests again
#        (the lockout hint and the countdown, by eye)
#   G-5  Shift+Tab to the last control (the power-off capsule), Enter: armed
#        and the fake logind recorded no action; Enter again: exactly one
#        `PowerOff false`
#   G-6  the right password (an extra capture `G-6-checking.png` while the
#        fake holds its answer): `start_session ["'niri-session'"]`, the greeter
#        exits 0 and the nest's niri ends by the profile's own chain
#   G-7  no `GREETD_SOCK`: the greeter says so at start and shows the fatal
#        line (by eye); no key is typed and nothing reaches the fake greetd
#
# The run directory is printed at the end and kept: the captures, the two
# reports, the greeter's log of each nest, the nests' logs. The passwords are
# deleted, and the kept files are searched for them first.

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
self=$here/$(basename -- "$0")

# Whatever the caller had: this script decides both, on one command line each.
unset GREETD_SOCK DBUS_SYSTEM_BUS_ADDRESS

now_ms() { date +%s%3N; }

# How many lines FILE has; 0 when it is not there.
count_lines() {
    n=$(grep -c '' "$1" 2>/dev/null) || true
    printf '%s\n' "${n:-0}"
}

# The lines of FILE after its first BASE lines.
fresh() { # fresh FILE BASE
    tail -n "+$(($2 + 1))" "$1" 2>/dev/null
}

alive() { [ -n "${1:-}" ] && [ -d "/proc/$1" ]; }

# ── inside the nest ──────────────────────────────────────────────────────────
# `dev-session.sh` starts this same file twice there (`--nest-hold` and the
# probe) and the generated profile once more when the greeter has ended
# (`--nest-quit`).

if [ "${GREETER_REHEARSAL_INSIDE:-}" = 1 ]; then
    set -u
    work=$GREETER_REHEARSAL_WORK
    phase=$GREETER_REHEARSAL_PHASE
    host_display=$GREETER_REHEARSAL_HOST_DISPLAY
    host_socket=$GREETER_REHEARSAL_HOST_NIRI_SOCKET
    niri_binary=$GREETER_REHEARSAL_NIRI
    nest=$work/$phase
    ctl=$nest/ctl
    steps_log=$nest/steps.log
    results=$work/results
    secrets=$work/secrets
    greeter_log=$nest/greeter.log
    greetd_report=$work/greetd.report
    logind_report=$work/logind.report
    nest_display=${WAYLAND_DISPLAY:-}
    nest_socket=${NIRI_SOCKET:-}

    say() {
        printf '%s %s\n' "$(now_ms)" "$*" >> "$steps_log"
    }

    # The pid in the name of the nest's NIRI_SOCKET (niri.<display>.<pid>.sock).
    nest_pid() {
        printf '%s' "$nest_socket" | sed -n 's/.*niri\.[^.]*\.\([0-9]*\)\.sock$/\1/p'
    }

    # The nest, or nothing: DISPLAY is not the host's, its listener is the
    # niri named by NIRI_SOCKET, and that niri was started with this run's
    # generated configuration.
    guard() { # guard DISPLAY
        [ -n "$host_display" ] || { say "ABORT: the host's display is not known"; return 1; }
        case "$1" in
            ''|"$host_display") say "ABORT: display is '$1'"; return 1 ;;
        esac
        sock=$XDG_RUNTIME_DIR/$1
        want=$(nest_pid)
        have=$(ss -xlp 2>/dev/null | grep -F " $sock " | sed -n 's/.*pid=\([0-9]*\),.*/\1/p' | head -n 1)
        if [ -z "$want" ] || [ "$want" != "$have" ]; then
            say "ABORT: listener of $1 is '$have', NIRI_SOCKET says '$want'"
            return 1
        fi
        if ! tr '\0' ' ' < "/proc/$want/cmdline" 2>/dev/null | grep -qF -- "$nest/run.kdl"; then
            say "ABORT: niri $want was not started with this run's configuration"
            return 1
        fi
        return 0
    }

    # A client of the nest: a clean environment and the display it is given,
    # which must be the nest's.
    nest_client() { # nest_client DISPLAY COMMAND [ARG...]
        client_display=$1
        shift
        case "$client_display" in
            ''|"$host_display") say "REFUSED: a client for display '$client_display'"; return 1 ;;
        esac
        guard "$client_display" || return 1
        env -i WAYLAND_DISPLAY="$client_display" XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" PATH=/usr/bin "$@"
    }

    # The compositor's IPC, against the socket it is given, which must be the
    # nest's: not empty, not the host's, and of a niri started with this run's
    # generated configuration.
    nest_niri() { # nest_niri SOCKET ARG...
        niri_socket=$1
        shift
        case "$niri_socket" in
            ''|"$host_socket") say "REFUSED: the compositor socket '$niri_socket'"; return 1 ;;
        esac
        [ -S "$niri_socket" ] || return 1
        owner=$(printf '%s' "$niri_socket" | sed -n 's/.*niri\.[^.]*\.\([0-9]*\)\.sock$/\1/p')
        if [ -z "$owner" ] || ! tr '\0' ' ' < "/proc/$owner/cmdline" 2>/dev/null | grep -qF -- "$nest/run.kdl"; then
            say "REFUSED: the compositor of '$niri_socket' is not this run's nest"
            return 1
        fi
        env NIRI_SOCKET="$niri_socket" "$niri_binary" msg "$@"
    }

    if [ "${1:-}" = "--nest-hold" ]; then
        # The "binary" of the nest: it only holds the nest open until the
        # probe is done or the nest's niri is gone (step G-6 ends it through
        # the profile). The nest ends when this returns.
        guard "$nest_display" || exit 3
        holder_of=$(nest_pid)
        i=0
        while [ ! -e "$ctl/finish" ] && alive "$holder_of" && [ "$i" -lt 3000 ]; do
            sleep 0.2
            i=$((i + 1))
        done
        exit 0
    fi

    if [ "${1:-}" = "--nest-quit" ]; then
        # The last link of the profile's chain: the greeter has ended, so the
        # compositor is asked to quit, as the kiosk profile does.
        say "the greeter ended with status $(sed -n 1p "$nest/greeter.status" 2>/dev/null); closing the nest"
        nest_niri "$nest_socket" action quit --skip-confirmation >> "$steps_log" 2>&1
        exit 0
    fi

    # ── the probe: helpers ───────────────────────────────────────────────────

    ok() {
        say "RESULT $1 ok"
        printf '%s ok\n' "$1" >> "$results"
    }

    fail() { # fail STEP WHY
        say "RESULT $1 FAIL: $2"
        printf '%s FAIL: %s\n' "$1" "$2" >> "$results"
    }

    sleep_until() { # sleep_until EPOCH_MS
        while [ "$(now_ms)" -lt "$1" ]; do sleep 0.1; done
    }

    # The requests the fake greetd got in this nest, on one line, with the
    # account name left out: `create_session,post_auth_message_response len=17,`.
    requests() {
        fresh "$greetd_report" "$greetd_base" | sed 's/^create_session .*$/create_session/' | tr '\n' ','
    }

    # The actions (not the `Can*` probes) the fake logind got in this nest.
    actions() {
        fresh "$logind_report" "$logind_base" | grep -E '^(Suspend|Reboot|PowerOff) ' | tr '\n' ','
    }

    # wait_request PATTERN N SECONDS: until the fake greetd got N requests
    # matching PATTERN in this nest (steps of 100 ms).
    wait_request() {
        i=0
        while [ "$i" -lt $(($3 * 10)) ]; do
            n=$(fresh "$greetd_report" "$greetd_base" | grep -c -- "$1")
            [ "${n:-0}" -lt "$2" ] || return 0
            sleep 0.1
            i=$((i + 1))
        done
        return 1
    }

    # The proof that this nest's greeter talks to the fake logind: its three
    # probes at start, in the fake's report, within 20 s. Only this writes
    # the marker the key helpers ask for.
    require_fake_logind() {
        i=0
        while [ "$i" -lt 200 ]; do
            seen=$(fresh "$logind_report" "$logind_base")
            if printf '%s\n' "$seen" | grep -qx CanSuspend \
                && printf '%s\n' "$seen" | grep -qx CanReboot \
                && printf '%s\n' "$seen" | grep -qx CanPowerOff; then
                : > "$ctl/logind-seen"
                say "the fake logind saw the greeter's three probes"
                return 0
            fi
            sleep 0.1
            i=$((i + 1))
        done
        say "ABORT: no CanSuspend, CanReboot and CanPowerOff in $logind_report within 20 s"
        return 1
    }

    # Keys, to the nest's display and only after the proof above.
    keys() { # keys WTYPE_ARGUMENT...
        [ -e "$ctl/logind-seen" ] || { say "REFUSED: a key before the fake logind saw the greeter"; return 1; }
        nest_client "$nest_display" wtype "$@" 2>> "$steps_log"
    }

    # A password: the bytes of FILE through the typing tool's standard input,
    # so it is in no command line. Nothing here reads or prints the file.
    type_secret() { # type_secret FILE
        [ -e "$ctl/logind-seen" ] || { say "REFUSED: a key before the fake logind saw the greeter"; return 1; }
        nest_client "$nest_display" wtype -d 15 - < "$1" 2>> "$steps_log"
    }

    shot() { # shot NAME: a capture of the nest at $work/NAME.png
        rm -f "$work/$1.png"
        nest_client "$nest_display" grim "$work/$1.png" 2>> "$steps_log"
        if [ -s "$work/$1.png" ]; then
            say "capture $work/$1.png"
            return 0
        fi
        say "capture $1 FAILED"
        return 1
    }

    greeter_pid() {
        sed -n '1s/^\([0-9][0-9]*\)$/\1/p' "$nest/greeter.pid" 2>/dev/null
    }

    # The greeter runs, said what it read at start, and has its layer surface.
    wait_greeter() {
        i=0
        until alive "$(greeter_pid)"; do
            i=$((i + 1))
            [ "$i" -lt 200 ] || { why="the profile never started the greeter"; return 1; }
            sleep 0.1
        done
        i=0
        until grep -qF 'the start was read' "$greeter_log" 2>/dev/null; do
            i=$((i + 1))
            [ "$i" -lt 200 ] || { why="the greeter never logged its start (see $greeter_log)"; return 1; }
            alive "$(greeter_pid)" || { why="the greeter ended at start (see $greeter_log)"; return 1; }
            sleep 0.1
        done
        i=0
        until nest_niri "$nest_socket" --json layers 2>> "$steps_log" | grep -qF 'celestina-greeter'; do
            i=$((i + 1))
            [ "$i" -lt 150 ] || { why="the nest has no layer surface named celestina-greeter"; return 1; }
            sleep 0.1
        done
        return 0
    }

    # ── the steps ────────────────────────────────────────────────────────────

    step_g1() {
        wait_greeter || { fail G-1 "$why"; return 1; }
        grep -F 'the start was read' "$greeter_log" | grep -qF 'socket=true' \
            || { fail G-1 "the greeter did not find GREETD_SOCK (its start line does not say socket=true)"; return 1; }
        # The first frames: the fonts, the clock's first answer.
        sleep 1
        shot G-1 || { fail G-1 "no capture"; return 1; }
        [ -z "$(requests)" ] || { fail G-1 "the fake greetd was sent something before any key: $(requests)"; return 1; }
        ok G-1
    }

    step_g2() {
        type_secret "$secrets/wrong-1" || { fail G-2 "the keys could not be typed into the nest"; return 1; }
        sleep 0.5
        shot G-2 || { fail G-2 "no capture"; return 1; }
        [ -z "$(requests)" ] || { fail G-2 "typing reached the fake greetd before Enter: $(requests)"; return 1; }
        if cmp -s "$work/G-1.png" "$work/G-2.png"; then
            fail G-2 "the capture did not change after typing: the keys did not reach the field"
            return 1
        fi
        ok G-2
    }

    step_g3() {
        keys -k Return || { fail G-3 "Enter could not be typed into the nest"; return 1; }
        wait_request '^cancel_session$' 1 10 \
            || { fail G-3 "no cancel_session within 10 s; the fake greetd got: $(requests) (an empty list: the field was empty when Enter came)"; return 1; }
        refused_at=$(now_ms)
        sleep 0.4
        shot G-3 || { fail G-3 "no capture"; return 1; }
        want="create_session,post_auth_message_response len=$len_wrong1,cancel_session,"
        [ "$(requests)" = "$want" ] || { fail G-3 "the fake greetd got '$(requests)', not '$want'"; return 1; }
        ok G-3
    }

    step_g4() {
        # The 2 s wait after the first refusal, and a second of margin: the
        # field refuses keys until it is over.
        sleep_until $((refused_at + 3000))
        type_secret "$secrets/wrong-2" || { fail G-4 "the keys could not be typed into the nest"; return 1; }
        keys -k Return || { fail G-4 "Enter could not be typed into the nest"; return 1; }
        wait_request '^cancel_session$' 2 10 \
            || { fail G-4 "no second cancel_session within 10 s; the fake greetd got: $(requests)"; return 1; }
        refused_at=$(now_ms)
        sleep 0.4
        shot G-4 || { fail G-4 "no capture"; return 1; }
        want="create_session,post_auth_message_response len=$len_wrong1,cancel_session,create_session,post_auth_message_response len=$len_wrong2,cancel_session,"
        [ "$(requests)" = "$want" ] || { fail G-4 "the fake greetd got '$(requests)', not '$want'"; return 1; }
        ok G-4
    }

    step_g5() {
        # The 4 s wait after the second refusal, and a second of margin: the
        # field is the first control Tab walks only when the wait is over.
        sleep_until $((refused_at + 5000))
        [ -z "$(actions)" ] || { fail G-5 "the fake logind already holds an action: $(actions)"; return 1; }
        # Backwards from the field: the last control, the power-off capsule.
        keys -M shift -k Tab -m shift || { fail G-5 "Shift+Tab could not be typed into the nest"; return 1; }
        sleep 0.3
        keys -k Return || { fail G-5 "Enter could not be typed into the nest"; return 1; }
        sleep 0.5
        shot G-5-armed || { fail G-5 "no capture of the armed capsule"; return 1; }
        [ -z "$(actions)" ] || { fail G-5 "one Enter already reached the fake logind: $(actions)"; return 1; }
        keys -k Return || { fail G-5 "the second Enter could not be typed into the nest"; return 1; }
        i=0
        until [ -n "$(actions)" ]; do
            i=$((i + 1))
            [ "$i" -lt 50 ] || { fail G-5 "no action reached the fake logind within 5 s of the second Enter (the capsule was not armed, or the arming had run out)"; return 1; }
            sleep 0.1
        done
        sleep 0.3
        shot G-5 || { fail G-5 "no capture"; return 1; }
        [ "$(actions)" = "PowerOff false," ] || { fail G-5 "the fake logind recorded '$(actions)', not one 'PowerOff false'"; return 1; }
        alive "$(greeter_pid)" || { fail G-5 "the greeter ended"; return 1; }
        ok G-5
    }

    step_g6() {
        compositor=$(nest_pid)
        type_secret "$secrets/right" || { fail G-6 "the keys could not be typed into the nest"; return 1; }
        keys -k Return || { fail G-6 "Enter could not be typed into the nest"; return 1; }
        # The fake accepts the password late on purpose: the screen that says
        # it is being checked is captured meanwhile. An extra capture: without
        # it the step goes on, and says so.
        if wait_request "^post_auth_message_response len=$len_right\$" 1 10; then
            sleep 0.4
            shot G-6-checking || printf 'G-6 note: no capture of the checking screen\n' >> "$results"
        fi
        wait_request '^start_session ' 1 10 \
            || { fail G-6 "no start_session within 10 s; the fake greetd got: $(requests)"; return 1; }
        # The fake answers start_session late on purpose too: the screen that
        # says the session starts is captured before the greeter leaves, once
        # the field has changed from the dots to that word.
        sleep 0.6
        shot G-6 || { fail G-6 "no capture before the greeter left"; return 1; }
        want="create_session,post_auth_message_response len=$len_wrong1,cancel_session,create_session,post_auth_message_response len=$len_wrong2,cancel_session,create_session,post_auth_message_response len=$len_right,start_session [\"'niri-session'\"],"
        [ "$(requests)" = "$want" ] || { fail G-6 "the fake greetd got '$(requests)', not '$want'"; return 1; }
        i=0
        until [ -s "$nest/greeter.status" ]; do
            i=$((i + 1))
            [ "$i" -lt 150 ] || { fail G-6 "the greeter did not end within 15 s of start_session"; return 1; }
            sleep 0.1
        done
        status=$(sed -n 1p "$nest/greeter.status")
        [ "$status" = 0 ] || { fail G-6 "the greeter ended with status $status, not 0"; return 1; }
        i=0
        while alive "$compositor"; do
            i=$((i + 1))
            [ "$i" -lt 150 ] || { fail G-6 "the nest's niri was still running 15 s after the greeter ended"; return 1; }
            sleep 0.1
        done
        grep -qF 'greetd started the session' "$greeter_log" \
            || { fail G-6 "the greeter's log does not say that greetd started the session"; return 1; }
        ok G-6
    }

    step_g7() {
        wait_greeter || { fail G-7 "$why"; return 1; }
        grep -F 'the start was read' "$greeter_log" | grep -qF 'socket=false' \
            || { fail G-7 "the greeter's start line does not say socket=false"; return 1; }
        sleep 1
        shot G-7 || { fail G-7 "no capture"; return 1; }
        [ -z "$(requests)" ] || { fail G-7 "the fake greetd was sent something without a socket: $(requests)"; return 1; }
        alive "$(greeter_pid)" || { fail G-7 "the greeter ended instead of showing the fatal line"; return 1; }
        ok G-7
    }

    # G-1 to G-6, in one life of the greeter: the first failure ends them.
    phase_login() {
        require_fake_logind \
            || { fail G-1 "the fake logind did not see the greeter's CanSuspend, CanReboot and CanPowerOff within 20 s: no proof that the greeter talks to the fake, so no key was typed"; return; }
        step_g1 || return
        step_g2 || return
        step_g3 || return
        step_g4 || return
        step_g5 || return
        step_g6 || return
    }

    # G-7: a greeter started without the socket. No key is typed.
    phase_fatal() {
        require_fake_logind \
            || { fail G-7 "the fake logind did not see the greeter's CanSuspend, CanReboot and CanPowerOff within 20 s"; return; }
        step_g7 || return
    }

    # ── the probe ────────────────────────────────────────────────────────────

    finish() { # the nest ends when the holder sees this
        trap - EXIT
        : > "$ctl/finish"
        : > "$ctl/probe-done"
    }
    trap finish EXIT
    trap 'finish; exit 1' INT TERM

    first=G-1
    [ "$phase" = login ] || first=G-7
    guard "$nest_display" || { fail "$first" "the probe is not inside this run's nest (see $steps_log)"; exit 3; }
    say "probe for $phase on $nest_display (host is $host_display), nest niri from $nest_socket"
    printf 'WAYLAND_DISPLAY=%s\nNIRI_SOCKET=%s\n' "$nest_display" "$nest_socket" > "$ctl/nest.env"
    logind_base=$(sed -n 1p "$nest/logind.base")
    greetd_base=$(sed -n 1p "$nest/greetd.base")
    len_wrong1=$(wc -c < "$secrets/wrong-1" | tr -d ' ')
    len_wrong2=$(wc -c < "$secrets/wrong-2" | tr -d ' ')
    len_right=$(wc -c < "$secrets/right" | tr -d ' ')
    refused_at=0
    why=
    case "$phase" in
        login) phase_login ;;
        fatal) phase_fatal ;;
        *) say "unknown phase $phase"; exit 2 ;;
    esac
    exit 0
fi

# ── on the host ──────────────────────────────────────────────────────────────

set -eu
umask 077

usage() {
    echo "usage: greeter-rehearsal.sh [--bin-dir DIR] [--scale FACTOR] [--check]" >&2
}

bin_dir=
scale=1.5
check=no
while [ "$#" -gt 0 ]; do
    case "$1" in
        --bin-dir) [ "$#" -ge 2 ] || { usage; exit 2; }; bin_dir=$2; shift 2 ;;
        --scale) [ "$#" -ge 2 ] || { usage; exit 2; }; scale=$2; shift 2 ;;
        --check) check=yes; shift ;;
        --help|-h) usage; exit 0 ;;
        *) usage; exit 2 ;;
    esac
done

refuse() {
    echo "greeter-rehearsal: $*" >&2
    exit 1
}

case "$scale" in
    ''|*[!0-9.]*|*.*.*) refuse "--scale wants a number" ;;
esac

project=$(CDPATH= cd -- "$here/.." && pwd)
checkout=$(CDPATH= cd -- "$project/.." && pwd)

# The cargo target directory: the `target-dir` of the checkout's cargo
# configuration (the worktrees share one), else the project's own.
target_dir() {
    for config in "$project/.cargo/config.toml" "$checkout/.cargo/config.toml"; do
        [ -f "$config" ] || continue
        dir=$(sed -n 's/^[[:space:]]*target-dir[[:space:]]*=[[:space:]]*"\(.*\)"[[:space:]]*$/\1/p' "$config" | head -n 1)
        if [ -n "$dir" ]; then
            printf '%s\n' "$dir"
            return 0
        fi
    done
    printf '%s\n' "$project/target"
}
[ -n "$bin_dir" ] || bin_dir=$(target_dir)/debug
case "$bin_dir" in
    /*) ;;
    *) bin_dir=$(pwd)/$bin_dir ;;
esac
greeter=$bin_dir/celestina-greeter
fake_greetd=$bin_dir/examples/greeter_fake_greetd
fake_logind=$bin_dir/examples/greeter_fake_logind
profile_source=$project/contrib/greetd/celestina-greeter.kdl
fonts=$checkout/celestina-style/fonts
icons=$checkout/celestina-style/icons
crate=$project/crates/celestina-greeter
domain=$checkout/celestina-rs/crates/celestina-greetd
# How long the fake greetd holds its answer to an accepted start_session and
# its acceptance of the right password, so G-6 has both screens to capture.
start_delay_ms=3000
accept_delay_ms=1500

# The refusals.
[ "$(id -u)" != 0 ] || refuse "not as root"
[ -n "${XDG_RUNTIME_DIR:-}" ] || refuse "XDG_RUNTIME_DIR is empty"
[ -n "${WAYLAND_DISPLAY:-}" ] || refuse "WAYLAND_DISPLAY is empty: a nested niri needs a host compositor to open its window in"
host_display=$WAYLAND_DISPLAY
host_socket=${NIRI_SOCKET:-}
for tool in grim wtype ss dbus-daemon dbus-run-session timeout mkfifo cmp find; do
    command -v "$tool" > /dev/null 2>&1 || refuse "$tool is not installed"
done
# The niri the nest runs, chosen as `dev-session.sh` chooses it, so the
# compositor and the program that talks to it are one build.
niri_binary=${CELESTINA_NEST_NIRI:-}
if [ -z "$niri_binary" ]; then
    patched=${CELESTINA_NIRI_PREFIX:-${HOME:-}/.local/lib/celestina}/niri
    if [ -x "$patched" ]; then
        niri_binary=$patched
    else
        niri_binary=$(command -v niri) || refuse "niri is not installed"
    fi
fi
[ -x "$greeter" ] || refuse "$greeter is not an executable; build it: (cd celestina && cargo build -p celestina-greeter --locked)"
for example in "$fake_greetd" "$fake_logind"; do
    [ -x "$example" ] || refuse "$example is not an executable; build it: (cd celestina && cargo build -p celestina-greeter --examples --locked)"
done
# A binary older than its own sources would rehearse yesterday's code.
stale=$(find "$crate/src" "$domain/src" -type f -newer "$greeter" 2>/dev/null | head -n 1)
[ -z "$stale" ] || refuse "$greeter is older than $stale; build it again"
# Each example against its own source only: cargo does not rebuild one
# because the other's file changed.
for pair in "$fake_greetd:fake_greetd.rs" "$fake_logind:fake_logind.rs"; do
    example=${pair%%:*}
    stale=$(find "$crate/examples/${pair#*:}" -newer "$example" 2>/dev/null | head -n 1)
    [ -z "$stale" ] || refuse "$example is older than $stale; build the examples again"
done
[ -f "$profile_source" ] || refuse "$profile_source is missing"
[ "$(grep -c '^spawn-at-startup ' "$profile_source")" = 1 ] || refuse "$profile_source does not have exactly one spawn-at-startup line to replace"
[ -f "$fonts/Geist-Variable.ttf" ] || refuse "$fonts/Geist-Variable.ttf is missing"
[ -f "$icons/power.svg" ] || refuse "$icons/power.svg is missing"
# These paths are written into the nest's profile between single quotes
# inside a KDL string, and into the private bus's configuration.
plain_path() { # plain_path WHAT PATH
    case "$2" in
        ''|*[!A-Za-z0-9._/+-]*) refuse "$1 ($2) holds a character other than letters, digits and . _ / + -" ;;
    esac
}
plain_path "this script's path" "$self"
plain_path "the greeter's path" "$greeter"
plain_path "the fonts directory" "$fonts"
plain_path "the icons directory" "$icons"
plain_path "the niri binary" "$niri_binary"

echo "greeter-rehearsal: host display $host_display, runtime $XDG_RUNTIME_DIR"
echo "greeter-rehearsal: greeter $greeter"
echo "greeter-rehearsal: fakes $fake_greetd, $fake_logind"
echo "greeter-rehearsal: nest niri $niri_binary, scale $scale, profile from $profile_source"
echo "greeter-rehearsal: plan: a login nest (G-1 to G-6), then a nest without the socket (G-7)"
if [ "$check" = yes ]; then
    echo "greeter-rehearsal: --check: refusals passed, nothing started"
    exit 0
fi

work=
bus_pid=
logind_pid=
greetd_pid=
fakes_held=no
nest_launcher=
current_nest=
torn=no

# Whether PID is still the program it was recorded as (the kernel's name for
# it: the first 15 characters of the program's file name).
is_program() { # is_program PID NAME
    alive "$1" || return 1
    [ "$(cat "/proc/$1/comm" 2>/dev/null || true)" = "$(printf '%.15s' "$2")" ]
}

# Stops one process by the pid its launcher recorded, after checking that the
# pid is still that program: TERM, and KILL when it is still there after 3 s.
stop_pid() { # stop_pid PID NAME
    is_program "$1" "$2" || return 0
    kill -TERM "$1" 2> /dev/null || true
    i=0
    while alive "$1" && [ "$i" -lt 30 ]; do sleep 0.1; i=$((i + 1)); done
    is_program "$1" "$2" || return 0
    kill -KILL "$1" 2> /dev/null || true
}

# Ends the nest of `current_nest`, whatever state it is in: the launcher
# (`timeout`, which passes TERM on to the nest's whole process group), then
# the nest's niri by the pid in the NIRI_SOCKET the probe recorded (after
# checking it was started with this run's .kdl), then the greeter by the pid
# its launcher wrote.
stop_nest() {
    if [ -n "$nest_launcher" ]; then
        stop_pid "$nest_launcher" timeout
        nest_unregister "$nest_launcher"
        nest_launcher=
    fi
    [ -n "$current_nest" ] || return 0
    : > "$current_nest/ctl/finish"
    if [ -f "$current_nest/ctl/nest.env" ]; then
        socket=$(sed -n 's/^NIRI_SOCKET=//p' "$current_nest/ctl/nest.env")
        npid=$(printf '%s' "$socket" | sed -n 's/.*niri\.[^.]*\.\([0-9]*\)\.sock$/\1/p')
        if alive "$npid" && tr '\0' ' ' < "/proc/$npid/cmdline" 2>/dev/null | grep -qF -- "$current_nest/run.kdl"; then
            echo "greeter-rehearsal: the nest (niri $npid) did not end by itself; stopping it by that pid" >&2
            kill -TERM "$npid" 2> /dev/null || true
            i=0
            while alive "$npid" && [ "$i" -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
        fi
    fi
    gpid=$(sed -n '1s/^\([0-9][0-9]*\)$/\1/p' "$current_nest/greeter.pid" 2>/dev/null || true)
    if [ -n "$gpid" ]; then
        # A greeter whose compositor is gone ends by itself; give it a moment.
        i=0
        while is_program "$gpid" celestina-greeter && [ "$i" -lt 30 ]; do sleep 0.1; i=$((i + 1)); done
        if is_program "$gpid" celestina-greeter; then
            echo "greeter-rehearsal: the greeter ($gpid) outlived its nest by 3 s; stopping it by that pid" >&2
            stop_pid "$gpid" celestina-greeter
        fi
    fi
    current_nest=
}

# The fakes end when their standard input closes; one that does not is
# stopped by the pid `$!` gave.
stop_fakes() {
    if [ "$fakes_held" = yes ]; then
        exec 8>&-
        fakes_held=no
    fi
    for pair in "$logind_pid:$fake_logind" "$greetd_pid:$fake_greetd"; do
        pid=${pair%%:*}
        [ -n "$pid" ] || continue
        i=0
        while alive "$pid" && [ "$i" -lt 30 ]; do sleep 0.1; i=$((i + 1)); done
        stop_pid "$pid" "$(basename -- "${pair#*:}")"
    done
    logind_pid=
    greetd_pid=
}

stop_bus() {
    [ -z "$bus_pid" ] || stop_pid "$bus_pid" dbus-daemon
    bus_pid=
}

# On any exit: the nest, the fakes, the private bus, the passwords, the lock.
teardown() {
    status=$?
    trap '' INT TERM
    if [ "$torn" = no ]; then
        torn=yes
        set +e
        stop_nest
        stop_fakes
        stop_bus
        if [ -n "$work" ]; then
            rm -rf "$work/secrets"
            rm -f "$work/greetd.sock" "$work/system-bus" "$work/fakes.in"
        fi
        nest_lock_release
        [ -z "$work" ] || echo "greeter-rehearsal: run directory (kept): $work"
    fi
    exit "$status"
}

# A measuring run's turn: the host-wide nest lock is held from here to the
# end, so no smoke counts frames while this run's nests are open. Only this
# outer driver takes it: the inner invocations end in the branch at the top.
# shellcheck source=scripts/nest-run.sh
. "$here/nest-run.sh"
trap teardown EXIT
nest_lock_acquire "greeter-rehearsal.sh"
trap 'exit 143' TERM
trap 'exit 130' INT

work=$(mktemp -d "${TMPDIR:-/tmp}/celestina-greeter-rehearsal.XXXXXX")
plain_path "the run directory" "$work"
: > "$work/results"
mkdir "$work/secrets" "$work/bus-services"

# Random letters and digits, no newline: the bytes of the file are the
# password. Three lengths, so the fake's report tells which one arrived.
make_secret() { # make_secret FILE LENGTH
    LC_ALL=C tr -dc 'A-Za-z0-9' < /dev/urandom | head -c "$2" > "$1"
    [ "$(wc -c < "$1" | tr -d ' ')" = "$2" ] || refuse "could not make a test password"
}
make_secret "$work/secrets/wrong-1" 17
make_secret "$work/secrets/wrong-2" 19
make_secret "$work/secrets/right" 20

# wait_line FILE LINE SECONDS: until FILE has the whole line LINE.
wait_line() {
    i=0
    until grep -qxF -- "$2" "$1" 2>/dev/null; do
        i=$((i + 1))
        [ "$i" -lt $(($3 * 10)) ] || return 1
        sleep 0.1
    done
}

# The private bus the greeter is told is the system bus: a daemon of this
# run's own, listening inside the run directory, with an empty service
# directory (nothing can be activated on it) and a permissive policy, as
# `celestina-fake-system` configures its own.
cat > "$work/bus.conf" << CONF
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:path=$work/system-bus</listen>
  <servicedir>$work/bus-services</servicedir>
  <keep_umask/>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
CONF
dbus-daemon --config-file="$work/bus.conf" --nofork --nopidfile --print-address=1 \
    < /dev/null > "$work/bus.address" 2> "$work/bus.err" &
bus_pid=$!
i=0
until [ -s "$work/bus.address" ]; do
    i=$((i + 1))
    [ "$i" -lt 100 ] || refuse "the private bus did not start (see $work/bus.err)"
    sleep 0.1
done
bus_address=$(sed -n 1p "$work/bus.address")
# Inside the run directory, or nothing is started against it.
case "$bus_address" in
    "unix:path=$work/system-bus"*) ;;
    *) refuse "the private bus says its address is '$bus_address', which is not inside $work" ;;
esac
case "$bus_address" in
    *[!A-Za-z0-9._/+=:,-]*) refuse "the private bus's address holds an unexpected character: $bus_address" ;;
esac

# The fakes. Their standard input is a pipe this script holds open (read and
# write, so neither end blocks): they end when it closes, with this script.
mkfifo "$work/fakes.in"
exec 8<> "$work/fakes.in"
fakes_held=yes
env DBUS_SYSTEM_BUS_ADDRESS="$bus_address" "$fake_logind" "$work/logind.report" \
    < "$work/fakes.in" > "$work/logind.out" 2>&1 8>&- &
logind_pid=$!
wait_line "$work/logind.report" ready 10 || refuse "the fake logind did not start (see $work/logind.out)"
"$fake_greetd" "$work/greetd.sock" "$work/secrets/right" "$work/greetd.report" "$start_delay_ms" "$accept_delay_ms" \
    < "$work/fakes.in" > "$work/greetd.out" 2>&1 8>&- &
greetd_pid=$!
wait_line "$work/greetd.report" listening 10 || refuse "the fake greetd did not start (see $work/greetd.out)"
[ -S "$work/greetd.sock" ] || refuse "the fake greetd has no socket at $work/greetd.sock"

# The nest's profile: the kiosk profile without its own start line, the
# nest's one output, and this run's start line. The greeter's environment is
# the line's and nothing else (`env -i`): the display niri gives its
# children, the private bus, the fake's socket or none, and the checkout's
# fonts and icons. Then the profile's chain: the greeter's pid and exit
# status are written down and the compositor is asked to quit.
write_profile() { # write_profile NEST_DIRECTORY SOCKET_ASSIGNMENT
    launch="env -i PATH=/usr/bin XDG_RUNTIME_DIR=\$XDG_RUNTIME_DIR WAYLAND_DISPLAY=\$WAYLAND_DISPLAY DBUS_SYSTEM_BUS_ADDRESS='$bus_address' $2 CELESTINA_FONTS='$fonts' CELESTINA_ICONS='$icons' '$greeter' < /dev/null >> '$1/greeter.log' 2>&1 & g=\$!; echo \$g > '$1/greeter.pid'; wait \$g; echo \$? > '$1/greeter.status'; exec /bin/sh '$self' --nest-quit"
    {
        grep -v '^spawn-at-startup ' "$profile_source"
        printf '\noutput "winit" {\n    scale %s\n}\n\n' "$scale"
        printf 'spawn-at-startup "/bin/sh" "-c" "%s"\n' "$launch"
    } > "$1/profile.kdl"
}

# One nest and its probe. The results the probe wrote are printed when the
# nest has ended.
run_nest() { # run_nest PHASE LIMIT_SECONDS SOCKET_ASSIGNMENT
    nest=$work/$1
    mkdir -p "$nest/ctl"
    : > "$nest/steps.log"
    count_lines "$work/logind.report" > "$nest/logind.base"
    count_lines "$work/greetd.report" > "$nest/greetd.base"
    shown=$(count_lines "$work/results")
    write_profile "$nest" "$3"
    echo "greeter-rehearsal: the $1 nest ..."
    nest_check
    current_nest=$nest
    set +e
    (
        GREETER_REHEARSAL_INSIDE=1
        GREETER_REHEARSAL_WORK=$work
        GREETER_REHEARSAL_PHASE=$1
        GREETER_REHEARSAL_HOST_DISPLAY=$host_display
        GREETER_REHEARSAL_HOST_NIRI_SOCKET=$host_socket
        GREETER_REHEARSAL_NIRI=$niri_binary
        CELESTINA_NEST_CONFIG=$nest/profile.kdl
        CELESTINA_DDC=0
        CELESTINA_BACKLIGHT=0
        export GREETER_REHEARSAL_INSIDE GREETER_REHEARSAL_WORK GREETER_REHEARSAL_PHASE \
            GREETER_REHEARSAL_HOST_DISPLAY GREETER_REHEARSAL_HOST_NIRI_SOCKET \
            GREETER_REHEARSAL_NIRI CELESTINA_NEST_CONFIG CELESTINA_DDC CELESTINA_BACKLIGHT
        # `--monitor none`: the nest's window is left where the host puts it
        # and nothing here touches the host compositor's IPC.
        exec timeout "$2" "$here/dev-session.sh" --own-bus --monitor none --scale "$scale" \
            --binary "$self" --probe "$self" --once "$nest/run" -- --nest-hold \
            8>&- > "$nest/nest.log" 2>&1
    ) &
    nest_launcher=$!
    # The subshell execs `timeout`, so `$!` leads the nest's process group:
    # the registry keeps the lock while it lives even if this driver dies.
    nest_register "$nest_launcher"
    wait "$nest_launcher"
    launcher_status=$?
    nest_unregister "$nest_launcher"
    nest_launcher=
    # G-6 ends the nest before its probe has written the result: wait for
    # the probe's own end, when there was a probe at all.
    if [ -f "$nest/ctl/nest.env" ]; then
        i=0
        while [ ! -e "$nest/ctl/probe-done" ] && [ "$i" -lt 600 ]; do sleep 0.1; i=$((i + 1)); done
    fi
    set -e
    stop_nest
    fresh "$work/results" "$shown"
    if [ "$(count_lines "$work/results")" = "$shown" ]; then
        first=G-1
        [ "$1" = login ] || first=G-7
        echo "$first FAIL: no result from the $1 nest (launcher status $launcher_status; see $nest/steps.log, $nest/nest.log and $nest/run.probe)" | tee -a "$work/results"
    fi
}

# Whether every step named has its `ok` line.
passed() {
    for step in "$@"; do
        grep -qxF "$step ok" "$work/results" || return 1
    done
}

# The kept files are searched for the three passwords before those are
# deleted: none of them may be in a report, a log or a probe's output.
leaked() {
    found=no
    for secret in wrong-1 wrong-2 right; do
        where=$(grep -rIlF -D skip -f "$work/secrets/$secret" --exclude-dir=secrets "$work" 2>/dev/null || true)
        if [ -n "$where" ]; then
            found=yes
            echo "greeter-rehearsal: a test password is in a kept file:" >&2
            printf '%s\n' "$where" >&2
        fi
    done
    [ "$found" = yes ]
}

run_nest login 240 "GREETD_SOCK='$work/greetd.sock'"
if passed G-1 G-2 G-3 G-4 G-5 G-6; then
    run_nest fatal 90 ""
fi

failed=no
passed G-1 G-2 G-3 G-4 G-5 G-6 G-7 || failed=yes
if grep -q ' FAIL' "$work/results"; then
    failed=yes
fi
if leaked; then
    failed=yes
fi
if [ "$failed" = yes ]; then
    echo "greeter-rehearsal: FAILED (results in $work/results)" >&2
    exit 1
fi
echo "greeter-rehearsal: seven steps ok"
