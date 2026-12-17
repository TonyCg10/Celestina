#!/bin/sh
set -eu

# Smoke phase `magnetita`: Magnetita in Rust (`magnetita/rust/`, binary
# `magnetita-rust`) starts in a nest the way the shell starts an application,
# by its name on PATH, on the scripted phone (`MAGNETITA_FAKE=1`: the daemon
# is never asked). The phase builds the package beside the binary under test
# (as `hematita` builds Hematita), starts
# `magnetita-rust --log-sections --exit-after 30`, checks through
# `niri msg --json windows` that exactly one window with the app id
# `org.celestina.MagnetitaRust` exists, drives Ctrl+2, Ctrl+3 and Ctrl+1 with
# `wtype` (the window says on standard error which section it shows), and the
# process must exit 0 on its own. A second run, `magnetita-rust --mirror
# --exit-after 8`, plays a raw H.264 sample that `ffmpeg` makes and the fake
# loops into a FIFO: one window titled `Espejo…` must appear, the stream must
# load and the process must exit 0. No shell runs in this phase, the nest's own
# bus is the session bus, and it never starts a client whose display is the
# host's.
#
# Run it through the driver: `scripts/smoke.sh --binary PATH --only magnetita`.
# smoke-paths: magnetita/rust/ celestina-rs/crates/magnetita-client/ celestina/crates/celestina-app/ celestina/crates/celestina-video/
SMOKE_PHASE=magnetita
. "${SMOKE_SCRIPTS:-$(dirname -- "$0")/..}/smoke/common.sh"

need_python3
command -v wtype >/dev/null 2>&1 ||
    fail "wtype is absent: the sections cannot be driven, so this smoke is not OK"
case "$bin" in
    */debug/celestina) profile=debug; profile_flag= ;;
    */release/celestina) profile=release; profile_flag=--release ;;
    *) fail "the binary is not under a debug or release target directory: magnetita-rust cannot be built beside it" ;;
esac
command -v cargo >/dev/null 2>&1 || fail "cargo is absent: magnetita-rust cannot be built"
command -v ffmpeg >/dev/null 2>&1 ||
    fail "ffmpeg is absent: the fake mirror has no stream, so this smoke is not OK"
target_dir=$(dirname -- "$(dirname -- "$bin")")
# Its own workspace and lockfile, on the shell's target, like Hematita's.
# shellcheck disable=SC2086 # profile_flag is one word or none
nest 3600 CARGO_TARGET_DIR="$target_dir" cargo build --locked --offline $profile_flag \
    --manifest-path "$here/../../magnetita/rust/Cargo.toml" > "$work/magnetita-build.log" 2>&1 ||
    { tail -n 40 "$work/magnetita-build.log" >&2; fail "magnetita-rust did not build"; }
bindir=$target_dir/$profile
[ -x "$bindir/magnetita-rust" ] || fail "magnetita-rust is not at $bindir/magnetita-rust"

run=$work/magnetita
wrapper=$work/magnetita-run
{
    printf '#!/bin/sh\n'
    printf "BINDIR='%s'\nRUN='%s'\nNIRI='%s'\nHOST_DISPLAY='%s'\nAPP_ID='%s'\n" \
        "$bindir" "$run" "$niri_binary" "${WAYLAND_DISPLAY:-}" "org.celestina.MagnetitaRust"
    cat <<'WRAPPER'
# Runs magnetita-rust found by name on PATH, looks for its window through the
# nest's niri, drives its sections with wtype once the window is there and
# writes what it saw to $RUN.magnetita; exits with the process's status.
if [ -z "${NIRI_SOCKET:-}" ] || [ -z "${WAYLAND_DISPLAY:-}" ] ||
    [ "$WAYLAND_DISPLAY" = "$HOST_DISPLAY" ]; then
    echo "smoke-magnetita-unsafe-display" >&2
    exit 1
fi
PATH="$BINDIR:$PATH"
export PATH
MAGNETITA_FAKE=1
export MAGNETITA_FAKE
# windows: how many windows carry the app id (printed).
windows() {
    "$NIRI" msg --json windows 2>/dev/null | APP_ID="$APP_ID" python3 -I -c '
import json, os, sys
windows = json.load(sys.stdin)
print(sum(1 for w in windows if w.get("app_id") == os.environ["APP_ID"]))
' 2>/dev/null || echo 0
}
magnetita-rust "$@" &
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
printf 'window=%s\n' "$seen" > "$RUN.magnetita"
if [ "$seen" = yes ]; then
    sleep 1
    for key in 2 3 1; do
        wtype -M ctrl "$key" -m ctrl || echo "smoke-magnetita-wtype-failed $key" >&2
        sleep 0.5
    done
    printf 'windows-after=%s\n' "$(windows)" >> "$RUN.magnetita"
fi
# An instance that never showed its window is stopped here, by its pid.
if [ "$seen" = no ] && kill -0 "$first" 2>/dev/null; then
    kill "$first" 2>/dev/null || true
fi
status=0
wait "$first" || status=$?
printf 'first-status=%s\n' "$status" >> "$RUN.magnetita"
exit "$status"
WRAPPER
} > "$wrapper"
chmod +x "$wrapper"
status=0
nest 90 "$here/dev-session.sh" --own-bus --monitor none --binary "$wrapper" \
    --once "$run" -- --log-sections --exit-after 30 \
    > "$work/niri.log" 2>&1 || status=$?
[ "$status" -eq 0 ] || fail "the nested niri exited with $status (magnetita run)"
[ -f "$run.status" ] || fail "magnetita-rust never ran inside the nest (magnetita run)"
if grep -q 'smoke-magnetita-' "$run.err"; then
    fail "the magnetita driver failed: $(grep 'smoke-magnetita-' "$run.err" | head -n 3)"
fi
if grep -q 'panicked' "$run.err"; then
    fail "magnetita-rust panicked"
fi
grep -qx 'window=yes' "$run.magnetita" ||
    fail "no window with the app id org.celestina.MagnetitaRust appeared in the nest"
grep -q 'MAGNETITA_FAKE=1' "$run.err" ||
    fail "magnetita-rust did not say it runs on the scripted phone"
for section in messages settings devices; do
    grep -q "magnetita-rust: section $section" "$run.err" ||
        fail "Ctrl+2, Ctrl+3 and Ctrl+1 did not show the $section section"
done
grep -qx 'windows-after=1' "$run.magnetita" ||
    fail "the window count after the keys was $(sed -n 's/^windows-after=//p' "$run.magnetita"), not 1"
[ "$(cat "$run.status")" = 0 ] ||
    fail "magnetita-rust exited with $(cat "$run.status"), not 0 after --exit-after 30"
echo "smoke: magnetita: magnetita-rust opened one window with the app id org.celestina.MagnetitaRust, Ctrl+2, Ctrl+3 and Ctrl+1 showed Mensajes, Ajustes and Dispositivos, and it exited 0 after --exit-after 30"

# The mirror: the fake loops the sample (720x1560, the fake's picture) into a
# FIFO in $work; the window must show it.
sample=$work/mirror-sample.h264
nest 120 ffmpeg -loglevel error -f lavfi -i testsrc2=size=720x1560:rate=30 -t 4 \
    -c:v libx264 -preset ultrafast -bsf:v h264_mp4toannexb -f h264 "$sample" ||
    fail "ffmpeg did not make the mirror sample"
mirror_run=$work/magnetita-mirror
mirror_wrapper=$work/magnetita-mirror-run
{
    printf '#!/bin/sh\n'
    printf "BINDIR='%s'\nRUN='%s'\nNIRI='%s'\nHOST_DISPLAY='%s'\nAPP_ID='%s'\nSAMPLE='%s'\nSMOKE_DIR='%s'\n" \
        "$bindir" "$mirror_run" "$niri_binary" "${WAYLAND_DISPLAY:-}" "org.celestina.MagnetitaRust" "$sample" "$work"
    cat <<'WRAPPER'
# Runs `magnetita-rust --mirror` on the fake mirror and writes the titles of
# its windows, seen through the nest's niri, to $RUN.mirror.
if [ -z "${NIRI_SOCKET:-}" ] || [ -z "${WAYLAND_DISPLAY:-}" ] ||
    [ "$WAYLAND_DISPLAY" = "$HOST_DISPLAY" ]; then
    echo "smoke-magnetita-unsafe-display" >&2
    exit 1
fi
PATH="$BINDIR:$PATH"
MAGNETITA_FAKE=1
MAGNETITA_FAKE_MIRROR=$SAMPLE
export PATH MAGNETITA_FAKE MAGNETITA_FAKE_MIRROR SMOKE_DIR
magnetita-rust "$@" &
first=$!
sleep 5
"$NIRI" msg --json windows 2>/dev/null | APP_ID="$APP_ID" python3 -I -c '
import json, os, sys
for w in json.load(sys.stdin):
    if w.get("app_id") == os.environ["APP_ID"]:
        print("title=" + (w.get("title") or ""))
' > "$RUN.mirror" 2>/dev/null || true
status=0
wait "$first" || status=$?
printf 'first-status=%s\n' "$status" >> "$RUN.mirror"
exit "$status"
WRAPPER
} > "$mirror_wrapper"
chmod +x "$mirror_wrapper"
status=0
nest 60 "$here/dev-session.sh" --own-bus --monitor none --binary "$mirror_wrapper" \
    --once "$mirror_run" -- --mirror --exit-after 8 \
    > "$work/niri-mirror.log" 2>&1 || status=$?
[ "$status" -eq 0 ] || fail "the nested niri exited with $status (mirror run)"
[ -f "$mirror_run.status" ] || fail "magnetita-rust --mirror never ran inside the nest"
grep -q 'panicked' "$mirror_run.err" && fail "magnetita-rust --mirror panicked"
[ "$(grep -c '^title=' "$mirror_run.mirror")" = 1 ] ||
    fail "the mirror run showed $(grep -c '^title=' "$mirror_run.mirror") windows, not 1"
grep -q '^title=Espejo' "$mirror_run.mirror" ||
    fail "the mirror window's title does not start with Espejo: $(head -n 1 "$mirror_run.mirror")"
grep -q 'magnetita-rust: mirror: stream loaded' "$mirror_run.err" ||
    fail "the mirror never loaded the fake stream"
[ "$(cat "$mirror_run.status")" = 0 ] ||
    fail "magnetita-rust --mirror exited with $(cat "$mirror_run.status"), not 0 after --exit-after 8"
echo "smoke: magnetita: magnetita-rust --mirror opened one window titled Espejo, loaded the fake stream and exited 0"
