#!/usr/bin/env bash

# Architectural guard for the whole suite. Keep it usable both from CI and from
# a checkout: it inspects tracked files plus non-ignored, not-yet-added files.
set -uo pipefail

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo_root=$(cd -- "$script_dir/.." && pwd)
readonly baseline_file="${ARCHITECTURE_BASELINE_FILE:-$script_dir/architecture-baseline.tsv}"
readonly architecture_scanner="$script_dir/architecture_scanners.py"

cd "$repo_root"

failures=0

fail() {
    printf 'architecture: ERROR: %s\n' "$*" >&2
    failures=1
}

# The registry is the only place that knows which projects exist; the guards
# below read it and never carry a hand-written list of applications.
readonly registry_file="${ARCHITECTURE_REGISTRY_FILE:-$repo_root/docs/projects.toml}"

is_generated_path() {
    case $1 in
        build/* | */build/* | target/* | */target/*) return 0 ;;
        *) return 1 ;;
    esac
}

is_guarded_source() {
    case $1 in
        *.rs) return 0 ;;
        *) return 1 ;;
    esac
}

check_baseline_history() {
    local compare_ref=${ARCHITECTURE_COMPARE_REF:-}
    [[ -n $compare_ref ]] || return

    if ! git rev-parse --verify --quiet "$compare_ref^{commit}" >/dev/null; then
        fail "cannot resolve ARCHITECTURE_COMPARE_REF=$compare_ref; history is missing to protect the baseline"
        return
    fi

    if ! git cat-file -e "$compare_ref:scripts/architecture-baseline.tsv" 2>/dev/null; then
        echo "architecture: initial baseline; no history at $compare_ref"
        return
    fi

    if ! python3 "$architecture_scanner" baseline-history \
        "$compare_ref" "$baseline_file" "$repo_root/docs/projects.toml" \
        --root "$repo_root"
    then
        fail "the architecture baseline may only decrease against $compare_ref"
    fi
}

check_modularity_debt() {
    if [[ ! -f $baseline_file ]]; then
        fail "missing baseline $baseline_file"
        return
    fi

    declare -A baseline=()
    declare -A baseline_entries=()
    local raw kind path maximum extra entry line_number=0

    while IFS= read -r raw || [[ -n $raw ]]; do
        ((line_number += 1))
        [[ -z $raw || $raw == \#* ]] && continue

        IFS=$'\t' read -r kind path maximum extra <<< "$raw"
        if [[ -z ${kind:-} || -z ${path:-} || -z ${maximum:-} || -n ${extra:-} ]]; then
            fail "scripts/architecture-baseline.tsv:$line_number: expected exactly three TSV columns"
            continue
        fi
        if [[ $kind != lines ]]; then
            fail "scripts/architecture-baseline.tsv:$line_number: unknown class '$kind'"
            continue
        fi
        if [[ ! $maximum =~ ^[1-9][0-9]*$ ]]; then
            fail "scripts/architecture-baseline.tsv:$line_number: '$maximum' is not a positive maximum"
            continue
        fi
        entry="$kind:$path"
        if [[ ${baseline_entries[$entry]+present} ]]; then
            fail "scripts/architecture-baseline.tsv:$line_number: duplicate entry for '$kind $path'"
            continue
        fi
        baseline_entries["$entry"]=1

        if is_generated_path "$path" || ! is_guarded_source "$path"; then
            fail "scripts/architecture-baseline.tsv:$line_number: '$path' is not in the guarded set"
            continue
        fi
        baseline["$path"]=$maximum
    done < "$baseline_file"

    local file
    local guarded_count=0
    while IFS= read -r -d '' file; do
        is_generated_path "$file" && continue
        is_guarded_source "$file" || continue
        [[ -f $file ]] || continue
        ((guarded_count += 1))

    done < <(git ls-files --cached --others --exclude-standard -z)

    if ((guarded_count == 0)); then
        fail "found no Rust sources to measure"
    fi

    local lines expected
    for path in "${!baseline[@]}"; do
        if [[ ! -f $path ]]; then
            fail "scripts/architecture-baseline.tsv: stale debt or missing file: '$path'"
            continue
        fi
        # awk counts the final logical line even when a file omits its trailing
        # newline; removing that newline must not evade the debt ratchet.
        lines=$(awk 'END { print NR }' "$path")
        expected=${baseline[$path]}
        if ((lines > expected)); then
            fail "$path: grew from $expected to $lines lines; inventoried debt may not grow"
        elif ((lines < expected)); then
            fail "$path: fell from $expected to $lines lines; lower the baseline to $lines to lock the improvement in"
        fi
    done
}

check_activation_contract() {
    # The activation contract (CONV-1-A): an application's bus name is claimed
    # only by celestina-core's shared hand-off; Siderita's FileManager1 and
    # portal names are the allowlisted exceptions, with reasons, in the script.
    local activation_roots=() identifier app_path
    while IFS=$'\t' read -r identifier app_path; do
        activation_roots+=("$identifier=$app_path")
    done < <(python3 scripts/architecture_scanners.py registry-rust-applications "$registry_file")
    if ! python3 scripts/activation_contract.py "${activation_roots[@]}"; then
        fail "the activation contract failed"
    fi
}

check_dependency_direction() {
    local hits metadata

    # The celestina-rs workspace is the UI-free domain boundary. Dependency
    # declarations for UI/compositor stacks belong in an app adapter instead.
    # cargo metadata resolves renamed and workspace-inherited dependencies, so
    # aliases cannot evade this boundary.
    if ! metadata=$(cargo metadata --manifest-path celestina-rs/Cargo.toml \
        --format-version 1 --no-deps --locked 2>/dev/null); then
        fail "cargo metadata could not validate the celestina-rs dependencies"
    elif ! hits=$(python3 "$architecture_scanner" dependency-metadata \
        <<< "$metadata"); then
        fail "the dependency scanner could not parse cargo metadata"
    elif [[ -n $hits ]]; then
        printf '%s\n' "$hits"
        fail "a celestina-rs crate declares a UI/compositor dependency"
    fi
}

check_production_inputs() {
    # A fingerprint hashes only what the registry declares, so an input the
    # registry forgets is a fix that never reaches the installed binary. The
    # rule and Cargo's view of each app's path packages live in
    # production_artifact.py; this guard only runs it over the registry.
    local output
    if ! output=$(python3 "$script_dir/production_artifact.py" \
        --registry "$registry_file" check-inputs --root "$repo_root" 2>&1); then
        printf '%s\n' "$output" >&2
        fail "a buildable project's production_inputs miss what its artifact is made from"
    fi
}

check_smoke_paths() {
    # The smoke's path to phase map (landing tiers design §4): every zone of
    # the shell is claimed by a phase or listed as shared, so a medium or
    # large landing never skips a phase a path reaches. A tree without the
    # shell's smoke driver has no map to check.
    local output
    [[ -f $repo_root/celestina/scripts/smoke.sh ]] || return 0
    if ! output=$(python3 "$script_dir/check-smoke-paths.py" --root "$repo_root" 2>&1); then
        printf '%s\n' "$output" >&2
        fail "the smoke's path to phase map leaves a zone unclaimed (scripts/check-smoke-paths.py)"
    fi
}

check_lock_alignment() {
    # Cuprita and the Rust build of Hematita build on the shell's Cargo target
    # (BLD-1-C): a dependency version only their lock holds is compiled twice.
    # A tree without the shell's lock has nothing to compare; the guard skips a
    # package whose lock does not exist.
    local output
    [[ -f $repo_root/celestina/Cargo.lock ]] || return 0
    if ! output=$(python3 "$script_dir/check-lock-alignment.py" --root "$repo_root" 2>&1); then
        printf '%s\n' "$output" >&2
        fail "a lockfile on the shell's target holds a version the shell's lockfile lacks (scripts/check-lock-alignment.py)"
    fi
}

check_crate_size() {
    # No Rust crate passes 20,000 lines unless the baseline lists it
    # (BLD-1-D, ADR 0017). A tree without the guard has nothing to check; a
    # missing baseline file means no crate is listed, so the guard still runs.
    local output
    [[ -f $script_dir/check-crate-size.py ]] || return 0
    if ! output=$(python3 "$script_dir/check-crate-size.py" --root "$repo_root" 2>&1); then
        printf '%s\n' "$output" >&2
        fail "the crate size guard failed (scripts/check-crate-size.py)"
    fi
    # The growth of a listed crate is printed, never refused.
    [[ -z $output ]] || printf '%s\n' "$output"
}

check_style_literals() {
    # UI crates take metrics and colours from the theme, not from literals
    # (COH-1). A tree without the guard or the registry has nothing to check.
    local output
    [[ -f $script_dir/check-style-literals.py && -f $repo_root/docs/projects.toml ]] || return 0
    if ! output=$(python3 "$script_dir/check-style-literals.py" --root "$repo_root" 2>&1); then
        printf '%s\n' "$output" >&2
        fail "a literal metric or colour in a UI crate (scripts/check-style-literals.py)"
    fi
}

check_baseline_history
check_modularity_debt
check_activation_contract
check_dependency_direction
check_production_inputs
check_smoke_paths
check_lock_alignment
check_crate_size
check_style_literals

if ((failures)); then
    exit 1
fi

echo "Architecture contract: OK"
