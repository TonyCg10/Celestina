#!/bin/sh
# Links the system CEF headers where cef-dll-sys looks (CEF_PATH, see .cargo/config.toml).
# Git cannot hold the absolute symlink, so builds run this first; it is idempotent.
set -eu
dir=$(CDPATH= cd -- "$(dirname -- "$0")/../engine/cef-sistema" && pwd)
ln -sfn /usr/include/cef/include "$dir/include"
