#!/bin/sh
# Installs the code map as `code-map` for every repository: a symlink in
# ~/.local/bin to this canonical checkout's scripts/code_map.py.
#
#   scripts/install-code-map.sh            install or refresh the symlink
#   scripts/install-code-map.sh --remove   remove it
#
# It refuses to run from a session worktree, whose files go when it closes.
set -eu

suite_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
link=${XDG_BIN_HOME:-$HOME/.local/bin}/code-map

case ${1:-} in
    --remove)
        if [ -L "$link" ]; then
            rm -- "$link"
            echo "code-map: removed $link"
        fi
        exit 0
        ;;
    '') ;;
    *) echo "usage: scripts/install-code-map.sh [--remove]" >&2; exit 2 ;;
esac
if [ -e "$suite_root/.celestina-worktree" ]; then
    echo "code-map: run this from the canonical checkout, not a session worktree" >&2
    exit 1
fi
if [ -e "$link" ] && [ ! -L "$link" ]; then
    echo "code-map: $link exists and is not a symlink; leaving it" >&2
    exit 1
fi
mkdir -p -- "$(dirname -- "$link")"
ln -sfn -- "$suite_root/scripts/code_map.py" "$link"
echo "code-map: $link -> $suite_root/scripts/code_map.py"
