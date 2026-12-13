# Contributing to Celestina

This monorepo is one Git history and several products with independent
boundaries. These rules apply equally to people and agents.

## Minimum context

Before proposing, changing, or reviewing:

1. Read the root and nearest local `AGENTS.md`.
2. Read the applicable `README.md`, `STATUS.md`, `ROADMAP.md`, and
   `VALIDATION.md`.
3. Read the active plan ledger when one exists.
4. Inspect `git status`, consumers, manifests, and guards in the checkout.
5. Search for equivalent contracts with `rg` or `rg --files` before creating
   another.

The source map is [docs/README.md](docs/README.md), the project registry is
[docs/projects.toml](docs/projects.toml), and repository language is defined by
[docs/standards/language.md](docs/standards/language.md).
Product commit kinds and SemVer history are defined by
[docs/contracts/versioning.md](docs/contracts/versioning.md).

## Language and technical level

Development truth is English and product copy is Spanish; the boundary is in
[the language standard](docs/standards/language.md). Agents speak to the author
in Spanish unless asked otherwise. Work with expert Rust, modern C++, Qt 6, QML, and CXX-Qt
judgment: verify ownership, lifecycle, thread affinity, Qt models/signals, QML
registration, FFI, errors, consumers, and toolchain before deciding.

## Authority and scope

- An audit authorizes reading and diagnosis only.
- A fix authorizes the minimum correction, tests, documentation, and canonical
  deployment of the affected app.
- A plan or document never expands authority granted by the author and
  applicable `AGENTS.md` files.
- Local `AGENTS.md` files only add restrictions.
- Verify does not install or activate. Completing a bug or milestone deploys
  verified bytes through `complete-production.sh`; replacing the live shell or
  another live-session mutation still requires an explicit request.

See [change-policy.md](docs/governance/change-policy.md).

## Two delivery lanes

`ROADMAP.md` contains implementation, required documentation, and
agent-executable evidence. Implementation closes when its automated exit is
satisfied; a pending manual check does not keep it open.

Author-run checks live in `VALIDATION.md` with independent IDs and states. A
manual failure creates a linked remediation unit; it never inserts code work
into the validation queue or rewrites the closed milestone.

## Plans and monorepo ledger

Every active plan has a change ledger. Before editing, its active unit declares:

- commit prefix;
- stable paths, areas, or symbols;
- provisional diffstat placeholder;
- intended change;
- expected automated evidence;
- related author validation, if any.

Update the ledger when scope or status changes. Line numbers may supplement but
never replace stable locations. The ledger is the cross-session hand-off. A
light unit needs the ledger row and no other plan document; see
[the verification standard](docs/standards/verification.md#light-units).

An `active` or `blocked` roadmap names exactly one `Active implementation
checkpoint` and has one active plan with the same owner and checkpoint. For
`planned`, `idle`, or `done`, the field is `none`. A plan without that link is
orphaned. Each plan has a unique immutable `Plan ID` before its first inventory
commit; prefer a durable basename without the date prefix.

Local plan units use only their owner's primary prefix. Component prefixes are
for atomic code/manifest commits that do not close a ledger unit. Only suite
plans use `suite:`.

## Closing a unit

Work on a unit in a session worktree opened with `scripts/worktree.sh`; declare
and keep its ledger row current there. Before a unit becomes `done`:

1. Run its complete agent-executable exit.
2. Link the dated evidence record under the owner's `docs/evidence/` from the
   row's `Automated evidence`.
3. Request the landing; `scripts/land-unit.py` computes the inventory, the
   diffstat and the links.

The landing sets the row to `done`, links
`<owner>/docs/inventories/<plan-slug>/<unit>.numstat.tsv`, or root `docs/` for
suite work, from `Files / areas`, and records the exact `N files, +X/-Y`; see
[the landing contract](docs/contracts/landing.md).

The inventory contains:

- `Base revision<TAB><40 hex>` using the `HEAD` immediately before the unit;
- one or more narrow `Pathspec<TAB>path` boundaries;
- `added<TAB>deleted<TAB>content<TAB>path` rows for every changed path;
- the plan, evidence record, and its own `self` row;
- final SHA-256 values, `deleted`, `-/-` for binary numstat, and `0/0` for
  mode-only changes.

Every row and every Git change inside the Pathspec union must match. Only a
`suite:` unit may use `Pathspec<TAB>.`. Boundaries must fit the registered
prefix. The primary project prefix includes its tree, associated crates, and
exact workspace manifests. A component prefix includes only component roots and
those manifests, never plans or evidence.

Before commit, `scripts/check-staged-units.py` compares staged paths, numstat,
and SHA-256 with the inventory union, and `scripts/check-code-headers.py`
refuses an added source file without a header comment: the code map
(`scripts/code_map.py`) describes every file by that header. After commit, the inventory's base must be
the direct parent of the single commit containing code, plan, evidence, and
inventory.

Tracked inventories are immutable. Never edit, move, rename, recalculate, or
reuse one. Later corrections get new units and inventories. Units in one plan
may share only their host plan path; each keeps separate exact Pathspecs,
inventory, and evidence.

All uncommitted `done` units in one plan form one atomic batch. Do not commit the
shared plan with only part of that batch.

## Archiving

Archive a completed plan by moving only it from `plans/active/` to
`plans/archive/` without changing basename, checkpoint, Plan ID, units, or
links. Evidence and inventories stay at stable roots. If the move needs a
separate traceable commit, first add an administrative ledger unit and new
inventory; never rewrite an old one.

## Build, verify, and deploy

Each buildable project registers separate entries for:

- one canonical production build;
- verification of those exact bytes without installation/activation;
- deployment of the current verified artifact;
- installed-byte status;
- for deployable apps, one `complete-production.sh` that chains the exit.

Do not clean caches or rebuild release between verify and deploy; the landing
removes the debug builds from the build trees only after deploying. Shell
completion updates its bundle but activation remains separate. See
[production-artifacts.md](docs/contracts/production-artifacts.md).

An application's QML is compiled into its binary, so changing it, even a
colour in `CelestinaTheme`, needs a build before the installed application
shows it. While iterating on QML, run the application with
`scripts/qml-dev.sh <app>` instead: it lays the source QML out as an import
tree and starts the installed binary on it, so each change needs only a
restart. It reads the module the last release build generated and is never a
delivery path; Rust or C++ changes, and a new QML file, image or font, still
need a build. See
[Development QML](docs/contracts/production-artifacts.md#development-qml).

## Git and commits

Do not commit or push without an explicit request. When requested:

1. choose the one unit its session branch carries; a landing lands one unit
   per commit;
2. keep unrelated work off that branch, because the landing commits the
   branch's whole diff against `origin/main` and compares its inventory with
   the index itself;
3. separate projects unless the unit is genuinely cross-suite;
4. keep the single ledger base prefix and use
   `<prefix>-<bug|milestone|release|maintenance>: <English imperative>`;
5. leave the version alone: for a product bug, milestone or release, the
   landing applies the exact SemVer transition and appends the version-history
   row; maintenance changes leave both untouched;
6. request the landing: `python3 scripts/land-unit.py <branch> --kind <kind>`
   from the canonical checkout runs the version, staged-inventory and
   commit-scope guards itself;
7. let the landing include code, version declarations, history, plan,
   inventory and evidence in its one commit.

Finish merges before closing delivery units. Enable local hooks with
`git config core.hooksPath .githooks`.
