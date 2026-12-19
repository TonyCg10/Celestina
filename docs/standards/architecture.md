# Architecture standard

## Responsibility boundaries

| Responsibility | Canonical destination | Boundary |
|---|---|---|
| Pure domain, operations, protocol, and testable IO | core/ops/engine/net crates in `celestina-rs/` | no Qt, QML, or visual composition |
| Shared Qt/C++ seam CXX-Qt cannot express | `fluorita-qt` or a future approved exception in `celestina-rs/` | no domain, QML, or app composition |
| UI state and Qt/D-Bus/XDG adaptation | application `src/` | no extractable domain rules |
| Surface presentation | application `qml/` | no IO or domain decisions |
| Common visual tokens and controls | `celestina-style/` | no application state or workflow |
| App-local CXX-Qt gap | application `cpp/` | no logic Rust/CXX-Qt can cover |
| Inter-process contract | stable backward-compatible API | no internal QML IDs or types |
| Wayland, painting and UI tree for the shell and Rust applications | `celestina/crates/celestina-wayland`, `celestina-paint`, `celestina-ui` | no product, no application state; scope closed by ADR 0015 |
| Bounded decoding and scaling of untrusted image files for the shell and Rust applications | `celestina/crates/celestina-image` | png, jpeg, webp, gif, bmp, ico and tiff in-process; heic, heif, avif and jxl through one bounded `ffmpeg` child; no painting, no application state; the toolkit's "async images" (ADR 0015) take its output |
| Window host and shared controls of Rust applications | `celestina/crates/celestina-app` | no product copy, no application workflow; the shell uses only its `controls` module and `ControlSurface` (ADR 0016) |
| Shared media views of Rust applications: virtual grid, media cell, stage, chrome, transport | `celestina/crates/celestina-media` (over `celestina-app`; host-free maths in `celestina-app-kit` `media`) | no product copy, no application workflow, no decoding or playback |
| A Rust application's state and views | application `src/` | no extractable domain rules |

Dependencies point from presentation and adapters toward pure contracts, never
in reverse. One application does not import another application's UI.
Integrated consumers share narrow domain and seams while retaining their own Qt
state and QML composition.

Siderita is such a consumer of `grafita-core`, `fluorita-core` and
`hematita-core::usage` (the folder scan, tree and layout only; never
`usage::remove` or `hematita/src`). The Rust shell
`celestina/` is such a consumer of `hematita-core::{cpu, memory, sensors}`
only (the parsers of `/proc` and hwmon text behind its system monitor; never
`usage`, `process`, `services` or `history`). It is also a consumer of `cuprita-core`'s NetworkManager and
BlueZ clients and their traits (`nm`, `bluez`, `network`, `bluetooth`, `model`,
`error`; the `wpctl` audio client and Cuprita's window never), behind its own
narrower action type, and never edits them.

[ADR 0005](../decisions/0005-bounded-qt-bridge-crates.md)
bounds the real Qt exception: it exists only for a stable shared host seam or a
CXX-Qt gap and never turns `celestina-rs` into presentation. The historical
name `siderita-qt` is not such an exception; it is safe Rust with opaque view
contracts and no Qt linkage.

## Decide location before writing

A new piece needs a named responsibility, owner, consumers, and lifecycle. If
it does not fit the table, stop and record a decision. Proximity to the open
file does not determine ownership.

Search the whole monorepo before creating an abstraction. A second appearance
requires a semantic comparison: extract the real intersection or document why
the concepts differ. Do not add application flags to simulate reuse.

## Rust applications

A new Rust application follows this template. Cuprita does, except test
support: it still turns on `celestina-app`'s `test-support` feature, until the
unit that moves the toolkit to its own project makes that a crate. The size guard is
`scripts/check-crate-size.py`.

- `<app>` is the binary and its window: views, state and copy, as a library
  plus a thin `main.rs`.
- `<app>-core` in `celestina-rs` holds the domain, with no toolkit dependency.
- A second view crate exists only when `<app>` passes the cap of 20,000 lines
  of Rust per crate, tests included. It splits along the application's own
  sections. The shell, `grafita-core` and `celestina-shell` are listed in
  `scripts/crate-size-baseline.tsv` at their size. The guard prints the growth
  of a listed crate and refuses a crate over the cap without a row, or a row
  whose crate is gone or under the cap, so the list only shrinks.
- Copy lives per crate, never in one shared file.
- A new crate has one integration test binary, `tests/it/main.rs`, with the
  cases as modules. A source guard that reads files as text and needs no
  library may stay apart. The shell's 21 test files stay as they are.
- Test support is a crate, named only under `[dev-dependencies]`.
- A new area of the shell is born as a crate under `celestina/crates/`,
  publishing through a closure as the four providers do. No guard can tell a
  new area from a change to an old one, so plans and reviews hold this rule.
- Production builds share one target: Cuprita builds on `celestina/target`,
  and its lockfile stays aligned with the shell's
  (`scripts/check-lock-alignment.py`). The landing's tests build in the dev
  profile in `celestina/target/tests`.

## Cohesion, extraction, and refactoring

Size finds surfaces worth reviewing; it does not approve architecture. There is
no universal line limit. Extract when a real boundary exists even in a small
file, and do not split a cohesive unit just to lower a counter.

Every extraction must satisfy all of these:

1. The responsibility can be named without “misc”, “utils”, “manager”, or a
   list of unrelated domains.
2. It has a distinct reason to change, lifecycle/state, dependencies, or test
   boundary.
3. Its API is minimal and typed; it owns its invariants and does not reach into
   caller-private IDs or state.
4. Dependencies follow the canonical direction and remain acyclic.
5. The old path disappears or delegates to the single owner; the rule is not
   implemented twice.
6. Characterization tests protect prior behavior and boundary tests prove the
   extraction.

A host coordinates; a coherent region owns a component. A QObject does not
accumulate independent domains. A CXX-Qt bridge declares a contract and
delegates instead of hosting logic. Every new QML file is registered through
the project build.

Reject refactors that merely move lines, create pass-through wrappers, rename a
monolith to `Manager`, add consumer mode flags, or leave two active paths. The
legacy coordinators in `scripts/architecture-baseline.tsv` may not grow. That
file is a ratchet for concrete debt, not a size standard for new code. Raising
it requires author approval, justification, and a removal condition.

The ratchet is an equality, not a ceiling: shrinking a guarded file also fails
the guard until its row records the exact staged value. Lower that row in the
same commit as the change that earned it. `commit_policy.shared_ratchet_files`
puts the baseline inside every project and component prefix precisely so that
improvement and its row cannot be split into two commits, the first of which
would be a published revision whose own architecture guard is red.

Resolving a coordinator's architectural debt is qualitative; it is not defined
by crossing a line-count threshold or deleting the filename. A `lines` row may
be removed while its source remains only when the same unit changes that source
and records this exact field in its staged evidence:

```text
- **Resolved architecture debt:** `path/to/source`
```

That evidence must name the extracted owners, the removed reasons to change and
the characterization or boundary tests that prove the old path now only
coordinates or delegates. Deleting or renaming the source still requires the
field so moving the same debt cannot bypass the ratchet. It lives only in the
owning project's canonical `docs/evidence/`, or root `docs/evidence/` for a
`suite:` unit; a component prefix cannot invent a nested lookalike directory.
Control rows are mechanical and disappear only when the staged source measures
zero under the scanner committed in HEAD. The same committed Python interprets
both HEAD and INDEX registry TOML plus INDEX baselines; no staged or unstaged
rule module executes in the current hook. Commit authority is the intersection
of the HEAD and INDEX scopes, so a staged registry cannot grant its own prefix
or broader paths. Delivery roots are the conservative union of both registry
layouts and a conflicting owner or prefix fails. Merge commits cannot change
either ratchet and every staged guarded source in a merge must still equal its
INDEX baseline.

A guard implementation change becomes interpretation authority only after it
lands. If a semantic scanner change alters measurement, migrate it in two
compatible commits: first land dormant or backward-compatible implementation
without changing current counts; then activate it and update the ratchet under
that now-committed rule. These hooks are repository-integrity controls, not an
adversarial sandbox and not a substitute for protected remote review.

## Reuse and non-redundancy

Search by responsibility, not only name. Every domain rule, transformation,
protocol decision, and shared control has one canonical owner.

- Compare contract and consumers at the second appearance; extract the real
  intersection or explain the semantic distinction in evidence.
- Do not copy validation, conversion, state, or domain decisions between QML,
  adapters, and crates. Layers delegate to the correct owner.
- A shared abstraction does not accept application branches or booleans to
  pretend several behaviors are one.
- Visual similarity alone does not imply a shared component. Equivalent
  behavior and interaction require evaluating one.
- Pure domain may be extracted with one consumer when its boundary is stable
  and tested. A new visual control remains local until two consumers prove the
  same semantics.

## Comments

A reader, a person or an agent, reads every comment together with the code
under it. A comment that says what the code says is read twice and can go
stale, so new code carries a comment only for what the code cannot say.

- The file header is one or two lines: what the file is for, in the words
  someone would search for. `scripts/code_map.py` prints it, and it is the
  index of the file. It is not a summary of the functions below.
- Write the reason, not the action: why this order, why this bound, which
  failure the line prevents, which unit or coordinate space a number is in,
  which outside behavior the code depends on.
- A public item of a crate other crates use states its contract when the
  signature leaves it open: what `None` or an error means, what the caller
  must do first, what is safe to call twice.
- Write no comment that repeats a name or a signature (`/// Whether the tick
  asked for another frame.` over `fn wants_redraw`), that narrates the next
  lines, or that tells the change's story: that belongs in the commit.
- A name that needs a comment to be understood is renamed.
- When a line changes, its comment changes or goes in the same commit.

Existing files keep their comments until they are edited for another reason;
no unit strips comments alone.

## Sharing and assets

`celestina-style` is the single style source. Every host declares its supported
consumption path in the build, such as a relative link or source import, and
guards verify it. Copying or renaming shared QML is forbidden.

Cuprita's production build, clippy and tests use the shell's Cargo target
(`celestina/target`), so the dependencies the shell compiled are reused. A
dependency version only Cuprita's `Cargo.lock` holds is compiled twice, and
`scripts/check-lock-alignment.py` refuses it.

## External contracts

- Evolve D-Bus and persisted formats backward-compatibly.
- A best-effort integration failure degrades the feature instead of blocking UI.
- Treat network and filesystem input as hostile, bounded, and sanitized.
- Blocking IO never runs on the Qt thread.
- Workers publish only current results and shut down deterministically.
- A write never destroys the source before confirming the destination.

Cross-cutting interaction contracts live in [../contracts/](../contracts/) and
change together with a decision, consumers, and tests in one unit.
