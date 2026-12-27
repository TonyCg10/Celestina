#!/bin/sh
# Installs the verified malaquita, its desktop entry, icon and the paru-sudo
# shim (libexec/malaquita/); never writes
# under /etc and starts nothing.
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
. "$suite_root/scripts/production-common.sh"
prefix=${HOME}/.local
if [ "${1:-}" = "--prefix" ]; then shift; prefix=${1:?--prefix requires a directory}; shift; fi
[ "$#" -eq 0 ] || { echo "usage: scripts/deploy-production.sh [--prefix DIR]" >&2; exit 2; }

app_id=org.celestina.Malaquita

production_require_verified "$suite_root" malaquita

# The entry that opens an AppImage file; installed first so the database
# refresh of the next call covers it.
production_install_file \
    "$project_root/$app_id.AppImage.desktop" \
    "$prefix/share/applications/$app_id.AppImage.desktop" 0644

production_install_xdg_application \
    "$suite_root/celestina/target/release/malaquita" malaquita "$app_id" \
    "$project_root/$app_id.desktop" \
    "$suite_root/celestina-style/icons/apps/$app_id.svg" "$prefix"

production_install_file \
    "$suite_root/celestina-rs/target/release/paru-sudo" \
    "$prefix/libexec/malaquita/paru-sudo" 0755

echo ">> verified Malaquita deployed to $prefix without rebuilding"
