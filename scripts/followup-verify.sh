#!/bin/sh
# The full verification of main, the full smoke included, on the author's
# word (docs/contracts/landing.md, "The full verification of main"). No
# landing starts it.
#
# `scripts/land-unit.py --followup-start` writes the commit of main to
# `requested` in the state directory, then starts this script at low priority:
#
#     systemd-run --user --collect --nice=19 -p IOSchedulingClass=idle \
#         --unit=celestina-followup-<short sha> \
#         --setenv=CELESTINA_FOLLOWUP_DIR=<dir> --setenv=CELESTINA_FOLLOWUP_TREE=<tree> \
#         <canonical>/scripts/followup-verify.sh
#
# The state directory is $CELESTINA_FOLLOWUP_DIR, by default
# $XDG_STATE_HOME/celestina/followup (~/.local/state when XDG_STATE_HOME is
# unset). One run at a time holds its `lock`; a run that finds the lock taken
# exits 0 and leaves the request to the running one, which reads `requested`
# again when it ends, so a burst of landings verifies only the newest main.
# Only this shell holds the lock's descriptor: every command it starts runs
# with it closed, as celestina/scripts/nest-run.sh does for the nest lock, so
# a stray survivor of a smoke can never keep the lock for ever.
#
# The run works in a persistent detached worktree, $CELESTINA_FOLLOWUP_TREE,
# by default <parent of the canonical checkout>/<its name>.followup, added
# with `git worktree add --force --detach` (never scripts/worktree.sh, whose
# session marker the artifact runner refuses) and moved with `git checkout
# --detach --force` afterwards. When the tree has no celestina/target, it
# copies the canonical checkout's with `cp -a --reflink=always` to
# target.partial and renames it, and builds cold when that fails. After each
# run a target over the cap ($CELESTINA_FOLLOWUP_TARGET_CAP_KIB, 80 GiB) is
# removed whole, so the next run copies it again.
#
# It runs `production_artifact.py run-build celestina` by the tree's absolute
# path, so its command lines name the tree (`CELESTINA.followup`) and never
# read as a landing's `scripts/production_artifact.py run-verification`. Then
# it waits while a land-unit.py runs (pgrep -f, at most
# $CELESTINA_FOLLOWUP_WAIT_MAX seconds, 6 hours), drops a request a newer one
# replaced, checks the environment the smoke needs (niri on PATH, the socket
# of WAYLAND_DISPLAY), then runs `run-verification celestina` with
# CELESTINA_VERIFY_TIER=critical. It never deploys, never runs
# complete-production.sh, never activates and never writes the canonical
# checkout's files; it only registers the tree in its repository.
#
# A failing step runs once more; a second failure is `failed`. A missing
# environment, a missing tool (exit 127), the nest lock's timeout (69) or its
# lost holder (70), or a signal, the runner's or its entry's, is
# `inconclusive` and is not run again. The result goes to <sha>.result
# (`status`, `reason`, `log`, `step`, `finished`), the output to <sha>.log. A
# result that cannot be written stops the run with status 1. Fixtures
# (scripts/test-followup-verify.sh) set CELESTINA_FOLLOWUP_WAIT_FOR (the pgrep
# pattern, scripts/land-unit.py), CELESTINA_FOLLOWUP_POLL (seconds, 20) and
# CELESTINA_FOLLOWUP_NIRI (the compositor command, niri).
#
# Everything runs inside functions called from the last line, so the shell
# has read the whole file before it starts: a landing may rewrite this file
# in the canonical checkout while a run goes on.
set -u

fv_say() {
    printf 'followup-verify: %s\n' "$*" >&2
}

fv_note() {
    printf 'followup-verify: %s\n' "$*" >> "$fv_log"
}

# The requested commit when it has no result yet.
fv_next() {
    [ -s "$fv_dir/requested" ] || return 1
    fv_next_sha=$(sed -n '1p' "$fv_dir/requested")
    case $fv_next_sha in
        '' | *[!0-9a-f]*) return 1 ;;
    esac
    [ ! -e "$fv_dir/$fv_next_sha.result" ] || return 1
    printf '%s\n' "$fv_next_sha"
}

fv_toml() {
    printf '%s' "$1" | sed 's/[\\"]/\\&/g'
}

# fv_result STATUS STEP REASON: write <sha>.result whole, through a rename;
# non-zero when it could not be written.
fv_result() {
    fv_tmp=$fv_dir/.$fv_sha.result.tmp
    if ! {
        printf 'status = "%s"\n' "$1"
        printf 'reason = "%s"\n' "$(fv_toml "$3")"
        printf 'log = "%s"\n' "$(fv_toml "$fv_log")"
        printf 'step = "%s"\n' "$(fv_toml "$2")"
        printf 'finished = "%s"\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    } > "$fv_tmp" 2> /dev/null || ! mv -f "$fv_tmp" "$fv_dir/$fv_sha.result"; then
        rm -f "$fv_tmp" 2> /dev/null
        fv_say "cannot write $fv_dir/$fv_sha.result; stopping"
        return 1
    fi
    fv_say "main $fv_sha: $1${2:+ at $2}${3:+ ($3)} (log $fv_log)"
}

fv_interrupted() {
    if [ -n "${fv_sha:-}" ] && [ ! -e "$fv_dir/$fv_sha.result" ]; then
        fv_result inconclusive interrupted 'the run was interrupted'
    fi
    exit 130
}

fv_checkout() {
    if [ -e "$fv_tree/.git" ]; then
        git -C "$fv_tree" checkout --quiet --detach --force "$1" || return 1
    else
        if [ -e "$fv_tree" ]; then
            echo "followup-verify: $fv_tree exists and is not a worktree"
            return 1
        fi
        # --force adds the tree even when a removed copy is still registered.
        git -C "$fv_canonical" worktree add --quiet --force --detach "$fv_tree" "$1" || return 1
    fi
    fv_cache=$fv_project/target
    rm -rf "$fv_tree/$fv_cache.partial"
    if [ ! -e "$fv_tree/$fv_cache" ] && [ -d "$fv_canonical/$fv_cache" ]; then
        if cp -a --reflink=always "$fv_canonical/$fv_cache" "$fv_tree/$fv_cache.partial" \
            && mv "$fv_tree/$fv_cache.partial" "$fv_tree/$fv_cache"; then
            echo "followup-verify: copied $fv_cache from the canonical checkout"
        else
            rm -rf "$fv_tree/$fv_cache.partial"
            echo "followup-verify: the reflink copy of $fv_cache failed: building cold"
        fi
    fi
}

# 0 once no landing runs; 1 after the result for a wait past the bound.
fv_wait_landings() {
    if ! command -v pgrep > /dev/null 2>&1; then
        fv_note "pgrep is missing: not waiting for landings"
        return 0
    fi
    fv_waited=0
    while pgrep -f -- "$fv_wait_for" > /dev/null 2>&1; do
        if [ "$fv_waited" -eq 0 ]; then
            fv_say "waiting while a landing runs ($fv_wait_for)"
            fv_note "waiting while a landing runs ($fv_wait_for)"
        fi
        if [ "$fv_waited" -ge "$fv_wait_max" ]; then
            fv_result inconclusive wait "a landing ran for more than $fv_wait_max seconds"
            return 1
        fi
        sleep "$fv_poll"
        fv_waited=$((fv_waited + fv_poll))
    done
}

# The reason the smoke cannot run here, if any.
fv_environment() {
    if ! command -v "$fv_niri" > /dev/null 2>&1; then
        echo "$fv_niri is not on PATH, so the smoke would run no nest"
    elif [ -z "${WAYLAND_DISPLAY:-}" ]; then
        echo 'WAYLAND_DISPLAY is empty'
    else
        case $WAYLAND_DISPLAY in
            /*) fv_socket=$WAYLAND_DISPLAY ;;
            *) fv_socket=${XDG_RUNTIME_DIR:-}/$WAYLAND_DISPLAY ;;
        esac
        [ -S "$fv_socket" ] || echo "no Wayland socket at $fv_socket"
    fi
}

# fv_step run-build|run-verification: 0 when it passed, 1 once the result is written.
fv_step() {
    fv_attempt=1
    while :; do
        fv_note "$1 $fv_project (attempt $fv_attempt)"
        fv_mark=$(($(wc -l < "$fv_log") + 1))
        (
            cd "$fv_tree" || exit 1
            CELESTINA_VERIFY_TIER=critical CELESTINA_SMOKE_ONLY= \
                CELESTINA_VERIFY_DEPENDENT= CELESTINA_CHANGED_PATHS= CELESTINA_CRATES_NOTE= \
                exec python3 "$fv_tree/scripts/production_artifact.py" "$1" "$fv_project"
        ) >> "$fv_log" 2>&1
        fv_rc=$?
        [ "$fv_rc" -ne 0 ] || return 0
        # The runner exits 1 when an entry failed and names the entry's status.
        fv_entry=$(tail -n "+$fv_mark" "$fv_log" \
            | sed -n 's/.*registered [a-z_]* failed with exit \(-\{0,1\}[0-9][0-9]*\):.*/\1/p' \
            | tail -n 1)
        fv_code=${fv_entry:-$fv_rc}
        case $fv_rc:$fv_code in
            127:* | *:127) fv_why="a tool is missing (exit 127)" ;;
            *:69) fv_why="the nest lock stayed busy (exit 69)" ;;
            *:70) fv_why="the nest lock's holder vanished (exit 70)" ;;
            *:-*) fv_why="interrupted by a signal (exit $fv_code)" ;;
            *)
                fv_why=
                if [ "$fv_rc" -gt 128 ] || [ "$fv_code" -gt 128 ]; then
                    fv_why="interrupted by a signal (exit $fv_code)"
                fi
                ;;
        esac
        if [ -n "$fv_why" ]; then
            fv_result inconclusive "$1" "$fv_why"
            return 1
        fi
        if [ "$fv_attempt" -ge 2 ]; then
            fv_result failed "$1" "$1 failed twice (last exit $fv_code)"
            return 1
        fi
        fv_attempt=2
    done
}

# 0 with the result written, 2 when a newer request replaced this one,
# 1 when the result could not be written.
fv_verify() {
    fv_sha=$1
    fv_log=$fv_dir/$fv_sha.log
    : >> "$fv_log"
    fv_say "full verification of main $fv_sha in $fv_tree"
    if ! fv_checkout "$fv_sha" >> "$fv_log" 2>&1; then
        fv_result inconclusive worktree 'the follow-up tree could not be checked out'
        return
    fi
    if ! fv_step run-build; then
        [ -e "$fv_dir/$fv_sha.result" ]
        return
    fi
    if ! fv_wait_landings; then
        [ -e "$fv_dir/$fv_sha.result" ]
        return
    fi
    if [ "$(fv_next)" != "$fv_sha" ]; then
        fv_say "main $fv_sha: a newer request replaced it; not verifying it"
        fv_note "a newer request replaced it; not verified"
        return 2
    fi
    fv_why=$(fv_environment)
    if [ -n "$fv_why" ]; then
        fv_result inconclusive environment "$fv_why"
        return
    fi
    if ! fv_step run-verification; then
        [ -e "$fv_dir/$fv_sha.result" ]
        return
    fi
    fv_result ok '' ''
}

fv_cap() {
    fv_target=$fv_tree/$fv_project/target
    [ -d "$fv_target" ] || return 0
    fv_size=$(du -sk "$fv_target" 2> /dev/null | cut -f1)
    if [ -n "$fv_size" ] && [ "$fv_size" -gt "$fv_cap_kib" ]; then
        rm -rf "$fv_target"
        fv_say "removed $fv_target: $fv_size KiB, over the cap of $fv_cap_kib KiB"
    fi
}

fv_main() {
    fv_canonical=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd) || exit 1
    if [ -e "$fv_canonical/.celestina-worktree" ]; then
        fv_say "$fv_canonical is a session worktree; run the canonical checkout's scripts/followup-verify.sh"
        exit 1
    fi
    fv_dir=${CELESTINA_FOLLOWUP_DIR:-${XDG_STATE_HOME:-$HOME/.local/state}/celestina/followup}
    fv_tree=${CELESTINA_FOLLOWUP_TREE:-$(dirname -- "$fv_canonical")/$(basename -- "$fv_canonical").followup}
    fv_wait_for=${CELESTINA_FOLLOWUP_WAIT_FOR:-scripts/land-unit.py}
    fv_poll=${CELESTINA_FOLLOWUP_POLL:-20}
    fv_wait_max=${CELESTINA_FOLLOWUP_WAIT_MAX:-21600}
    fv_niri=${CELESTINA_FOLLOWUP_NIRI:-niri}
    fv_cap_kib=${CELESTINA_FOLLOWUP_TARGET_CAP_KIB:-83886080}
    fv_project=celestina
    fv_sha=
    mkdir -p "$fv_dir" || exit 1
    if ! command -v flock > /dev/null 2>&1; then
        fv_say "flock (util-linux) is required"
        exit 69
    fi
    # Appending never truncates the pid a running holder wrote.
    exec 9>> "$fv_dir/lock" || exit 1
    trap fv_interrupted HUP INT TERM
    while :; do
        flock -n 9 || exit 0
        # land-unit.py --followup probes the lock; the pid is for the author.
        printf '%s\n' "$$" > "$fv_dir/lock"
        while fv_sha=$(fv_next 9>&-); do
            fv_verify "$fv_sha" 9>&-
            fv_status=$?
            fv_cap 9>&-
            if [ "$fv_status" -eq 1 ]; then
                exit 1
            fi
            fv_sha=
        done
        flock -u 9
        # A request written after the last read, whose launch found the lock
        # still taken, is picked up here.
        fv_next > /dev/null 9>&- || exit 0
    done
}

fv_main "$@"; exit
