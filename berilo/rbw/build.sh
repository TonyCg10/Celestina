#!/usr/bin/env bash
# The suite's rbw build for Berilo's vault (threat model D1): the audited
# rbw 1.15.0 commit, a refreshed lockfile and the patches (MAC required, KDF
# floor, item commands, own password), without the clipboard feature.
#
#   berilo/rbw/build.sh <out-dir>          build into <out-dir>/{rbw,rbw-agent}
#   sudo install -Dm755 <out-dir>/rbw <out-dir>/rbw-agent -t /usr/lib/berilo/
set -euo pipefail

TAG=1.15.0
COMMIT=e673049e1fe58a1d266ce64722ea467e2edb9c2a
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?usage: build.sh <out-dir>}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

git clone -q --depth 1 --branch "$TAG" https://github.com/doy/rbw.git "$work/rbw"
cd "$work/rbw"
test "$(git rev-parse HEAD)" = "$COMMIT" || { echo "tag $TAG is not $COMMIT" >&2; exit 1; }
for patch in "$here"/patches/*.patch; do
    git apply --check "$patch"
    git apply "$patch"
done
cp "$here/Cargo.lock" Cargo.lock
CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}" cargo test --locked --no-default-features
CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}" cargo build --release --locked --no-default-features --bins
mkdir -p "$out"
install -m755 target/release/rbw target/release/rbw-agent "$out/"
"$out/rbw" --version
