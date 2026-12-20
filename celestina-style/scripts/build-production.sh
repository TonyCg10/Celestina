#!/bin/sh
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
artifact_tool=$suite_root/scripts/production_artifact.py

if [ "$#" -eq 0 ]; then
    exec python3 "$artifact_tool" run-build celestina-style
fi
if [ "$#" -ne 1 ] || [ "$1" != "--production-runner-internal" ] || \
    [ "${CELESTINA_PRODUCTION_RUNNER_PHASE:-}" != "build" ]; then
    echo "build-production: internal mode is reserved for the production runner" >&2
    exit 2
fi

# celestina-style is data: nothing compiles. The build proves the files the
# Rust crates embed exist.
for required in tokens.toml fonts icons scripts/gen-tokens.py; do
    [ -e "$project_root/$required" ] || {
        echo "build-production: missing $required" >&2
        exit 1
    }
done

echo ">> style data present (nothing to build)"
