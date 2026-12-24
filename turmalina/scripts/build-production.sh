#!/bin/sh
# Builds the release turmalina window and turmalinad (production runner only).
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
rust_workspace=$suite_root/celestina-rs
artifact_tool=$suite_root/scripts/production_artifact.py

if [ "$#" -eq 0 ]; then
    exec python3 "$artifact_tool" run-build turmalina
fi
if [ "$#" -ne 1 ] || [ "$1" != "--production-runner-internal" ] || \
    [ "${CELESTINA_PRODUCTION_RUNNER_PHASE:-}" != "build" ]; then
    echo "build-production: internal mode is reserved for the production runner" >&2
    exit 2
fi

# The window builds on the shell's target, so the dependencies the shell
# already compiled are reused (BLD-1-C).
(cd "$project_root" && CARGO_TARGET_DIR="$suite_root/celestina/target" \
    cargo build --release --locked --bin turmalina)
(cd "$rust_workspace" && cargo build --release --locked -p turmalinad)

echo ">> Turmalina + turmalinad build steps completed (not installed; service untouched)"
