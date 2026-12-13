# ADR 0017: One workspace for the shell and the Rust applications, and compile rules for sessions

- **Date:** 2026-12-12
- **Status:** accepted

## Context

Seven applications are still Qt and will be written in Rust on the shell's toolkit, as Cuprita was.
Each Rust application is its own Cargo workspace: Cuprita's lockfile shares 254 of its 256 packages
with the shell's and compiles them again in its own target. In the 70 sessions since 2026-12-05 the
commands hold about 660 `cargo test`, 240 `cargo clippy`, 208 `cargo build` and 71 `cargo check`
(counted in command text, so approximate); a unit session runs 40 to 80 of them. The shell is one
crate of 228,000 lines with 21 integration test binaries that each link the whole library.

The author approved [the design](../superpowers/specs/2026-12-12-suite-build-structure-design.md)
on 2026-12-12; [the first plan](../superpowers/plans/2026-12-12-suite-build-structure-plan-1.md)
covers its baseline and its compile rules.

## Decision

1. **One root workspace** holds the shell, its crates, Cuprita and each application as it becomes
   Rust, with one lockfile and one target. `celestina-rs` stays a workspace of its own. The Qt
   applications stay out.
2. **Compile rules for sessions.** While working, `cargo check -p <crate>` and
   `cargo test -p <crate> <filter>` only; `scripts/session-checks.py <project>` once when the code is
   finished and again only after a fix from it or from the review; a subagent runs the first rule
   only; no release build in a session unless the unit's proof needs the artifact. The run record
   counts the runs and the landing prints the count; a count above 3 is reported, not refused.
3. **An application template.** An application is a library plus a thin `main.rs`; its domain stays
   in its `-core` crate in `celestina-rs`; a second view crate appears only past the size cap. A crate
   holds at most 20,000 lines of Rust, tests included, with the shell, `grafita-core` and
   `celestina-shell` listed at their size in a baseline that only goes down. One integration test
   binary per crate; test support is a crate named only under `[dev-dependencies]`.
4. **The shell is not split.** A new area of the shell is born as a crate under `celestina/crates/`.
5. **The toolkit's move to a project of its own stays as ADR 0015 dates it.**

## Consequences

- A toolkit crate has no feature a consumer turns on, so the shell and an application share one
  artifact; `celestina-app`'s `test-support` becomes a crate.
- A lockfile change for one application must not become a production input of the shell: the
  fingerprint reads the resolved entries of a project's closure.
- Registry mirrors, guards and production scripts move to the root paths in the unit that creates the
  workspace, which is a critical landing.
- Each later unit repeats the measurement of the baseline it claims to improve.

## Amendment (2026-12-12, plan 2)

[Plan 2](../superpowers/plans/2026-12-12-suite-build-structure-plan-2.md), approved by the author on
2026-12-12, changes four points of the decision after [the baseline](../evidence/2026-12-12-bld-1-a-baseline.md):

1. **Point 1 is deferred.** The root workspace moves to the unit that moves the toolkit to a project
   of its own (point 5). Until then the shell and Cuprita stay two workspaces with two lockfiles.
   The baseline built Cuprita in 16.6 s on the shell's target against 66.6 s on its own, so a root
   workspace adds nothing to that figure and would make one lockfile a production input of every
   project and move artifact paths in about 25 scripts and tests.
2. **The production target is shared, not the workspace.** Cuprita's build, clippy and tests use
   `celestina/target`, and `scripts/check-lock-alignment.py` refuses a dependency version only
   Cuprita's lockfile holds. The Consequences about a toolkit crate without a consumer feature and
   about `celestina-app-test` move with the root workspace.
3. **The shell's 21 integration tests stay 21 files.** In the dev profile they build in 3.2 s
   together. Point 3's one-binary rule applies to new crates.
4. **No automatic cap on the release profile.** `trim_session_target` ends by emptying profiles,
   which would delete sealed artifacts. The landing's tests build in the dev profile in a test
   target the prune keeps and caps (`BLD-1-E`), so the release target stops growing with test
   executables; the one-time cleanup of the old ones is a command for the author.

## Alternatives rejected

- **The archived split of the shell** (8 to 10 critical landings for about 20 s per landing).
- **Rules only.** Fewer compilations, but every application still pays for its own toolkit copy.

## Revisit when

The baseline shows a cold build is what costs (then `sccache` or another linker), or extracting the
shell's providers and protocols would pay for the cycle-breaking it needs.
