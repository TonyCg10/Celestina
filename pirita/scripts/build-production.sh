#!/bin/sh
# Builds Pirita's production binary.
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
artifact_tool=$suite_root/scripts/production_artifact.py

if [ "$#" -eq 0 ]; then
    exec python3 "$artifact_tool" run-build pirita
fi
if [ "$#" -ne 1 ] || [ "$1" != "--production-runner-internal" ] || \
    [ "${CELESTINA_PRODUCTION_RUNNER_PHASE:-}" != "build" ]; then
    echo "build-production: internal mode is reserved for the production runner" >&2
    exit 2
fi

# Pirita builds on the shell's target, so the dependencies the shell already
# compiled are reused (BLD-1-C); the artifact lands in celestina/target/release.
shared_target=$suite_root/celestina/target
(cd "$project_root" && CARGO_TARGET_DIR="$shared_target" cargo build --release --locked --bin pirita)

echo ">> Pirita release build steps completed (not installed)"
