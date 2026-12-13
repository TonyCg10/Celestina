#!/bin/sh
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
artifact_tool=$suite_root/scripts/production_artifact.py

if [ "$#" -eq 0 ]; then
    exec python3 "$artifact_tool" run-build celestina
fi
if [ "$#" -ne 1 ] || [ "$1" != "--production-runner-internal" ] || \
    [ "${CELESTINA_PRODUCTION_RUNNER_PHASE:-}" != "build" ]; then
    echo "build-production: internal mode is reserved for the production runner" >&2
    exit 2
fi

(cd "$project_root" && cargo build --release --locked --bin celestina)
# The session lock's two binaries are built in an invocation of their own
# (CEL-2-H, design §4.14): with the shell in the same command, feature
# unification would switch the toolkit's `gl` feature on for the one process
# that can end the lock. `cargo test --workspace` unifies the same way, which
# is why verify-production.sh runs the tests in a target of their own.
(cd "$project_root" && cargo build --release --locked -p celestina-lock -p celestina-lock-verify)
# The greeter (CEL-I-020) is built on its own too: it is a different process
# from the shell, and the lock pair's invocation above stays exactly the lock
# pair. Its rehearsal examples (a fake greetd, a fake logind) are not built here.
(cd "$project_root" && cargo build --release --locked -p celestina-greeter)

echo ">> Celestina release build steps completed (not installed)"
