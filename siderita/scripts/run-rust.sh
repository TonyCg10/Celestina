#!/bin/sh

set -eu

# run-rust.sh — build Siderita's Rust window (siderita/rust) in release and
# install it beside the Qt build into the user's XDG prefix (~/.local):
# bin/siderita-rust and its desktop entry. The Qt `siderita` stays installed
# until the switch, with the portal backend and FileManager1: this script
# never installs portal files. The entry reuses the Qt icon. The author runs
# this, a development session never does.

usage() {
    cat >&2 <<'USAGE'
usage: scripts/run-rust.sh [--uninstall] [--no-build] [--prefix DIR]

Builds siderita-rust in release and installs it into the XDG prefix
(default ~/.local): bin/siderita-rust, share/applications/.

options:
  --uninstall   remove what was installed and exit (no build)
  --no-build    install the binary already built (to test the installer)
  --prefix DIR  another prefix (default ~/.local)
USAGE
}

uninstall=0
build=1
prefix=${HOME}/.local

while [ "$#" -gt 0 ]; do
    case "$1" in
        -h|--help) usage; exit 0 ;;
        --uninstall) uninstall=1 ;;
        --no-build) build=0 ;;
        --prefix) shift; prefix=${1:?--prefix needs a directory} ;;
        *) echo "error: unknown option: $1" >&2; usage; exit 2 ;;
    esac
    shift
done

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
rust_dir=$(CDPATH= cd -- "$script_dir/../rust" && pwd)
# A fixed target directory, so the binary is found whatever a cargo config
# elsewhere says.
target_dir=$rust_dir/target

app_id=org.celestina.SideritaRust
bin_dir=$prefix/bin
apps_dir=$prefix/share/applications

if [ "$uninstall" -eq 1 ]; then
    rm -f "$bin_dir/siderita-rust" "$apps_dir/$app_id.desktop"
    update-desktop-database "$apps_dir" 2>/dev/null || true
    echo ">> removed from $prefix" >&2
    exit 0
fi

if [ "$build" -eq 1 ]; then
    cargo build --release --locked --manifest-path "$rust_dir/Cargo.toml" \
        --target-dir "$target_dir"
fi

binary=$target_dir/release/siderita-rust
if [ ! -x "$binary" ]; then
    echo "error: $binary is missing: build it first" >&2
    exit 1
fi

mkdir -p "$bin_dir" "$apps_dir"
install -m 0755 "$binary" "$bin_dir/siderita-rust"
install -m 0644 "$rust_dir/$app_id.desktop" "$apps_dir/$app_id.desktop"
update-desktop-database "$apps_dir" 2>/dev/null || true

echo ">> siderita-rust built and installed into $prefix" >&2
case ":$PATH:" in
    *":$bin_dir:"*) ;;
    *) echo "   note: $bin_dir is not on PATH" >&2 ;;
esac
echo "   open it from the launcher or with: siderita-rust PATH" >&2
