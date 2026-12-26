#!/bin/sh
# Builds the release malaquita window and the paru-sudo shim (production runner only).
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
artifact_tool=$suite_root/scripts/production_artifact.py

if [ "$#" -eq 0 ]; then
    exec python3 "$artifact_tool" run-build malaquita
fi
if [ "$#" -ne 1 ] || [ "$1" != "--production-runner-internal" ] || \
    [ "${CELESTINA_PRODUCTION_RUNNER_PHASE:-}" != "build" ]; then
    echo "build-production: internal mode is reserved for the production runner" >&2
    exit 2
fi

# The window builds on the shell's target, so the dependencies the shell
# already compiled are reused (BLD-1-C).
(cd "$project_root" && CARGO_TARGET_DIR="$suite_root/celestina/target" \
    cargo build --release --locked --bin malaquita)
# The shim paru runs as its --sudo lives in the celestina-rs workspace.
(cd "$suite_root/celestina-rs" && cargo build --release --locked \
    -p malaquita-proto --bin paru-sudo)

echo ">> Malaquita build step completed (not installed)"
