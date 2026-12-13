#!/bin/sh
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
artifact_tool=$suite_root/scripts/production_artifact.py

if [ "$#" -eq 0 ]; then
    exec python3 "$artifact_tool" run-verification cuprita
fi
if [ "$#" -ne 1 ] || [ "$1" != "--production-runner-internal" ] || \
    [ "${CELESTINA_PRODUCTION_RUNNER_PHASE:-}" != "verify" ]; then
    echo "verify-production: internal mode is reserved for the production runner" >&2
    exit 2
fi

"$suite_root/scripts/test-production-artifacts.sh"
bash "$suite_root/scripts/check-architecture-contract.sh"
(cd "$project_root" && cargo fmt --all --check)
# Release profile here so clippy and tests share the release artifact cache
# the build step filled.
(cd "$project_root" && cargo clippy --release --all-targets --locked -- -D warnings)
(cd "$project_root" && cargo test --release --locked)
# `cargo test` builds with the dev-dependencies' features (`celestina-app`'s
# `test-support`); the artifact is put back with its production command
# (cached, a relink at most) before the runner seals its bytes.
(cd "$project_root" && cargo build --release --locked --bin cuprita)
(cd "$suite_root/celestina-rs" && cargo fmt --all --check)
(cd "$suite_root/celestina-rs" && \
    cargo clippy --locked -p cuprita-core --all-targets -- -D warnings)
(cd "$suite_root/celestina-rs" && cargo test --locked -p cuprita-core)
# The window's own smoke is the `cuprita` phase of the shell's smoke
# (`celestina/scripts/smoke/cuprita.sh`): it needs the shell's artifact, so the
# shell's verification runs it, not this one.

echo ">> Cuprita verification steps completed; awaiting the runner seal"
