#!/usr/bin/env bash

set -uo pipefail

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
scanner="$script_dir/architecture_scanners.py"
fixtures="$script_dir/fixtures/architecture"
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

if ! mkdir -p "$fixture_tmp/qml" "$fixture_tmp/absolute"; then
    echo "architecture fixtures: ERROR: could not prepare the temporary fixture" >&2
    exit 1
fi

relative_shared=$(realpath --relative-to="$fixture_tmp/qml" \
    "$fixtures/style/SharedButton.qml")
relative_violations=$(realpath --relative-to="$fixture_tmp/qml" \
    "$fixtures/qml/StyleViolations.qml")
relative_surface=$(realpath --relative-to="$fixture_tmp/qml" \
    "$fixtures/style/SharedSurface.qml")
if ! ln -s "$relative_shared" "$fixture_tmp/qml/SharedButton.qml" \
    || ! ln -s "$relative_shared" "$fixture_tmp/qml/RenamedButton.qml" \
    || ! ln -s "$relative_violations" "$fixture_tmp/qml/StyleViolationsLink.qml" \
    || ! ln -s "$relative_surface" "$fixture_tmp/qml/RenamedSurface.qml" \
    || ! ln -s "$fixtures/style/SharedButton.qml" \
        "$fixture_tmp/absolute/SharedButton.qml"; then
    echo "architecture fixtures: ERROR: could not create the test symlinks" >&2
    exit 1
fi

output=''
if ! output=$(python3 "$scanner" qml-auto-bindings "$fixtures/qml/Clean.qml"); then
    fail "the auto-binding scanner failed on the clean fixture"
elif [[ -n $output ]]; then
    fail "the clean fixture produced a false positive: $output"
fi

if ! output=$(python3 "$scanner" qml-auto-bindings "$fixtures/qml/AutoBinding.qml"); then
    fail "the auto-binding scanner failed on the positive fixture"
elif [[ $output != *"x: x;"* ]]; then
    fail "x: x; was not detected"
fi

if ! output=$(python3 "$scanner" local-controls "$fixtures/qml/RawControl.qml"); then
    fail "the control scanner failed on the positive fixture"
elif [[ $output != *$'RawControl.qml\tButton'* ]]; then
    fail "the local Qt control was not detected"
fi

if ! output=$(python3 "$scanner" local-controls \
    "$fixtures/qml/InlineControls.qml"); then
    fail "the control scanner failed on inline/object-valued declarations"
elif [[ $(grep -c $'InlineControls.qml\tButton' <<< "$output") -ne 4 ]]; then
    fail "inline or object-valued declarations evaded the Qt control scanner"
fi

if ! output=$(python3 "$scanner" local-controls \
    "$fixture_tmp/qml/RenamedButton.qml"); then
    fail "the control scanner failed while following a symlink"
elif [[ $output != *$'RenamedButton.qml\tButton'* ]]; then
    fail "a Qt control behind a renamed symlink was not detected"
fi

if ! output=$(python3 "$scanner" local-controls \
    --style-root "$fixtures/style" "$fixture_tmp/qml/SharedButton.qml"); then
    fail "the control scanner rejected a canonical style symlink"
elif [[ -n $output ]]; then
    fail "a canonical shared control counted as a local reconstruction: $output"
fi

if ! output=$(python3 "$scanner" local-controls "$fixtures/qml/Clean.qml"); then
    fail "the control scanner failed on the clean fixture"
elif [[ -n $output ]]; then
    fail "a control inside a comment produced a false positive"
fi

if ! output=$(python3 "$scanner" qml-style-contract \
    "$fixtures/style/CelestinaTheme.qml" "$fixtures/qml/StyleClean.qml"); then
    fail "the visual scanner failed on the clean fixture"
elif [[ -n $output ]]; then
    fail "the clean visual fixture produced a false positive: $output"
fi

if ! output=$(python3 "$scanner" qml-style-contract \
    "$fixtures/style/CelestinaTheme.qml" \
    "$fixture_tmp/qml/StyleViolationsLink.qml"); then
    fail "the visual scanner failed while following a symlink"
elif [[ $output != *"named color"* || $output != *"direct numeric radius"* \
        || $output != *"local color transformation"* ]]; then
    fail "a symlink hid direct visual values"
fi

if ! output=$(python3 "$scanner" qml-style-contract \
    "$fixtures/style/CelestinaTheme.qml" "$fixtures/qml/StyleViolations.qml"); then
    fail "the visual scanner failed on the positive fixture"
elif [[ $output != *"named color"* || $output != *"direct numeric radius"* \
        || $output != *"local color transformation"* || $output != *'"blue"'* \
        || $output != *'"green"'* ]]; then
    fail "multiline/property color visual values were not detected"
fi

# The generated token data holds the primitive values by construction and is
# exempt like the theme, but only when it is named as the token data.
printf 'import QtQuick\nQtObject {\n    readonly property color night: "#050608"\n}\n' \
    > "$fixture_tmp/TokenData.qml"
if ! output=$(python3 "$scanner" qml-style-contract \
    "$fixtures/style/CelestinaTheme.qml" --token-data "$fixture_tmp/TokenData.qml" \
    "$fixture_tmp/TokenData.qml" "$fixtures/qml/StyleClean.qml"); then
    fail "the visual scanner failed with token data"
elif [[ -n $output ]]; then
    fail "the token data was not exempt: $output"
fi
if ! output=$(python3 "$scanner" qml-style-contract \
    "$fixtures/style/CelestinaTheme.qml" "$fixture_tmp/TokenData.qml"); then
    fail "the visual scanner failed on unnamed token data"
elif [[ $output != *"hexadecimal literal"* ]]; then
    fail "a token file not named as the token data escaped the visual scanner"
fi

if ! output=$(python3 "$scanner" style-copies \
    "$fixtures/style" "$fixtures/style-copy"); then
    fail "the style-copy comparison failed"
elif [[ $output != *"RenamedSurface.qml: structural copy"* ]]; then
    fail "a renamed style copy was not detected"
fi

if ! output=$(python3 "$scanner" style-copies \
    "$fixtures/style" "$fixture_tmp/qml/RenamedSurface.qml"); then
    fail "the style comparison failed while following a renamed symlink"
elif [[ $output != *"RenamedSurface.qml: structural copy"* ]]; then
    fail "a renamed symlink hid a structural style copy"
fi

if ! python3 "$scanner" shared-style-links \
    "$fixtures/style" "$fixture_tmp/qml/SharedButton.qml"; then
    fail "a relative symlink to the canonical component was rejected"
fi

if output=$(python3 "$scanner" shared-style-links \
    "$fixtures/style" "$fixture_tmp/qml/RenamedButton.qml" 2>&1); then
    fail "a renamed symlink evaded the target restriction"
elif [[ $output != *"sibling component"* ]]; then
    fail "the renamed symlink failed without a canonical-target diagnostic"
fi

if output=$(python3 "$scanner" shared-style-links \
    "$fixtures/style" "$fixture_tmp/absolute/SharedButton.qml" 2>&1); then
    fail "an absolute symlink evaded the relative-link policy"
elif [[ $output != *"must be relative"* ]]; then
    fail "the absolute symlink failed without a relative-link diagnostic"
fi

if ! python3 "$scanner" cmake-qml-registration \
    "$fixtures/cmake-valid/CMakeLists.txt" \
    "$fixtures/cmake-valid/qml" \
    celestina; then
    fail "the valid CMake registration was rejected"
fi

if output=$(python3 "$scanner" cmake-qml-registration \
    "$fixtures/cmake-invalid/CMakeLists.txt" \
    "$fixtures/cmake-invalid/qml" \
    celestina 2>&1); then
    fail "an unregistered QML file evaded CMake parity"
elif [[ $output != *"Unregistered.qml"* || $output != *"Missing.qml"* ]]; then
    fail "CMake parity did not report both sides of the mismatch"
fi

if python3 "$scanner" qml-auto-bindings "$fixtures/does-not-exist" \
    >/dev/null 2>&1; then
    fail "a missing input did not make the scanner fail"
fi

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

# Guard coverage: both guards derive their QML roots from docs/projects.toml,
# because a project omitted from a hand-written list "passes" without ever being
# inspected. This does not test a scanner; it tests that scanners receive every
# registered project.
repo_root=$(cd -- "$script_dir/.." && pwd)
architecture_guard="$script_dir/check-architecture-contract.sh"
style_guard="$repo_root/celestina-style/scripts/check-style-contract.sh"

for guard in "$architecture_guard" "$style_guard"; do
    [[ -f $guard ]] || fail "missing guard $guard"
done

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
assert not is_evidence("siderita/qml/docs/evidence/refactor.md", roots)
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
        'lines	app/src/Coordinator.qml	3' \
        > "$history_tmp/scripts/architecture-baseline.tsv"
    printf '%s\n' 'line one' 'line two' 'line three' \
        > "$history_tmp/app/src/Coordinator.qml"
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
            > "$history_tmp/app/src/Coordinator.qml"
        printf '%s\n' '# Temporary architecture debt.' \
            > "$history_tmp/scripts/architecture-baseline.tsv"
    }

    remove_history_debt
    mkdir -p "$history_tmp/app/src/docs/evidence"
    printf '%s\n' '# Fake nested evidence' '' \
        '- **Resolved architecture debt:** `app/src/Coordinator.qml`' \
        > "$history_tmp/app/src/docs/evidence/resolution.md"
    if check_history_fixture; then
        fail "nested fake evidence passed the real baseline-history command"
    fi

    reset_history_fixture
    remove_history_debt
    mkdir -p "$history_tmp/app/docs/evidence"
    printf '%s\n' '# Owner architecture resolution' '' \
        '- **Resolved architecture debt:** `app/src/Coordinator.qml`' \
        > "$history_tmp/app/docs/evidence/resolution.md"
    check_history_fixture \
        || fail "canonical owner evidence was rejected by baseline-history"

    reset_history_fixture
    remove_history_debt
    mkdir -p "$history_tmp/docs/evidence"
    printf '%s\n' '# Suite architecture resolution' '' \
        '- **Resolved architecture debt:** `app/src/Coordinator.qml`' \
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

# Neither guard may enumerate projects by hand: a hand-written list is exactly
# how a registered project gets skipped in silence. The style guard once did,
# and Hematita's QML went uninspected until the list was noticed.
while IFS= read -r registered_id; do
    for guard in "$architecture_guard" "$style_guard"; do
        if grep -qE "(for app in|--style-root|scanners?\.py [a-z-]+ |find ).*\b$registered_id\b" \
            "$guard"; then
            fail "$(basename -- "$guard"): hard-codes the registered project '$registered_id'"
        fi
    done
done < <(python3 "$scanner" registry-qml-projects "$repo_root/docs/projects.toml" \
    | cut -f2)

# Every QML root that exists on disk belongs to a registered project, so the
# registry, not the directory listing, is the complete input of both guards.
registered_qml_roots=$(python3 "$scanner" registry-qml-projects \
    "$repo_root/docs/projects.toml" | cut -f4)
for candidate in "$repo_root"/*/qml/; do
    [[ -d $candidate ]] || continue
    project=$(basename -- "$(dirname -- "$candidate")")
    if ! grep -qxF "$project/qml" <<< "$registered_qml_roots"; then
        fail "$project/qml exists but no registered project owns it, so no guard inspects it"
    fi
done

# The derived list must contain every registered project that owns QML, read
# independently from the registry rather than from the scanner's own answer.
if ! python3 - "$scanner" "$repo_root/docs/projects.toml" <<'PY'
import runpy
import sys
import tomllib

namespace = runpy.run_path(sys.argv[1], run_name="_architecture_registry_fixture")
with open(sys.argv[2], "rb") as handle:
    registry = tomllib.load(handle)

derive = namespace["registry_qml_projects"]
expected = {
    project["id"]
    for project in registry["projects"]
    if project["kind"].startswith("cxx-qt-")
    or project["kind"] in {"qt-shell", "qml-module"}
}
assert {row[1] for row in derive(registry)} == expected, "derived project set drifted"

# A registered application that does not declare its own QML root is an error,
# not a project the guard may quietly skip.
broken = tomllib.loads(
    """
schema_version = 1
[suite]
commit_prefix = "suite"
[[projects]]
id = "shell"
kind = "qt-shell"
path = "shell"
source_roots = ["shell/qml"]
[[projects]]
id = "style"
kind = "qml-module"
path = "style"
source_roots = ["style"]
[[projects]]
id = "sextita"
kind = "cxx-qt-application"
path = "sextita"
source_roots = ["sextita/src"]
"""
)
try:
    derive(broken)
except namespace["ScannerError"] as error:
    assert "sextita/qml" in str(error), error
else:
    raise AssertionError("a registered application without a QML root was accepted")
PY
then
    fail "the registry-derived QML project list was inconsistent"
fi

# A Rust application owns no QML root, so the QML list skips it; the activation
# contract reads it from its own list, which must hold exactly the registered
# projects of that kind (Cuprita's Rust window is one).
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
    fail "the Rust applications derived from the registry drifted: '$rust_applications' is not '$expected_rust_applications'"
if python3 "$scanner" registry-qml-projects "$repo_root/docs/projects.toml" | cut -f2 \
    | grep -qxF cuprita; then
    fail "a Rust application was listed as owning QML"
fi

# The list fails closed: an unknown kind and a repeated id are errors.
if ! python3 - "$scanner" <<'PY'
import runpy
import sys

namespace = runpy.run_path(sys.argv[1], run_name="_architecture_rust_fixture")
derive = namespace["registry_rust_applications"]
error_type = namespace["ScannerError"]


def project(identifier, kind):
    return {"id": identifier, "kind": kind, "path": identifier}


assert derive({"projects": [project("a", "rust-application"), project("b", "cxx-qt-application")]}) == [("a", "a")]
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

# End to end: a sixth registered application cannot be left uninspected. The
# guard must fail closed on it instead of printing OK.
registry_fixture="$fixture_tmp/projects.toml"
{
    cat "$repo_root/docs/projects.toml"
    printf '%s\n' \
        '' \
        '[[projects]]' \
        'id = "sextita"' \
        'name = "Sextita"' \
        'path = "sextita"' \
        'kind = "cxx-qt-application"' \
        'commit_prefix = "sextita"' \
        'source_roots = ["sextita/src", "sextita/qml"]' \
        'commit_roots = ["sextita/"]'
} > "$registry_fixture"

if output=$(ARCHITECTURE_REGISTRY_FILE="$registry_fixture" \
    bash "$architecture_guard" 2>&1); then
    fail "a registered application that does not exist on disk was not inspected"
elif [[ $output != *"sextita"* ]]; then
    fail "the guard failed without naming the unregistered-on-disk project"
fi

# A second registered shared style must stop the style guard, not replace the
# first one as the theme every consumer is checked against.
second_style_fixture="$fixture_tmp/projects-second-style.toml"
{
    cat "$repo_root/docs/projects.toml"
    printf '%s\n' \
        '' \
        '[[projects]]' \
        'id = "second-style"' \
        'name = "Second style"' \
        'path = "second-style"' \
        'kind = "qml-module"' \
        'commit_prefix = "second-style"' \
        'source_roots = ["second-style"]' \
        'commit_roots = ["second-style/"]'
} > "$second_style_fixture"

if output=$(ARCHITECTURE_REGISTRY_FILE="$second_style_fixture" \
    bash "$style_guard" 2>&1); then
    fail "the style guard accepted a second registered shared style"
elif [[ $output != *"more than one shared style"* ]]; then
    fail "the style guard failed on a second shared style without saying so"
fi

# The architecture guard reads the same rows and must refuse the registry
# itself; its own prefix tells its refusal apart from the style guard it runs.
if output=$(ARCHITECTURE_REGISTRY_FILE="$second_style_fixture" \
    bash "$architecture_guard" 2>&1); then
    fail "the architecture guard accepted a second registered shared style"
elif ! grep -q '^architecture: ERROR: .*registers more than one shared style' \
    <<< "$output"; then
    fail "the architecture guard failed on a second shared style without saying so"
fi

# The style guard reads the same registry and must fail closed on the same
# project instead of scanning the roots it already knew.
if output=$(ARCHITECTURE_REGISTRY_FILE="$registry_fixture" \
    bash "$style_guard" 2>&1); then
    fail "the style guard did not inspect a registered application"
elif [[ $output != *"sextita/qml"* ]]; then
    fail "the style guard failed without naming the registered QML root it lacks"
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
