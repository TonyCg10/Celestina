#!/bin/sh
# Berilo's security harness (plan chunk 20, threat model): the CEF cases
# (sandbox, switches, bridge, filters, share) and the vault cases against a
# local Vaultwarden with the suite's rbw build. Local servers only; never
# the person's session, accounts or profiles.
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
"$project_root/scripts/cef-sistema.sh"
cd "$project_root"
cargo test --locked -p berilo-engine-harness --features cef-harness --test cef_harness
# The vault cases need the suite's rbw (berilo/rbw/build.sh, installed under
# /usr/lib/berilo) and vaultwarden; without them the run says so and fails.
rbw_dir=${BERILO_TEST_RBW_DIR:-/usr/lib/berilo}
if [ ! -x "$rbw_dir/rbw" ] || [ ! -x "$rbw_dir/rbw-agent" ]; then
    echo "security-harness: no rbw build in $rbw_dir (run berilo/rbw/build.sh)" >&2
    exit 1
fi
if ! command -v vaultwarden >/dev/null 2>&1; then
    echo "security-harness: vaultwarden is not installed" >&2
    exit 1
fi
BERILO_TEST_RBW_DIR=$rbw_dir cargo test --locked -p berilo-vault-harness --features vault-harness --test vault_harness
