#!/bin/sh
set -eu

# Smoke phase `access` (CEL-I-071): a nested run on the nest's own session
# bus turns the access duty on. The shell must exit 0, not panic, and say it
# owns the portal backend's name or that it queued for it. No xdg-desktop-portal
# runs on the nest's bus, so no card may be shown.
#
# Run it through the driver: `scripts/smoke.sh --binary PATH --only access`.
# smoke-paths: celestina/src/access/ celestina/src/polkit/
SMOKE_PHASE=access
. "${SMOKE_SCRIPTS:-$(dirname -- "$0")/..}/smoke/common.sh"

xdg_access=$work/xdg-access
mkdir -p "$xdg_access/celestina"
printf '{"schema_version":1,"duties":%s}\n' "$(duties access)" > "$xdg_access/celestina/shell.json"
access=$work/access-run
cat > "$access" <<WRAPPER
#!/bin/sh
# Runs the shell with the access duty on, over the nest's own session bus.
# The provider logs an opened request at debug: the phase's last check reads it.
XDG_CONFIG_HOME='$xdg_access'
export XDG_CONFIG_HOME
exec env RUST_LOG=info,celestina::providers::access=debug "$bin" "\$@"
WRAPPER
chmod +x "$access"
run=$work/access
status=0
nest 60 "$here/dev-session.sh" --own-bus --monitor none --binary "$access" \
    --once "$run" -- --exit-after 5 \
    > "$work/niri.log" 2>&1 || status=$?
[ "$status" -eq 0 ] || fail "the nested niri exited with $status (access run)"
[ -f "$run.status" ] || fail "the shell never ran inside the nest (access run)"
shell_status=$(cat "$run.status")
[ "$shell_status" = 0 ] || fail "the shell exited with $shell_status (access run)"
if grep -q 'panicked' "$run.err"; then
    fail "the shell panicked with the access duty on"
fi
grep -q 'access: the duty is on' "$run.err" ||
    fail "the access duty did not start"
grep -Eq 'access: (the backend owns org.freedesktop.impl.portal.desktop.celestina-shell|queued for the backend name)' "$run.err" ||
    fail "the shell neither owned nor queued for the backend's name"
if grep -Eq 'access: a request is opened' "$run.err"; then
    fail "an access request was shown with nothing asking"
fi
echo "smoke: access on over the nest's bus: the backend's name is held and no card was shown"
