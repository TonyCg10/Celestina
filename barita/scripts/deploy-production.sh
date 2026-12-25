#!/bin/sh
# Installs the verified barita, its desktop entry and icon; never writes
# under /etc and starts nothing.
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
. "$suite_root/scripts/production-common.sh"
prefix=${HOME}/.local
if [ "${1:-}" = "--prefix" ]; then shift; prefix=${1:?--prefix requires a directory}; shift; fi
[ "$#" -eq 0 ] || { echo "usage: scripts/deploy-production.sh [--prefix DIR]" >&2; exit 2; }

app_id=org.celestina.Barita

production_require_verified "$suite_root" barita

production_install_xdg_application \
    "$suite_root/celestina/target/release/barita" barita "$app_id" \
    "$project_root/$app_id.desktop" \
    "$suite_root/celestina-style/icons/apps/$app_id.svg" "$prefix"

echo ">> verified Barita deployed to $prefix without rebuilding"
