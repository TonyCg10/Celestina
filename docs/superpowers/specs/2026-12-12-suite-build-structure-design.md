# One workspace, an app template and compile rules — design

- **Date:** 2026-12-12
- **Status:** approved by the author on 2026-12-12; changed by plan 2 on the same day (see "Status note")
- **Repository:** `/home/toni/CODIGO/CELESTINA`, `main` at `c79d1db9` (shell 1.85.0, Cuprita 1.1.0)
- **Inputs:** [the archived shell split](2026-12-05-celestina-build-speed-archive.md),
  suite [ADR 0015](../../decisions/0015-app-windows-on-the-shell-toolkit.md) (app windows on the shell toolkit),
  [ADR 0013](../../decisions/0013-development-speed.md) (development speed),
  [the dev-speed design](2026-11-24-suite-dev-speed-design.md).
- **Unit ids** (`BLD-1-A` …) are proposals; the plan takes the ids the ledger allows.

## Status note (plan 2, 2026-12-12)

[Plan 2](../plans/2026-12-12-suite-build-structure-plan-2.md), approved by the author after the
[baseline](../../evidence/2026-12-12-bld-1-a-baseline.md), changes four things. Where the text below
says otherwise, this note wins; [ADR 0017](../../decisions/0017-one-workspace-and-compile-rules.md)
carries the same amendment.

1. The root workspace (§1) waits for the unit that moves the toolkit to its own project; the shell and
   Cuprita stay two workspaces.
2. The production target is shared: Cuprita builds on `celestina/target`, and a guard keeps the two
   lockfiles aligned.
3. The shell's 21 integration tests stay 21 files; the one-binary rule is for new crates.
4. The release profile gets no automatic cap; the landing's tests move to the dev profile (`BLD-1-E`).

## Why

Seven applications are still Qt and will be written in Rust on the shell's
toolkit, as Cuprita was. Three facts make that slower and heavier on the
machine than it has to be:

1. **Every Rust application is its own workspace.** Cuprita's lockfile shares
   254 of its 256 packages with the shell's, and compiles all of them again in
   `cuprita/target`. Eight applications would be eight copies of the toolkit
   and its dependencies, in production and in every session's checks.
2. **Sessions compile far more than the work needs.** In the 70 sessions since
   2026-12-05 the commands hold about 660 `cargo test`, 240 `cargo clippy`,
   208 `cargo build` and 71 `cargo check` (counted in command text, so
   approximate). A unit session runs 40 to 80 of them.
3. **The shell is one crate of 228,000 lines** with 3,683 unit tests and 21
   integration test binaries, each linking the whole library. A landing
   compiles it three ways (clippy, test, build) in release.

The archived split of the shell answers only the third, costs 8 to 10 critical
landings and was estimated at about 20 s per landing. This design takes the
cheaper levers first and keeps the shell from growing, without that program.

## Goals

- The toolkit and the common dependencies compile once for the shell and for
  every Rust application.
- A unit session compiles the crate it touches while it works, and the whole
  verification once, at the end.
- A new application is born in crates small enough that a change rebuilds
  little; no new crate grows like the shell did.
- Each step is measured against a baseline taken first.

## Non-goals

- The 8-to-10-unit split of the shell.
- Any change to the Qt applications; they leave with their migration.
- Moving the toolkit to a project of its own. ADR 0015 dates that move to when
  two or three applications run on the base and nobody is editing
  `celestina-paint`; the shell-controls plan (SC1 onwards) still edits it.
- `sccache`, another linker or a nightly compiler, until the baseline shows a
  cold build is what costs.

## Anti-goals

- A lockfile change for one application that forces the shell's critical
  verification again.
- Rules that only live in prose. What can be checked by a guard or by
  `session-checks.py` is checked there.

## Approaches

- **A. The archived split.** Break the 23-module cycle, then 8 to 10 crates.
  About 20 s per landing, almost nothing in development, 8 to 10 critical
  landings. Rejected as a program.
- **B. One workspace, a template and rules (chosen by the author,
  2026-12-12).** Described below.
- **C. Rules only.** Fewer compilations, same structure; every new application
  still pays for its own copy of the toolkit. It is unit B of this design, so
  nothing is lost by doing it first.

## Design

### 1. A root workspace

A virtual `Cargo.toml` at the repository root:

- **Members:** `celestina` (the shell), `celestina/crates/*`, `cuprita`, and
  each application as it becomes Rust. One `Cargo.lock` and one `target/` at
  the root. `celestina/Cargo.toml` and `cuprita/Cargo.toml` stop being
  workspace roots; `[workspace.package]`, lints and the `image` and `rustix`
  pins move to the root.
- **Out:** the Qt applications (`exclude`), and `celestina-rs`, which stays a
  workspace of its own: it holds the Qt bridge crates and Magnetita's daemon
  (tokio, quinn, UniFFI) and declares Rust 1.85. Its domain crates are already
  path dependencies and build inside the consumer's target.
- **Builds name their package:** `cargo build --release -p cuprita`,
  `cargo test -p celestina`. The registry's `artifact_paths`,
  `artifact_manifest`, `cargo_manifests`, `production_inputs` and
  `cargo-lock` mirrors move to the root paths; so do the production scripts.
- **Same artifact for every consumer.** With the version-2 resolver a
  `-p` build unifies features only over what it selects, so a toolkit crate is
  shared between the shell and an application only when both ask for the same
  features. Rule: a toolkit crate has no feature a consumer turns on. Today
  one breaks it: `celestina-app`'s `test-support`, which is why Cuprita's
  verification builds the binary a second time. It becomes a crate,
  `celestina-app-test`, as `celestina-fake-system` already is for the shell.
  `celestina-wayland`'s `gl` stays: every consumer uses the default.
- **The lockfile as an input.** One lockfile for all would make any
  application's new dependency a production input of the shell.
  `scripts/cargo_closure.py` already asks `cargo metadata` for each project's
  packages; the lock's part in a project's fingerprint becomes the resolved
  entries of that project's closure, not the file's bytes. My call; it is a
  change to a landing script, so a critical landing.

### 2. Compile rules for sessions

Written in the root `AGENTS.md` and in the author's global instructions, and
put in every brief:

1. While working: `cargo check -p <crate>` after an edit, and
   `cargo test -p <crate> <filter>` for the module touched. Nothing wider.
2. `python3 scripts/session-checks.py <project>` once, when the unit's code is
   finished, and again only after a fix that came out of it or of the review.
3. A subagent runs rule 1 only. Clippy, the full tests, the smoke and
   `session-checks` belong to the session that owns the unit.
4. No release build in a session unless the unit's proof needs the artifact
   (a nest, a smoke phase).

Checked, not only written: `session-checks.py` records each run in the
worktree (time, result, tip); the unit's evidence states the count, and the
landing prints it. A count above 3 is reported, not refused.

### 3. The application template

Added to `docs/standards/architecture.md`; Cuprita is the first to conform.

- `<app>` — the binary and its window: views, state, copy. A library plus a
  thin `main.rs`, as today.
- `<app>-core` in `celestina-rs` — the domain, with no toolkit dependency.
  Exists already for every application.
- A second view crate only when `<app>` passes the size cap, split along the
  application's own sections.
- **Size cap:** 20,000 lines of Rust per crate, tests included. A guard with a
  baseline: the shell (228,392), `grafita-core` (82,640) and `celestina-shell`
  (29,171) are listed at their size; the guard prints their growth and refuses
  only a crate that is not listed and passes the cap. A new area of the shell
  is born as a crate under `celestina/crates/`, publishing through a closure
  as four providers do; that part is a rule for plans and reviews, since no
  guard can tell a new area from a change to an old one.
- **Copy per crate**, never one shared file.
- **One integration test binary per crate:** `tests/it/main.rs` with the cases
  as modules. Source guards that read files as text may stay apart when they
  need no library.
- **Test support is a crate**, named only under `[dev-dependencies]`.

### 4. Cheaper landings

Each decided by the baseline of unit A:

- The shell's 21 integration test files become one binary (21 links to 1).
- The landing's tests run in the dev profile if they are not much slower there
  than in release; the archive estimated the test binary at 6 to 10 s against
  53 s. Clippy stays as it is.
- A size cap for the root `target/release`, with the trim
  `scripts/build_trees.py` already does for the session target. Today
  `celestina/target/release` holds 46 GB.

### 5. The shell

Not split by this design. The size ratchet stops its growth, and the baseline
says whether extracting the providers and protocols (34,000 lines, the
archive's `celestina-system`) pays for the cycle-breaking it needs. If it
does, that is a unit proposed after unit E, with its own numbers.

## Units

| Unit | Delivers | Tier expected |
|---|---|---|
| `BLD-1-A` | Baseline, no source change: `cargo build --timings` for the shell and Cuprita, cold and one-line builds, the test binary in dev and release, the test run time in both, link time of the 21 binaries | documents |
| `BLD-1-B` | The compile rules and the run record of `session-checks.py` | critical (a script the landing reads) |
| `BLD-1-C` | The root workspace, `celestina-app-test`, the lockfile closure in the fingerprint, registry and scripts on the new paths | critical |
| `BLD-1-D` | The template in the architecture standard, the size guard with its baseline, Cuprita's tests as one binary | critical (a guard) |
| `BLD-1-E` | The shell's one integration binary, dev-profile tests if measured good, the release target cap | critical |

B does not depend on A and can land first. C, D and E each repeat the
measurement of A that they claim to improve, in their evidence.

## Left to the builder

- The exact form of the `session-checks` run record and where the landing
  prints it.
- How the closure of a lockfile is serialised into the fingerprint.
- Whether `celestina/rust-toolchain.toml` and `cuprita/rust-toolchain.toml`
  (both 1.97.1) become one root file or stay as copies the guard compares.

## Not checked

- No time was measured for this design; the archive's figures are from
  2026-12-03, before `celestina-app` and Cuprita.
- Whether a member outside its workspace root's directory tree needs anything
  beyond its place in `members` in this Cargo release; here every member is
  below the root, so it should not arise.
- What the language, architecture, smoke-path and version guards do with a
  root manifest and lockfile. Unit C finds out; the registry's guards read
  `cargo_manifests` and the lock mirrors by path.
- The compile counts come from command text and include commands that were
  only quoted in documents.
