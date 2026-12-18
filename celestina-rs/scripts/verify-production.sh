#!/bin/sh
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
artifact_tool=$suite_root/scripts/production_artifact.py

if [ "$#" -eq 0 ]; then
    exec python3 "$artifact_tool" run-verification celestina-rs
fi
if [ "$#" -ne 1 ] || [ "$1" != "--production-runner-internal" ] || \
    [ "${CELESTINA_PRODUCTION_RUNNER_PHASE:-}" != "verify" ]; then
    echo "verify-production: internal mode is reserved for the production runner" >&2
    exit 2
fi

# The generated token outputs must match tokens.toml before anything else runs.
python3 "$suite_root/celestina-style/scripts/gen-tokens.py" --check
# The suite's guards and the artifact tool's tests run once per landing
# (land-unit.py pre_guards), not here.
(cd "$project_root" && cargo fmt --all --check)
# The landing names the changed paths that reach the workspace
# (CELESTINA_CHANGED_PATHS): lint and tests cover the crates they touch and
# the crates that depend on those. A run by hand checks the workspace.
crates=$(python3 "$suite_root/scripts/affected-crates.py" "$project_root/Cargo.toml")
echo ">> crates: $crates"
# shellcheck disable=SC2086
(cd "$project_root" && cargo clippy $crates --all-targets --locked -- -D warnings)
# shellcheck disable=SC2086
(cd "$project_root" && cargo test $crates --locked)

echo ">> Rust workspace verification steps completed"
