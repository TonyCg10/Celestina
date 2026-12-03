#!/bin/sh
# Fixture tests of scripts/followup-verify.sh, the background full
# verification of main (docs/contracts/landing.md, "The follow-up
# verification"). Each test builds a fixture repository whose one project,
# `celestina`, has build and verify doubles over the real artifact runner, and
# runs the script synchronously with its own state directory and tree.
set -eu

suite_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
scratch=$(mktemp -d)
trap '[ -n "${KEEP_SCRATCH:-}" ] || rm -rf "$scratch"' EXIT HUP INT TERM
failures=0

REGISTRY='schema_version = 1

[suite]
id = "suite"
commit_prefix = "suite"
active_plans = "docs/plans/active"
allow_all_commit_paths = true

[[projects]]
id = "celestina"
commit_prefix = "celestina"
path = "celestina"
versioned = false
commit_roots = ["celestina/"]
include_workspace_manifests = false
deployable = true
build_script = "celestina/scripts/build-production.sh"
verify_script = "celestina/scripts/verify-production.sh"
deploy_script = "celestina/scripts/deploy-production.sh"
status_script = "celestina/scripts/status-production.sh"
complete_script = "celestina/scripts/complete-production.sh"
artifact_manifest = "celestina/target/production-artifact.toml"
artifact_paths = ["celestina/target/release/celestina"]
production_inputs = ["celestina/src"]
verification_inputs = ["celestina/tests"]
'

# The build and verify doubles: record the phase, the commit and the tier the
# runner passed, then exit with the next code of FIXTURE_<PHASE>_EXITS (one per
# call, 0 once the list is used up). `signal` kills the entry itself. With
# FIXTURE_HOLD=<phase>:<sha>, that phase of that commit says it started and
# waits until FIXTURE_RELEASE exists. Each call also records the runner's
# command line and whether the runner holds the follow-up lock open.
ENTRY='#!/bin/sh
set -eu
suite_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$suite_root"
phase=@PHASE@
if [ "$#" -eq 0 ]; then
    exec python3 scripts/production_artifact.py run-@COMMAND@ celestina
fi
head=$(git rev-parse HEAD)
printf "%s %s tier=%s smoke=%s\n" "$phase" "$head" "${CELESTINA_VERIFY_TIER-unset}" \
    "${CELESTINA_SMOKE_ONLY-unset}" >> "$FIXTURE_RECORDS/entries"
tr "\\0" " " < /proc/$PPID/cmdline >> "$FIXTURE_RECORDS/runner-cmdlines"
echo >> "$FIXTURE_RECORDS/runner-cmdlines"
for fd in /proc/$PPID/fd/*; do
    if [ "$(readlink "$fd")" = "$CELESTINA_FOLLOWUP_DIR/lock" ]; then
        echo "$phase $fd" >> "$FIXTURE_RECORDS/lock-leaks"
    fi
done
if [ "${FIXTURE_HOLD:-}" = "$phase:$head" ]; then
    : > "$FIXTURE_RECORDS/held"
    while [ ! -e "$FIXTURE_RELEASE" ]; do sleep 0.1; done
fi
counter=$FIXTURE_RECORDS/.$phase-calls
calls=$(($(cat "$counter" 2>/dev/null || echo 0) + 1))
printf "%s\n" "$calls" > "$counter"
case $phase in
    build) exits=${FIXTURE_BUILD_EXITS:-} ;;
    *) exits=${FIXTURE_VERIFY_EXITS:-} ;;
esac
code=$(printf "%s\n" $exits | sed -n "${calls}p")
case ${code:-0} in
    0) ;;
    signal) kill -TERM $$ ;;
    *) exit "$code" ;;
esac
if [ "$phase" = build ]; then
    mkdir -p celestina/target/release
    printf "%s\n" "$head" > celestina/target/release/celestina
fi
'

RECORDING='#!/bin/sh
printf "%s\n" @PHASE@ >> "$FIXTURE_RECORDS/entries"
'

fail() {
    printf 'FAIL %s: %s\n' "$current" "$*" >&2
    failures=$((failures + 1))
}

# A fixture repository with three commits on main; $sha1..$sha3 name them.
setup() {
    current=$1
    top=$scratch/$1
    repo=$top/CELESTINA
    records=$top/records
    state=$top/state
    tree=$top/tree
    mkdir -p "$repo/scripts" "$repo/docs" "$repo/celestina/scripts" "$repo/celestina/src" \
        "$repo/celestina/tests" "$records"
    for name in production_artifact.py project_registry.py repo_git.py cargo_closure.py \
        complete-production.py production-common.sh \
        followup-verify.sh; do
        cp "$suite_root/scripts/$name" "$repo/scripts/$name"
    done
    printf '%s' "$REGISTRY" > "$repo/docs/projects.toml"
    printf 'target/\n__pycache__/\n' > "$repo/.gitignore"
    printf 'fn main() {}\n' > "$repo/celestina/src/main.rs"
    printf 'case\n' > "$repo/celestina/tests/case.txt"
    for phase in build verify; do
        printf '%s' "$ENTRY" | sed "s/@PHASE@/$phase/; s/@COMMAND@/$(
            [ "$phase" = build ] && echo build || echo verification)/" \
            > "$repo/celestina/scripts/$phase-production.sh"
    done
    for phase in deploy status complete; do
        printf '%s' "$RECORDING" | sed "s/@PHASE@/$phase/" \
            > "$repo/celestina/scripts/$phase-production.sh"
    done
    chmod 0755 "$repo"/celestina/scripts/*.sh "$repo/scripts/followup-verify.sh"
    git -C "$repo" init --quiet --initial-branch=main
    git -C "$repo" config user.name 'Follow-up Fixture'
    git -C "$repo" config user.email fixture@example.invalid
    git -C "$repo" add --all
    git -C "$repo" commit --quiet -m 'Establish the fixture'
    sha1=$(git -C "$repo" rev-parse HEAD)
    for n in 2 3; do
        printf '// %s\n' "$n" >> "$repo/celestina/src/main.rs"
        git -C "$repo" commit --quiet -am "Change $n"
    done
    sha2=$(git -C "$repo" rev-parse HEAD~1)
    sha3=$(git -C "$repo" rev-parse HEAD)
    # The canonical checkout's warm build cache.
    mkdir -p "$repo/celestina/target/release"
    printf 'warm\n' > "$repo/celestina/target/warm"
    mkdir -p "$state" "$top/bin" "$top/run"
    printf '#!/bin/sh\n' > "$top/bin/fixture-niri"
    chmod 0755 "$top/bin/fixture-niri"
    python3 -c 'import socket, sys; socket.socket(socket.AF_UNIX).bind(sys.argv[1])' \
        "$top/run/wayland-fixture"
}

# Run the script as land-unit.py's launcher would, synchronously.
followup() {
    env GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
        CELESTINA_FOLLOWUP_DIR="$state" CELESTINA_FOLLOWUP_TREE="$tree" \
        CELESTINA_FOLLOWUP_WAIT_FOR="$top/landing-in-progress" CELESTINA_FOLLOWUP_POLL=1 \
        FIXTURE_RECORDS="$records" FIXTURE_RELEASE="$top/release" \
        CELESTINA_SMOKE_ONLY=osd CELESTINA_VERIFY_TIER=small \
        PATH="$top/bin:$PATH" CELESTINA_FOLLOWUP_NIRI=fixture-niri \
        XDG_RUNTIME_DIR="$top/run" WAYLAND_DISPLAY=wayland-fixture \
        "$@" timeout 120 sh "$repo/scripts/followup-verify.sh" >> "$top/output" 2>&1
}

request() {
    printf '%s\n' "$1" > "$state/requested"
}

result_field() {
    sed -n "s/^$2 = \"\(.*\)\"\$/\1/p" "$state/$1.result" 2>/dev/null || true
}

entries() {
    cat "$records/entries" 2>/dev/null || true
}

expect_status() {
    actual=$(result_field "$1" status)
    [ "$actual" = "$2" ] || fail "$1: status '$actual', expected '$2'; $(cat "$top/output")"
}

test_followup_verifies_the_requested_commit_at_the_critical_tier() {
    setup verifies
    request "$sha2"
    followup || fail "exit $?"
    expect_status "$sha2" ok
    [ "$(git -C "$tree" rev-parse HEAD)" = "$sha2" ] || fail "the tree is not on the requested commit"
    [ "$(entries)" = "build $sha2 tier=critical smoke=
verify $sha2 tier=critical smoke=" ] || fail "entries: $(entries)"
    [ "$(result_field "$sha2" log)" = "$state/$sha2.log" ] || fail "log: $(result_field "$sha2" log)"
    result_field "$sha2" finished | grep -Eq '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:]{8}Z$' \
        || fail "finished: $(result_field "$sha2" finished)"
    # The tree's cache starts as a copy of the canonical one when reflinks work.
    if [ -e "$tree/celestina/target/warm" ]; then
        :
    elif ! grep -q 'reflink copy of celestina/target failed: building cold' "$state/$sha2.log"; then
        fail "no warm copy and no cold-build line in the log"
    fi
    [ ! -e "$tree/.celestina-worktree" ] || fail "the tree carries a session marker"
    [ ! -e "$tree/celestina/target.partial" ] || fail "the partial copy stayed"
    [ ! -e "$records/lock-leaks" ] || fail "a child holds the lock open: $(cat "$records/lock-leaks")"
    # A landing's wrapper tells this runner apart by the tree in its command line.
    [ "$(grep -c "$tree/scripts/production_artifact.py run-" "$records/runner-cmdlines")" -eq 2 ] \
        || fail "runner command lines: $(cat "$records/runner-cmdlines")"
    [ "$(result_field "$sha2" reason)" = '' ] || fail "reason on ok: $(result_field "$sha2" reason)"
    # A second run with the result in place does nothing.
    followup || fail "second run exit $?"
    [ "$(entries | wc -l)" -eq 2 ] || fail "a second run verified again: $(entries)"
    # A later request moves the persistent tree with a checkout.
    request "$sha3"
    followup || fail "third run exit $?"
    expect_status "$sha3" ok
    [ "$(git -C "$tree" rev-parse HEAD)" = "$sha3" ] || fail "the tree did not move to $sha3"
}

test_followup_never_deploys() {
    setup never-deploys
    request "$sha1"
    before=$(git -C "$repo" rev-parse HEAD)
    followup || fail "exit $?"
    expect_status "$sha1" ok
    entries | grep -Eq '^(deploy|status|complete)$' && fail "an entry deployed: $(entries)"
    [ "$(git -C "$repo" rev-parse HEAD)" = "$before" ] || fail "the canonical checkout moved"
    [ ! -e "$repo/celestina/target/production-artifact.toml" ] \
        || fail "the canonical checkout's manifest was written"
    return 0
}

test_followup_retries_once_then_fails() {
    setup retries
    request "$sha1"
    followup FIXTURE_VERIFY_EXITS='3 3' || fail "exit $?"
    expect_status "$sha1" failed
    [ "$(result_field "$sha1" step)" = run-verification ] \
        || fail "step: $(result_field "$sha1" step)"
    [ "$(entries | grep -c '^verify ')" -eq 2 ] || fail "verify ran: $(entries)"
    grep -q 'failed with exit 3' "$state/$sha1.log" || fail "the log lacks the failure"
    [ "$(result_field "$sha1" reason)" = 'run-verification failed twice (last exit 3)' ] \
        || fail "reason: $(result_field "$sha1" reason)"
}

test_followup_retry_that_passes_is_ok() {
    setup retry-passes
    request "$sha1"
    followup FIXTURE_BUILD_EXITS='1 0' || fail "exit $?"
    expect_status "$sha1" ok
    [ "$(entries | grep -c '^build ')" -eq 2 ] || fail "build ran: $(entries)"
}

test_followup_lock_timeout_is_inconclusive() {
    setup lock-timeout
    request "$sha1"
    followup FIXTURE_VERIFY_EXITS=69 || fail "exit $?"
    expect_status "$sha1" inconclusive
    [ "$(result_field "$sha1" step)" = run-verification ] \
        || fail "step: $(result_field "$sha1" step)"
    [ "$(entries | grep -c '^verify ')" -eq 1 ] || fail "an inconclusive step ran again: $(entries)"
    [ "$(result_field "$sha1" reason)" = 'the nest lock stayed busy (exit 69)' ] \
        || fail "reason: $(result_field "$sha1" reason)"
    request "$sha2"
    followup FIXTURE_VERIFY_EXITS='0 70' || fail "exit $?"
    expect_status "$sha2" inconclusive
}

test_followup_missing_tool_and_signal_are_inconclusive() {
    setup missing-tool
    request "$sha1"
    followup FIXTURE_BUILD_EXITS=127 || fail "exit $?"
    expect_status "$sha1" inconclusive
    [ "$(result_field "$sha1" step)" = run-build ] || fail "step: $(result_field "$sha1" step)"
    [ "$(result_field "$sha1" reason)" = 'a tool is missing (exit 127)' ] \
        || fail "reason: $(result_field "$sha1" reason)"
    request "$sha2"
    followup FIXTURE_VERIFY_EXITS=signal || fail "exit $?"
    expect_status "$sha2" inconclusive
}

test_followup_missing_environment_is_inconclusive() {
    setup environment
    request "$sha1"
    followup CELESTINA_FOLLOWUP_NIRI=no-such-niri || fail "exit $?"
    expect_status "$sha1" inconclusive
    [ "$(result_field "$sha1" step)" = environment ] || fail "step: $(result_field "$sha1" step)"
    [ "$(result_field "$sha1" reason)" = 'no-such-niri is not on PATH, so the smoke would run no nest' ] \
        || fail "reason: $(result_field "$sha1" reason)"
    entries | grep -q '^verify ' && fail "verified without niri"
    request "$sha2"
    followup WAYLAND_DISPLAY= || fail "exit $?"
    expect_status "$sha2" inconclusive
    [ "$(result_field "$sha2" reason)" = 'WAYLAND_DISPLAY is empty' ] \
        || fail "reason: $(result_field "$sha2" reason)"
    request "$sha3"
    followup WAYLAND_DISPLAY=wayland-gone || fail "exit $?"
    expect_status "$sha3" inconclusive
    [ "$(result_field "$sha3" reason)" = "no Wayland socket at $top/run/wayland-gone" ] \
        || fail "reason: $(result_field "$sha3" reason)"
    return 0
}

test_followup_unwritable_result_stops_the_run() {
    setup unwritable
    request "$sha1"
    : > "$state/lock"
    : > "$state/$sha1.log"
    chmod 0555 "$state"
    followup && fail "a run that cannot write its result exited 0"
    chmod 0755 "$state"
    [ ! -e "$state/$sha1.result" ] || fail "a result was written"
    [ "$(entries | grep -c '^verify ')" -eq 1 ] || fail "the commit was verified again: $(entries)"
    grep -q "cannot write $state/$sha1.result" "$top/output" || fail "no line: $(cat "$top/output")"
}

test_followup_skips_a_request_superseded_during_its_build() {
    setup superseded
    request "$sha1"
    followup FIXTURE_HOLD="build:$sha1" &
    held=$!
    waited=0
    while [ ! -e "$records/held" ] && [ "$waited" -lt 600 ]; do
        sleep 0.1
        waited=$((waited + 1))
    done
    request "$sha3"
    : > "$top/release"
    wait "$held" || fail "the held run exited $?"
    [ ! -e "$state/$sha1.result" ] || fail "the superseded commit got a result"
    entries | grep -q "^verify $sha1" && fail "the superseded commit was verified"
    expect_status "$sha3" ok
}

test_followup_caps_its_target() {
    setup cap
    request "$sha1"
    followup CELESTINA_FOLLOWUP_TARGET_CAP_KIB=1 || fail "exit $?"
    expect_status "$sha1" ok
    [ ! -e "$tree/celestina/target" ] || fail "the target over the cap stayed"
    grep -q 'over the cap' "$top/output" || fail "no cap line: $(cat "$top/output")"
    request "$sha2"
    followup || fail "exit $?"
    [ -e "$tree/celestina/target/release/celestina" ] || fail "the target under the cap was removed"
}

test_followup_refuses_a_session_worktree() {
    setup session
    request "$sha1"
    : > "$repo/.celestina-worktree"
    followup && fail "ran from a session worktree"
    [ ! -e "$tree" ] || fail "a tree was added from a session worktree"
    return 0
}

test_followup_coalesces_requests() {
    setup coalesces
    request "$sha1"
    followup FIXTURE_HOLD="verify:$sha1" &
    held=$!
    waited=0
    while [ ! -e "$records/held" ] && [ "$waited" -lt 600 ]; do
        sleep 0.1
        waited=$((waited + 1))
    done
    [ -e "$records/held" ] || fail "the first run never reached its verification"
    # Two landings request while the first run holds the lock: each launch
    # leaves its request for the running one and exits at once.
    request "$sha2"
    followup || fail "a launch during a run exited $?"
    request "$sha3"
    followup || fail "a launch during a run exited $?"
    : > "$top/release"
    wait "$held" || fail "the held run exited $?"
    expect_status "$sha1" ok
    expect_status "$sha3" ok
    [ ! -e "$state/$sha2.result" ] || fail "the superseded request got a result"
    [ "$(entries | grep -c "^build $sha2")" -eq 0 ] || fail "the superseded commit was built"
    [ "$(entries | grep -c '^build ')" -eq 2 ] || fail "builds: $(entries)"
}

test_followup_waits_while_a_landing_runs() {
    setup waits
    request "$sha1"
    printf 'while [ ! -e "%s" ]; do sleep 0.1; done\n' "$top/landed" > "$top/landing-in-progress"
    sh "$top/landing-in-progress" &
    landing=$!
    followup &
    run=$!
    waited=0
    while ! grep -q '^build ' "$records/entries" 2>/dev/null && [ "$waited" -lt 600 ]; do
        sleep 0.1
        waited=$((waited + 1))
    done
    sleep 2
    entries | grep -q '^verify ' && fail "the verification ran during a landing"
    : > "$top/landed"
    wait "$landing" || true
    wait "$run" || fail "the run exited $?"
    expect_status "$sha1" ok
    grep -q 'waiting while a landing runs' "$top/output" || fail "no waiting line: $(cat "$top/output")"
}

for test in \
    test_followup_verifies_the_requested_commit_at_the_critical_tier \
    test_followup_never_deploys \
    test_followup_retries_once_then_fails \
    test_followup_retry_that_passes_is_ok \
    test_followup_lock_timeout_is_inconclusive \
    test_followup_missing_tool_and_signal_are_inconclusive \
    test_followup_missing_environment_is_inconclusive \
    test_followup_unwritable_result_stops_the_run \
    test_followup_skips_a_request_superseded_during_its_build \
    test_followup_caps_its_target \
    test_followup_refuses_a_session_worktree \
    test_followup_coalesces_requests \
    test_followup_waits_while_a_landing_runs; do
    failed_before=$failures
    "$test"
    if [ "$failures" -eq "$failed_before" ]; then
        printf 'ok %s\n' "$test"
    fi
done

if [ "$failures" -ne 0 ]; then
    printf 'test-followup-verify: %s failure(s)\n' "$failures" >&2
    exit 1
fi
printf 'test-followup-verify: all tests passed\n'
