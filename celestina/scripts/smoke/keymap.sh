#!/bin/sh
set -eu

# Smoke phase `keymap`: one nested run covers the keymap dot (CEL-D-033). The
# nest's profile is the reference one plus a binding mode `tools` that a mouse
# button enters and another leaves, with niri's own indicator off, and a
# virtual pointer (`smoke/vptr.py`) drives it. With no mode there is no
# `celestina-keymap` surface and no frame; entering the mode creates one
# surface per nested output and reads one row; the pointer on the bottom right
# corner opens the card and moving it away closes it; leaving the mode destroys
# every surface. No frame is drawn at rest before the mode, with the card open,
# with the dot closed or after the mode. Without binding modes (a niri that is
# not the fork) the phase is skipped with a notice and exits 0.
#
# Run it through the driver: `scripts/smoke.sh --binary PATH --only keymap`.
# smoke-paths: celestina/src/keymap/
SMOKE_PHASE=keymap
. "${SMOKE_SCRIPTS:-$(dirname -- "$0")/..}/smoke/common.sh"

need_python3
modes=$work/keymap-modes.kdl
cat > "$modes" <<'KDL'
binding-mode-indicator {
    off
}
binding-mode "tools" {
    MouseBack hotkey-overlay-title=null { exit-binding-mode; }
    C hotkey-overlay-title="Smoke color" { spawn "true"; }
}
KDL
# A niri without binding modes refuses these words by themselves, whatever it
# makes of the rest of the profile.
if ! "$niri_binary" validate -c "$modes" >/dev/null 2>&1; then
    echo "smoke: keymap phase skipped: $niri_binary has no binding modes"
    exit 0
fi
# The profile: the way into the mode goes inside the reference profile's one
# `binds` block, since niri refuses a second one. Not `$run.kdl`, which
# `dev-session.sh --once` writes itself.
profile=$work/keymap-profile.kdl
awk '{ print }
    /^binds \{$/ { print "    MouseForward { enter-binding-mode \"tools\"; }" }' \
    "$here/dev-session.kdl" > "$profile"
cat "$modes" >> "$profile"
grep -q 'MouseForward' "$profile" || fail "dev-session.kdl has no binds block to add the way into the mode to"

# The shell reads the binds from its own configuration home (niri does not
# hand `-c` on to what it starts), so the same profile goes there.
keymap_home=$work/xdg-keymap
mkdir -p "$keymap_home/celestina" "$keymap_home/niri"
printf '{"schema_version":1,"duties":%s}\n' "$(duties)" > "$keymap_home/celestina/shell.json"
cp "$profile" "$keymap_home/niri/config.kdl"
# What the pointer's guard compares the nest against.
CEL_NEST_HOST_WAYLAND=${WAYLAND_DISPLAY:-}
CEL_NEST_HOST_NIRI=${NIRI_SOCKET:-}
CEL_NEST_HOST_BUS=$CELESTINA_HOST_BUS
CEL_NEST_HOST_RUNTIME=${XDG_RUNTIME_DIR:-}
export CEL_NEST_HOST_WAYLAND CEL_NEST_HOST_NIRI CEL_NEST_HOST_BUS CEL_NEST_HOST_RUNTIME
# The wrapper runs the shell, then walks the mode through its life, marking
# each step on the shell's own stderr. A `*-begin` and `*-end` pair brackets
# three seconds in which nothing is asked of the nest.
run=$work/keymap
cat > "$work/keymap-run" <<WRAPPER
#!/bin/sh
# Runs the shell, drives the nest's pointer and exits with the shell's status.
XDG_CONFIG_HOME='$keymap_home'
export XDG_CONFIG_HOME
RUST_LOG=info,celestina_wayland::runtime=debug "$bin" "\$@" &
shell=\$!
mark() { echo "smoke-keymap-\$1" >&2; }
rest() { mark "\$1-begin"; sleep 3; mark "\$1-end"; }
pointer() {
    EXT=\$size python3 -I '$here/smoke/vptr.py' "\$@" || echo "smoke-keymap-pointer-failed \$*" >&2
}
sleep 3
# The nest has one output; its logical size places the pointer.
'$niri_binary' msg --json outputs | python3 -I -c '
import json, sys
outputs = json.load(sys.stdin).values()
sizes = [o["logical"] for o in outputs if o.get("logical")]
print(len(sizes), sizes[0]["width"], sizes[0]["height"])' > '$run.outputs'
read -r count width height < '$run.outputs'
size=\${width}x\${height}
middle="\$((width / 2)) \$((height / 2))"
corner="\$((width - 24)) \$((height - 24))"
pointer move \$middle
sleep 1
rest before
mark enter
pointer click forward
sleep 1.5
mark corner
pointer move \$corner
sleep 1.5
rest open
mark away
pointer move \$middle
sleep 1.5
rest closed
mark exit
pointer click back
sleep 1.5
rest left
wait "\$shell"
WRAPPER
chmod +x "$work/keymap-run"
while [ "$(date +%S)" -gt 28 ] || [ "$(date +%S)" -lt 2 ]; do
    sleep 1
done
status=0
nest 90 CELESTINA_NEST_CONFIG="$profile" "$here/dev-session.sh" --own-bus --monitor none \
    --binary "$work/keymap-run" --once "$run" -- --exit-after 28 \
    > "$work/niri.log" 2>&1 || status=$?
[ "$status" -eq 0 ] || fail "the nested niri exited with $status (keymap run)"
[ -f "$run.status" ] || fail "the shell never ran inside the nest (keymap run)"
shell_status=$(cat "$run.status")
[ "$shell_status" = 0 ] || fail "the shell exited with $shell_status (keymap run)"
if grep -q 'panicked' "$run.err"; then
    fail "the shell panicked (keymap run)"
fi
if grep -q 'smoke-keymap-pointer-failed' "$run.err"; then
    fail "the nest's pointer did not move: $(grep 'vptr:\|smoke-keymap-pointer-failed' "$run.err")"
fi
grep -q 'smoke-keymap-left-end' "$run.err" ||
    fail "the shell ended before the walk through the mode did"
# between A B PATTERN: the lines holding PATTERN after the mark A and before
# the mark B; `end` as B reads to the end of the journal.
between() {
    awk -v from="smoke-keymap-$1" -v to="smoke-keymap-$2" -v pattern="$3" '
    $0 == from { on = 1; next }
    $0 == to { on = 0 }
    on && index($0, pattern) { n++ }
    END { print n + 0 }' "$run.err"
}
if awk '$0 == "smoke-keymap-enter" { exit } /keymap surface created/ { found = 1 } END { exit !found }' "$run.err"; then
    fail "a keymap surface existed with no binding mode"
fi
read -r outputs _ _ < "$run.outputs"
created=$(grep -c 'keymap surface created' "$run.err" || true)
[ "$(between enter corner 'keymap surface created')" -eq "$outputs" ] && [ "$created" -eq "$outputs" ] ||
    fail "entering the mode did not make one keymap surface per output ($created made, $outputs output(s))"
[ "$(between enter corner 'keymap menu loaded rows=1')" -ge 1 ] ||
    fail "the mode's one row was not read: $(grep 'keymap menu' "$run.err" || echo 'no menu line')"
[ "$(between enter corner 'keymap open')" -eq 0 ] ||
    fail "the card opened with the pointer away from the corner"
[ "$(between corner away 'keymap open')" -eq 1 ] ||
    fail "the pointer on the bottom right corner did not open the card"
[ "$(between corner away 'keymap closed')" -eq 0 ] ||
    fail "the card closed with the pointer still on the corner"
[ "$(between away exit 'keymap closed')" -eq 1 ] ||
    fail "moving the pointer away did not close the card"
[ "$(between enter exit 'keymap surface destroyed')" -eq 0 ] ||
    fail "a keymap surface was destroyed during the mode"
[ "$(between exit end 'keymap surface destroyed')" -eq "$created" ] ||
    fail "leaving the mode did not destroy every keymap surface"
for stretch in before open closed left; do
    frames=$(between "$stretch-begin" "$stretch-end" 'frame drawn')
    [ "$frames" -eq 0 ] ||
        rest_fail "$run.err" "frames were drawn at rest around the keymap (stretch $stretch: $frames)"
done
echo "smoke: keymap: $created surface(s) for the mode, one row, the corner opened and closed the card, none left after it, no frame at rest"
