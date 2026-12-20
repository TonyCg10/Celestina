#!/bin/sh
# Builds, verifies and deploys Pirita in one run.
set -eu
suite_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
exec python3 "$suite_root/scripts/complete-production.py" pirita
