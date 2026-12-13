# Celestina suite implementation roadmap

- **Status:** active
- **Active implementation checkpoint:** TRK-1
- **Author validation:** `VAL-GOV-1` in [VALIDATION.md](VALIDATION.md), independent

This file contains only cross-project implementation. Each project's
`ROADMAP.md` is canonical for its own work. Manual Wayland, hardware, visual and
assistive-technology checks live in the corresponding `VALIDATION.md`; they do
not keep an implementation checkpoint open.

The detailed suite roadmap that preceded this structure is preserved in
[history](docs/history/suite-roadmap-through-2026-08-03.md).

## GOV-1 — Neutral repository governance and delivery

**Hypothesis:** an unfamiliar agent can discover the correct rules, current
state, implementation unit, author-only checks, commit scope and production
artifact command without relying on a provider-specific file or prior chat.

**Tangible outcome:** one documented source-of-truth system, short local agent
deltas, reusable verified artifacts and registry-backed guards across every
project.

- [x] Establish governance, standards, contracts, decisions, templates and the
      machine-readable project registry.
- [x] Migrate root and project README/STATUS/ROADMAP/VALIDATION/AGENTS documents,
      preserving detailed completed work under history.
- [x] Standardize build, verify, status, deploy and shell activation commands so
      verification and deployment consume the same production artifact.
- [x] Make the persistent change ledger and strict registered commit prefixes
      enforceable without session context.
- [x] Add deterministic agent-context and documentation-contract checks with
      positive and negative fixtures, then run them in CI.
- [x] Standardize canonical repository content on English, keep author dialogue
      in Spanish, and ratchet remaining legacy code/UI language debt downward.
- [x] Remove the tracked vendor-specific instruction symlink and stale
      references without touching registered worktrees.

The exact build order, exclusions, commit inventory and results live in the
[archived plan](docs/plans/archive/2026-08-03-repository-governance.md) and
[evidence record](docs/evidence/2026-08-03-repository-governance.md).

## GOV-2 — Align the guards with the contract they enforce

**Hypothesis:** the mechanical gaps found by auditing GOV-1 and the author's
accepted typed-version convention can share one coherent guard boundary because
both are interpreted from the same committed registry and staged delivery.

**Tangible outcome:** a green run of every guard and fixture suite prints
English only; a project commit that shrinks a guarded file is accepted together
with its baseline row; `agent-context.py` prints the standards local contracts
require; typed product commits advance exact SemVer declarations and append
durable history; and no root document describes a workflow, exit command or CI
job the checkout lacks.

- [x] Translate every changed unratcheted guard and production entry point that
      emitted Spanish, and lower or remove each baseline row whose measured
      debt was eliminated by the translated sections.
- [x] Register `commit_policy.shared_ratchet_files` so a shrunk guarded file and
      its ratchet row land in the same commit instead of publishing a revision
      whose own architecture guard is red.
- [x] Register `suite.shared_rules` and print it from `scripts/agent-context.py`
      so the deterministic context is complete, not merely sufficient.
- [x] Correct ADR 0001, the CI contract map, every stale project exit command,
      the shell plan's deployment wording and the volatile claims in the root
      `STATUS.md`.
- [x] Adopt `bug`, `milestone`, `release` and `maintenance` commit kinds,
      register the six current product version sources, and enforce exact
      SemVer/history transitions without inventing retrospective releases.
- [x] Close the single ledger unit with its inventory and evidence record
      when the author requests the commit.

The remaining exclusions are deliberate and each needs an accepted decision first:
hardening the language detector (it would force a re-based ratchet), requiring
inventories for project-prefixed source commits, defining proportionality for
`complete-production.sh` fan-out across shared-crate consumers, and collapsing
the ledger rules that are currently written in five documents. They are recorded
in [the archived plan](docs/plans/archive/2026-08-03-guard-contract-alignment.md).

## ACT-1 — Source-first standalone library navigation

**Hypothesis:** the activation contract can name the configured media source as
the standalone library's top-level axis without weakening any invariant it
already enforces.

**Tangible outcome:** the contract describes Gallery and Music as catalogue
projections a selected source resolves to, an accepted ADR records why, and the
Fluorita implementation plan is authorized against a contract it does not
contradict.

- [x] Record the accepted decision and its index row.
- [x] Amend the single behavioural-invariant bullet naming the standalone
      surfaces, leaving the gesture mapping and embedded-surface boundary
      untouched.

The build order, exclusions and ledger are in the
[archived plan](docs/plans/archive/2026-08-04-source-first-library-navigation.md).
The product work it unblocked is owned by
[fluorita/ROADMAP.md](fluorita/ROADMAP.md).

## PRD-1 — The shell's desktop entry as a registered artifact

**Hypothesis:** a file the shell deploys is a file the manifest seals, and the
registry is the only place that decides which those are.

**Tangible outcome:** `celestina.desktop` is a production input and a sealed
artifact, so deploy copies only what verification sealed and the installed copy
can be reported on.

- [x] Register the entry and close the delivered LNG-1 checkpoint so exactly one
      suite checkpoint is active.

The build order, exclusions and results live in
[the archived PRD-1 plan](docs/plans/archive/2026-08-05-desktop-entry-registration.md).

## LNG-1 — Spanish product copy

**Hypothesis:** the language contract can hold development truth in English and
product copy in Spanish without weakening anything it enforces, because the
boundary between them is mechanical.

**Tangible outcome:** a Spanish desktop stops being contradicted by its own
rules. The guard accepts Spanish where a person reads it, keeps rejecting it
everywhere else, and its ratchet can record the reduction that acceptance
causes.

- [x] Record the decision and amend the standard, the root contract and the
      workflow documents that repeat it.
- [x] Teach the scanner the `qsTr()` and `product-copy` exemptions, with
      positive and negative fixtures for each.
- [x] Add the declared-migration escape to the commit guard, so a row whose
      reduction no source earned can still be recorded.
- [x] Record the reduction the migration earned.

The build order, exclusions and ledger are in the
[archived plan](docs/plans/archive/2026-08-04-spanish-product-copy.md).

## LND-1 — Seal at landing

**Hypothesis:** the closure of a unit is a function of the commit that will be
its parent, so producing it at landing time removes every reason a second
session has to wait for the first.

**Tangible outcome:** sessions work in their own worktrees and never build
production there; `scripts/land-unit.py` lands one unit from the canonical
checkout with one build at most, and none when the product's inputs did not
move; no guard changes.

- [x] Add the session worktree entry with a shared Cargo cache and refuse
      production runs inside a session worktree.
- [x] Add the landing tool with its fixture tests and CI step.
- [x] Record the decision and move closure from hand-computed inventories to
      the landing.

The build order, exclusions and ledger are in
[the archived plan](docs/plans/archive/2026-09-25-seal-at-landing.md).

## AUD-1 — Monorepo hardening

**Hypothesis:** restoring the pipeline's enforcement first (green CI,
fingerprints that cover every crate an app links, and a landing that accepts
stacked branches) lets each of the 2026-09-26 audit's delivery units land as
one single-prefix commit with a trustworthy guard chain, and no project needs
a second active checkpoint to carry its share.

**Tangible outcome:** the audit's 184 findings are durable evidence, and every
scheduled finding has a ledger row in exactly one plan, except the Celestina
shell's, withdrawn when the author halted the shell on 2026-09-27 (see
[Halted projects](AGENTS.md#halted-projects)). When the suite rows
close, GitHub `contracts` is green on `main`, a fix to any linked crate stales
and rebuilds every app that links it, the Magnetita protocol has one owner on
both ends, and the hooks judge the index with committed rules.

- [x] Record the audit as evidence and open the hardening plans (`AUD-1-A`).
- [x] Restore green CI and cover Hematita with the style guard (`AUD-1-B`,
      P-1).
- [x] Let the landing accept a stacked branch (`AUD-1-C`, P-0b).
- [x] Derive production inputs from Cargo and declare Magnetita Android's
      inputs (`AUD-1-D`, P-2).
- [x] Give the Magnetita protocol rules one owner and negotiate capabilities
      on both ends (`AUD-1-E`, P-13).
- [x] Make the hooks and the landing trustworthy and fast, and correct the
      governance documents (`AUD-1-F`, P-20).

The project units of the same program are rows of each project's own plan;
the build order, exclusions and ledger are in
[the archived plan](docs/plans/archive/2026-09-26-monorepo-hardening.md), and the
findings in [the audit evidence](docs/evidence/2026-09-26-monorepo-audit.md).

## CONV-1 — Suite conventions

**Hypothesis:** one shared activation interface, one appearance file,
open-with inside the suite and drag-and-drop between the applications make the
five first-party applications behave as one system, each convention with a
single owner in `celestina-rs` and a guard against private copies.

**Tangible outcome:** a second launch of any application reaches its running
window; reduced motion and the text scale come from one file edited in
Cuprita; Siderita opens the suite's applications through the bus and offers
them in its context menu; Grafita, Fluorita and Magnetita accept drops; the
conventions are an ADR; the architecture contract enforces the activation
convention.

- [x] Add the shared activation interface and adopt it in every application
      (`CONV-1-A`).
- [x] Add the shared appearance file with the text scale (`CONV-1-B`).
- [x] Add Cuprita's appearance section (`CONV-1-C`).
- [x] Add open-with inside the suite (`CONV-1-D`).
- [x] Add drag-and-drop between the applications (`CONV-1-E`).
- [x] Record the conventions as an ADR (`CONV-1-F`).

The build order, exclusions and ledger are in
[the archived plan](docs/plans/archive/2026-10-09-suite-conventions.md), and the
design in [the spec](docs/superpowers/specs/2026-10-09-suite-conventions-design.md).

## EXT-1 — Reading and capture

**Hypothesis:** two small applications in the suite's grammar, built on the
CONV-1 conventions, take the last two daily needs out of the web browser and
the terminal: reading a PDF and capturing or recording the screen.

**Tangible outcome:** Calcita opens a PDF from Siderita, a drop or a second
launch, with continuous pages, zoom, search, the outline, selection and a
reading mode; Selenita takes a screenshot of the screen, a window or a region
to the clipboard and the pictures folder, keeps a history and records the
screen to MP4; both are registered, deployed at 1.0 and offered by Siderita.

- [x] Register Calcita with its skeleton and icon (`EXT-1-A`).
- [x] Open a document with its pages, zoom and navigation (`CAL-1-A`).
- [x] Add search, the outline, selection and links (`CAL-1-B`).
- [x] Add the reading mode and recents, and reach 1.0 (`CAL-1-C`).
- [x] Register Selenita with its skeleton and icon (`EXT-1-B`).
- [x] Add screenshots with delay, destinations and history (`SEL-1-A`).
- [x] Add screen recording (`SEL-1-B`).
- [x] Reach Selenita's 1.0 (`SEL-1-C`).
- [x] Close the program (`EXT-1-C`).

The application units are rows of each project's own plan; the build order,
exclusions and suite ledger are in
[the archived plan](docs/plans/archive/2026-10-09-reading-and-capture.md), and the
design in [the spec](docs/superpowers/specs/2026-10-09-reading-and-capture-design.md).

## PRV-2 — Capture preview fixes

**Hypothesis:** the first live use of PRV-1 showed five defects that block
daily use: a tiled preview, a blurred preview, a cut toolbar, `S` capturing
every monitor, and the English recordings folder name.

**Tangible outcome:** a sharp floating preview, a whole toolbar, the focused
monitor for `S`, recordings in the videos folder's `Grabaciones`.

- [x] Fix the preview rule and the folder name in the suite documents (`PRV-2-A`).
- [x] Fix the preview's sharpness, the focused monitor and `Grabaciones` (`SEL-3-A`).
- [x] Fix the edit window's size and take the adoption rule from Selenita (`FLU-P2-A`).

The plan is [preview fixes](docs/plans/archive/2026-10-10-preview-fixes.md).

## PRV-1 — Capture preview

**Hypothesis:** a capture is most often taken to be sent or touched up at
once; a small preview in the corner of the screen, as macOS and Android show,
lets the file be dragged into any program that takes files, which is how a
video reaches a chat, and a click opens it in a floating Fluorita editor.

**Tangible outcome:** after every Selenita capture or finished recording the
result appears in the bottom-right corner without taking focus; dragging it
offers the file as a copy; clicking it opens Fluorita's floating editor,
which saves both versions or only the edited one and can trim a video
frame-accurately; an edited copy joins Selenita's history.

- [x] Fix the interfaces between Selenita and Fluorita (`PRV-1-A`).
- [x] Add the corner preview with drag, edit and adopt (`SEL-2-A`).
- [x] Add the floating editor that opens any path (`FLU-P1-A`).
- [x] Add the frame-accurate video trim through ffmpeg (`FLU-P1-B`).
- [x] Close the program with the niri window rules (`PRV-1-E`).

Two support units landed beside them: `PRV-1-S` (`selenita-core` among
Fluorita's production inputs) and `PRV-1-T` (ADR 0009's amendment for the
video trim). The application units are rows of each project's own plan; the
build order, exclusions and suite ledger are in
[the archived plan](docs/plans/archive/2026-10-10-capture-preview.md), and the
design in [the spec](docs/superpowers/specs/2026-10-10-capture-preview-design.md).

## RSH-1 — Register the Celestina shell in pure Rust

**Hypothesis:** the halted Qt shell can move to `celestina-qt/` and the Rust
shell take `celestina/` without rewriting any inventory, history row or halted
byte, once the version contract knows a renamed owner and the staged-units
guard knows a moved inventory.

**Tangible outcome:** `celestina-qt/` registered, halted and byte-identical to
the old tree; `celestina/` registered as `rust-shell` with its document set and
a stub binary at 0.1.0; the shared tokens as data consumed by QML and Rust.

- [x] Let a language scanner migration through the pre-commit hook (`CEL-1-A0`).
- [x] Add the guard rules for the rename and rehearse it (`CEL-1-A1`).
- [x] Move the halted shell and register the Rust shell (`CEL-1-A`, the author).
- [x] Generate the style's tokens from one data file (`CEL-1-C`).

The same ledger carried the suite units of the shell's parity program, CEL-2,
and of the Qt shell's retirement: `CEL-2-OPEN`, `CEL-2-SALV`, `CEL-2-K-DEPS`,
`CEL-2-F-DEPS`, `CEL-2-L-DOCS`, `CEL-2-M-DOCS`, `CI-CELESTINA`, `CI-GREEN`,
`CEL-QT-RESCUE`, `CEL-QT-RETIRE` and `CEL-QT-REMOVE`, all landed. CEL-2 itself
is the shell's own program ([celestina/ROADMAP.md](celestina/ROADMAP.md)); it
closed with CEL-2-M (celestina 1.14.0) after the author's cutover of
2026-11-24 and CEL-2-M-LOCK-POLKIT (1.15.0), since when the Rust shell is the session's shell and Noctalia is
not started.

The build order, exclusions and ledger are in
[the archived plan](docs/plans/archive/2026-10-14-rust-shell.md), and the design in
[the spec](docs/superpowers/specs/2026-10-14-celestina-rust-shell-design.md).

## DEV-1 — Development speed

**Hypothesis:** a session can read about 40 KB instead of 373 KB before acting,
and build against a cache that stays under 40 GiB, without any landing
verifying less than it does today.

**Tangible outcome:** a session build cache that a cap bounds and that a landed
unit's worktree no longer leaves behind, a lighter dev profile for session
builds, an agent preflight in tiers whose first tier has a budget that cannot
grow back unnoticed, and a light lane with a review cap and one list of
sensitive paths.

- [x] Add a lighter session dev profile, a cap on the session Cargo target and
      the closing of a landed unit's worktree (`DEV-1-A`).
- [x] Add tiers to the agent preflight and a budget for its first tier
      (`DEV-1-B`).
- [x] Add the light lane, the review cap and the sensitive-path list
      (`DEV-1-C`).
- [x] Add the smoke's phases and helpers to the shell's verification inputs and
      to the sensitive paths (`DEV-1-D`).

The smoke in phases (`SMOKE-PHASES`) and the order that runs next the phase
whose minute window is open (`SMOKE-ORDER`) landed in the shell's own plan.
The build order, exclusions and ledger are in
[the archived plan](docs/plans/archive/2026-11-24-dev-speed.md), the design in
[the spec](docs/superpowers/specs/2026-11-24-suite-dev-speed-design.md) and the
decision in [ADR 0013](docs/decisions/0013-development-speed.md).

## ARC-1 — Archive the finished project plans (closed 2026-11-25)

Four project plans had every row done and stayed active: CEL-2 (the shell),
CUP-1 (Cuprita), GRA-H1 (Grafita) and RS-H1 (`celestina-rs`). One suite unit
moved them to their archives and left those projects idle; a suite unit,
because documents of the suite link to CEL-2.

- [x] Archive the four finished project plans and mark their roadmaps idle
      (`ARC-1-A`).

The plan, opened and closed in the same commit, is
[the archived plan](docs/plans/archive/2026-11-25-plan-archives.md).

## ARC-2 — Archive the STYLE-G7 plan (closed 2026-11-25)

STYLE-G7 stayed active for two rows a landing never closed: `STYLE-G7-K`,
delivered by `1e30380a` before it had an inventory, and `STYLE-G7-J`, whose
one consumer left with the Qt shell. One suite unit recorded both and
archived the plan.

- [x] Archive the STYLE-G7 plan with its two open rows recorded (`ARC-2-A`).

The plan, opened and closed in the same commit, is
[the archived plan](docs/plans/archive/2026-11-25-style-g7-archive.md).

## TRK-1 — Documents of the shell's standing tracks (standing)

The shell's standing tracks, design (`CEL-D`) and improvements (`CEL-I`), keep
their design notes and task plans under `docs/superpowers/`. Documents-only
suite units commit them, so each shell entry stays a shell-only unit. The
tracks themselves are the shell's checkpoint `CEL-TRACKS`, opened by its
first entry, `CEL-I-004`.

- [x] Add the tracks' design and first plans (`CEL-TRACKS-OPEN`).
- [ ] Record the audio entry's revisions and add the session menu's plan
      (`CEL-TRACKS-DOCS-2`).

The plan is [TRK-1](docs/plans/active/2026-11-25-cel-tracks-docs.md).

## VIS-1 — Preview visible changes before building them (closed 2026-11-25)

A visible change now starts with a faithful preview the author approves,
before its plan and its code.

- [x] Add the rule to the root `AGENTS.md` (`VIS-1-A`).

The plan, opened and closed in the same commit, is
[the archived plan](docs/plans/archive/2026-11-25-visible-change-preview.md).

## DEV-2 — Land a series unit with only its smoke phases (closed 2026-11-25)

A unit of a series lands with `--smoke ID[,ID...]` and runs only those smoke
phases; the series' last landing runs the full smoke, and verifies again an
artifact whose last smoke was partial.

- [x] `--smoke` in the landing and the scope file of the shell's verification (`DEV-2-A`).

The plan, opened and closed in the same commit, is
[the archived plan](docs/plans/archive/2026-11-25-landing-smoke-phases.md).

## GRT-1 — Register the greeter binary and the celestina-greetd crate (closed 2026-12-02)

The registry names the shell's greeter binary and its pure crate, and the
verification standard lists their paths as sensitive, before `CEL-I-020`
builds them.

- [x] The registry lines, the workspace member and the sensitive paths (`GRT-1-A`).

The plan, opened and closed in the same commit, is
[the archived plan](docs/plans/archive/2026-12-02-greeter-registration.md).

## APP-1 — Documents of the app base (closed 2026-12-06)

ADR 0015 widens the shell's toolkit to application windows, by consumer, and the
architecture standard names where a Rust application's parts live, before the
code units of the app base start.

- [x] ADR 0015, the destination rows and the app-base design and plan (`APP-1-A`).

The plan, opened and closed in the same commit, is
[the archived plan](docs/plans/archive/2026-12-06-app-base-docs.md).

## SHC-1 — Documents of the shell's controls (closed 2026-12-11)

ADR 0016 lets the shell use the suite's controls from `celestina-app` through one seam, and the
plan moves its switches, level sliders, buttons, password fields and bar glyphs onto them, before
the code units start.

- [x] ADR 0016, the destination rows and the shell controls plan and preview (`SHC-1-A`).

The plan, opened and closed in the same commit, is
[the archived plan](docs/plans/archive/2026-12-11-shell-controls-docs.md).

## DEV-4 — Land at the cost of the change (closed 2026-12-03)

The landing picks a tier from the unit's diff (documents, small, medium,
large, critical) and verifies the shell only as far as that tier needs; a
full verification of `main` follows every landing that verified less. The
shared Cargo workspace manifests count for an app only in the part its build
reads.

- [x] The shared workspace manifests count by slice (`DEV-4-A`).
- [x] The tier, the verify scope, `--tier` and the norms (`DEV-4-B`).
- [x] The smoke phases a medium or large unit's paths reach (`DEV-4-C`).
- [x] The session stamp that lets a small unit skip clippy and the tests (`DEV-4-D`).
- [x] The background full verification and the after measurements (`DEV-4-E`).

Each unit's plan is opened and closed in its commit:
[DEV-4-A](docs/plans/archive/2026-12-02-landing-tiers.md),
[DEV-4-B](docs/plans/archive/2026-12-02-landing-tiers-b.md),
[DEV-4-C](docs/plans/archive/2026-12-02-landing-tiers-c.md),
[DEV-4-D](docs/plans/archive/2026-12-02-landing-tiers-d.md),
[DEV-4-E](docs/plans/archive/2026-12-02-landing-tiers-e.md).

## BLD-1 — Build structure

ADR 0017 puts the shell and the Rust applications in one workspace and gives sessions four compile
rules; the plan measures the baseline first.

- [ ] Baseline of the build and test cost of the shell and Cuprita (`BLD-1-A`).
- [ ] The compile rules and the `session-checks.py` run record (`BLD-1-B`).
- [ ] The root workspace (`BLD-1-C`).
- [ ] The application template and the crate size guard (`BLD-1-D`).
- [ ] One integration binary for the shell and a capped release target (`BLD-1-E`).

The units are rows of [TRK-1](docs/plans/active/2026-11-25-cel-tracks-docs.md), the one active suite plan.

## Project implementation fronts

| Project | Canonical implementation queue |
|---|---|
| Celestina shell | [celestina/ROADMAP.md](celestina/ROADMAP.md) |
| Shared Rust crates | [celestina-rs/ROADMAP.md](celestina-rs/ROADMAP.md) |
| Shared visual language | [celestina-style/ROADMAP.md](celestina-style/ROADMAP.md) |
| Siderita | [siderita/ROADMAP.md](siderita/ROADMAP.md) |
| Magnetita | [magnetita/ROADMAP.md](magnetita/ROADMAP.md) |
| Magnetita Android | [magnetita-android/ROADMAP.md](magnetita-android/ROADMAP.md) |
| Grafita | [grafita/ROADMAP.md](grafita/ROADMAP.md) |
| Fluorita | [fluorita/ROADMAP.md](fluorita/ROADMAP.md) |
| Hematita | [hematita/ROADMAP.md](hematita/ROADMAP.md) |

The table follows the projects registered in [docs/projects.toml](docs/projects.toml),
which is the list to trust when the two differ.

## Later suite-level implementation

New cross-project work starts only after a concrete consumer exposes it and a
plan defines ownership and an automated exit. Likely fronts include stable
release/version contracts for shared crates, common activation semantics and
packaging beyond the author's machine. They are not active tasks until promoted
from an accepted decision.

## Implementation exit rule

A suite checkpoint closes when its code or documents, same-change tests,
registry/consumer updates and agent-executable evidence pass. A pending author
validation does not keep it open. A failed author validation creates a new
linked remediation unit instead of reopening or rewriting the completed work.
