# Verification standard

Evidence runs in the layer that can observe the claim. Compilation, startup,
interaction, appearance, and accessibility are different proofs.

## Agent lane

An agent closes implementation only with reproducible checks and, for a
deployable app, an updated author-test binary:

1. common architecture guard;
2. affected formatting, lint, domain, and app tests;
3. build of the exact production artifact;
4. safe verification and smoke against those same bytes;
5. deployment without recompilation plus matching installed status through
   `complete-production.sh`;
6. scanners for every changed cross-cutting contract;
7. exact commands, results, and limits in evidence or the ledger.

A session runs items 1, 2 and 6 in its worktree and records item 7 there.
Items 3 to 5 happen at landing: on the tree it commits, `scripts/land-unit.py`
builds and verifies every affected project whose artifact is not current,
completes each deployable one, and appends the result to the evidence record;
see
[the landing contract](../contracts/landing.md).

A landing's tests prove behaviour; other steps prove the release bytes. Since
BLD-1-E the shell's and Cuprita's `verify-production.sh` build their tests in the dev
profile, in the project's `target/tests` (the registry's `test_target`, kept
and capped at 12 GiB by the prune after a landing), with overflow checks and
debug assertions on. The scripts set the sessions' profile on the command
line (`--config`: line tables for the members, no debug information for
dependencies, as `scripts/worktree.sh` writes it), so a session's check
stamp and the landing's tests prove the same thing, and a test target holds
about 5 GB (14 GB with full debug information). What the release
artifact is rests on the other steps: the release build itself, clippy in
release, the lock closure test (T-D1) and the artifact checks, and the
smoke on the release binary. When BLD-1-E looked, no code in the shell, its
toolkit or Cuprita sat under `cfg(debug_assertions)`, so no release-only path
lost a unit test.

`verify_script` never installs or activates. Registered `complete_script`
chains the full exit and never activates the live shell. See
[production-artifacts.md](../contracts/production-artifacts.md).

## Minimum matrix

| Area | Minimum agent evidence |
|---|---|
| Common architecture | `bash scripts/check-architecture-contract.sh` |
| `celestina-rs` | fmt, clippy with warnings denied, workspace tests |
| Application Rust | fmt, clippy, and affected package/crate tests |
| `celestina-style` | `gen-tokens.py --check`, contrast guard, affected consumers |
| Guard or CI | positive and negative fixtures plus normal execution |
| D-Bus/protocol | producer tests and consumer compatibility |
| Documentation | schema, inventory, links, and lifecycle |
| Language | canonical full scan and non-growth legacy baseline |

Run the narrowest subset that proves the change plus every required
cross-cutting guard. A missing dependency or environment means “not run,” not a
pass.

## Author lane

Real Wayland, appearance, compositor, hardware, portals, physical keyboard, and
AT-SPI live in `VALIDATION.md`. A completed implementation unit does not remain
open for them. A manual failure creates a linked corrective unit.

## Evidence wording

- State the exact command and exit status.
- Name the artifact or manifest under test.
- Distinguish offscreen, simulated, and real-session results.
- Record skipped checks and the missing precondition.
- Do not claim behavior from code presence, a build, or a smoke alone.

## Defects

A defect is behaviour that was wrong on `main`, or a failure that stopped a
landing, a guard or a session. Its fix follows three rules, in a light unit
too.

1. **A test that fails without the fix.** Where no test can reach the cause
   (the compositor, hardware, a tool outside the repository), the evidence
   says why and names the manual row that covers it.
2. **The class, in one line.** The evidence's `Result` has a `Class` line that
   answers "can something alike happen elsewhere?": `one-off`, or the kind of
   failure in a few words and the home its lesson went to.
3. **The lesson goes to the first home below that can hold it.** Fix the
   class there, not only the case.

| Home | Holds | Cost to a later session |
|---|---|---|
| A guard or a test the landing runs | what a machine can check | none |
| A rule in a standard or a contract | a duty no machine can check | read under that document's trigger |
| A line in [traps.md](traps.md) | a fact about a tool or a library that bites again | one section, read only by who touches that zone |

A `one-off` defect leaves its test and its evidence, nothing else. Nothing
records defects one by one outside the evidence: `traps.md` holds classes and
has a size cap, stated at its top.

## Sensitive paths

A change is sensitive when it touches any of these:

- the session lock: `celestina/crates/celestina-lock`,
  `celestina/crates/celestina-lock-verify`,
  `celestina-rs/crates/celestina-lock-proto`, `celestina/src/lock`,
  `celestina/crates/celestina-wayland/src/lock.rs` and `src/lock/` beside it,
  `celestina-rs/crates/celestina-shell/src/lock.rs`,
  `celestina/scripts/lock-rehearsal.sh`;
- polkit, PAM and secrets: `celestina/src/polkit`,
  `celestina/src/providers/polkit`,
  `celestina-rs/crates/celestina-shell/src/polkit.rs`,
  `celestina/crates/celestina-ui/src/secret.rs`, the keyring prompter
  (`celestina/src/keyring`, `celestina/src/providers/keyring`,
  `celestina-rs/crates/celestina-shell/src/keyring.rs` and `src/keyring/`
  beside it), the portal access dialog (`celestina/src/access`,
  `celestina/src/providers/access`,
  `celestina-rs/crates/celestina-shell/src/access.rs` and `src/access/`
  beside it), the NetworkManager secret agent (`celestina/src/nm_secrets`,
  `celestina/src/providers/nm_agent`,
  `celestina-rs/crates/celestina-shell/src/nm_secrets.rs`, `src/nm_secrets/`
  beside it, and `celestina-rs/crates/celestina-shell/src/prompt_gate.rs`),
  `celestina/contrib/pam.d`,
  `celestina/crates/celestina-greeter`, `celestina-rs/crates/celestina-greetd`,
  `celestina/contrib/greetd`;
- the login session's start: `celestina/contrib/session`,
  `celestina/tests/session_scripts.rs`, `celestina/tests/session_menu.rs`;
- their source guards: `celestina/tests/lock_*.rs` and
  `celestina/tests/polkit_*.rs`, `celestina/tests/access_*.rs` and
  `celestina/tests/nm_secret_*.rs`;
- what a landing runs: a `*-production.sh`, or `smoke*.sh`
  script of any project, every file under a project's `scripts/smoke/`, and
  every file under `celestina/scripts/` (the nest helpers, the probes and the
  fakes the smoke runs);
- the guards and the landing: `scripts/*.py` and `scripts/*.sh` at the
  repository root, `scripts/fixtures/`, `scripts/documentation-errata.tsv`,
  `scripts/landing-tiers.toml`, `.githooks/`, `.github/`;
- the rules themselves: `docs/projects.toml`, any `AGENTS.md`,
  `CONTRIBUTING.md`, `docs/contracts/`, `docs/governance/`, `docs/standards/`.

The ratchet baselines (`scripts/*-baseline.tsv`) are not sensitive.

`scripts/landing-tiers.toml` holds this list as glob patterns for the
landing's tier; a test of `scripts/test-land-unit.py` keeps the two equal.

## Deliveries

A ledger unit is a delivery, and a program is one delivery. A program is
everything one request needs: an application moved or written from nothing,
a feature, a change to the shell. It is split into chunks, and it lands
once, when every chunk is done.

- Only a delivery has a ledger row, the full checks
  (`scripts/session-checks.py`), a final review and a landing. Each happens
  once, with every chunk of the delivery done.
- A chunk is a commit on the delivery's branch, in one session worktree. It is
  checked with `cargo check -p <crate>` and the filtered tests of the module
  it touches. It has no checks run, no reviewer and no landing of its own.
- No smoke, nest or nest capture is part of a chunk, a delivery or a landing.
  A nest is for a spike or a design prototype; anything else of the kind
  waits for the author to ask ([Landing tiers](#landing-tiers)).
- There is no landing in the middle. What the toolkit lacks and the
  application that needs it are chunks of the same delivery, on the same
  branch: the base is not a delivery of its own.
- A second landing exists in two cases only. Separate work the author asked
  for on the way, which is not part of the program, is its own delivery. The
  switch of the installed binary with the removal of the old build is its
  own delivery, on the author's word after the author's validation.
- A plan states its chunks and its landings. A plan with any other landing
  waits for the author's answer before it is executed; a reason written in
  the plan is not that answer.
- A plan's design and plan documents land as a text change (below) or with
  the delivery; they are never a delivery of their own.
  The ledger row of a delivery lands with that delivery.

The landing prints how many times the checks ran in the unit's worktree; the
evidence explains a number above 3.

## Session cost

Every turn of a session sends its whole context again, and every subagent
starts with a fixed context of its own before it reads a line. The cost of a
delivery is its turns times its context, far more than its builds: measured
over 47 delivery sessions on 2026-12-16, 41% of the working time was the
model's turns and 36% was waiting for subagents and background tasks; checks,
builds, smokes and landings together were 15%.

- Group commands. Independent reads and searches go in one call, and a
  sequence whose steps do not need a decision between them is one command.
- Read what the work needs. The mandatory preflight is the list in the root
  `AGENTS.md`; `docs/contracts/landing.md` is for the session that lands, at
  the moment it lands.
- A subagent is for a chunk that writes code, or for the final review. A
  search, a check or a question the session can answer in a few calls stays
  in the session.
- A subagent's brief carries what it needs: the chunk's text from the plan,
  the files, the rules that apply and the commands to run. It names what not
  to read: a chunk's subagent does not land, so it reads neither the landing
  contract nor the ledger, and it writes no plan.
- A session that implements a delivery with several chunks gives the larger
  ones to subagents, so its own context holds the plan and the diffs, not
  every file a chunk read.

## Text changes

A change that is only text is not a unit. It has no ledger row, evidence
file, inventory or version, and no landing by `scripts/land-unit.py`: its
record is its commit.

```sh
python3 scripts/land-text.py <branch> --summary "Imperative sentence"
python3 scripts/land-text.py <branch> --summary "Imperative sentence" --check
```

Text is every `.md` file, and the documents and pictures under a `docs/`
directory (`.txt`, `.html`, `.css`, `.png`, `.jpg`, `.jpeg`, `.webp`, `.svg`).
The rule files are text (an `AGENTS.md`, `CONTRIBUTING.md`, `docs/standards/`,
`docs/contracts/`, `docs/governance/`): for a text change the sensitive-path
list above does not apply. Never text, wherever it lives, because a build, a
guard, a test or the landing reads it: `docs/projects.toml`, an active plan
and its ledger (`docs/plans/active/`), inventories, everything under the
root `scripts/`, `.githooks/` and `.github/`, and every `fixtures/` or
`tests/` directory. A link, a submodule and an executable file are not text
either. `scripts/landing-tiers.toml` holds both lists (`text`, `text_never`).
A branch with one path that is not text, or that changes an input of a
registered project, is refused whole and lands as a unit.

The tool runs from the canonical checkout. It squashes the branch onto
`origin/main` in a temporary worktree, runs the documentation and language
contracts there, makes one commit `suite-maintenance: <summary>` under the
commit hooks, pushes it, fast-forwards `main` and removes the branch with its
clean session worktree. It reads the branch once: a commit made on it later
is not landed, and the branch then stays. It refuses while a landing is open.
`--check` stops before the commit. Exit 3 means the commit is on
`origin/main` and a local step after the push failed; the message says what
to do by hand.

A session edits text in a session worktree as it edits code; the author
requests the landing of text as of anything else.

## Light units

A unit is light when all three hold:

1. its kind is `maintenance` or `bug`;
2. it changes at most 150 lines, added plus deleted, outside documents,
   lockfiles and ratchet baselines (`git diff --numstat origin/main...`,
   leaving out `*.md`, `Cargo.lock` and `scripts/*-baseline.tsv`);
3. it touches no sensitive path.

The session sizes the unit before it starts and writes `light unit` in the
`Scope` line of its evidence. It measures the unit again before the review
round and gives that line count in the evidence. A unit that stops qualifying
becomes an ordinary unit from that point: the session says so and follows the
ordinary rules for what remains.

A light unit:

- has no design and no task-plan document; its ledger row describes it;
- is implemented by the session itself, without subagents;
- records its evidence from
  [the short template](../templates/evidence-light.md): at most 40 lines
  before the section the landing appends, with commands, exits and limits,
  and no narrative or review history;
- takes one review round;
- when it changes something visible, links its approved preview from its
  evidence (see "Visible changes" in the root `AGENTS.md`).

Everything else is ordinary: the ledger row, the inventory, the version rule,
and the landing's build and verification at the unit's tier.

## Landing tiers

The light unit is the session's rule: how it plans, implements and reviews.
The tier is the landing's: how much of the shell's verification the landing
runs. `scripts/land-unit.py` computes the tier from the unit's own diff
against its fork from `main` (paths main brought and the landing's own
writes, the version bump and the history row, left out), prints it with its
reason and writes it in the evidence's Landing section. `--tier` raises it,
never lowers it. The first rule that holds decides:

| Tier | When | The shell's verification |
|---|---|---|
| critical | any changed path is sensitive | build, fmt, guards, clippy, tests, the lock checks and the artifact tool's tests |
| documents | only documents, and no registered project's production or verification input | no build, no verification, no deploy |
| small | kind `bug` or `maintenance`, at most 150 counted lines, at most one zone | as critical without the artifact tool's tests; clippy and the tests skipped when the session's check stamp matches the tip |
| large | kind `milestone` or `release`, and a zone new to the base or three zones or more | as critical without the artifact tool's tests |
| medium | everything else | as large |

Lines are counted as for a light unit, every document left out. A zone is a module under
`celestina/src`, a crate under `celestina/crates` or `celestina-rs/crates`,
the style's icons, fonts or tokens, or else a path's first two segments; tests,
examples and ratchet baselines add none. A change to a `Cargo.lock` is a
dependency change, so the unit is at least medium. `scripts/landing-tiers.toml`
holds the lists.

No tier runs a smoke, and no landing starts anything in the background. A
landing waits for smoke phases in two cases only:

- `--smoke ID[,ID...]` names them, at any tier but documents;
- the unit changes a security path: it waits for the blocking phases.

The security paths are `security` in `scripts/landing-tiers.toml`: the lock,
polkit, PAM, the keyring, the portal access dialog, the NetworkManager
secret agent, secrets and the greeter, with their source guards (the first three groups of the sensitive
paths above). The blocking phases
are `blocking_phases` there (`polkit`, `keyring`, `access`, `clipboard`, `energy`,
`cutover`, `notify`, `bar`: security and startup). The landing hands the
phases to the shell's verification in `CELESTINA_SMOKE_ONLY`, with `none` for
no phase.

Nothing else starts a smoke or a nest: not a session, not a delivery, not a
landing. The author asks for one by name: some phases
(`celestina/scripts/smoke.sh --binary PATH --only ID[,ID...]`), the full
smoke, or the full verification of `main` (below). A session that was not
asked says in its evidence that no smoke ran.

Each `celestina/scripts/smoke/ID.sh` still declares the paths it exercises in
a `# smoke-paths:` line of its head, and `shared` in
`scripts/landing-tiers.toml` lists the paths every phase may exercise. No
landing reads this map. `scripts/check-smoke-paths.py`, part of
`check-architecture-contract.sh`, keeps it whole for a smoke run by hand:
every id of `blocking_phases` is a phase file, every file of
`celestina/scripts` that a `full_smoke` file names is in `full_smoke`, every
zone under `celestina/src` and `celestina/crates` is claimed by a phase or
listed in `shared`, and every phase that runs a module claims whole each
module it uses (`crate::other`, grouped imports included, test code left out).

A session runs the shell's fast checks with
`python3 scripts/session-checks.py celestina` (`celestina/AGENTS.md`, "Local
verification") and Cuprita's with `python3 scripts/session-checks.py cuprita`
(fmt, clippy and the tests of the package, from `cuprita/`), and Hematita's
with `python3 scripts/session-checks.py hematita` (the same three, from `hematita/`),
and Selenita's with `python3 scripts/session-checks.py selenita` (the same
three, from `selenita/`).
Each run, passed
or failed, adds a line to `target/session-checks-runs.jsonl` of the worktree
(project, tip, exit code, seconds, whether it stamped) and ends with
`session-checks: run N in this worktree`; the record lives under `target/`, so
it is no input of the stamp. A unit's evidence states the last N it saw before
landing, because the landing writes the evidence before it closes the worktree.
The landing counts the same valid lines when it closes the worktree and prints
the count (see the [landing contract](../contracts/landing.md)); the count
sums every project the unit checked, and a count above 3 is reported, not
refused. Cuprita's stamp is written the same way and is not yet read by
`cuprita/scripts/verify-production.sh`. `session-checks.py` builds in `target/session-checks` under the worktree's
root, never in the shared session target: Cargo judges a crate fresh by file
times, not content, so a worktree whose files are older than another
worktree's build would check that worktree's crates. The first run in a
worktree therefore builds cold (minutes), and the variables that change what
Cargo compiles (`RUSTFLAGS`, the wrappers and their kin) are dropped for the
checks. When fmt, clippy and the tests all pass and the inputs did not
move while they ran, it writes an empty check stamp named by their digest in
`$XDG_STATE_HOME/celestina/check-stamps/celestina/` (`~/.local/state` by
default). The digest covers the shell's production fingerprint, its
verification fingerprint (which holds `celestina/clippy.toml`), the
toolchain and the scripts that define the checks and the version slice
(`session-checks.py`, `version_tool.py`, `version_contract.py`), with
`celestina/Cargo.toml` and `celestina/Cargo.lock` read without the
`celestina` package's version, so the bump of a `bug` keeps the stamp; every
other byte counts. At a small landing,
`verify-production.sh` asks `production_artifact.py stamp celestina` for the
tip's stamp; with it, clippy and the tests are
skipped and the scope records `lint=stamp:<digest>`. A rebase over another
shell landing changes the digest, so the stamp misses and they run. The
script refuses outside a session worktree and in the canonical checkout, and
deletes stamps older than 14 days.

The stamp has limits. The session's clippy runs in the dev profile and the
landing's in release, so a lint that only release code trips is seen by the
landing alone; both run the tests in the dev profile. Tests that skip themselves when a host
tool is missing (`dbus-daemon`, `/usr/bin/niri`) pass empty in a session
without it and still stamp. An edit made and undone while the checks run is
not seen. The checks drop the environment variables that change the
compiler, its flags, the profile, the target, the test runner or the clippy
configuration, but the worktree's own `.cargo/config.toml`, which
`scripts/worktree.sh` writes, is read and is not in the digest. The stamp is a local file, trusted as the artifact manifest is:
anything that can write the state directory can forge one. Nothing
checks these limits after the fact unless the author starts the full
verification of `main` (below). A stamped small landing's artifact also
records `lint=stamp:<digest>`, so the next landing whose tier needs more
(medium and above) verifies again with clippy in release and the tests, and
the `celestina` CI workflow runs the three checks on `main`.

Only the shell's verification reads the tier; under the documents tier no
project's verification runs. A landing verifies what the unit reaches and no more: a project
that only depends on the change skips formatting and lint, the shell and the
`celestina-rs` workspace lint and test the crates the change touches and the
crates that depend on them,
a frozen project is left alone unless the unit changes its own roots, and
the suite's guards run once per landing, not once per project
([landing contract](../contracts/landing.md), steps 6 and 7). What the shell's verification ran is recorded beside the
artifact, and a later landing whose tier needs more verifies again. The
manifest still says `verified` after a partial verification, so a
`complete-production.sh` run by hand accepts it; only `land-unit.py` reads
the difference.

### The full verification of `main`

No landing starts it. On the author's word, `land-unit.py --followup-start`
writes the commit of `main` to `requested` in
`$XDG_STATE_HOME/celestina/followup/` and starts
`scripts/followup-verify.sh` with
`systemd-run --user --collect --nice=19 -p IOSchedulingClass=idle`. The script
builds and verifies that commit at the critical tier with the full smoke
(clippy in release, the tests, the artifact tool's tests) in its own
persistent worktree, `<parent>/CELESTINA.followup/`, and never deploys. It
waits while a landing runs before its smoke; a landing that starts after that
smoke began waits for the nest lock when it has phases to smoke. The nest
opens as a window in the live session. A step that fails runs once more; a
second failure is `failed`. A missing environment (`niri` not on `PATH`, no
Wayland socket), a missing tool, the nest lock's timeout or lost holder, or a
signal is `inconclusive`, which proves nothing either way. Each result names
its reason.

The next landing's `preflight` prints every `failed` result not yet
acknowledged, and the landing goes on. A failure means `main` is broken in a
way the landings did not see: open a corrective unit, then run
`land-unit.py --followup-ack <sha>`. `land-unit.py --followup` prints the
state; a request whose run died without a result is not started again. The
tree's `celestina/target` costs up to a second shell cache: a target over
80 GiB is removed after the run and copied again (by reflink) on the next.
The contract is in
[the landing contract](../contracts/landing.md#the-full-verification-of-main).

## Review rounds

A round is one independent review of the unit's diff, followed by its fixes.
Every unit takes at least one. Beyond that these are caps, not targets, and
each later round reads only the fixes of the one before:

| Unit | Rounds at most |
|---|---|
| Light | 1 |
| Ordinary, off the sensitive paths | 2 |
| Touches a sensitive path | 3 |

After the last round, a finding that is a defect in what the unit set out to
do is fixed and checked by the session, with no further reviewer. Any other
finding becomes a backlog entry in the owner's plan or a line under
`Follow-up` in the evidence. More rounds need the author's request.

Evidence records what ran, not the review: one line gives the rounds, the
findings fixed and the findings deferred.
