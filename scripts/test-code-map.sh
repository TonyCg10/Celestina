#!/bin/sh
# Runs the tests of the code map and of the code-header guard.
set -eu

suite_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
exec python3 "$suite_root/scripts/test-code-map.py"
