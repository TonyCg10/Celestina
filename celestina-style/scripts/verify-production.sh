#!/bin/sh
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
build_dir=$project_root/build
artifact_tool=$suite_root/scripts/production_artifact.py

if [ "$#" -eq 0 ]; then
    exec python3 "$artifact_tool" run-verification celestina-style
fi
if [ "$#" -ne 1 ] || [ "$1" != "--production-runner-internal" ] || \
    [ "${CELESTINA_PRODUCTION_RUNNER_PHASE:-}" != "verify" ]; then
    echo "verify-production: internal mode is reserved for the production runner" >&2
    exit 2
fi

# The generated token outputs must match tokens.toml before anything else runs.
python3 "$suite_root/celestina-style/scripts/gen-tokens.py" --check
python3 "$project_root/scripts/test-gen-tokens.py"
python3 "$project_root/scripts/test-contrast-contract.py"
# The suite's guards and the artifact tool's tests run once per landing
# (land-unit.py pre_guards), not here.
bash "$project_root/scripts/check-style-contract.sh"
cmake --build "$build_dir" --target all_qmllint
ctest --test-dir "$build_dir" --output-on-failure
"$project_root/scripts/smoke-production.sh"

echo ">> CelestinaStyle verification steps completed"
