#!/bin/sh
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
artifact_tool=$suite_root/scripts/production_artifact.py
binary=$project_root/target/release/celestina
test_target=$project_root/target/tests

# --- lock artifact checks (begin) ---------------------------------------------
# Assertions about the lock's two shipped binaries (CEL-2-H, design §4.13,
# §4.14, §9.3). Read-only: they inspect files, run nothing of the lock.
check_lock_artifacts() {
    lock_dir=$1
    lock=$lock_dir/celestina-lock
    verifier=$lock_dir/celestina-lock-verify
    for file in "$lock" "$verifier"; do
        [ -f "$file" ] && [ -x "$file" ] || {
            echo "verify-production: $file is missing or not executable" >&2
            return 1
        }
    done
    # The rehearsal twin is built only with `fake-verifier`. Its binary must
    # not be beside the lock, and none of its marks may be in the shipped one:
    # its name, its fixed fake verifier path and its auto-typing field.
    [ ! -e "$lock_dir/unlock_probe" ] || {
        echo "verify-production: unlock_probe is in the release directory" >&2
        return 1
    }
    for mark in unlock_probe /usr/bin/true auto_type_after; do
        if grep -aqF -- "$mark" "$lock"; then
            echo "verify-production: the shipped celestina-lock holds the probe mark '$mark'" >&2
            return 1
        fi
    done
    # The lock draws on the CPU and links no GPU, font-configuration or
    # toolkit library; the verifier links PAM and the C runtime and nothing
    # else.
    lock_libs=$(ldd "$lock") || return 1
    if printf '%s\n' "$lock_libs" | grep -Eiq 'libEGL|libGL|libGLES|libOpenGL|libvulkan|libfontconfig|libfreetype|libwayland|libX11|libxcb'; then
        echo "verify-production: celestina-lock links a library it must not:" >&2
        printf '%s\n' "$lock_libs" >&2
        return 1
    fi
    verifier_libs=$(ldd "$verifier") || return 1
    printf '%s\n' "$verifier_libs" | grep -q 'libpam\.so' || {
        echo "verify-production: celestina-lock-verify does not link libpam" >&2
        return 1
    }
    stray=$(printf '%s\n' "$verifier_libs" | awk '{print $1}' | \
        grep -Ev '^(linux-vdso\.so|libpam\.so|libc\.so|libm\.so|libgcc_s\.so|libaudit\.so|libcap-ng\.so|/lib64/ld-linux|/lib/ld-linux|ld-linux)' || true)
    [ -z "$stray" ] || {
        echo "verify-production: celestina-lock-verify links more than PAM and libc:" >&2
        printf '%s\n' "$stray" >&2
        return 1
    }
    echo ">> lock artifacts: no probe marks, no GPU or font libraries in celestina-lock, PAM only in celestina-lock-verify"
}
# --- lock artifact checks (end) -----------------------------------------------

# --- greeter artifact check (begin) -------------------------------------------
# The greeter's one shipped binary (CEL-I-020, design §7). Read-only: it
# inspects the file and runs nothing of it. The rehearsal's fake greetd and
# fake logind are examples, built for the rehearsal only, so they are not in
# the release directory beside it; none of their marks may be in the binary,
# and it links no PAM (greetd runs PAM, the greeter never does).
check_greeter_artifact() {
    greeter=$1/celestina-greeter
    [ -f "$greeter" ] && [ -x "$greeter" ] || {
        echo "verify-production: $greeter is missing or not executable" >&2
        return 1
    }
    for mark in fake_greetd fake_logind greeter-rehearsal; do
        if grep -aqF -- "$mark" "$greeter"; then
            echo "verify-production: the shipped celestina-greeter holds the rehearsal mark '$mark'" >&2
            return 1
        fi
    done
    greeter_libs=$(ldd "$greeter") || return 1
    if printf '%s\n' "$greeter_libs" | grep -q 'libpam'; then
        echo "verify-production: celestina-greeter links libpam" >&2
        return 1
    fi
    echo ">> greeter artifact: no rehearsal marks, no PAM"
}
# --- greeter artifact check (end) ---------------------------------------------

if [ "$#" -eq 0 ]; then
    exec python3 "$artifact_tool" run-verification celestina
fi
if [ "$#" -ne 1 ] || [ "$1" != "--production-runner-internal" ] || \
    [ "${CELESTINA_PRODUCTION_RUNNER_PHASE:-}" != "verify" ]; then
    echo "verify-production: internal mode is reserved for the production runner" >&2
    exit 2
fi

# The landing's tier (land-unit.py, CELESTINA_VERIFY_TIER) decides what runs;
# a missing or unknown tier is critical, so a run by hand without
# CELESTINA_SMOKE_ONLY verifies fully. The
# documents tier never runs this entry. CELESTINA_SMOKE_ONLY names the smoke
# phases: the landing sets it to the phases its paths reach (the `smoke-paths`
# map), with the blocking phases at critical, or to `none` when they reach no
# phase, which runs no smoke (scope `smoke=none`). Empty means the full smoke,
# except at small, which then runs no smoke; the follow-up verification sets
# critical and an empty list.
tier=${CELESTINA_VERIFY_TIER:-critical}
case $tier in
    small|medium|large|critical) ;;
    *) tier=critical ;;
esac
smoke_only=${CELESTINA_SMOKE_ONLY:-}
if [ -n "$smoke_only" ]; then
    smoke=$smoke_only
elif [ "$tier" = small ]; then
    smoke=none
else
    smoke=full
fi
# What this verification ran, written only once everything passed:
# `tier=`, `lint=` (`ran`, `narrowed`, `dependent` or `stamp:<digest>`) and `smoke=` (full, none or
# the phase ids). A landing verifies again a current artifact whose scope does
# not cover its tier. The one-line `smoke-scope` of earlier verifications goes
# with it.
scope_file=$project_root/target/release/verify-scope
rm -f "$scope_file" "$project_root/target/release/smoke-scope"
# At small, a session that passed clippy and the tests on these same inputs
# (scripts/session-checks.py, in the dev profile) left a stamp named by their
# digest; with it, clippy and the tests are skipped. Every other tier runs
# them.
lint=ran
if [ "$tier" = small ] && stamp=$(python3 "$artifact_tool" stamp celestina); then
    lint=$stamp
    echo ">> lint: the session's check stamp matches these inputs ($lint); clippy and the tests skipped"
fi

# The suite's guards and the artifact tool's tests run once per landing
# (land-unit.py pre_guards), not here.
# What the landing says about the unit: CELESTINA_VERIFY_DEPENDENT when it
# changed nothing of the shell's own (formatting and lint already passed on
# this code), and CELESTINA_CHANGED_PATHS, the changed paths that reach the
# shell, which narrow lint and tests to the crates they touch and the crates
# that depend on those. A run by hand sets neither and checks the workspace.
# Two crates join every narrowed selection, because their tests are source
# guards over crates they do not depend on: `celestina-wayland`
# (tests/lock_profile.rs reads every crate's sources) and
# `celestina-lock-verify` (tests/source_guards.rs includes the gates of
# celestina-wayland/tests/support).
dependent=${CELESTINA_VERIFY_DEPENDENT:-}
crates=$(python3 "$suite_root/scripts/affected-crates.py" "$project_root/Cargo.toml" \
    --always celestina-wayland --always celestina-lock-verify)
echo ">> crates: $crates"
if [ -z "$dependent" ]; then
    (cd "$project_root" && cargo fmt --all --check)
fi
if [ "$lint" = ran ] && [ -z "$dependent" ]; then
    # Clippy stays in release, the profile the artifact is built in.
    # shellcheck disable=SC2086
    (cd "$project_root" && cargo clippy $crates --release --all-targets --locked -- -D warnings)
fi
if [ "$lint" = ran ]; then
    # The tests build in the sessions' dev profile (scripts/worktree.sh) in a
    # target of their own (BLD-1-E): seconds instead of minutes, and the
    # session's check stamp proves the same. `cargo test --workspace` unifies
    # features across the workspace (`gl` on for the lock), and a narrowed
    # selection over its crates only; in its own target
    # it writes nothing at the artifacts' paths, so the binaries below are
    # still the build step's. The release bytes are proved by the build,
    # clippy, T-D1, the checks and the smoke.
    # The source guards read the whole-workspace command below by its text
    # (tests/lock_scripts.rs, tests/greeter_scripts.rs), so it stays literal.
    if [ "$crates" = --workspace ]; then
        (cd "$project_root" && CARGO_TARGET_DIR="$test_target" cargo \
            --config 'profile.dev.debug="line-tables-only"' \
            --config 'profile.dev.package."*".debug=false' \
            test --workspace --locked)
    else
        # shellcheck disable=SC2086
        (cd "$project_root" && CARGO_TARGET_DIR="$test_target" cargo \
            --config 'profile.dev.debug="line-tables-only"' \
            --config 'profile.dev.package."*".debug=false' \
            test $crates --locked)
    fi
fi
# The closure of exactly that command against the checked-in allowlist (T-D1),
# by name, so a verification that skipped it would say so.
(cd "$project_root" && cargo test --release --locked -p celestina-lock -p celestina-lock-verify --test closure)
check_lock_artifacts "$project_root/target/release"
# The greeter's production command again, a no-op on the cached build, so the
# check below reads the bytes that command makes.
(cd "$project_root" && cargo build --release --locked -p celestina-greeter)
check_greeter_artifact "$project_root/target/release"
# The media phase of the smoke drives the shell with a fake MPRIS player, an
# example next to the release binary; it is test support, not part of the
# artifact, built only when the smoke runs that phase.
case $smoke in
    full|media|media,*|*,media|*,media,*)
        (cd "$project_root" && cargo build --release --locked --example fake-mpris-player)
        ;;
esac
case $smoke in
    none) echo ">> smoke: none for the $tier tier" ;;
    full) "$project_root/scripts/smoke.sh" --binary "$binary" ;;
    *) "$project_root/scripts/smoke.sh" --binary "$binary" --only "$smoke" ;;
esac
# The record says how much of the lint this run made itself: the rest passed
# in the verification of the code it left out, which has not changed since.
if [ "$lint" = ran ] && [ -n "$dependent" ]; then
    lint=dependent
elif [ "$lint" = ran ] && [ "$crates" != --workspace ]; then
    lint=narrowed
fi
printf 'tier=%s\nlint=%s\nsmoke=%s\n' "$tier" "$lint" "$smoke" > "$scope_file"

echo ">> Celestina verification steps completed; awaiting the runner seal"
