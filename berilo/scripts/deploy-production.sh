#!/bin/sh
# Installs Berilo's verified binaries, desktop entry and icon to the test prefix.
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
. "$suite_root/scripts/production-common.sh"
prefix=${HOME}/.local
if [ "${1:-}" = "--prefix" ]; then shift; prefix=${1:?--prefix requires a directory}; shift; fi
[ "$#" -eq 0 ] || { echo "usage: scripts/deploy-production.sh [--prefix DIR]" >&2; exit 2; }

app_id=org.celestina.Berilo
production_require_verified "$suite_root" berilo
production_install_xdg_application \
    "$suite_root/celestina/target/release/berilo" berilo "$app_id" \
    "$project_root/$app_id.desktop" \
    "$suite_root/celestina-style/icons/apps/$app_id.svg" "$prefix"
install -Dm755 "$suite_root/celestina/target/release/berilo-pinentry" "$prefix/bin/berilo-pinentry"
command -v update-desktop-database >/dev/null 2>&1 &&
    update-desktop-database "$prefix/share/applications" 2>/dev/null || true
echo ">> verified Berilo deployed to $prefix without rebuilding"

