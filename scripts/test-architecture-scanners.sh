#!/usr/bin/env bash

set -uo pipefail

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
scanner="$script_dir/architecture_scanners.py"
failures=0
fixture_tmp=''

fail() {
    printf 'architecture fixtures: ERROR: %s\n' "$*" >&2
    failures=1
}

if ! fixture_tmp=$(mktemp -d); then
    echo "architecture fixtures: ERROR: could not create the temporary directory" >&2
    exit 1
fi
trap 'rm -R -- "$fixture_tmp"' EXIT

if python3 "$scanner" dependency-metadata </dev/null >/dev/null 2>&1; then
    fail "empty metadata did not make the dependency scanner fail"
fi

metadata='{"packages":[{"name":"core","dependencies":[{"name":"qt6-types","rename":"ui"}]}]}'
if ! output=$(python3 "$scanner" dependency-metadata <<< "$metadata"); then
    fail "the scanner rejected valid metadata"
elif [[ $output != "core: qt6-types (alias ui)" ]]; then
    fail "a renamed UI dependency was not detected"
fi

metadata='{"packages":[{"name":"core","dependencies":[{"name":"gtk4"},{"name":"iced"},{"name":"slint"},{"name":"smithay-client-toolkit"}]}]}'
if ! output=$(python3 "$scanner" dependency-metadata <<< "$metadata"); then
    fail "the scanner rejected valid UI metadata"
elif [[ $output != *"gtk4"* || $output != *"iced"* || $output != *"slint"* \
        || $output != *"smithay-client-toolkit"* ]]; then
    fail "a UI/compositor family was not detected"
fi

# Guard coverage: the guard derives the Rust applications it scans from
# docs/projects.toml, because a project omitted from a hand-written list
# "passes" without ever being inspected.
repo_root=$(cd -- "$script_dir/.." && pwd)
architecture_guard="$script_dir/check-architecture-contract.sh"
[[ -f $architecture_guard ]] || fail "missing guard $architecture_guard"

if ! python3 - "$scanner" "$repo_root/docs/projects.toml" <<'PY'
import runpy
import sys
import tomllib

namespace = runpy.run_path(sys.argv[1], run_name="_architecture_evidence_fixture")
with open(sys.argv[2], "rb") as handle:
    registry = tomllib.load(handle)

root_for_prefix = namespace["canonical_evidence_root_for_prefix"]
roots_for_source = namespace["canonical_evidence_roots_for_source"]
is_evidence = namespace["is_canonical_evidence_path"]

assert root_for_prefix(registry, "suite") == "docs/evidence"
assert root_for_prefix(registry, "siderita") == "siderita/docs/evidence"
assert root_for_prefix(registry, "siderita-core") is None

roots = roots_for_source(
    registry, "celestina-rs/crates/siderita-core/src/lib.rs"
)
assert "docs/evidence" in roots
assert "siderita/docs/evidence" in roots
assert "celestina-rs/docs/evidence" in roots
assert is_evidence("siderita/docs/evidence/refactor.md", roots)
assert is_evidence("docs/evidence/refactor.md", roots)
assert not is_evidence(
    "celestina-rs/crates/siderita-core/docs/evidence/refactor.md", roots
)
assert not is_evidence("siderita/src/docs/evidence/refactor.md", roots)
PY
then
    fail "canonical architecture evidence ownership rules were inconsistent"
fi

# Exercise the real history command in an isolated Git repository. Helper-only
# assertions cannot prove that changed-path discovery and evidence reads are
# wired to the canonical roots.
history_tmp="$fixture_tmp/history"
if ! mkdir -p "$history_tmp/docs" "$history_tmp/scripts" "$history_tmp/app/src"; then
    fail "could not prepare the architecture history fixture"
else
    printf '%s\n' \
        'schema_version = 1' \
        '' \
        '[suite]' \
        'commit_prefix = "suite"' \
        '' \
        '[[projects]]' \
        'path = "app"' \
        'commit_prefix = "app"' \
        'commit_roots = ["app/"]' \
        > "$history_tmp/docs/projects.toml"
    printf '%s\n' '# Temporary architecture debt.' \
        'lines	app/src/Coordinator.rs	3' \
        > "$history_tmp/scripts/architecture-baseline.tsv"
    printf '%s\n' 'line one' 'line two' 'line three' \
        > "$history_tmp/app/src/Coordinator.rs"
    git -C "$history_tmp" init -q
    git -C "$history_tmp" config user.name Fixture
    git -C "$history_tmp" config user.email fixture@example.invalid
    git -C "$history_tmp" config core.hooksPath /dev/null
    git -C "$history_tmp" add .
    git -C "$history_tmp" commit -qm 'fixture: establish architecture debt'

    reset_history_fixture() {
        git -C "$history_tmp" reset --hard -q HEAD
        git -C "$history_tmp" clean -fdq
    }
    check_history_fixture() {
        python3 "$scanner" baseline-history HEAD \
            "$history_tmp/scripts/architecture-baseline.tsv" \
            "$history_tmp/docs/projects.toml" \
            --root "$history_tmp" >/dev/null 2>&1
    }
    remove_history_debt() {
        printf '%s\n' 'line one' 'line two' \
            > "$history_tmp/app/src/Coordinator.rs"
        printf '%s\n' '# Temporary architecture debt.' \
            > "$history_tmp/scripts/architecture-baseline.tsv"
    }

    remove_history_debt
    mkdir -p "$history_tmp/app/src/docs/evidence"
    printf '%s\n' '# Fake nested evidence' '' \
        '- **Resolved architecture debt:** `app/src/Coordinator.rs`' \
        > "$history_tmp/app/src/docs/evidence/resolution.md"
    if check_history_fixture; then
        fail "nested fake evidence passed the real baseline-history command"
    fi

    reset_history_fixture
    remove_history_debt
    mkdir -p "$history_tmp/app/docs/evidence"
    printf '%s\n' '# Owner architecture resolution' '' \
        '- **Resolved architecture debt:** `app/src/Coordinator.rs`' \
        > "$history_tmp/app/docs/evidence/resolution.md"
    check_history_fixture \
        || fail "canonical owner evidence was rejected by baseline-history"

    reset_history_fixture
    remove_history_debt
    mkdir -p "$history_tmp/docs/evidence"
    printf '%s\n' '# Suite architecture resolution' '' \
        '- **Resolved architecture debt:** `app/src/Coordinator.rs`' \
        > "$history_tmp/docs/evidence/resolution.md"
    check_history_fixture \
        || fail "canonical suite evidence was rejected by baseline-history"
fi

baseline_fixture="$fixture_tmp/architecture-baseline.tsv"
if ! awk -F '\t' \
    '$1 != "lines" || $2 != "celestina-rs/crates/magnetitad/src/main.rs"' \
    "$script_dir/architecture-baseline.tsv" > "$baseline_fixture"; then
    fail "could not prepare the missing-baseline-row fixture"
elif output=$(ARCHITECTURE_BASELINE_FILE="$baseline_fixture" \
    ARCHITECTURE_COMPARE_REF=HEAD bash "$architecture_guard" 2>&1); then
    fail "removing a lines baseline row did not make the architecture guard fail"
elif [[ $output != *"baseline row removed without a changed source and canonical resolution evidence: "* \
        || $output != *"celestina-rs/crates/magnetitad/src/main.rs"* ]]; then
    fail "the removed baseline row failed without the source-presence diagnostic"
fi
# The activation contract reads each Rust application from the registry, and
# the list must hold exactly the registered projects of that kind.
rust_applications=$(python3 "$scanner" registry-rust-applications \
    "$repo_root/docs/projects.toml" | cut -f1 | sort | paste -sd' ')
expected_rust_applications=$(python3 - "$repo_root/docs/projects.toml" <<'PY'
import sys
import tomllib

with open(sys.argv[1], "rb") as handle:
    registry = tomllib.load(handle)
print(" ".join(sorted(p["id"] for p in registry["projects"] if p["kind"] == "rust-application")))
PY
)
[[ -n $rust_applications && $rust_applications == "$expected_rust_applications" ]] ||

# The list fails closed: an unknown kind and a repeated id are errors.
if ! python3 - "$scanner" <<'PY'
import runpy
import sys

namespace = runpy.run_path(sys.argv[1], run_name="_architecture_rust_fixture")
derive = namespace["registry_rust_applications"]
error_type = namespace["ScannerError"]


def project(identifier, kind):
    return {"id": identifier, "kind": kind, "path": identifier}


assert derive({"projects": [project("a", "rust-application"), project("b", "data-package")]}) == [("a", "a")]
for bad, why in (
    ([project("a", "rust-appliction")], "a misspelled kind"),
    ([project("a", "go-application")], "an unknown kind"),
    ([project("a", "rust-application"), project("a", "rust-application")], "a repeated id"),
):
    try:
        derive({"projects": bad})
    except error_type:
        continue
    raise AssertionError(f"{why} was accepted")
PY
then
    fail "the Rust application list accepted an unknown kind or a repeated id"
fi

# The registry guard: a Cargo path package an app links but its production
# inputs omit must stop the architecture guard, naming the app and the crate
# (TOOL-3, FLU-21: Fluorita links siderita-ops).
missing_input_fixture="$fixture_tmp/projects-missing-input.toml"
if ! python3 - "$repo_root/docs/projects.toml" "$missing_input_fixture" <<'PY'
import sys

source, target = sys.argv[1:]
text = open(source, encoding="utf-8").read()
start = text.index('id = "fluorita"')
end = text.index("[[projects]]", start)
section = text[start:end]
edited = section.replace(', "celestina-rs/crates/siderita-ops"]', "]", 1)
if edited == section:
    raise SystemExit("the fluorita inputs no longer name siderita-ops")
open(target, "w", encoding="utf-8").write(text[:start] + edited + text[end:])
PY
then
    fail "could not prepare the missing-input registry fixture"
elif output=$(ARCHITECTURE_REGISTRY_FILE="$missing_input_fixture" \
    bash "$architecture_guard" 2>&1); then
    fail "the architecture guard accepted production inputs that omit a linked crate"
elif [[ $output != *"fluorita: production_inputs miss celestina-rs/crates/siderita-ops"* ]]; then
    fail "the architecture guard did not name the linked crate the inputs omit"
fi

if ((failures)); then
    exit 1
fi

echo "Architecture fixtures: OK"
