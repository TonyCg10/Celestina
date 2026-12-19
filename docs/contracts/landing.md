# Landing contract

A unit is prepared in a session worktree and reaches `main` through one
landing. The session writes the change, its tests, its documents, its evidence
record and its open ledger row. The landing, run from the canonical checkout on
top of the current `origin/main`, produces everything that depends on the
parent commit: the version transition, the one production run the artifact
contract needs, the exact inventory, the ledger closure and the single commit.
The reason is recorded in [ADR 0011](../decisions/0011-seal-at-landing.md).

The landing produces the artifacts that
[ADR 0004](../decisions/0004-monorepo-change-ledger.md) and the
[change policy](../governance/change-policy.md) define, and it decides whether
to build with the manifest identity of
[ADR 0003](../decisions/0003-reusable-production-artifacts.md) and
[the production artifact contract](production-artifacts.md). Version
transitions follow [the version contract](versioning.md). No guard, hook,
inventory format or version rule is different for a landed unit.

## Session worktrees

Every path below is derived from the canonical checkout `<parent>/<name>/`:

```text
<parent>/<name>/                                 canonical checkout, on main
<parent>/<name>.worktrees/<project>-<unit>/      one session worktree per unit
<parent>/<name>.worktrees/.cargo-target/         Cargo target directory shared by sessions, trimmed at 40 GiB
<parent>/<name>.worktrees/.landing/              landing worktree and its state file
```

The worktrees live outside the repository, so the documentation guard, which
walks the repository tree, never sees them and no ignore rule is needed.

Open and close a session worktree from the canonical checkout:

```sh
scripts/worktree.sh open siderita SID-U2-A
scripts/worktree.sh open siderita SID-U2-B --from unit/siderita/SID-U2-A
scripts/worktree.sh close siderita SID-U2-A
```

`PROJECT` is a registered project id or `suite`, and `UNIT` is the ledger's
unit id. Both must start with a letter or digit and contain only letters,
digits, `.`, `_` and `-`. The entry refuses an unregistered project and refuses
to run inside a session worktree. It exits 1 on a refusal and 2 on a usage
error, with one line on stderr.

`open` runs `git fetch origin main`, creates the branch `unit/<project>/<unit>`
from `origin/main`, adds the worktree at
`<parent>/<name>.worktrees/<project>-<unit>/` and prints its path. With
`--from BRANCH`, which only `open` takes, the branch starts from the local
branch `BRANCH` instead, for a unit stacked on another unit's branch (see
[Stacked branches](#stacked-branches)); it refuses when `BRANCH` does not
exist. It refuses when that directory or that branch already exists. It
writes two untracked files at the worktree's root:

- `.cargo/config.toml`, whose `[build]` table sets `target-dir` to
  `<parent>/<name>.worktrees/.cargo-target`, so `cargo test` and
  `cargo clippy` from every session reuse one set of compiled crates. Cargo
  locks that directory, but judges a crate fresh by file times, not content,
  so a worktree whose files are older than another worktree's build of the
  same crate reuses that build; `scripts/session-checks.py`, whose run stamps,
  builds in a target of its own for that reason. The file also sets
  the session dev profile: `[profile.dev] debug = "line-tables-only"` for the
  workspace members and `[profile.dev.package."*"] debug = false` for every
  dependency, which shrinks the debug build and its test binaries. A session
  that needs a target of its own sets `CARGO_TARGET_DIR` to
  `<worktree>/target/<name>`; no session creates a directory beside the
  worktrees. The CI workflows `celestina.yml` and `celestina-rs.yml` set
  `CARGO_PROFILE_DEV_DEBUG: line-tables-only`; the dependencies' `debug = false`
  has no single environment variable and is not mirrored there.
- `.celestina-worktree`, the session marker, which records `project`, `unit`
  and `canonical` (the canonical checkout's path).

Both paths are added to `info/exclude` in the common Git directory, so no
session stages them. `core.hooksPath` is repository configuration, so the
hooks run in every worktree.

`close` runs `git fetch origin main` and refuses while the worktree holds any
change other than the two files `open` wrote, or while `unit/<project>/<unit>`
has a commit that is not reachable from `origin/main` and `origin/main` tracks
no inventory `<root>/<plan-slug>/<unit>.numstat.tsv` in the owner's inventory
root: `docs/inventories` for `suite`, and `<path>/docs/inventories` for a
project, with `path` from `docs/projects.toml`. An inventory of the same unit
id anywhere else, such as another project's unit or a tracked fixture, does
not count. It also refuses while the branch has a commit, not on
`origin/main`, whose committer time is later than that of the commit that
added the inventory: the landing never saw it, and deleting the branch would
lose it. Otherwise it removes those two files, then the worktree's own `target/`
directory (a symbolic link there is unlinked, never followed), then the
worktree, and deletes the branch. A worktree opened with the older two-line
Cargo config closes the same way. `close` never deletes `.cargo-target`; after
the branch is gone it runs `scripts/build_trees.py trim-session-target` on it.
Under 40 GiB the trim does nothing. Above it, the trim takes Cargo's lock on
the `debug` and `release` profiles without waiting, and when either is held by
a running build it skips the whole trim and prints `session target is in use;
not trimmed`. Otherwise it removes `debug/incremental`, `debug/examples`, the
regular files directly in `debug` (except `.cargo-lock`) and the workspace
members' entries in `debug/deps`, `debug/build` and `debug/.fingerprint`; the
members are the crates named under `debug/incremental`. If the target is still
over the cap, it removes `debug` and `release` whole, except a profile's
`.cargo-lock`, which a waiting Cargo holds open. A target that is missing,
is not a directory or is a symbolic link is left alone. A failed trim prints
`worktree: warning: the session Cargo target was not trimmed` on stderr and
`close` still exits 0. Both entries give up on a fetch that takes longer than
`CELESTINA_NETWORK_TIMEOUT` seconds (300 by default) instead of hanging. The landing publishes one new sealed commit, so the session's own
commits never reach `origin/main`; after a landing, the unit's inventory on
`origin/main` is what lets `close` accept the branch.

While `.celestina-worktree` is a file at the repository root,
`scripts/production_artifact.py` refuses `run-build`, `run-verification` and
`status`, which the no-argument build, verify and status entries delegate to,
with exit 1 and:

```text
production-artifact: this is a session worktree; production runs happen at landing (scripts/land-unit.py)
```

`check` only reads, so it keeps working there; its callers are
`production-common.sh`'s deploy helper and `land-unit.py`. `land-unit.py`
refuses to run in a session worktree as well.

A session does, in its worktree: the whole unit (code, tests and documents);
the dated evidence record under the owner's `docs/evidence/`; the ledger row
with its intent; and the fast checks (`cargo test`, `cargo clippy`, the guard
chain). It commits there as often as it likes;
those commits are temporary and never published. A session does not build
production, deploy, bump a version, set its row to `done` with an inventory
link, or write an inventory. Those are landing steps.

A session does not run `qmllint-cxxqt.sh`: it lints against the release QML
module that only `build-production.sh` generates, which a session never runs,
so it runs inside the project's `verify-production.sh` at landing. It reads the
module under the target directory that
`cargo metadata --no-deps --format-version 1 --offline` reports from the
application's root, or `<application>/target` when Cargo gives no answer, and
it takes the application's own module: the URI its `build.rs` declares with
`QmlModule::new`, generated in a build directory of its own package
(`<package>-<hash>`), the newest when several are. A module of another
application in a shared target directory is never used; without its own, the
lint stops.

For the landing to accept the branch, its diff against `origin/main` must
change exactly one active plan (a Markdown file other than `README.md` directly
in an owner's registered `active_plans` directory), and that plan must have
exactly one ledger row that is `active`, or `done` without an inventory link.
A row whose text equals `origin/main`'s row does not count: it is open on
`origin/main` as well, such as the author's own in-flight work, and the branch
did not change it. So the unit's row is the one open row the branch changed
or added. When the branch also changed a row that is open on `origin/main`,
`preflight` stops and says that row belongs to its own unit. What a unit that
already landed left on the branch does not count either, which is what lets
a [stacked branch](#stacked-branches) land:

- a changed active plan whose text on the branch equals `origin/main`'s or
  the fork point's once the rows `origin/main` settles are masked (see
  `merge_plan` under [Hot files](#hot-files)) is set aside while another
  changed plan remains;
- in the unit's plan, a row open on the branch that `origin/main` closed
  (`done` with an inventory link) is set aside while another open row
  remains.

A plan that a renamed halted owner (`history_owner` and `halted` in the
branch's registry, as `check-staged-units.py` pairs the moves) moves
byte-identically from its old `active_plans` directory to the new one is not
a plan the branch changes: its old path is left out before the deletion stop
(`moved_plan_paths`). Likewise, an inventory such an owner moves
byte-identically from its old `<docs root>/inventories/` to the new one is not
an edit of a tracked inventory: its old path is left out of `preflight`'s
immutable-inventory stop (`moved_inventory_paths`). While the branch renames
such an owner, and only then,
a plan the branch adds, which neither `origin/main` nor the fork point has,
with no open row is set aside as documentation the rename delivers (the new
project's plan with only `planned` rows), and so is a plan that differs from
`origin/main`'s only in links that follow the renamed owner's `docs/` tree;
both are set aside while another changed plan remains and count as settled
plans afterwards.

A retired halted owner (registered `halted` on `origin/main`, absent from the
branch's `[[projects]]` and listed in its `[[retired_projects]]`; see
[Retiring a project](versioning.md#retiring-a-project)) takes its plans and
inventories with its tree. A changed path under its `commit_roots` that the
branch deletes is not a plan the branch changes when it is a plan file of one
of its `<docs root>/plans/` directories (active or archived), and not an edit
of a tracked inventory when it is a `.numstat.tsv` under its
`<docs root>/inventories/`: `preflight` leaves both out of the deletion stop
and of the immutable-inventory stop (`retired_owner_deletions`,
`retired_owner_roots`), and the unit's own inventory claims every deleted
path with a `deleted` row. While the branch retires such an owner, and only
then, another owner's active plan that differs from `origin/main`'s only
where it stops linking the retired tree is set aside like one that follows a
rename (`only_drops_retired_links`). The rule is strict: the two texts have
the same lines, each line that differs holds an inline link resolving under
the retired `commit_roots` on `origin/main` and none on the branch, and in a
table row only the cells that held such a link may differ, so no status,
unit or other cell of that plan changes with it.

The row of the unit a branch `unit/<project>/<unit>` is named after is never
set aside: when `origin/main` closed it, in any changed plan, it is the unit,
and `preflight` then refuses it as landed. The unit found must be the one
the branch is named after, or `preflight` stops naming both. When more than
one plan or row remains, the stop lists them and names the open rows
`origin/main` has not closed; for each one whose branch `unit/*/<unit>`
exists and is an ancestor of the landing's branch, it says to land that unit
first. A remaining plan that the fork point had and `origin/main` no longer
has under `active/` is named as such instead.

That row's `Commit prefix` must be the plan owner's registered prefix, its
`Intended change` is the subject's imperative text unless `--summary` replaces
it, and its `Automated evidence` must link an existing `.md` record under the
owner's `docs/evidence/` (root `docs/evidence/` for a suite plan).

## Landing

The author requests the landing; it commits and pushes `main`. From the
canonical checkout:

```sh
python3 scripts/land-unit.py unit/siderita/SID-U2-A --kind bug
python3 scripts/land-unit.py unit/siderita/SID-U2-A --kind bug --summary "Fix picker synchronization"
python3 scripts/land-unit.py unit/suite/AUD-1-B --kind maintenance --accept-red-ci
python3 scripts/land-unit.py unit/celestina/CEL-I-004 --kind milestone --smoke osd
python3 scripts/land-unit.py unit/celestina/CEL-I-031 --kind bug --tier medium
python3 scripts/land-unit.py --continue
python3 scripts/land-unit.py --abort
python3 scripts/land-unit.py --followup
python3 scripts/land-unit.py --followup-start
python3 scripts/land-unit.py --followup-ack 1a2b3c4d5e6f
```

`--kind` is `bug`, `milestone`, `release` or `maintenance`. The subject is
`<prefix>-<kind>: <summary>`, where the summary is `--summary` or the row's
`Intended change`. For a versioned kind the same text is the version-history
summary, so the subject and the history row agree as the version contract
requires. `--continue` and `--abort` take no branch, `--kind`, `--summary`,
`--accept-red-ci`, `--smoke` or `--tier`; a resumed landing keeps the phases
and the tier it started with. `--followup`, `--followup-start` and `--followup-ack SHA` (see
[The full verification of main](#the-full-verification-of-main)) take none of them
either, nor `--continue` or `--abort`.

The landing's tier (documents, small, medium, large or critical) is computed
from the unit's own diff, as
[the verification standard](../standards/verification.md#landing-tiers)
describes, at `preflight` on the branch and again at `build_if_stale` on the
rebased tip; the landing keeps the highest of the two and `--tier`, prints
`land-unit: tier <tier> (<reason>)` and writes a `Tier` line in the evidence's
Landing section. `--tier small|medium|large|critical` raises it; one below the
`preflight` tier stops the landing there with the computed tier and its
reason. A rebase can only raise it.

No landing runs a smoke of its own accord, at any tier
([Landing tiers](../standards/verification.md#landing-tiers)). `--smoke
ID[,ID...]` names smoke phases the shell's verification waits for, at any
tier but documents. The ids are those `smoke.sh --list` prints, on the
rebased tip, for each project whose smoke runs in phases (`SMOKE_PHASES` in
`scripts/landing.py`; today the shell), so a unit may name a phase it adds.
An unknown, repeated or empty id stops the landing at `build_if_stale` before
any entry runs; `--smoke ""` is a usage error.

A unit whose own paths (those the tier reads) include one of `security` in
`scripts/landing-tiers.toml` also waits for the ids of `blocking_phases`
there. The phases a landing smokes are those ids and the `--smoke` ids,
nothing else: a path a phase claims, a shared path and the smoke's own files
select no phase. `scripts/check-smoke-paths.py`, run by
`check-architecture-contract.sh`, still refuses a `blocking_phases` id that is no
phase file, a file of `celestina/scripts` that the smoke names and
`full_smoke` leaves out, a zone under `celestina/src` or
`celestina/crates` that no phase claims and `shared` does not list, a phase
file without a `smoke-paths` line, a phase the driver does not list, a
claim that names no path, and a module some phase runs that uses another
module (`crate::other`, grouped imports included, test code left out) the
same phase does not claim whole.
The tool prints `land-unit: <step>` as each step starts, and exits 0 when the
unit landed, 1 when the landing stopped or failed, and 2 on a usage error.

1. **`preflight`.** First prints the full-verification results the author has not
   dealt with (see [The full verification of main](#the-full-verification-of-main)),
   which never stop the landing. Stops when the landing worktree already exists, when the
   canonical checkout is not a clean `main` (the message lists the
   `git status --porcelain` lines), when local `main` has commits that are not
   on `origin/main` after `git fetch origin main`, when the latest GitHub
   run on `main` of any workflow of the repository failed (see [A red main](#a-red-main)) and
   `--accept-red-ci` was not given, when the branch does not
   exist or has no changes, when the branch does not satisfy the plan and row
   rules of the previous section, when the unit's inventory already exists on
   `origin/main` (the unit already landed), when a changed path lies outside
   the row prefix's registered commit scope, when the branch changes an
   inventory that exists on `origin/main`, or when `--kind` is `bug`,
   `milestone` or `release` and the owner has no version to bump: a `suite`
   unit, or a project the version contract does not version
   (`versioned = false`, such as `celestina-rs`). The
   [version contract](versioning.md) allows a `suite-bug`, `suite-milestone`
   or `suite-release` that bumps one or more products, but the tool refuses it
   because the author records those by hand. The scope check leaves out the
   changed paths that only carry units `origin/main` already holds: a path
   whose bytes on the branch equal `origin/main`'s, a plan set aside by the
   rules of the previous section, and another unit's evidence record or
   inventory that the fork point lacks and `origin/main` has, which the rebase
   resolves to `origin/main`'s copy. `pre_guards` and `run_guards` then judge
   what the rebased tip really changes. The registry is read from
   `origin/main`. Then it adds the landing worktree, detached on the branch,
   and writes the state file.
2. **`unbump`.** Stops when local `main` is not an ancestor of `origin/main`
   (it holds commits made elsewhere), before anything is rebuilt: keep those
   commits on another branch and reset `main` to `origin/main`. In the landing
   worktree, the branch becomes one temporary
   commit on its fork point with `origin/main`, made with `git commit-tree`.
   When the branch changed a registered version assignment, a mirror or
   `docs/version-history.tsv`, only those version bytes return to the fork
   point's, and the tool warns:

   ```text
   land-unit: warning: the session bumped <paths>; the landing drops that change and computes the version itself
   ```

   Other edits in the same manifest, such as an added dependency, stay. The
   branch's registry says where each owner's sources are: an owner the branch
   renames (`history_owner`) is unbumped at its new paths against the former
   owner's at the fork point, and a new owner has nothing to unbump.
3. **`rebase`.** Records `origin/main` as the base. Stops when the base
   tracks the unit's inventory, with the preflight's message
   `<unit> already landed: origin/main tracks <inventory>`: a retry after a
   rejected push rebases on a newer `origin/main`, which may carry the unit.
   Stops when the plan existed at the fork point but is no longer
   on `origin/main`: archiving a plan while a unit is open is the author's
   decision. Otherwise it runs
   `git rebase --no-autosquash <base>` in the landing worktree. Conflicts in hot
   files are resolved as the next section says; any other conflict stops.
4. **`bump_version`.** For `bug`, `milestone` and `release`, it runs the landing
   worktree's version tool on the rebased tree and records the result as
   another temporary `git commit-tree` commit; `maintenance` changes nothing:

   ```sh
   python3 scripts/version_tool.py --root <landing worktree> bump <project> <kind> --unit <unit> --summary <summary>
   ```
5. **`checkout_canonical`.** The canonical checkout checks out the rebased tip
   detached. Its `target/` and `build/` directories are the production
   caches, so a build below reuses them; the previous landing's `prune` step
   removed only their debug profiles.
6. **`pre_guards`.** On the rebased tip, before anything is built or deployed,
   the guards whose verdict does not depend on the seal, in order:
   `commit_scope.py --check <subject>` with the paths the unit changes on
   stdin, `version_tool.py check`, `check-language-contract.py` and
   `check-architecture-contract.sh`; then, when the unit changes
   `docs/projects.toml` or a path under `scripts/`, the fixture tests that read
   the registry, the guards' own code or the artifact tool,
   `test-architecture-scanners.sh`, `test-version-contract.py` and
   `test-production-artifacts.sh`; the last one also when the unit changes a
   project's `*-production.sh` entry or `celestina/clippy.toml`, which it
   reads; and `test-affected-crates.py` when the unit changes a path under
   `scripts/`, a `Cargo.toml` or a `Cargo.lock`, since it reads the dependency
   graph of the real workspaces. No verify entry runs these guards or tests: they run here, once
   for the whole tree. The first failure stops the
   landing with its output.
7. **`build_if_stale`.** The registry is the rebased tip's, so a unit that
   renames an input and registers the new name is read with the new name.
   The affected projects are the owning project first (a `suite` unit has
   none), then, in registry order, every other registered project with a
   production or verification input the unit changed, such as the deployable
   consumers of a library. Whether a changed path is an input is decided by
   `inputs_changed` in `scripts/production_artifact.py`, the one owner of that
   matching, which `agent-context.py` shares: the path is one of the
   production inputs the tool fingerprints, expanded on the tip, or a
   directory above one, or it or a directory above it matches a raw production
   or verification input pattern (`fnmatch`), so a deleted file still counts.
   The verification inputs are exactly the set whose bytes make the
   verification fingerprint, which `verification_input_patterns` returns: the
   project's `verification_inputs`, its registered verify, status, activate,
   complete and deploy entries, `scripts/complete-production.py` for a
   deployable project, and the shared paths a verify entry reads:
   `scripts/production-common.sh`, `scripts/qmllint-cxxqt.sh` and the two
   style guards. The suite's guards and the artifact tool with its tests are
   no input of any project: step 6 runs them over the whole tree, so a unit
   that changes one verifies no project again. Two shared files count per
   project, for the fingerprint as for this matching: `docs/projects.toml`
   through the project's own table and the commit policy, and
   `scripts/qmllint-baseline.tsv` through the project's row. A unit that edits
   one project's table or lowers one project's ratchet row therefore affects
   that project only, while a change to `production-common.sh` still marks
   every registered project, and each one whose production inputs and
   artifacts are current takes the verification-only path below, with no
   build. A project the registry marks `halted` is never affected, not even
   as the owner: no landing builds, verifies or deploys it (see
   [Halted projects](../../AGENTS.md#halted-projects)). A project it marks
   `frozen` is affected only as the owner or when the unit changes a path
   under its `commit_roots` (see
   [Frozen projects](#frozen-projects)).
   A production input the tip's registry names but the tip lacks stops the
   landing at `build_if_stale`, naming the project and the pattern. For each
   affected project, it runs
   `production_artifact.py check <project> --require-verified`. Exit 0 means
   the artifact is current and verified for these exact inputs, and nothing
   runs. When the check fails only with the verification errors
   (`artifact is not verified yet` or `tests or rules changed`), the
   production inputs and artifacts are unchanged, so only the registered
   `verify_script` runs. Otherwise the project runs its `build_script`, then
   its `verify_script`. Nothing is deployed here: for a deployable project the
   rest of what its `complete_script` runs, the `deploy_script` and the
   `status_script`, waits for the push (step 11), so a unit that a later
   guard, a hook or a lost push race stops is never installed. A non-zero exit
   stops the landing. After the entries, `check --require-verified` runs again
   and must pass, so the fingerprints the evidence records are the current
   ones; otherwise the landing stops at `build_if_stale`. A `suite` unit that
   changes no registered production or verification input runs nothing.
   Under the documents tier no entry runs and nothing is deployed: the
   evidence's `Check` line says the documents tier changed no production
   input. Otherwise every entry runs with two facts about the unit.
   `CELESTINA_VERIFY_DEPENDENT` is `1` when the project only depends on the
   change: it is not the owner, and no changed path is under its
   `commit_roots` or is one of its verification inputs. Its own code, tests
   and rules are then the ones its last verification passed, so the entries
   of the shell and of the Rust applications skip formatting and lint, and
   the applications the lint and tests of their own `celestina-rs` crates,
   and run their tests against the changed dependency; every other entry
   ignores the variable. A dependency change that makes untouched code fail
   lint (a deprecation, a new `must_use`) is therefore found by the project's
   next own landing. The evidence's `Build` line says the project was told it
   only depends on the change.
   `CELESTINA_CHANGED_PATHS` names a file with the changed paths that reach
   the project (its inputs, and any path under its `commit_roots` but its documents), one per
   line; the entries of the shell and of the
   `celestina-rs` workspace give it to `scripts/affected-crates.py`, which narrows lint and tests to the
   workspace members that hold a changed path and the members that depend on
   a changed crate, and answers `--workspace` whenever it cannot narrow. The
   shell's entry always adds `celestina-wayland` and `celestina-lock-verify`,
   whose tests are source guards over crates they do not depend on. A
   run by hand sets neither and verifies everything. The evidence's `Build`
   line ends each project with the selection of each workspace its entries
   narrowed (`CELESTINA_CRATES_NOTE` names the file `affected-crates.py`
   notes it in) and the seconds its entries took. Every entry also runs
   with `CELESTINA_VERIFY_TIER` set to the tier and, for a project whose smoke runs in phases, `CELESTINA_SMOKE_ONLY`
   set to the phases the landing waits for: the `--smoke` ids and, for a unit
   that changes a security path, the blocking phases, or `none` (no smoke)
   when there are none. It is never empty, so no landing runs the full smoke. The shell's
   `verify-production.sh` runs that tier's steps and, once they passed,
   writes what it ran to `celestina/target/release/verify-scope`: three lines,
   `tier=`, `lint=` (`ran`; `narrowed` or `dependent` when the landing narrowed the crates or told the project it only depends on the change, which cover what `ran` covers; or `stamp:<digest>`) and `smoke=` (`full`, `none` or the phase ids; `none` is the empty set of phases).
   At small, when `production_artifact.py stamp celestina` finds the check
   stamp a session's `scripts/session-checks.py celestina` left for the tip's
   digest, the entry skips clippy and the tests
   and records `lint=stamp:<digest>` (`docs/standards/verification.md`,
   "Landing tiers", with the stamp's limits). A
   current, verified shell artifact whose scope does not cover the landing's
   tier is treated as unverified and runs the `verify_script` alone; the
   evidence's `Check` line says so. Critical needs `tier=critical`,
   `lint=ran` and its phases (`smoke=full` covers every set); medium and large need a run lint (`ran`, `narrowed` or `dependent`) and their phases;
   small needs a run lint or a stamp, and its phases; a landing with no phase needs no smoke of the artifact. A missing scope file reads as a critical
   verification; the one-line `smoke-scope` of earlier verifications reads as
   critical with that smoke; an unreadable or incomplete file covers nothing.
   A missing or unknown `CELESTINA_VERIFY_TIER` is critical, so a run by hand
   without `CELESTINA_SMOKE_ONLY` verifies fully.
8. **`seal`.** On the canonical checkout, the index holds the rebased tip and
   `HEAD` the base. It appends a `## Landing` section to the evidence record,
   closes the ledger row and writes the inventory, then stages the unit.
   The section reads:

   ```text
   ## Landing

   - **Base revision:** `<base>`
   - **Tier:** <tier> (<reason>)
   - **Check:** <per project: the check command, its exit and its first output line>
   - **Build:** <per project that ran: `<project> build:` or `<project> verify:`, each entry with exit 0, then the manifest's source_fingerprint and verification_fingerprint>
   - **Deploy:** after the push: <per deployable affected project: `<project>:` and the deploy and status entries>
   - **CI:** GitHub workflows had failed on main (<workflow file> <run>[; <workflow file> <run>]); landed with `--accept-red-ci`
   ```

   The `Tier` line gives the landing's tier and the reason `land-unit.py`
   printed. The `Deploy` line appears when a deployable project is affected, and the
   `CI` line only for a landing with `--accept-red-ci`. For example:
   `app verify: verify-production.sh exit 0, manifest source_fingerprint sha256:<digest>, verification_fingerprint sha256:<digest>`
   and `after the push: app: deploy-production.sh, status-production.sh`.
   The fingerprints identify the inputs and the verification the artifact was
   made from; the manifest's `git_revision` names only the temporary detached
   tip. When nothing ran, the `Build` line reads `artifact current; no build`.

   A `suite` unit that changes no registered production or verification input
   records the check
   `not applicable: the suite unit changes no registered production or verification input`
   and the build `none; no registered production input changed`. The row becomes
   `done`; `Files / areas` becomes an `inventory` link and `Automated evidence`
   an `evidence` link, both relative to the plan; and `Diffstat` becomes the
   exact `N files, +X/-Y` including the inventory's own row. The inventory is
   written at `<owner>/docs/inventories/<plan-slug>/<unit>.numstat.tsv`, or
   under root `docs/` for a suite unit, after the evidence and the plan, so it
   hashes their final bytes. It has `Base revision` = the base, one exact `Pathspec` per
   changed path, the plan, the evidence and itself, the `Calculation` and
   `Hashes` lines, and one row per path in the format of the
   [change policy](../governance/change-policy.md). A path the unit deletes
   is already staged as a deletion, so only the paths that exist are added.
9. **`run_guards`.** With the unit staged, the hooks' own commands in order:
   `check-staged-units.py <inventory>`, `commit_scope.py --check <subject>`
   with the staged paths on stdin, `version_tool.py check`,
   `check-architecture-contract.sh`, `check-language-contract.py` and
   `check-documentation-contract.sh`. The first failure stops the landing
   with its output.
10. **`commit_and_push`.** One `git commit -m <subject>` through the
    repository hooks; a hook failure stops the landing. Local `main` is
    fast-forwarded to the sealed commit with a compare-and-swap, checked out,
    and pushed with `git push --set-upstream origin main`; a fetch or push
    that takes longer than `LAND_UNIT_NETWORK_TIMEOUT` seconds (300 by
    default) is a failure, not a hang. From the
    fast-forward to the end of the push, any failure or Ctrl-C first returns
    local `main` to where it was. On success the tool
    prints `land-unit: landed <commit> <subject>` and records in its state
    that the unit is pushed. When the push fails, local `main` returns to where it was and the
    tool fetches. If `origin/main` already is the sealed commit, the unit
    landed. Otherwise the sealed commit is discarded and local `main` is
    fast-forwarded to `origin/main` with `git merge --ff-only`, so a commit
    made on local `main` from elsewhere is never discarded; when it cannot
    fast-forward, the landing stops at `push`, saying whether those commits
    sit on this landing's unpushed sealed commit, and to keep them on another
    branch and run `git reset --hard origin/main` on `main`; `--continue` then
    restarts at `unbump`, which stops again while `main` still holds them.
    If `origin/main` moved, the landing restarts at
    `unbump` from the branch's unsealed commits, at most three times (four
    pushes in total); if it did not move, or after the third retry, the landing
    stops.

11. **`deploy`.** Only now, with the unit on `origin/main`, each deployable
    project `build_if_stale` found affected runs its registered
    `deploy_script`, then its `status_script`, in the order of step 7, whether
    or not a build ran: an artifact that was already current may never have
    been installed, as after a lost push race or an abort before the push, and
    deploying verified bytes again changes nothing. A
    project leaves the pending list in the state file once both passed. A
    non-zero exit stops the landing at `deploy`: the unit is on `main`, and
    `--continue` deploys the projects still pending. No landing requests the
    full verification of `main` afterwards.
12. **`prune`.** With every affected project deployed and checked, the tool
    runs `scripts/build_trees.py`'s prune over the canonical checkout with the
    sealed commit's registry: the Cargo debug profiles of every build tree of
    a project that is not halted go, each registered `test_target` (where the
   verification builds the tests in the dev profile) is kept and trimmed to
   12 GiB, and the release caches stay (see
    [Pruning after deploy](production-artifacts.md#pruning-after-deploy)). It
    prints `land-unit: pruned the debug builds from the build trees; freed <N> GiB`.
    A failure only warns, since the unit has landed. Then the tool removes the
    landing worktree, and last closes the landed unit's session worktree: for
    a branch `unit/<project>/<unit>` it first prints
    `land-unit: session checks ran <N> time(s) in this unit's worktree`, with
    ` (more than 3: the evidence should say why)` added when N is above 3, where
    N counts the valid lines of the worktree's
    `target/session-checks-runs.jsonl` (a half-written last line is skipped; a
    missing or unreadable record prints nothing, and no count changes the exit
    code). It then runs `scripts/worktree.sh close <project> <unit>` from the
    canonical checkout, bounded by twice `LAND_UNIT_NETWORK_TIMEOUT`, and
    prints `land-unit: closed the session
    worktree of <unit>`. `close` refuses while the session holds uncommitted
    work or a commit made after the landing; a refusal or a close that cannot
    run prints `land-unit: warning: the session worktree stays: <reason>`, the
    work stays, and the landing still exits 0. A branch outside
    `unit/<project>/<unit>` is not closed, and neither is a branch that no
    longer points at the commit `unbump` took: a commit made on it during the
    landing never landed, so the tool warns
    `<branch> moved during the landing (<old> -> <new>)` and keeps it. A unit
    that changes `land-unit.py` itself lands with the old script, so its own session worktree is closed by
    hand with `scripts/worktree.sh close`.

The sealed commit is derived, never rebased: every retry recomputes the
version, the build decision and the inventory against the parent the commit
will have.

### The full verification of main

No landing verifies the shell with the full smoke, and none asks for it
afterwards. The author starts the full verification of `main` in the
background with `land-unit.py --followup-start`, from the canonical checkout.
It refuses while a run holds the lock and for a commit that already passed or
failed; an inconclusive result of that commit is removed and the run starts again.

- **The request.** `--followup-start` writes the commit of the local `main` to `requested` in the
  state directory, `$XDG_STATE_HOME/celestina/followup/`
  (`~/.local/state/celestina/followup/` by default; `CELESTINA_FOLLOWUP_DIR`
  overrides it), and starts the script from the canonical checkout:
  `systemd-run --user --collect --nice=19 -p IOSchedulingClass=idle
  --unit=celestina-followup-<first 12 characters of the sha>
  --setenv=CELESTINA_FOLLOWUP_DIR=<dir> --setenv=CELESTINA_FOLLOWUP_TREE=<tree>
  <canonical>/scripts/followup-verify.sh`. The two `--setenv` always carry the
  resolved paths, because the user manager does not inherit the landing's
  environment. It prints `land-unit: started a full verification of main
  <sha> in the background; land-unit.py --followup shows its state`. When the
  request cannot be written, or `systemd-run` is missing or fails, it prints
  a warning with the exact command to run, and still exits 0.
  `CELESTINA_FOLLOWUP_LAUNCH` replaces the `systemd-run` prefix, and only
  while `CELESTINA_FOLLOWUP_DIR` names a directory other than the default:
  fixtures use it.
- **The run.** `scripts/followup-verify.sh` takes the state directory's
  `lock` with `flock -n`, or exits 0 and leaves the request to the run that
  holds it, which reads `requested` again before it ends; a burst of
  landings therefore verifies only the newest `main`, and an older request
  gets no result. Only the script's own shell holds the lock: every command
  it starts runs with the descriptor closed, as `celestina/scripts/nest-run.sh`
  does for the nest lock, so no survivor of a smoke can keep it. A refusal
  comes first when the script runs from a session worktree. It works in a
  persistent detached worktree, `<parent>/CELESTINA.followup/`
  (`CELESTINA_FOLLOWUP_TREE` overrides it), added with
  `git worktree add --force --detach` and moved with
  `git checkout --detach --force` afterwards. That registers the tree in the
  canonical checkout's repository; it is never a session worktree, whose
  marker the artifact runner refuses. When the tree has no `celestina/target`,
  the script copies the canonical one with `cp -a --reflink=always` to
  `target.partial` and renames it, and builds cold when that fails, saying so
  in the log. It runs `production_artifact.py run-build celestina`, waits
  while a `land-unit.py` runs (`pgrep -f scripts/land-unit.py`, every 20
  seconds, at most 6 hours, then `inconclusive`), and skips the commit
  without a result when a newer request replaced it meanwhile. It then
  checks the smoke's environment (`niri` on `PATH`, the socket of
  `WAYLAND_DISPLAY` under `XDG_RUNTIME_DIR`) and runs `run-verification
  celestina` with `CELESTINA_VERIFY_TIER=critical` and an empty
  `CELESTINA_SMOKE_ONLY`. The nest opens as a window in the live session. A
  landing that starts after the follow-up's smoke began waits for the nest
  lock like any other smoke (up to 1800 seconds, then status 69 stops it).
  It never deploys, never runs `complete-production.sh`, never activates and
  never writes the author's prefix or the canonical checkout's files.
- **Telling it apart from a landing.** The script runs the artifact runner
  by the tree's absolute path, so its command lines read
  `python3 <parent>/CELESTINA.followup/scripts/production_artifact.py ...`.
  A tool that checks whether a landing runs matches `scripts/land-unit.py`,
  or the canonical checkout's `scripts/production_artifact.py`; the follow-up
  shows `CELESTINA.followup` in its command lines and matches neither.
- **The result.** A step that fails runs once more, and a second failure is
  `failed`. A missing environment, a missing tool (exit 127), the nest
  lock's timeout (exit 69) or its lost holder (exit 70), or a signal, the
  runner's or its entry's, is `inconclusive` and does not run again. The
  script writes `<sha>.result` with `status = "ok" | "failed" |
  "inconclusive"`, `reason` (why, such as `run-verification failed twice
  (last exit 1)` or `WAYLAND_DISPLAY is empty`; empty when `ok`), `log` (the
  path of `<sha>.log`, which holds the output), `step` (`run-build`,
  `run-verification`, `environment`, `wait`, `worktree` or `interrupted`;
  empty when `ok`) and `finished` (UTC). A result that cannot be written
  stops the run with status 1, so the same commit is never verified in a
  loop. Results, logs and `acknowledged` are never removed.
- **The cache.** After each run, a `celestina/target` in the tree over
  80 GiB (`du -sk`) is removed whole, and the next run copies the canonical
  one again. `scripts/build_trees.py trim-session-target` is not used: it
  empties the profiles and keeps the target, so the next run would build
  cold instead of copying.
- **The report.** `preflight` prints, for each `failed` result not listed in
  `acknowledged`, `land-unit: main <sha> failed its full verification at
  <step>: open a corrective unit (log <path>); land-unit.py --followup-ack
  <sha> once it exists`, and for an `inconclusive` result of the commit
  still requested a line with its reason and `land-unit.py --followup-start` to try again; an older
  inconclusive result is not printed. None of this stops the landing, and
  a request whose run never finished is not started again.
  `land-unit.py --followup` prints the requested commit, whether a run holds
  the lock (it probes the lock) and every result; `--followup-ack SHA` (the
  full sha or a unique prefix of at least seven characters of a commit with a
  result) appends it to `acknowledged`.

## Frozen projects

A project marked `frozen = "YYYY-MM-DD"` in `docs/projects.toml` is built,
verified and deployed by a landing only when the unit is its own or changes a
path under its `commit_roots`. A change to a shared crate, a shared asset or
a shared script never rebuilds it: its installed binary keeps the
dependencies it was last built with. Work on a frozen project is allowed as
on any other, and its next own landing builds it against the shared code of
that day. `scripts/agent-context.py` opens the reading order of a path
a frozen project owns with a `FROZEN:` line.

Frozen since 2026-12-18, each until its Rust replacement becomes the
installed binary: `calcita`, the Qt application that still waits for one
(`fluorita` and `siderita` left the list with their switches). Only the author freezes a project or ends a freeze,
by editing the registry and this list in the same commit.

## Text changes

A branch that changes only text lands with `scripts/land-text.py <branch>
--summary "..."`, not with this tool: no unit, row, evidence, inventory,
version, build, verification or deploy. What counts as text and what the
tool does are in [the verification standard](../standards/verification.md),
"Text changes". `land-text.py` refuses while the landing worktree `.landing`
exists; it leaves no mark of its own, so a `land-unit.py` started while it
runs is not told. `land-unit.py` rebases over what it pushed like over any
other commit of `main`.

## Hot files

Git's own merge stands for every file it merges cleanly. When the rebase stops
on a conflict, only these paths receive a semantic resolution; each is a pure
function in `scripts/landing.py`:

- **The unit's plan** (the active plan the branch changes). `merge_plan`
  first compares the branch's plan with the fork point's, both without this
  unit's ledger row and without every other row that `main` already settles:
  a branch row equal to `main`'s row, and a branch row that is open where
  `main`'s is closed with every cell other than `Status`, `Files / areas`,
  `Diffstat` and `Automated evidence` (the cells the seal writes) equal,
  which is a landed dependency's row as its session left it. That second
  rule requires the row to have as many cells as the header on both sides,
  and never applies to a row the fork point had already closed. A row equal
  to the fork point's is unchanged and needs no rule; `settled_rows` decides
  the rest. When the texts still differ, the branch changed the plan beyond
  its own row, and the landing stops at `rebase` naming the plan, the first
  line that differs on each side and, when that line is a ledger row, its
  unit (the comparison is by whole lines, so a reformatting also stops).
  Otherwise it
  takes `main`'s text and replaces the ledger row whose `Unit` is this unit
  with the branch's row, or, when `main` has no such row, inserts the branch's
  row after the row that precedes it on the branch (or first in the table).
  Every other row and all prose are `main`'s.
- **Another active plan** the branch changes, which a stacked branch carries
  from a dependency in another plan. `merge_settled_plan` takes `main`'s text
  when `plan_settled` holds: once the rows `settled_rows` accepts are masked
  on every side, the branch's plan equals `main`'s or the fork point's. The
  tool then says
  `land-unit: <path> holds only rows origin/main settles; the landing keeps origin/main's copy`.
  Otherwise the landing stops at `rebase` naming the plan.
- **The debt ratchets** listed in `commit_policy.shared_ratchet_files` of
  `docs/projects.toml`. `merge_ratchet` keys each row by its non-integer
  cells; a row with other than exactly one integer cell stops the landing.
  The comment line immediately above a row belongs to that row.
  A key present on both sides takes the lower value and keeps `main`'s
  comment, unless only the branch changed it; a key one side removed stays
  removed, with its comment; a key only the branch added is appended with its
  comment; every other line, such as the file's head comments, and the order
  follow `main`. The guards then prove every row equals the measurement.
- **Every file named `Cargo.lock`.** Every other conflicted path is resolved
  first, and each lockfile last. When a `Cargo.toml` in the lockfile's
  directory or below is still in conflict, the landing stops at `rebase`
  naming that `Cargo.toml`: resolve it in the landing worktree, `git add` it,
  then run `land-unit.py --continue`, which merges the lockfile and continues
  the rebase. Otherwise the landing takes `main`'s file and runs
  `cargo metadata --offline --format-version 1` in its directory, so that
  Cargo records what the branch's manifests require. When cargo
  fails, which includes needing the network, the landing stops. When a
  package `main` already locks changes version or checksum, `lockfile_upgrades`
  names it and the landing stops; a package the branch added or removed is
  accepted. Either lockfile stop says to merge the lockfile by hand,
  `git add` it in the landing worktree, then run `land-unit.py --continue`.

- **Another unit's added evidence record or inventory.** In an add/add
  conflict, a Markdown file directly in an owner's `docs/evidence/` other than
  its `README.md` and other than this unit's evidence record, and an
  inventory at `<owner docs>/inventories/<plan-slug>/` other than this
  unit's, are another unit's records; `other_unit_record` decides which
  paths these are. An inventory takes `main`'s copy. An evidence record takes
  `main`'s copy only when `merge_other_evidence` finds that the branch's copy,
  without trailing newlines, equals `main`'s without its trailing
  `\n\n## Landing` section, which is exactly what the seal appended; any
  other difference means the branch edited another unit's evidence, and the
  landing stops at `rebase` naming the file. The tool says:

  ```text
  land-unit: <path> is another unit's evidence record; the landing keeps origin/main's copy, which adds only its landing section
  land-unit: warning: <path> is another unit's inventory; the landing keeps origin/main's copy
  ```

  A modify/modify conflict on another unit's record, which the fork point
  already had, is an edit of an older record and stops like any other file.

A hot file deleted on one side stops the landing, and so does another unit's
record deleted on one side. Version
sources, their mirrors and `docs/version-history.tsv` are not hot files: after
`unbump` the branch carries no version change, and `bump_version` writes them
on the rebased tree. Every other conflict, including this unit's own evidence
record, `STATUS.md`, `ROADMAP.md`, `VALIDATION.md` and plan indexes, stops the
landing for the author to resolve. Two branches that set different active checkpoints
in one `ROADMAP.md` conflict in prose and stop; the one-active-checkpoint rule
is unchanged.

## Stacked branches

A unit that needs another unit's unlanded work is prepared on a branch
stacked on that unit's branch, its dependency. Open it from the canonical
checkout with

```sh
scripts/worktree.sh open siderita SID-U2-B --from unit/siderita/SID-U2-A
```

or by hand with
`git worktree add -b unit/siderita/SID-U2-B <parent>/<name>.worktrees/siderita-SID-U2-B unit/siderita/SID-U2-A`
(then write the two files `open` writes), or with `scripts/worktree.sh open`
followed by `git reset --hard unit/siderita/SID-U2-A` in the new worktree.
The stacked branch then carries the dependency's commits: its change, its
ledger row as its session left it, and its evidence record.

A unit that needs two unlanded units starts from one dependency's branch and
merges the other's (`git merge unit/<project>/<unit>`) in its worktree. A
dependency may belong to another plan and another prefix than the stacked
unit.

Units land in dependency order. While a dependency has not landed, the
stacked branch carries its open row: in the unit's plan, that plan has two
open rows; in another plan, the branch changes two plans that are not set
aside. Either way `preflight` stops and names the dependency's row; it says
to land that unit first only when a branch `unit/<project>/<dependency>`
exists and is an ancestor of the stacked branch. The dependency lands as one sealed commit, and its branch is
never rewritten, so the stacked branch keeps its commits. The stacked unit
then lands with the ordinary command, and the tool accepts what the
dependency's landing left on both sides:

- the dependency's row, open on the branch and closed on `main`, is set
  aside by `discover_unit` and masked by `merge_plan`; when it lies in
  another plan, that plan is set aside, the scope check leaves it out, and
  `merge_settled_plan` keeps `main`'s copy;
- the dependency's evidence record exists on both sides, and `main`'s copy,
  with its `## Landing` section, is kept when the branch's copy is the one
  the dependency's session left; an edit the stacked session made to it
  stops the landing; the scope check leaves the record out;
- the dependency's change exists on both sides, and Git's three-way merge
  resolves every hunk that is identical on both sides; a path whose bytes
  equal `main`'s is left out of the scope check;
- the dependency's version bump and inventory exist only on `main`, since a
  session writes neither and `unbump` drops a bump it did write, so they
  merge cleanly.

The sealed commit's diff against the previous `main` is then the stacked
unit's own change, plan row, evidence record and inventory. The rebase takes
the old fork point as its base, so a stacked change that touches lines next to
a line the dependency changed conflicts as an ordinary file and stops the
landing for the author to resolve. A file of the dependency that another
unit changed on `main` after the dependency landed differs from `main` on
the branch, so under another prefix it stops the scope check at
`preflight`; merge `origin/main` into the stacked branch in its session
worktree, keeping `main`'s side of the dependency's files, then land again.
The hooks accept that merge: an inventory it brings with exactly the bytes
a merged commit holds was sealed on that side, so the documentation contract
judges it at the commit that delivered it and the staged-unit guard does not
count it as a closure the merge makes.

## Stops and resumption

A stop prints `land-unit: stopped at <step>: <reason>`, where the reason names
the file at fault when there is one, and exits 1. The step label is
`preflight`, `unbump`, `rebase`, `build_if_stale`, `seal`, `guard` (for
`pre_guards` and `run_guards`), `commit`, `push` or `deploy`.
When the landing worktree exists, the tool adds
`land-unit: resolve it, then run land-unit.py --continue, or --abort to give up`,
unless the stop names its own remedy instead. After the seal, a `guard` stop of
`run_guards` and a `commit` stop judge the staged unit, so they add:

```text
land-unit: the unit is sealed, so --continue only repeats this step on the same bytes, which helps only when the cause lies outside the unit, such as a missing tool; otherwise run land-unit.py --abort, fix the branch in its session worktree, and land it again
```

A `rebase` stop for a unit that already landed adds
`land-unit: the unit is on main already: run land-unit.py --abort`, and a
lockfile stop names the lockfile to `git add` in the landing worktree.
Any other failure prints `land-unit: <reason>` and exits 1; Ctrl-C prints
`land-unit: interrupted during <step>; run land-unit.py --continue or --abort`.

A `preflight` stop creates nothing: fix the cause and run the same command
again. From `unbump` on, the tool keeps its state in
`<parent>/<name>.worktrees/.landing/.land-state.toml`: the step that was
running, the branch, the kind, the summary, the project, the unit, the retry
count, and what later steps recorded (base, landing tip, check and build
results, inventory path, `main`'s previous and sealed commits, the projects
still to deploy, and whether the push landed the unit).
`land-unit.py --continue` reads it and resumes at that step. For a rebase
conflict, the message says to resolve the files in the landing worktree,
`git add` them, run `git rebase --continue` there, then
`land-unit.py --continue`. When a push fails and `origin` cannot be fetched,
local `main` is restored and the sealed commit kept, so `--continue` pushes
it; after a rejected push that stopped the landing, `--continue` restarts at
`unbump`.

The canonical checkout is detached on the rebased tip from
`checkout_canonical` until `commit_and_push` moves `main`. A stop there leaves
it detached on purpose, with `main` untouched, so the author can inspect the
tree that was about to land. `land-unit.py --abort` before the push moves
local `main` back to its previous commit while it still is the sealed commit,
checks out `main` with `--force` (discarding the staged seal), deletes the
unit's untracked inventory if the seal wrote one, removes the landing worktree
with its state file, and prints
`land-unit: aborted; the canonical checkout is on main, and nothing was deployed`:
deployment waits for the push, so there is nothing to restore. After the push,
`--abort` leaves `main` as it is, removes the landing worktree, names each
project still to deploy with the entries to run by hand, and prints
`land-unit: aborted after the push; main keeps the landed unit`. The
branch is never changed, so a new landing starts from the same session work.

`LAND_UNIT_GIT`, `LAND_UNIT_CARGO`, `LAND_UNIT_PYTHON` and `LAND_UNIT_WORKTREE`
(which replaces `scripts/worktree.sh`, whose `close` the prune step runs) replace
the programs the tool runs; the tests use them. `LAND_UNIT_CI_STATUS` replaces the GitHub API
URL read for each workflow (the text `{workflow}` in it is replaced by the workflow's file name, percent-quoted as in the default URL, which a `file://` URL decodes again; a value without it is read as it stands once per workflow), or skips the read with `off`.

## A red main

A workflow run that is red on `main` enforces nothing, and the steps after
the failing one never ran. `preflight` therefore lists the workflow files
tracked on `origin/main` (`.github/workflows/*.yml`) and reads, for each one,
its newest push run on `main` through GitHub's public REST API
(`actions/workflows/<file>/runs?branch=main&event=push&per_page=1`), which
needs no credentials for a public repository. The file names are read
NUL-separated from the tree and percent-quoted in the URL. The whole read
shares one deadline of 20 s, each request getting what is left, and each
request has a byte bound; once the deadline is spent, the workflows not yet
read are reported in one warning that names them. Each workflow is read by
itself, so a workflow that runs
rarely (the `celestina` workflow runs only for pushes touching its paths) is
judged by its own newest run however many runs other workflows have had since.
That run is red only when it completed with `failure`, `timed_out` or
`startup_failure`; one still in progress is not red. A workflow whose file is
not on `origin/main` is never asked, so the last run of a retired workflow,
red forever, stops nothing. A workflow with no run at all has no status: the
tool prints one notice line and continues. When any workflow is red, the
landing stops and names each red workflow and its run; the unit that makes
`main` green again lands with `--accept-red-ci`, and the tool says it did and
writes the `CI` line of the evidence naming the same runs. A remote that is
not on GitHub is not read. A status that cannot be read (offline,
rate-limited, private, cut short, malformed) and a workflow list that cannot be
read are each a warning naming what failed, never a stop, and the other
workflows are still read.

Each Rust workflow runs the toolchain its workspace's `rust-toolchain.toml`
pins, the same one a session's local checks use, so a check that passes
locally passes on the runner; a workflow never names `stable`, which moves
(it turned `main` red with no commit to blame on 2026-11-09). Moving a pin is
a unit of its own whose evidence shows Clippy, the format check and the tests
on the new toolchain.

The landing is not the only way to reach `main`, so the author's own gate is
GitHub branch protection on `main` requiring the `suite-contracts` check of
`contracts.yml` to pass. That setting lives on GitHub, outside the repository,
and only the author can enable it.

The tests land one documentation-only `suite` unit in a clone of the
repository with the real guards, the real registry and the real hooks
(`RealGuardLanding` in `scripts/test-land-unit.py`); every other landing test
replaces them with doubles.

## What the tool never does

- Force-push, move the branch, or rewrite its commits. Local `main` moves only
  by fast-forward to the sealed commit, back to its previous commit when that
  seal was not pushed, or by fast-forward to `origin/main` after a rejected
  push.
- Edit a tracked inventory; it writes one new inventory, in the commit that
  lands it.
- Run with a dirty canonical checkout, off `main`, inside a session worktree,
  or while another landing is in progress.
- Land a path outside the row prefix's registered commit scope, or more than
  one unit in one commit.
- Pass `--no-verify`. The temporary commits of the landing worktree are made
  with `git commit-tree` and never published; the sealed commit is the only one
  that reaches `main`, and a hook failure fails the landing.
- Build in a session worktree, deploy without running the project's verify
  entry first, deploy before the push has put the unit on `main`, rebuild a
  project whose check reports only the verification errors, or run any entry
  for a project whose artifact `check --require-verified` already accepts.
- Prune before every affected project is deployed and checked, remove a
  release cache, a registered artifact or a manifest, or touch a halted
  project's build tree.
- Bump a product for a `suite` unit, or resolve a prose conflict.
