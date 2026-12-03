#!/bin/sh
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
suite_root=$(CDPATH= cd -- "$project_root/.." && pwd)
artifact_tool=$suite_root/scripts/production_artifact.py
binary=$project_root/target/release/celestina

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
# a missing or unknown tier is critical, so a run by hand verifies fully. The
# documents tier never runs this entry. CELESTINA_SMOKE_ONLY names the smoke
# phases below critical, which always runs the full smoke: the landing sets it
# to the phases its paths reach (the `smoke-paths` map), or to `none` when they
# reach no phase, which runs no smoke (scope `smoke=none`). Empty means the full
# smoke, except at small, which then runs no smoke.
tier=${CELESTINA_VERIFY_TIER:-critical}
case $tier in
    small|medium|large|critical) ;;
    *) tier=critical ;;
esac
smoke_only=${CELESTINA_SMOKE_ONLY:-}
[ "$tier" != critical ] || smoke_only=
if [ -n "$smoke_only" ]; then
    smoke=$smoke_only
elif [ "$tier" = small ]; then
    smoke=none
else
    smoke=full
fi
# What this verification ran, written only once everything passed:
# `tier=`, `lint=` (`ran`, or `stamp:<digest>`) and `smoke=` (full, none or
# the phase ids). A landing verifies again a current artifact whose scope does
# not cover its tier. The one-line `smoke-scope` of earlier verifications goes
# with it.
scope_file=$project_root/target/release/verify-scope
rm -f "$scope_file" "$project_root/target/release/smoke-scope"
# At small, a session that passed clippy and the tests on these same inputs
# (scripts/session-checks.py, in the dev profile) left a stamp named by their
# digest; with it, clippy, the tests and the two rebuilds after them are
# skipped. Every other tier runs them.
lint=ran
if [ "$tier" = small ] && stamp=$(python3 "$artifact_tool" stamp celestina); then
    lint=$stamp
    echo ">> lint: the session's check stamp matches these inputs ($lint); clippy and the tests skipped"
fi

# The artifact tool's own tests: any change they cover is critical.
if [ "$tier" = critical ]; then
    "$suite_root/scripts/test-production-artifacts.sh"
fi
bash "$suite_root/scripts/check-architecture-contract.sh"
(cd "$project_root" && cargo fmt --all --check)
if [ "$lint" = ran ]; then
    # Release profile here so clippy and tests share the release artifact
    # cache built above.
    (cd "$project_root" && cargo clippy --workspace --release --all-targets --locked -- -D warnings)
    (cd "$project_root" && cargo test --workspace --release --locked)
    # `cargo test --workspace` unifies features across the whole workspace, so
    # it rebuilds the shell's binary and the lock's with the feature set of
    # the whole workspace (the toolkit's `gl` feature on for the lock, every
    # crate feature any member asks for on the shell) and puts those builds at
    # their artifact paths. The artifacts are the ones the build step made:
    # put each back with its production invocation (cached, so this is a
    # relink at most) before anything below inspects the bytes. The shell is
    # restored with the exact command of build-production.sh, then the lock
    # pair.
    (cd "$project_root" && cargo build --release --locked --bin celestina)
    (cd "$project_root" && cargo build --release --locked -p celestina-lock -p celestina-lock-verify)
fi
# The closure of exactly that command against the checked-in allowlist (T-D1),
# by name, so a verification that skipped it would say so.
(cd "$project_root" && cargo test --release --locked -p celestina-lock -p celestina-lock-verify --test closure)
check_lock_artifacts "$project_root/target/release"
# The greeter is put back with its production command for the same reason as
# the lock pair, then checked.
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
printf 'tier=%s\nlint=%s\nsmoke=%s\n' "$tier" "$lint" "$smoke" > "$scope_file"

echo ">> Celestina verification steps completed; awaiting the runner seal"
