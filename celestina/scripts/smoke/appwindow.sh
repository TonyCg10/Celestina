#!/bin/sh
set -eu

# Smoke phase `appwindow`: the gallery example of `celestina-app` (A1) opens
# its window in a nest. The phase builds the example beside the binary under
# test (the way `connectivity` builds `fake_system_bus`), starts it in the nest
# with `--exit-after 6`, checks through `niri msg --json windows` that a window
# with the app id `org.celestina.Gallery` exists while it runs, and that the
# process exits 0 on its own. Once the window is there, `wtype` drives the
# context menu (A3): Ctrl+M opens it, a second Ctrl+M goes to the open menu and
# opens nothing, Escape closes it with no choice, and Ctrl+M opens it again
# before a last Escape; the gallery's standard error must say the shortcut
# opened it twice and that no item was chosen. No shell runs in this phase:
# the nest's program is the gallery and nothing else. It never starts a client
# whose display is the host's.
#
# Run it through the driver: `scripts/smoke.sh --binary PATH --only appwindow`.
# smoke-paths: celestina/crates/celestina-app/ celestina/crates/celestina-app-kit/ celestina/crates/celestina-gallery/ celestina/crates/celestina-media/
SMOKE_PHASE=appwindow
. "${SMOKE_SCRIPTS:-$(dirname -- "$0")/..}/smoke/common.sh"

need_python3
command -v wtype >/dev/null 2>&1 ||
    fail "wtype is absent: the menu cannot be driven, so this smoke is not OK"
case "$bin" in
    */debug/celestina) profile=debug; profile_flag= ;;
    */release/celestina) profile=release; profile_flag=--release ;;
    *) fail "the binary is not under a debug or release target directory: the gallery cannot be built beside it" ;;
esac
command -v cargo >/dev/null 2>&1 || fail "cargo is absent: the gallery example cannot be built"
target_dir=$(dirname -- "$(dirname -- "$bin")")
# shellcheck disable=SC2086 # profile_flag is one word or none
# The build runs through `nest` (a process group of its own, an hour at most:
# it may wait on the shared target directory's lock) so that TERM ends it too.
nest 3600 CARGO_TARGET_DIR="$target_dir" cargo build -p celestina-app --example gallery --locked --offline \
    $profile_flag --manifest-path "$here/../Cargo.toml" > "$work/gallery-build.log" 2>&1 ||
    { tail -n 40 "$work/gallery-build.log" >&2; fail "the gallery example did not build"; }
gallery=$target_dir/$profile/examples/gallery
[ -x "$gallery" ] || fail "the gallery example is not at $gallery"

run=$work/appwindow
wrapper=$work/appwindow-run
{
    printf '#!/bin/sh\n'
    printf "GALLERY='%s'\nRUN='%s'\nNIRI='%s'\nHOST_DISPLAY='%s'\nAPP_ID='%s'\n" \
        "$gallery" "$run" "$niri_binary" "${WAYLAND_DISPLAY:-}" "org.celestina.Gallery"
    cat <<'WRAPPER'
# Runs the gallery with the arguments it was given, looks for its window
# through the nest's niri while it runs, drives its menu with wtype once the
# window is there and writes what it saw to $RUN.appwindow; exits with the
# gallery's status.
if [ -z "${NIRI_SOCKET:-}" ] || [ -z "${WAYLAND_DISPLAY:-}" ] ||
    [ "$WAYLAND_DISPLAY" = "$HOST_DISPLAY" ]; then
    echo "smoke-appwindow-unsafe-display" >&2
    exit 1
fi
"$GALLERY" "$@" &
gallery=$!
seen=no
n=0
while [ "$n" -lt 150 ]; do
    if "$NIRI" msg --json windows 2>/dev/null | APP_ID="$APP_ID" python3 -I -c '
import json, os, sys
windows = json.load(sys.stdin)
sys.exit(0 if any(w.get("app_id") == os.environ["APP_ID"] for w in windows) else 1)
' 2>/dev/null; then
        seen=yes
        break
    fi
    kill -0 "$gallery" 2>/dev/null || break
    n=$((n + 1))
    sleep 0.1
done
printf 'window=%s\n' "$seen" > "$RUN.appwindow"
if [ "$seen" = yes ]; then
    # Ctrl+M opens the menu; the second goes to the open menu, which takes
    # every key; Escape closes it; Ctrl+M opens it again; Escape.
    sleep 1
    for step in open again close open close; do
        case "$step" in
            open | again) wtype -M ctrl m -m ctrl ;;
            close) wtype -k Escape ;;
        esac || echo "smoke-appwindow-wtype-failed $step" >&2
        sleep 0.5
    done
fi
# A gallery that never showed its window is stopped here, by its pid.
if [ "$seen" = no ] && kill -0 "$gallery" 2>/dev/null; then
    kill "$gallery" 2>/dev/null || true
fi
status=0
wait "$gallery" || status=$?
printf 'gallery-status=%s\n' "$status" >> "$RUN.appwindow"
exit "$status"
WRAPPER
} > "$wrapper"
chmod +x "$wrapper"
status=0
nest 90 "$here/dev-session.sh" --own-bus --monitor none --binary "$wrapper" \
    --once "$run" -- --exit-after 6 \
    > "$work/niri.log" 2>&1 || status=$?
[ "$status" -eq 0 ] || fail "the nested niri exited with $status (appwindow run)"
[ -f "$run.status" ] || fail "the gallery never ran inside the nest (appwindow run)"
if grep -q 'smoke-appwindow-' "$run.err"; then
    fail "the appwindow driver failed: $(grep 'smoke-appwindow-' "$run.err" | head -n 3)"
fi
if grep -q 'panicked' "$run.err"; then
    fail "the gallery panicked"
fi
grep -qx 'window=yes' "$run.appwindow" ||
    fail "no window with the app id org.celestina.Gallery appeared in the nest"
gallery_status=$(cat "$run.status")
[ "$gallery_status" = 0 ] || fail "the gallery exited with $gallery_status, not 0 after --exit-after 6"
opened=$(grep -c 'gallery: the shortcut opened the menu' "$run.err" || true)
[ "$opened" = 2 ] ||
    fail "the shortcut opened the menu $opened times, not 2: a key of the open menu reached the window, or Escape did not close it"
if grep -q 'gallery: menu item' "$run.err"; then
    fail "an item was chosen: $(grep 'gallery: menu item' "$run.err" | head -n 1)"
fi
echo "smoke: appwindow: the gallery opened a window with the app id org.celestina.Gallery, its menu opened twice from Ctrl+M and closed on Escape with no choice, and it exited 0 after --exit-after 6"
