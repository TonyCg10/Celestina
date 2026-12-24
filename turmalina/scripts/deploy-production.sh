#!/bin/sh
# Installs the verified turmalina, turmalinad, desktop entry, icon and user
# unit, then enables and restarts the daemon; never writes under /etc.
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
. "$suite_root/scripts/production-common.sh"
prefix=${HOME}/.local
if [ "${1:-}" = "--prefix" ]; then shift; prefix=${1:?--prefix requires a directory}; shift; fi
[ "$#" -eq 0 ] || { echo "usage: scripts/deploy-production.sh [--prefix DIR]" >&2; exit 2; }

app_id=org.celestina.Turmalina
daemon_unit=turmalinad.service
default_prefix=${HOME}/.local
service_was_active=0
service_stopped=0

restore_running_service() {
    if [ "$service_was_active" -eq 1 ] && [ "$service_stopped" -eq 1 ]; then
        systemctl --user start "$daemon_unit" >/dev/null 2>&1 || true
    fi
}

production_require_verified "$suite_root" turmalina

if [ "$prefix" = "$default_prefix" ] && command -v systemctl >/dev/null 2>&1; then
    if systemctl --user is-active --quiet "$daemon_unit"; then
        service_was_active=1
        systemctl --user stop "$daemon_unit"
        service_stopped=1
        trap restore_running_service EXIT HUP INT TERM
    fi
fi

production_install_xdg_application \
    "$suite_root/celestina/target/release/turmalina" turmalina "$app_id" \
    "$project_root/$app_id.desktop" \
    "$suite_root/celestina-style/icons/apps/$app_id.svg" "$prefix"
production_install_file "$suite_root/celestina-rs/target/release/turmalinad" \
    "$prefix/bin/turmalinad" 0755

if [ "$prefix" = "$default_prefix" ]; then
    config_root=${XDG_CONFIG_HOME:-${HOME}/.config}
    service_destination=$config_root/systemd/user/$daemon_unit
else
    service_destination=$prefix/share/systemd/user/$daemon_unit
fi
production_install_template "$project_root/turmalinad.service" \
    "$service_destination" '^ExecStart=.*$' "ExecStart=$prefix/bin/turmalinad"

if [ "$prefix" = "$default_prefix" ] && command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload
    # Turmalina replaces Solaar: the daemon starts now and with every session.
    systemctl --user enable "$daemon_unit" >/dev/null
    systemctl --user restart "$daemon_unit"
    service_stopped=0
fi
trap - EXIT HUP INT TERM

echo ">> verified Turmalina + turmalinad deployed to $prefix without rebuilding"
rules=/etc/udev/rules.d/70-turmalina.rules
if [ ! -f "$rules" ]; then
    echo "   $rules is missing; install it with:"
    echo "   sudo install -m 0644 $project_root/udev/70-turmalina.rules $rules"
    echo "   sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw"
fi

