#!/bin/sh
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
artifact_tool=$suite_root/scripts/production_artifact.py
shared_target=$suite_root/celestina/target
test_target=$shared_target/tests

if [ "$#" -eq 0 ]; then
    exec python3 "$artifact_tool" run-verification magnetita
fi
if [ "$#" -ne 1 ] || [ "$1" != "--production-runner-internal" ] || \
    [ "${CELESTINA_PRODUCTION_RUNNER_PHASE:-}" != "verify" ]; then
    echo "verify-production: internal mode is reserved for the production runner" >&2
    exit 2
fi

# The suite's guards and the artifact tool's tests run once per landing
# (land-unit.py pre_guards), not here.
# A landing whose unit changed nothing of this project's own (its folder, its
# crates, its tests and rules) sets CELESTINA_VERIFY_DEPENDENT: the code that
# passed formatting, lint and its crates' tests is the same, so only the
# window's tests run again, against the changed dependency.
dependent=${CELESTINA_VERIFY_DEPENDENT:-}
if [ -z "$dependent" ]; then
    (cd "$project_root" && cargo fmt --all --check)
    # Clippy in release, the profile the artifact is built in; the tests in the
    # dev profile in the shell's test target, so nothing they build lands at the
    # artifact's path (BLD-1-C, BLD-1-E).
    (cd "$project_root" && CARGO_TARGET_DIR="$shared_target" cargo clippy --release --all-targets --locked -- -D warnings)
fi
(cd "$project_root" && CARGO_TARGET_DIR="$test_target" cargo \
    --config 'profile.dev.debug="line-tables-only"' \
    --config 'profile.dev.package."*".debug=false' \
    test --locked)
if [ -z "$dependent" ]; then
    (cd "$suite_root/celestina-rs" && cargo fmt --all --check)
    (cd "$suite_root/celestina-rs" && cargo clippy --locked \
        -p celestina-core -p magnetita-core -p magnetita-net -p magnetitad \
        -p magnetita-proto -p magnetita-link -p magnetita-mobile -p magnetita-peer \
        --all-targets -- -D warnings)
    (cd "$suite_root/celestina-rs" && cargo test --locked \
        -p celestina-core -p magnetita-core -p magnetita-net -p magnetitad \
        -p magnetita-proto -p magnetita-link -p magnetita-mobile -p magnetita-peer)
fi
# The window's own smoke is the `magnetita` phase of the shell's smoke
# (`celestina/scripts/smoke/magnetita.sh`): it needs the shell's artifact.

echo ">> Magnetita + magnetitad verification steps completed; service untouched"
