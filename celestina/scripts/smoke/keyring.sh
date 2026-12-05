#!/bin/sh
set -eu

# Smoke phase `keyring` (CEL-I-047): a nested run on the nest's own session
# bus turns the keyring duty on. The shell must exit 0, not panic, and say it
# owns the prompter's name (no `gcr-prompter` runs on the nest's bus) or that
# it queued for it. No daemon asks anything there, so no prompt may be shown.
#
# Run it through the driver: `scripts/smoke.sh --binary PATH --only keyring`.
# smoke-paths: celestina/src/keyring/ celestina/src/polkit/
SMOKE_PHASE=keyring
. "${SMOKE_SCRIPTS:-$(dirname -- "$0")/..}/smoke/common.sh"

xdg_keyring=$work/xdg-keyring
mkdir -p "$xdg_keyring/celestina"
printf '{"schema_version":1,"duties":%s}\n' "$(duties keyring)" > "$xdg_keyring/celestina/shell.json"
keyring=$work/keyring-run
cat > "$keyring" <<WRAPPER
#!/bin/sh
# Runs the shell with the keyring duty on, over the nest's own session bus.
# The provider logs a shown prompt at debug: the phase's last check reads it.
XDG_CONFIG_HOME='$xdg_keyring'
export XDG_CONFIG_HOME
exec env RUST_LOG=info,celestina::providers::keyring=debug "$bin" "\$@"
WRAPPER
chmod +x "$keyring"
run=$work/keyring
status=0
nest 60 "$here/dev-session.sh" --own-bus --monitor none --binary "$keyring" \
    --once "$run" -- --exit-after 5 \
    > "$work/niri.log" 2>&1 || status=$?
[ "$status" -eq 0 ] || fail "the nested niri exited with $status (keyring run)"
[ -f "$run.status" ] || fail "the shell never ran inside the nest (keyring run)"
shell_status=$(cat "$run.status")
[ "$shell_status" = 0 ] || fail "the shell exited with $shell_status (keyring run)"
if grep -q 'panicked' "$run.err"; then
    fail "the shell panicked with the keyring duty on"
fi
grep -q 'keyring: the duty is on' "$run.err" ||
    fail "the keyring duty did not start"
grep -Eq 'keyring: (the prompter owns org.gnome.keyring.SystemPrompter|queued for the prompter name)' "$run.err" ||
    fail "the shell neither owned nor queued for the prompter's name"
if grep -Eq 'keyring: (a prompt is shown|prompt shown)' "$run.err"; then
    fail "a keyring prompt was shown with nothing asking"
fi
echo "smoke: keyring on over the nest's bus: the prompter's name is held and no prompt was shown"
