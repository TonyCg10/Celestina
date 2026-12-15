#!/bin/sh
set -eu

# Smoke phase `selenita`: Selenita (`selenita/`, binary `selenita`, app id
# `org.celestina.Selenita`) starts in a nest the way the shell starts an
# application, by its name on PATH, on the engine's fakes (`SELENITA_FAKE=1`:
# no capture tool runs, no portal is asked, no recording reaches the system).
# The phase builds the package beside the binary under test (as `hematita`
# builds Hematita), starts
# `selenita --log-sections --exit-after 30`, checks through
# `niri msg --json windows` that exactly one window with the app id
# `org.celestina.Selenita` exists, drives the keys 1 and 3 with `wtype`
# (the window says on standard error which target it chose), then starts a
# second `selenita`: it must exit 0 at once with no second window
# (single instance). With the instance alive, `selenita --record` must
# start a fake recording and `selenita --stop` end it (the instance says
# its recording state on standard error), and the first one must exit 0 on
# its own. Outside the nest, with no display, no niri and no bus,
# `selenita --pick-output` runs as the portal runs its chooser: a fresh
# request in its runtime folder prints `Monitor: FAKE-1` and is consumed;
# with none, and with a stale one (removed), the fallback in
# `SELENITA_FALLBACK_CHOOSER` answers `Monitor: FAKE-2`. No shell runs in this phase, the nest's own bus is the session bus,
# and it never starts a client whose display is the host's.
#
# Run it through the driver: `scripts/smoke.sh --binary PATH --only selenita`.
# smoke-paths: selenita/ celestina-rs/crates/selenita-engine/ celestina/crates/celestina-app/ celestina/crates/celestina-app-kit/
SMOKE_PHASE=selenita
. "${SMOKE_SCRIPTS:-$(dirname -- "$0")/..}/smoke/common.sh"

need_python3
command -v wtype >/dev/null 2>&1 ||
    fail "wtype is absent: the targets cannot be driven, so this smoke is not OK"
case "$bin" in
    */debug/celestina) profile=debug; profile_flag= ;;
    */release/celestina) profile=release; profile_flag=--release ;;
    *) fail "the binary is not under a debug or release target directory: selenita cannot be built beside it" ;;
esac
command -v cargo >/dev/null 2>&1 || fail "cargo is absent: selenita cannot be built"
target_dir=$(dirname -- "$(dirname -- "$bin")")
# Its own workspace and lockfile, on the shell's target, like Hematita's.
# shellcheck disable=SC2086 # profile_flag is one word or none
nest 3600 CARGO_TARGET_DIR="$target_dir" cargo build --locked --offline $profile_flag \
    --manifest-path "$here/../../selenita/Cargo.toml" > "$work/selenita-build.log" 2>&1 ||
    { tail -n 40 "$work/selenita-build.log" >&2; fail "selenita did not build"; }
bindir=$target_dir/$profile
[ -x "$bindir/selenita" ] || fail "selenita is not at $bindir/selenita"

run=$work/selenita
wrapper=$work/selenita-run
{
    printf '#!/bin/sh\n'
    printf "BINDIR='%s'\nRUN='%s'\nNIRI='%s'\nHOST_DISPLAY='%s'\nAPP_ID='%s'\n" \
        "$bindir" "$run" "$niri_binary" "${WAYLAND_DISPLAY:-}" "org.celestina.Selenita"
    cat <<'WRAPPER'
# Runs selenita found by name on PATH, looks for its window through the
# nest's niri, drives its targets with wtype once the window is there, starts
# a second instance, a fake recording and its stop, and writes what it saw to
# $RUN.selenita; exits with the first instance's status.
if [ -z "${NIRI_SOCKET:-}" ] || [ -z "${WAYLAND_DISPLAY:-}" ] ||
    [ "$WAYLAND_DISPLAY" = "$HOST_DISPLAY" ]; then
    echo "smoke-selenita-unsafe-display" >&2
    exit 1
fi
PATH="$BINDIR:$PATH"
export PATH
SELENITA_FAKE=1
export SELENITA_FAKE
# The fakes' captures and recordings land in the run's folders, never in the
# person's pictures and videos.
XDG_PICTURES_DIR="$RUN.pictures"
XDG_VIDEOS_DIR="$RUN.videos"
export XDG_PICTURES_DIR XDG_VIDEOS_DIR
# Its posters, picks and segment lists go to a runtime folder of the run's
# own; the display is named by its full path so it stays reachable.
case "$WAYLAND_DISPLAY" in /*) ;; *) WAYLAND_DISPLAY="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ;; esac
XDG_RUNTIME_DIR="$RUN.runtime"
mkdir -p "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
export WAYLAND_DISPLAY XDG_RUNTIME_DIR
# windows: how many windows carry the app id (printed).
windows() {
    "$NIRI" msg --json windows 2>/dev/null | APP_ID="$APP_ID" python3 -I -c '
import json, os, sys
windows = json.load(sys.stdin)
print(sum(1 for w in windows if w.get("app_id") == os.environ["APP_ID"]))
' 2>/dev/null || echo 0
}
selenita "$@" &
first=$!
seen=no
n=0
while [ "$n" -lt 150 ]; do
    if [ "$(windows)" -ge 1 ]; then
        seen=yes
        break
    fi
    kill -0 "$first" 2>/dev/null || break
    n=$((n + 1))
    sleep 0.1
done
printf 'window=%s\n' "$seen" > "$RUN.selenita"
if [ "$seen" = yes ]; then
    sleep 1
    wtype 2 || echo "smoke-selenita-wtype-failed 2" >&2
    sleep 0.5
    wtype 1 || echo "smoke-selenita-wtype-failed 1" >&2
    sleep 0.5
    # The second launch: it hands over and leaves; a hung one is cut at 10 s.
    second=0
    timeout 10 selenita > "$RUN.second.out" 2> "$RUN.second.err" || second=$?
    printf 'second-status=%s\n' "$second" >> "$RUN.selenita"
    printf 'windows-after=%s\n' "$(windows)" >> "$RUN.selenita"
    # A key binding's recording with the instance alive: the running instance
    # starts it, and `--stop` ends it.
    started=0
    timeout 10 selenita --record > "$RUN.record.out" 2> "$RUN.record.err" || started=$?
    printf 'record-status=%s\n' "$started" >> "$RUN.selenita"
    sleep 2
    stopped=0
    timeout 10 selenita --stop > "$RUN.stop.out" 2> "$RUN.stop.err" || stopped=$?
    printf 'stop-status=%s\n' "$stopped" >> "$RUN.selenita"
    sleep 2
    printf 'windows-last=%s\n' "$(windows)" >> "$RUN.selenita"
fi
# An instance that never showed its window is stopped here, by its pid.
if [ "$seen" = no ] && kill -0 "$first" 2>/dev/null; then
    kill "$first" 2>/dev/null || true
fi
status=0
wait "$first" || status=$?
printf 'first-status=%s\n' "$status" >> "$RUN.selenita"
exit "$status"
WRAPPER
} > "$wrapper"
chmod +x "$wrapper"
status=0
nest 90 "$here/dev-session.sh" --own-bus --monitor none --binary "$wrapper" \
    --once "$run" -- --log-sections --exit-after 30 \
    > "$work/niri.log" 2>&1 || status=$?
[ "$status" -eq 0 ] || fail "the nested niri exited with $status (selenita run)"
[ -f "$run.status" ] || fail "selenita never ran inside the nest (selenita run)"
if grep -q 'smoke-selenita-' "$run.err"; then
    fail "the selenita driver failed: $(grep 'smoke-selenita-' "$run.err" | head -n 3)"
fi
if grep -q 'panicked' "$run.err"; then
    fail "selenita panicked"
fi
grep -qx 'window=yes' "$run.selenita" ||
    fail "no window with the app id org.celestina.Selenita appeared in the nest"
grep -q 'SELENITA_FAKE=1' "$run.err" ||
    fail "selenita did not say it runs on the engine's fakes"
for target in window screen; do
    grep -q "selenita: target $target" "$run.err" ||
        fail "the keys 2 and 1 did not choose the $target target"
done
grep -qx 'second-status=0' "$run.selenita" ||
    fail "the second launch did not exit 0 ($(grep '^second-status=' "$run.selenita"))"
grep -qx 'windows-after=1' "$run.selenita" ||
    fail "the second launch left $(sed -n 's/^windows-after=//p' "$run.selenita") windows, not 1"
grep -qx 'record-status=0' "$run.selenita" ||
    fail "--record with an instance alive did not exit 0 ($(grep '^record-status=' "$run.selenita"))"
grep -q 'selenita: recording recording' "$run.err" ||
    fail "--record did not start a fake recording in the running instance"
grep -qx 'stop-status=0' "$run.selenita" ||
    fail "--stop did not exit 0 ($(grep '^stop-status=' "$run.selenita"))"
grep -q 'selenita: recording idle' "$run.err" ||
    fail "--stop did not end the fake recording"
grep -qx 'windows-last=1' "$run.selenita" ||
    fail "the recording left $(sed -n 's/^windows-last=//p' "$run.selenita") windows, not 1"
[ "$(cat "$run.status")" = 0 ] ||
    fail "selenita exited with $(cat "$run.status"), not 0 after --exit-after 30"
# `--pick-output` as the portal runs it, with nothing of the session: a
# private runtime folder, no display, no niri, a bus address that leads nowhere.
pick_run=$work/pick-run
mkdir -p "$pick_run/selenita"
chmod 0700 "$pick_run" "$pick_run/selenita"
request=$pick_run/selenita/pick-output
pick() {
    env -u WAYLAND_DISPLAY -u NIRI_SOCKET \
        XDG_RUNTIME_DIR="$pick_run" \
        DBUS_SESSION_BUS_ADDRESS="unix:path=$pick_run/no-session-bus" \
        SELENITA_FALLBACK_CHOOSER='echo Monitor: FAKE-2' \
        timeout 5 "$bindir/selenita" --pick-output </dev/null 2>"$work/pick.err"
}
printf 'output=FAKE-1\nwritten=%s\n' "$(date +%s%3N)" > "$request"
answer=$(pick) || fail "--pick-output with a fresh request exited $? ($(cat "$work/pick.err"))"
[ "$answer" = "Monitor: FAKE-1" ] ||
    fail "--pick-output with a fresh request answered '$answer', not 'Monitor: FAKE-1'"
[ ! -e "$request" ] || fail "--pick-output did not consume the request"
answer=$(pick) || fail "--pick-output without a request exited $? ($(cat "$work/pick.err"))"
[ "$answer" = "Monitor: FAKE-2" ] ||
    fail "--pick-output without a request answered '$answer', not the fallback's"
printf 'output=FAKE-1\nwritten=1000\n' > "$request"
answer=$(pick) || fail "--pick-output with a stale request exited $? ($(cat "$work/pick.err"))"
[ "$answer" = "Monitor: FAKE-2" ] && [ ! -e "$request" ] ||
    fail "--pick-output with a stale request answered '$answer' or left it"
echo "smoke: selenita: selenita opened one window with the app id org.celestina.Selenita, the keys 2 and 1 chose the window and screen targets, a second launch exited 0 without a second window, --record started a fake recording in the running instance and --stop ended it, and it exited 0 after --exit-after 30; --pick-output answered a fresh request and fell back otherwise"
