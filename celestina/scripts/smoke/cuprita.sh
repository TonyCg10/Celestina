#!/bin/sh
set -eu

# Smoke phase `cuprita`: Cuprita (`cuprita/`, the Rust package of the
# Cuprita-in-Rust plan) starts in a nest the way the shell starts it, by its
# name on PATH, with the scripted backends (`CUPRITA_FAKE=1`). The phase builds
# the package beside the binary under test (as `appwindow` builds the gallery),
# starts `cuprita --log-sections --exit-after 30`, checks through
# `niri msg --json windows` that exactly one window with the app id
# `org.celestina.Cuprita` exists, drives Ctrl+2 and Ctrl+4 with `wtype` (the
# window says on standard error which section it shows), then starts a second
# `cuprita`: it must exit 0 at once with no second window (single
# instance), and the first one must exit 0 on its own. No shell runs in this
# phase, the nest's own bus is the session bus, and it never starts a client
# whose display is the host's.
#
# Run it through the driver: `scripts/smoke.sh --binary PATH --only cuprita`.
# smoke-paths: cuprita/ celestina/crates/celestina-app/ celestina/crates/celestina-app-kit/
SMOKE_PHASE=cuprita
. "${SMOKE_SCRIPTS:-$(dirname -- "$0")/..}/smoke/common.sh"

need_python3
command -v wtype >/dev/null 2>&1 ||
    fail "wtype is absent: the sections cannot be driven, so this smoke is not OK"
case "$bin" in
    */debug/celestina) profile=debug; profile_flag= ;;
    */release/celestina) profile=release; profile_flag=--release ;;
    *) fail "the binary is not under a debug or release target directory: cuprita cannot be built beside it" ;;
esac
command -v cargo >/dev/null 2>&1 || fail "cargo is absent: cuprita cannot be built"
target_dir=$(dirname -- "$(dirname -- "$bin")")
# Its own workspace and lockfile, on the shell's target: in a release run the
# binary lands at celestina/target/release/cuprita, Cuprita's registered artifact
# (BLD-1-C). Cargo finds it fresh when Cuprita's inputs did not change; when they
# did, the stale seal refuses it until Cuprita's own verification runs.
# shellcheck disable=SC2086 # profile_flag is one word or none
nest 3600 CARGO_TARGET_DIR="$target_dir" cargo build --locked --offline $profile_flag \
    --manifest-path "$here/../../cuprita/Cargo.toml" > "$work/cuprita-build.log" 2>&1 ||
    { tail -n 40 "$work/cuprita-build.log" >&2; fail "cuprita did not build"; }
bindir=$target_dir/$profile
[ -x "$bindir/cuprita" ] || fail "cuprita is not at $bindir/cuprita"

run=$work/cuprita
wrapper=$work/cuprita-run
{
    printf '#!/bin/sh\n'
    printf "BINDIR='%s'\nRUN='%s'\nNIRI='%s'\nHOST_DISPLAY='%s'\nAPP_ID='%s'\n" \
        "$bindir" "$run" "$niri_binary" "${WAYLAND_DISPLAY:-}" "org.celestina.Cuprita"
    cat <<'WRAPPER'
# Runs cuprita found by name on PATH, looks for its window through the
# nest's niri, drives its sections with wtype once the window is there, starts
# a second instance and writes what it saw to $RUN.cuprita; exits with the
# first instance's status.
if [ -z "${NIRI_SOCKET:-}" ] || [ -z "${WAYLAND_DISPLAY:-}" ] ||
    [ "$WAYLAND_DISPLAY" = "$HOST_DISPLAY" ]; then
    echo "smoke-cuprita-unsafe-display" >&2
    exit 1
fi
PATH="$BINDIR:$PATH"
export PATH
CUPRITA_FAKE=1
export CUPRITA_FAKE
# windows: how many windows carry the app id (printed).
windows() {
    "$NIRI" msg --json windows 2>/dev/null | APP_ID="$APP_ID" python3 -I -c '
import json, os, sys
windows = json.load(sys.stdin)
print(sum(1 for w in windows if w.get("app_id") == os.environ["APP_ID"]))
' 2>/dev/null || echo 0
}
cuprita "$@" &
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
printf 'window=%s\n' "$seen" > "$RUN.cuprita"
if [ "$seen" = yes ]; then
    sleep 1
    wtype -M ctrl 2 -m ctrl || echo "smoke-cuprita-wtype-failed 2" >&2
    sleep 0.5
    wtype -M ctrl 4 -m ctrl || echo "smoke-cuprita-wtype-failed 4" >&2
    sleep 0.5
    # The second launch: it hands over and leaves; a hung one is cut at 10 s.
    second=0
    timeout 10 cuprita > "$RUN.second.out" 2> "$RUN.second.err" || second=$?
    printf 'second-status=%s\n' "$second" >> "$RUN.cuprita"
    printf 'windows-after=%s\n' "$(windows)" >> "$RUN.cuprita"
fi
# An instance that never showed its window is stopped here, by its pid.
if [ "$seen" = no ] && kill -0 "$first" 2>/dev/null; then
    kill "$first" 2>/dev/null || true
fi
status=0
wait "$first" || status=$?
printf 'first-status=%s\n' "$status" >> "$RUN.cuprita"
exit "$status"
WRAPPER
} > "$wrapper"
chmod +x "$wrapper"
status=0
nest 90 "$here/dev-session.sh" --own-bus --monitor none --binary "$wrapper" \
    --once "$run" -- --log-sections --exit-after 30 \
    > "$work/niri.log" 2>&1 || status=$?
[ "$status" -eq 0 ] || fail "the nested niri exited with $status (cuprita run)"
[ -f "$run.status" ] || fail "cuprita never ran inside the nest (cuprita run)"
if grep -q 'smoke-cuprita-' "$run.err"; then
    fail "the cuprita driver failed: $(grep 'smoke-cuprita-' "$run.err" | head -n 3)"
fi
if grep -q 'panicked' "$run.err"; then
    fail "cuprita panicked"
fi
grep -qx 'window=yes' "$run.cuprita" ||
    fail "no window with the app id org.celestina.Cuprita appeared in the nest"
grep -q 'CUPRITA_FAKE=1' "$run.err" ||
    fail "cuprita did not say it runs on the scripted backends"
for section in bluetooth appearance; do
    grep -q "cuprita: section $section" "$run.err" ||
        fail "Ctrl+2 and Ctrl+4 did not show the $section section"
done
grep -qx 'second-status=0' "$run.cuprita" ||
    fail "the second launch did not exit 0 ($(grep '^second-status=' "$run.cuprita"))"
grep -qx 'windows-after=1' "$run.cuprita" ||
    fail "the second launch left $(sed -n 's/^windows-after=//p' "$run.cuprita") windows, not 1"
[ "$(cat "$run.status")" = 0 ] ||
    fail "cuprita exited with $(cat "$run.status"), not 0 after --exit-after 30"
echo "smoke: cuprita: cuprita opened one window with the app id org.celestina.Cuprita, Ctrl+2 and Ctrl+4 showed Bluetooth and Apariencia, a second launch exited 0 without a second window, and it exited 0 after --exit-after 30"
