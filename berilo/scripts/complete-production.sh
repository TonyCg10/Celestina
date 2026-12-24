#!/bin/sh
# Builds, verifies and deploys Berilo in one run.
set -eu
suite_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
exec python3 "$suite_root/scripts/complete-production.py" berilo
