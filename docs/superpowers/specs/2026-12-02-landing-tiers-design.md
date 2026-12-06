# Landing tiers: a landing that costs what its change costs (DEV-4)

- **Date:** 2026-12-02
- **Status:** approach A chosen by the author on 2026-12-02; this design awaits approval
- **Checkpoint:** DEV-4 (suite)
- **Measurements:** the "Before" table below; raw data from a real landing

## Why

A two-line fix took seven minutes to land and a small weather change nine.
The author: these are exactly the cases the landing was meant to keep cheap,
and two or three minutes is still too much for a small change. On 2026-12-02
the author approved five tiers as an improvement on what exists, and chose
approach A below.

## Before (measured)

The landing of `CEL-I-020` on 2026-12-02, sampled once a second from outside
(`land-unit.py`'s child processes), warm cache, 8 cores:

| Stretch | Seconds |
|---|---|
| Whole landing | 1890 |
| Shell build (`build-production.sh`) | 7.5 |
| Shell `verify-production.sh` | 432 |
| of which `test-production-artifacts.sh` | 8.4 |
| of which fmt and release clippy | ~21 |
| of which `cargo test --workspace --release` (compile and run) | 121 |
| of which rebuilds after the tests and the lock closure test | ~15 |
| of which the `fake-mpris-player` example | 17.6 |
| of which the smoke, 15 phases in series | 262 |
| `celestina-rs` verification | 96 |
| The eight other apps, built and verified again | ~1430 |
| Final guards and deploy | ~20 |

Smoke phases, seconds: keymap 28.4, launcher 6.6, clipboard 30.6, overview
7.6, notify 4.4, bar 4.4, energy 6.6, osd 25.1, cutover 18.5, glance 35.8,
wallpaper 9.8, connectivity 29.7 (18.7 of it building the
`fake_system_bus` example), polkit 5.5, phone 20.8, media 26.2. The minute
waits are inside the phases; the driver leaves no gap between them.

Guards timed alone on `main`: `check-architecture-contract.sh` 3.7,
`check-language-contract.py` 1.5, `check-documentation-contract.sh` 2.3,
`version_tool.py check` 0.06, `production_artifact.py check` 0.1,
`git fetch` 0.2. Not measured: push, the commit hooks, the rebase.

The coordinator measured on 2026-12-02 (reflink copy, one file changed):
release binary 20 s, clippy 15 s, tests 54 s to compile and 66 s to run.

Two findings drive the design. The smoke and the tests are 89 % of the
shell's verification. And 24 of the 31.5 minutes went to eight apps whose
artifacts did not change: the unit added four lines to
`celestina-rs/Cargo.lock`, which `include_workspace_manifests` makes a
production input of every app, although every app builds with its own
`Cargo.lock`.

## Goals

- `land-unit.py` picks a tier from the diff and says which and why. The
  session may raise it, never lower it.
- Each tier runs only what its kind of change can break. Targets on a warm
  cache: documents ~30 s, small ~45–60 s, medium ~3 min, large ~4–5 min,
  critical as today.
- What a cheaper tier skipped still runs, in the background, on `main`; a
  failure is reported to the next landing and calls for a corrective unit.
- Positive and negative fixtures for every tier and every new rule.
- The verification standard and the landing contract describe the tiers.
- Before and after times in one table, measured the same way.

## Non-goals

- The release profile, and incremental compilation in production builds.
- Tiers for the other apps' own verifications: they keep their scripts. Only
  the documents tier, which runs no build at all, and the workspace-manifest
  fix reach them.
- Running the smoke in parallel with clippy and the tests (it measures rest
  frames; load makes it flaky).
- Removing the smoke's minute waits, and clippy limited to the touched
  crates (about 8 s): later units if wanted. Archived on 2026-12-05 with the
  shell split proposal as not important for now:
  `2026-12-05-celestina-build-speed-archive.md`.

## Anti-goals

- A critical change verified less than today.
- A partially verified artifact passing for a fully verified one.
- A tier the session can lower, or a tier that depends on the session's
  word rather than on the diff.

## Approaches

- **A (chosen):** the tool computes the tier; the shell's verify script runs
  the tier's steps; a stamp lets a small unit skip clippy and the tests the
  session already passed on the same inputs; each smoke phase declares its
  paths; a background full verification of `main` follows every landing
  that was not full; and the workspace manifests count for an app only in
  the part its build reads.
- **B:** as A without the background verification: the next full landing
  covers what a cheaper one skipped, as `smoke-scope` does today. Simpler,
  but a failure surfaces late and in the wrong unit.
- **C:** only the fixes that need no classifier (workspace manifests, the
  repeated `test-production-artifacts.sh`, the `fake_system_bus` build). Cuts
  the cascade, leaves the shell's seven minutes.

## Design

### 1. The tier (`scripts/landing.py`, `scripts/landing-tiers.toml`)

A new data file, `scripts/landing-tiers.toml`, holds the lists the tier
reads; the verification standard cites it instead of listing paths:

- `sensitive`: the sensitive paths of `docs/standards/verification.md`,
  moved here as patterns (a trailing `/` is a directory, `*` matches within
  one segment).
- `documents`: what counts as a document: `*.md`, `docs/evidence/**`,
  `**/*.numstat.tsv`, `docs/inventories/**`, images under `docs/`.
- `uncounted`: what the line count leaves out, as the light-unit rule does
  today: `*.md`, `Cargo.lock`, `scripts/*-baseline.tsv`.
- `zones`: how a path names its zone: `celestina/src/<x>` (a directory or
  `<x>.rs`), `celestina/crates/<c>`, `celestina-rs/crates/<c>`,
  `celestina-style/icons`, `celestina-style/tokens.toml`; any other path's
  zone is its first two segments. Test directories (`celestina/tests`,
  `celestina/examples`) add no zone.

`landing_tier(changed, numstat, kind, base_zones)` returns the tier and a
one-line reason, in this order:

| Tier | When |
|---|---|
| critical | any changed path is sensitive |
| documents | every changed path is a document and no registered project's production or verification input changed |
| small | kind `bug` or `maintenance`, at most 150 counted lines, one zone |
| large | kind `milestone` or `release`, and a zone that does not exist on the base or three zones or more |
| medium | everything else |

`land-unit.py --tier T` raises the tier; a lower one stops at `preflight`
with the computed tier and its reason. The tier is computed on the rebased
tip at `build_if_stale`, kept in the landing state (so `--continue` keeps
it), printed (`land-unit: tier small (bug, 12 lines, zone celestina/src/glance)`)
and written into the evidence's Landing section.

The light-unit rule of the standard stays as the session's process rule
(plans, subagents, review rounds); the tier is the landing's. A light unit
is usually small; the standard says the two are measured the same way.

### 2. What each tier runs

| Step | documents | small | medium | large | critical |
|---|---|---|---|---|---|
| pre-guards, hooks, guards | yes | yes | yes | yes | yes |
| `test-production-artifacts.sh` | no | no | no | no | yes |
| build | no | yes | yes | yes | yes |
| fmt, architecture guard, lock closure and lock artifact checks | no | yes | yes | yes | yes |
| clippy and tests | no | skipped with a matching stamp, else yes | yes | yes | yes |
| smoke | none | none | phases of the touched paths | those, `bar` and `overview` | full |
| deploy | no | yes | yes | yes | yes |
| background full verification | no | yes | yes | yes | no |

`land-unit.py` passes `CELESTINA_VERIFY_TIER` and, for medium and large,
`CELESTINA_SMOKE_ONLY` (the phases) to the shell's entries. Unknown or
missing tier in `verify-production.sh` means critical, so a hand run
verifies fully. The `fake-mpris-player` example is built only when `media`
runs; `connectivity` builds its `fake_system_bus` example before the
smoke instead of inside the phase when it runs (same cost, out of the phase
timing; noted, not a gain).

`test-production-artifacts.sh` runs only in the critical tier: any change
that could break what it tests (under `scripts/`, or `docs/projects.toml`)
is critical.

`--smoke` (DEV-2) keeps working as extra phases: for medium and large the
phases are the union of the map's and `--smoke`'s; critical always runs
the full smoke.

### 3. What the artifact records (`smoke-scope` becomes `verify-scope`)

`verify-production.sh` writes `celestina/target/release/verify-scope`, once
everything passed, as three lines:

```
tier=small
lint=stamp:<digest>        # or lint=ran
smoke=none                 # or smoke=full, or smoke=bar,osd
```

A current artifact is accepted by a landing only when what it recorded
covers what the landing's tier needs (lint `ran` or a stamp covers small;
medium needs `ran` and a superset of its phases; critical needs `ran` and
`full`); otherwise the verification runs again. A missing file counts as
`tier=critical lint=ran smoke=full`, as `smoke-scope` did. The old file is
read once for compatibility and removed.

### 4. The path→phase map (`celestina/scripts/smoke/<id>.sh`)

Each phase's head declares the paths it exercises:

```
# smoke-paths: celestina/src/bar/ celestina/src/pieces/
```

A guard (`scripts/check-smoke-paths.py`, run by
`check-architecture-contract.sh`) requires every zone under `celestina/src`
and `celestina/crates` to be claimed by a phase or listed under `shared` in
`landing-tiers.toml`. A touched path that is shared (the toolkit crates,
`app.rs`, `main.rs`, `lib.rs`, the domain crate, `Cargo.toml`, tokens,
fonts) turns a medium or large tier's smoke into the full smoke. The first
map is written from the phase headers and checked by the guard; the
reviewer reads it against each phase's header.

### 5. The stamp (`scripts/session-checks.py`)

A session runs its shell checks through
`python3 scripts/session-checks.py celestina` in its worktree: `cargo fmt
--all --check`, `cargo clippy --workspace --all-targets --locked -- -D
warnings`, `cargo test --workspace --locked`, the commands the shell's
`AGENTS.md` already names. It computes the digest of the shell's production
fingerprint, verification fingerprint and toolchain (the functions of
`production_artifact.py`) before and after; only when every command exited
0 and both digests are equal does it write an empty file
`$XDG_STATE_HOME/celestina/check-stamps/celestina/<digest>`.

At a small landing, `verify-production.sh` asks
`production_artifact.py stamp celestina` whether that file exists for the
tip's digest; if so it skips clippy, the tests and the rebuild after them,
and records `lint=stamp:<digest>`. A rebase over another shell landing
changes the digest, so the stamp misses and the steps run (~3.5 min
instead of ~1).

Limits stated in the standard: the session's checks run in the dev profile
and the landing's in release (code under `cfg(debug_assertions)`, overflow
checks); the stamp is a local file, trusted as the manifest is; the
background verification covers both. Stamps older than 14 days are deleted
by the same script.

### 6. The background full verification (`scripts/followup-verify.sh`)

After the push of a landing whose tier is small, medium or large,
`land-unit.py` requests a full verification of the new `main`:

- It writes the sealed commit to
  `$XDG_STATE_HOME/celestina/followup/requested` and starts
  `systemd-run --user --collect --nice=19 -p IOSchedulingClass=idle
  scripts/followup-verify.sh`. Without `systemd-run` it prints the command.
- `followup-verify.sh` holds a lock of its own; a run already going leaves
  the request for itself to pick up when it ends, so a burst of landings
  verifies only the newest `main`.
- It works in a persistent detached worktree,
  `<parent>/CELESTINA.followup/`, outside every session; on its first run it
  copies `celestina/target` with `cp -a --reflink=always` so the cache is
  warm. It runs `production_artifact.py run-build celestina` and
  `run-verification celestina` with the critical tier. It never deploys.
- Before its smoke it waits while a `land-unit.py` runs (the nest lock would
  delay that landing's smoke); the nest lock still serializes the rest.
- It writes `$XDG_STATE_HOME/celestina/followup/<sha>.result` (`ok` or
  `failed`, the log's path, the step that failed).
- `land-unit.py` reads the results at `preflight` and prints every failed
  one not yet acknowledged, naming the commit and the log: "main <sha> failed
  its full verification: open a corrective unit". It does not stop the
  landing. `land-unit.py --followup` prints the state;
  `--followup-ack SHA` acknowledges a failure once its corrective unit
  exists.

### 7. Workspace manifests (`scripts/production_artifact.py`)

For a project that has `include_workspace_manifests` and its own
`Cargo.lock` (every app today, the shell included), the shared workspace
manifests count only in the part its build reads:

- `celestina-rs/Cargo.lock`: nothing; the app's own lock decides.
- `celestina-rs/Cargo.toml`: `[workspace.package]`,
  `[workspace.dependencies]` and `[workspace.lints]`, which member crates
  inherit; not `members`, `exclude`, `[patch]` or `[profile]`, which only
  the root workspace reads.

This reuses the slice mechanism the registry and the ratchets already use
(`input_slice`, `inputs_changed`), so the fingerprint and the landing's
affected-project list agree. The `celestina-rs` project itself, which
lists both files as its own inputs, keeps them whole. Unreadable bytes
count whole, as today.

## Units and order

| Unit | Delivers | Needs |
|---|---|---|
| DEV-4-A | §7, its fixtures | — |
| DEV-4-B | §1, §2 without the map and the stamp (medium and large run the full smoke), §3, `--tier`, the standard and the contract | — |
| DEV-4-C | §4, the map, the guard, medium and large phase selection | B |
| DEV-4-D | §5 | B |
| DEV-4-E | §6, then the after measurements | B, C, D |

Each lands on its own, in that order, so a fault shows in the unit that
made it. The plan is born archived and sealed by hand, as DEV-2's was: the
active suite checkpoint is TRK-1.

## After (to measure)

Measured in a reflink copy of the repository whose `origin` is a local
bare clone and whose `HOME` is a throwaway directory (so the deploy writes
there), landing one fixture branch per tier: a document edit, a two-line
bug in `celestina/src/glance.rs`, a 200-line milestone in
`celestina/src/osd`, a new module, a change under `celestina/src/lock`.
Same sampling as "Before". The table goes in the evidence of DEV-4-E.

## Settled after the builder check (the session's calls)

A builder read this design against the code; these answers bind the plan.

1. **What the tier reads.** The paths and lines are the unit's own: the
   landed paths minus what the landing itself writes (the version source and
   its mirrors as changed by `bump_version`, `docs/version-history.tsv`, the
   plan, the evidence, the inventory). Documents add no zone and no line.
   The tier is computed at `preflight` on the branch's diff against `main`
   and again at `build_if_stale` on the rebased tip; the landing takes the
   highest of the two and `--tier`. A `--tier` below the `preflight` tier
   stops there; a rebase can only raise the tier, which needs no stop.
2. **The stamp and the version bump.** The stamp's digest reads the shell's
   version source and its lock mirror without the `celestina` package's
   version (the same slice idea as §7), so the bump of a `bug` keeps the
   stamp valid. Every other byte counts.
3. **A path no phase claims.** Any touched production input of the shell
   that no phase claims and that is not under a guarded zone (the
   `celestina-rs` crates, the style's icons and fonts, `celestina.desktop`,
   `Cargo.lock`) makes the smoke full. Fail-safe by default; the guard
   covers `celestina/src` and `celestina/crates`.
4. **The documents tier and the owner.** It skips `check_and_build` as the
   suite branch with no inputs does: `Check` says "documents tier: no
   production input changed", `Build` "none", and nothing is deployed.
5. **`--smoke` and the series rule.** `--smoke` adds phases at any tier
   below critical, including small (whose smoke then is those phases). The
   rule "the series' last unit runs the full smoke" is replaced by the
   background verification, which runs the full smoke after every landing
   that did not. The contract and the standard say so.
6. **What counts as a failed background run.** A failing step is run once
   more; only a second failure is `failed`. A missing tool, the nest lock's
   timeout (status 69) or an interrupted run is `inconclusive`, printed but
   not asking for a corrective unit.
7. **Landings the shell is not part of.** The tier is the landing's; only
   the shell's verify script reads it. Other affected projects run their
   own scripts as today, except under the documents tier, which runs none.
   The background verification is requested only when the shell was
   verified with less than the critical tier.
8. **A partial artifact outside the landing.** As today with `--smoke`: the
   manifest says `verified` and a hand-run `complete-production.sh` accepts
   it; only `land-unit.py` reads `verify-scope`, and every later landing
   that needs more verifies again. The standard states this limit.
9. **§7 wiring.** The production fingerprint and `inputs_changed` both gain
   the slice (today only verification inputs are sliced). A project "has its
   own lock" when the directory of its registered `cargo_manifests` holds a
   `Cargo.lock` that is one of its production inputs. Every app's
   fingerprint changes once, so DEV-4-A's own landing (critical: it changes
   `scripts/`) rebuilds and verifies every app one last time.
10. **`test-production-artifacts.sh`.** Any change under `scripts/` or to
    `docs/projects.toml` is critical, so the script runs only in the
    critical tier, inside the verify script as today; no `pre_guards`
    addition. §2's table reads "critical only".
11. **Pattern syntax.** `landing-tiers.toml` patterns are globs with `*`
    within a segment and `**` across segments, a trailing `/` meaning the
    directory and all below. Documents include `**/*.md`,
    `**/docs/evidence/**` and `**/docs/inventories/**`.

## Left to the builder

- Exact zone names of each path and the first `smoke-paths` lines, checked
  by the guard.
- The wording of the printed lines and the evidence lines.
- The internal layout of the state directory.
