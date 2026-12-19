#!/bin/sh
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
artifact_tool=$suite_root/scripts/production_artifact.py
binary=$project_root/target/release/calcita

if [ "$#" -eq 0 ]; then
    exec python3 "$artifact_tool" run-verification calcita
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
# passed formatting, lint and its crates' tests is the same, so only the tests
# run again, against the changed dependency.
dependent=${CELESTINA_VERIFY_DEPENDENT:-}
rust_dir=$project_root/rust
if [ -z "$dependent" ]; then
    (cd "$project_root" && cargo fmt --all --check)
    # Release profile here so clippy and tests share the release artifact cache
    # built above; CXX-Qt is expensive enough to compile once, let alone twice.
    (cd "$project_root" && cargo clippy --release --all-targets --locked -- -D warnings)
fi
(cd "$project_root" && cargo test --release --all-targets --locked)
# The Rust window (calcita/rust, its own lock and target) has no artifact here
# until the switch: its checks keep it green beside the Qt build.
if [ -z "$dependent" ]; then
    (cd "$rust_dir" && cargo fmt --all --check)
    (cd "$rust_dir" && cargo clippy --all-targets --locked -- -D warnings)
    (cd "$suite_root/celestina-rs" && cargo fmt --all --check)
    (cd "$suite_root/celestina-rs" && \
        cargo clippy --locked -p calcita-core -p calcita-render --all-targets -- -D warnings)
fi
(cd "$rust_dir" && cargo test --all-targets --locked)
(cd "$suite_root/celestina-rs" && cargo test --locked -p calcita-core -p calcita-render)
"$suite_root/scripts/qmllint-cxxqt.sh" "$project_root"
"$project_root/scripts/qml-tests.sh"
"$project_root/scripts/smoke.sh" --binary "$binary"

echo ">> Calcita verification steps completed; awaiting the runner seal"
