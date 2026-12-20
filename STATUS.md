# Suite status

- **Updated:** 2026-11-25
- **Current focus:** the Celestina shell is the shell of the author's niri
  session since 2026-11-24, when the author switched the session over and
  Noctalia stopped being started; the shell's parity program, CEL-2, is
  complete: CEL-2-M landed as celestina 1.14.0, and CEL-2-M-LOCK-POLKIT
  turned the lock and the polkit agent on by default in 1.15.0. Every RSH-1 and
  DEV-1 suite row has landed and both plans are archived. The suite's active
  checkpoint is TRK-1, the standing plan for the documents of the shell's
  standing tracks
  ([TRK-1](docs/plans/active/2026-11-25-cel-tracks-docs.md)). All project work
  follows each local roadmap
- **Implementation checkpoint:** TRK-1
- **Author-validation checkpoint:** VAL-GOV-1

## Completed governance migration

GOV-1 replaced the mixed README/ROADMAP/agent notes with one neutral
documentation system and separate homes for current status, implementation,
author validation, decisions, discussions, evidence and history.

The completed execution plan and persistent commit inventory are in
[docs/plans/archive/2026-08-03-repository-governance.md](docs/plans/archive/2026-08-03-repository-governance.md).
Manual acceptance is tracked independently in [VALIDATION.md](VALIDATION.md).

## Completed governance alignment

GOV-2 closed the gaps an audit of GOV-1 found between the written contract and
the tools: the guard chain emitted Spanish the language guard could not see, the
architecture ratchet could not be lowered in the commit that earned the
reduction, `agent-context.py` omitted the standards local contracts require,
product changes had no durable commit-kind/SemVer link, and several documents
described commands and CI jobs the checkout does not have.
Its unit, exclusions and exit are in
[the archived GOV-2 plan](docs/plans/archive/2026-08-03-guard-contract-alignment.md).

Four items were deliberately left out because they change how the author works
and need an accepted decision first: hardening the language detector, requiring
inventories for project-prefixed source commits, defining proportionality for
`complete-production.sh` across shared-crate consumers, and collapsing the
ledger rules currently written in five documents.

## Active cross-project work

BLD-1 (opened 2026-12-12; its units are rows of [TRK-1](docs/plans/active/2026-11-25-cel-tracks-docs.md)) measures the
build and test cost of the shell and Cuprita, writes the compile rules for sessions, and then moves
the shell and the Rust applications into one workspace under
[ADR 0017](docs/decisions/0017-one-workspace-and-compile-rules.md).

LIQ-1 (2026-12-20, row of [TRK-1](docs/plans/active/2026-11-25-cel-tracks-docs.md)) replaces the
tinted glass with the liquid glass material and adds Cuprita's `Material` section. It needs the
Melibea fork's U12 to show; switching waits for the author
([the niri notes](celestina/packaging/niri/README.md)).

## Completed cross-project work

DEV-4 (2026-12-02 to 2026-12-03) made a landing cost what its change costs: its
first unit counts the shared Cargo workspace manifests for an app only in the
part its build reads, its second picks the landing's tier from the unit's
diff, its third runs only the smoke phases a unit's paths reach, and its
fourth lets a small unit skip clippy and the tests its session passed, and
its fifth verifies `main` in full in the background after a cheaper landing;
the ledgers are [DEV-4-A](docs/plans/archive/2026-12-02-landing-tiers.md),
[DEV-4-B](docs/plans/archive/2026-12-02-landing-tiers-b.md),
[DEV-4-C](docs/plans/archive/2026-12-02-landing-tiers-c.md),
[DEV-4-D](docs/plans/archive/2026-12-02-landing-tiers-d.md) and
[DEV-4-E](docs/plans/archive/2026-12-02-landing-tiers-e.md).

GRT-1 registered on 2026-12-02 the shell's greeter binary and the
`celestina-greetd` crate, and listed their paths as sensitive; the ledger is
[the archived plan](docs/plans/archive/2026-12-02-greeter-registration.md).

DEV-2 added `land-unit.py --smoke` on 2026-11-25: a unit of a series lands
with only its smoke phases and the series' last unit with the full smoke; the
ledger is [the archived plan](docs/plans/archive/2026-11-25-landing-smoke-phases.md).

VIS-1 added on 2026-11-25 the rule that a visible change starts with a
faithful preview the author approves, in the root `AGENTS.md`; the ledger is
[the archived plan](docs/plans/archive/2026-11-25-visible-change-preview.md).

ARC-2 archived STYLE-G7 on 2026-11-25, recording `STYLE-G7-K` as delivered
by `1e30380a` and `STYLE-G7-J` as obsolete; the ledger is
[the archived plan](docs/plans/archive/2026-11-25-style-g7-archive.md).

ARC-1 archived, on 2026-11-25, four project plans whose rows were all done:
CEL-2, CUP-1, GRA-H1 and RS-H1. The ledger is
[the archived plan](docs/plans/archive/2026-11-25-plan-archives.md).

DEV-1 made suite development faster (2026-11-24 to 2026-11-25). The session
build cache has a cap of 40 GiB and a landing closes the landed unit's
worktree (`DEV-1-A`); the agent preflight reads a `now` tier with a byte budget
instead of every document, 27.7 KB instead of 368 KB for the shell
(`DEV-1-B`); a light unit and a cap on review rounds are defined in
`docs/standards/verification.md` (`DEV-1-C`); and the shell's smoke files are
verification inputs and sensitive paths (`DEV-1-D`). The shell's own plan
carried the smoke in phases and its order. The ledger is
[the archived plan](docs/plans/archive/2026-11-24-dev-speed.md) and the decision
is [ADR 0013](docs/decisions/0013-development-speed.md).

RSH-1 moved the halted Qt shell to `celestina-qt/`, registered a Rust shell at
`celestina/` and made the shared style tokens data that QML and Rust both read;
every suite row has landed, and the shell's own program, CEL-1, landed its last
unit, CEL-1-H, as release 1.0.0 (`00c6d0bb`). The same ledger then carried the
suite units of the shell's parity program, CEL-2 (its opening, the salvage
list, the documents the `celestina:` scope cannot carry, the CI fixes and the
retirement of the Qt shell). CEL-2 is complete: every unit of its plan is
`done`: CEL-2-M (`b99a22b4`, celestina 1.14.0) after the author's cutover of
2026-11-24, then CEL-2-M-LOCK-POLKIT (`c83807be`, 1.15.0), which put the lock
and the polkit agent among the duties on by default; the shell's own plan
awaits its archive. The
halted Qt/QML shell left the tree on 2026-10-24 (CEL-QT-REMOVE) and is a
retired project. The plan is archived (closed 2026-11-24). The ledger is
[the archived plan](docs/plans/archive/2026-10-14-rust-shell.md).

PRV-2 fixed what the first live use of the capture preview showed: the
preview's niri rule (Qt appends the display name to the title), its
sharpness, Fluorita's toolbar cut off, `S` capturing every monitor, and the
recordings folder renamed `Grabaciones`; Selenita landed its fixes at 1.1.1
and Fluorita at 1.7.1. The suite ledger is
[the archived plan](docs/plans/archive/2026-10-10-preview-fixes.md).

PRV-1 added the capture preview: after every capture or finished recording,
Selenita shows the result in the corner of the screen, where it can be dragged
out as a file or clicked into a floating Fluorita editor that saves both
versions or only the edited one and can trim a video; niri's two window rules
in the author's configuration place both windows. The two applications meet
only at `org.celestina.Fluorita1.Edit` and `org.celestina.Selenita1.Adopt`,
fixed in [ADR 0012](docs/decisions/0012-suite-conventions.md#follow-ups). The
suite ledger is
[the archived plan](docs/plans/archive/2026-10-10-capture-preview.md).

EXT-1 added two applications in the suite's grammar: Calcita, the PDF viewer,
and Selenita, the screen capture and recording tool, each registered by a suite
unit and built by its own ledger to 1.0.0. The suite ledger is
[the archived plan](docs/plans/archive/2026-10-09-reading-and-capture.md).

CONV-1 makes the first-party applications behave as one system: one
claim-first activation interface in `celestina-core` served by every
application, one appearance file, open-with inside the suite and
drag-and-drop between the applications. The ledger is
[the archived plan](docs/plans/archive/2026-10-09-suite-conventions.md).

AUD-1 carries the program of the 2026-09-26 monorepo audit: 184 findings
after de-duplication, 6 Critical, 78 Important and 100 Minor. The pure Rust
layer is strong; the problems sit at the edges: hostile input from files and
the network, the "never lose the source" promise, blocking IO on the Qt
thread, and a delivery pipeline whose CI has been red since 2026-09-25. The
suite plan carries the pipeline and cross-suite rows (`AUD-1-A` to
`AUD-1-F`); each affected project carries its own rows, in a new hardening
plan (Siderita, Hematita, Grafita, Fluorita, the Rust workspace) or as new
rows of its active plan (CelestinaStyle, Magnetita, Magnetita Android; the
Celestina shell's rows were withdrawn when the author halted the shell on
2026-09-27, see [Halted projects](AGENTS.md#halted-projects)). Only documentation-only suite units land from a container without
Qt, libmpv or the Android SDK; every other unit is prepared on its own branch
and landed by the author in program order. The findings and rulings are in
[the audit evidence](docs/evidence/2026-09-26-monorepo-audit.md) and the
ledger in [the archived plan](docs/plans/archive/2026-09-26-monorepo-hardening.md).

LND-1 moves the closure of a unit (inventory, ledger closure, version bump and
production build) from the session to a landing step that runs on the current
`main`, so sessions prepared in parallel worktrees no longer wait for each other
or reseal by hand. The build order, exclusions and ledger are in
[the archived plan](docs/plans/archive/2026-09-25-seal-at-landing.md).

LNG-1 makes product copy Spanish and leaves development truth English. The
standard listed "canonical UI copy" among the things English governs, and that
was enforced, so a Spanish desktop acquired an English media library. The
reasoning is in
[ADR 0007](docs/decisions/0007-spanish-product-copy.md); the unit is in the
[archived plan](docs/plans/archive/2026-08-04-spanish-product-copy.md).

ACT-1 amends the one activation-contract bullet that named Gallery and Music as
fixed standalone surfaces. The author specified the standalone library as a
sidebar of the folders they mapped, and the shipped two-tab surface contradicts
that; the projections themselves are unchanged and the embedded Siderita
surface is explicitly untouched. The reasoning is in
[ADR 0006](docs/decisions/0006-source-first-library-navigation.md) and the unit
is in the
[archived plan](docs/plans/archive/2026-08-04-source-first-library-navigation.md).

## Current truth boundary

The checkout and reproducible verification are authoritative for implemented
behaviour. Root and project documents now follow the registered taxonomy;
pre-migration detail is explicitly historical and is not current instruction.

## Delivery state

| Area | State | Canonical reference |
|---|---|---|
| Governance foundation | complete | archived GOV-1 plan |
| Project document migration | complete | root/project canonical documents and histories |
| Reusable production artifacts | entries complete for every project registered in [docs/projects.toml](docs/projects.toml); the Qt shell's left with its tree when CEL-QT-REMOVE retired it | production evidence |
| Registry-backed guards and commit policy | complete | production/documentation/architecture/hook fixtures |
| Product version convention | complete | registered sources, typed commits and append-only history |
| Repository language | canonical rules and current guard success output are English; legacy diagnostics and code/UI debt remain ratcheted | language standard and guard |
| Vendor-specific bootstrap removal | complete | documentation inventory guard |

Artifact currency is not a status claim and is never recorded here: it changes
whenever a registered input or guard changes. Reproduce it instead, per project:

```sh
PROJECT/scripts/status-production.sh
```

Legacy language debt is likewise reproduced, not transcribed:

```sh
python3 scripts/check-language-contract.py
```

## Blockers

No governance blocker is recorded and no project is halted. The Qt/QML
shell the author halted on 2026-09-27 was removed from the tree on
2026-10-24 and is registered as retired; the last Qt, QML, C++ and CMake
remnants (style module, guards, standard) left on 2026-12-20 (`QT-RETIRE-1`). Its history is in
[Halted projects](AGENTS.md#halted-projects). Product-specific blockers live
only in their project status documents.

## Evidence

The evidence of the active program is in
[the audit evidence](docs/evidence/2026-09-26-monorepo-audit.md) and in the
records its ledger rows link; the tooling unit `AUD-1-F` is in
[the tooling-integrity evidence](docs/evidence/2026-09-26-tooling-integrity.md).
Whether each artifact is current is reproduced with `status-production.sh`, as
above, and never transcribed here. The earlier GOV-2 record, including its
seven-manifest verification of that time, stays in
[the GOV-2 evidence](docs/evidence/2026-08-03-guard-contract-alignment.md) as
history; it is not the current state of any artifact.
