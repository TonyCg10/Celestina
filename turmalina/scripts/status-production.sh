#!/bin/sh
# Says whether the installed Turmalina binaries match the verified artifact.
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
. "$suite_root/scripts/production-common.sh"
prefix=${HOME}/.local
if [ "${1:-}" = "--prefix" ]; then shift; prefix=${1:?--prefix requires a directory}; shift; fi
[ "$#" -eq 0 ] || { echo "usage: scripts/status-production.sh [--prefix DIR]" >&2; exit 2; }
production_status "$suite_root" turmalina \
    --installed "celestina/target/release/turmalina=$prefix/bin/turmalina" \
    --installed "celestina-rs/target/release/turmalinad=$prefix/bin/turmalinad"
