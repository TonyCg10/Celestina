#!/bin/sh
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
. "$suite_root/scripts/production-common.sh"
prefix=${HOME}/.local
if [ "${1:-}" = "--prefix" ]; then shift; prefix=${1:?--prefix requires a directory}; shift; fi
[ "$#" -eq 0 ] || { echo "usage: scripts/deploy-production.sh [--prefix DIR]" >&2; exit 2; }

app_id=org.celestina.Calcita
production_require_verified "$suite_root" calcita
production_install_xdg_application \
    "$suite_root/celestina/target/release/calcita" calcita "$app_id" \
    "$project_root/$app_id.desktop" \
    "$suite_root/celestina-style/icons/apps/$app_id.svg" "$prefix"
# The Rust build was installed beside the Qt one as `calcita-rust` (CAL-RUST-1);
# the switch retires that name.
rm -f "$prefix/bin/calcita-rust" "$prefix/share/applications/org.celestina.CalcitaRust.desktop"
command -v update-desktop-database >/dev/null 2>&1 &&
    update-desktop-database "$prefix/share/applications" 2>/dev/null || true
echo ">> verified Calcita deployed to $prefix without rebuilding"

