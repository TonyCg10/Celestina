#!/bin/sh
# Runs Berilo's production checks: format, clippy and tests.
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
artifact_tool=$suite_root/scripts/production_artifact.py
shared_target=$suite_root/celestina/target
test_target=$shared_target/tests

if [ "$#" -eq 0 ]; then
    exec python3 "$artifact_tool" run-verification berilo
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
"$project_root/scripts/cef-sistema.sh"
dependent=${CELESTINA_VERIFY_DEPENDENT:-}
if [ -z "$dependent" ]; then
(cd "$project_root" && cargo fmt --all --check)
    # Clippy stays in release, the profile the artifact is built in, on the
    # shell's target like the build (BLD-1-C).
    (cd "$project_root" && CARGO_TARGET_DIR="$shared_target" cargo clippy --release --workspace --all-targets --locked -- -D warnings)
fi
# The tests build in the dev profile in the shell's test target (BLD-1-E), with
# the dev-dependencies' features (`celestina-app`'s `test-support`); nothing
# they build lands at the artifact's path, which the runner seals as the
# build step left it. The profile is the sessions' (scripts/worktree.sh).
(cd "$project_root" && CARGO_TARGET_DIR="$test_target" cargo \
    --config 'profile.dev.debug="line-tables-only"' \
    --config 'profile.dev.package."*".debug=false' \
    test --workspace --locked)
if [ -z "$dependent" ]; then
    # The security harness: the threat model's tests that need CEF or a
    # local Vaultwarden.
    CARGO_TARGET_DIR="$test_target" "$project_root/scripts/security-harness.sh"
    (cd "$suite_root/celestina-rs" && cargo fmt --all --check)
    (cd "$suite_root/celestina-rs" && \
        cargo clippy --locked -p berilo-core --all-targets -- -D warnings)
    (cd "$suite_root/celestina-rs" && cargo test --locked -p berilo-core)
fi

echo ">> Berilo verification steps completed; awaiting the runner seal"
