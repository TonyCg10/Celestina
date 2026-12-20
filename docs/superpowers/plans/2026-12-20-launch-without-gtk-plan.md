# Launch an application without `gtk-launch` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Siderita's "Abrir con…" and its Hematita hand-off start an application from its `.desktop` entry in Rust, so no suite binary runs `gtk-launch` (package `gtk3`) any more.

**Size:** small. One delivery `LAUNCH-1`, two chunks, one landing, one session. Lessons carried from `QT-RETIRE-1` and `QT-RETIRE-2`: [`2026-12-20-qt-retire-2-plan.md`](2026-12-20-qt-retire-2-plan.md).

## Audit (main 6e1a587b)

| Fact | Where |
|---|---|
| The one `gtk-launch` spawn in the suite | `siderita/model/src/apps.rs:146` (`launch_with(id, path)`) |
| Callers | `siderita/src/app/writes.rs:385` ("Abrir con…"), `siderita/model/src/suite.rs:69` (Hematita hand-off with a folder) |
| Desktop-file reader and finder, shared | `celestina-rs/crates/celestina-core/src/desktop_entry.rs` (`DesktopEntry`, `find`, `scan`); `terminal: bool` is parsed |
| Field-code expansion that drops every file code | `desktop_entry::exec_argv` (line 463), used by the shell launcher and the session restore |
| Strict file-URI codec | `celestina-rs/crates/celestina-core/src/file_uri.rs` |
| The shell launcher's detach and terminal | `celestina/src/launcher/spawn.rs`: `setsid -f`, `TERMINAL = ["kitty", "-e"]` (line 33) |
| Not parsed today | `Path=`, `DBusActivatable=` |
| Other mentions of `gtk-launch` | `celestina-shell/src/session_restore.rs:424,1105` (a list of launcher programs the restore refuses to relaunch: keep, it names a program other apps may run); comments in `siderita/model/src/suite.rs:66` and `apps.rs:24,144`; history in `siderita/ROADMAP.md:198` |
| What stays on the system | `gtk3` and `gtk4` are required by other apps (GIMP, `zenity`...); the goal is only that the suite does not need them |

## Decisions (author approved all three on 2026-12-20)

1. **`DBusActivatable=true`:** `gtk-launch` calls `org.freedesktop.Application.Open`. Here an entry that declares it launches through its `Exec` like any other; an entry with no `Exec` fails with a named error. **Recommended.** Doing the D-Bus call is a later unit if an app of yours needs it.
2. **Where the terminal command lives:** (a) `pub const TERMINAL: [&str; 2]` moves to `celestina-core::desktop_entry` and `celestina/src/launcher/spawn.rs` imports it (one-line change in the shell's crate); or (b) Siderita keeps its own copy of `["kitty", "-e"]`. **Recommended: (a)**, so one place names the terminal. It touches `celestina/`, so the landing tier follows the diff; no smoke runs either way.
3. **A file code the `Exec` does not carry** (`Exec=app` with no `%f`/`%u`): the file is not appended, as `gtk-launch` does. Recommended.

## Behaviour to build

`launch_argv(entry, targets) -> Launch { argv, cwd }`, pure, in `celestina-core::desktop_entry`:

- `%f`, `%u`: the first target (path or `file://` URI from `file_uri`); `%F`, `%U`: all targets as separate arguments; `%i`, `%c`, `%k`, `%%` as `exec_argv` does; an unknown code is dropped.
- A target is always absolute, so it never reads as an option. No shell: arguments only.
- `Terminal=true`: `TERMINAL` words first. `Path=` becomes `cwd` when it is an existing directory, else none.
- `DesktopEntry` gains `path: String` and `dbus_activatable: bool`, parsed like `terminal`.

`apps::launch_with(id, path)`: `desktop_entry::find(id)` on the same directories the chooser scans, build the launch, start it as `setsid -f <argv>` with `current_dir(cwd)`, stdin, stdout and stderr null, reaped on a throwaway thread. Errors, in Spanish in `siderita/model/src/copy.rs`: unknown id; an `Exec` that names no program; `setsid` missing (reuse `missing_launcher("setsid")`).

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. Worktree `scripts/worktree.sh open suite LAUNCH-1`; never edit the canonical checkout. `python3 scripts/agent-context.py PATH` and `code-map PATH` before each area.
- Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `LAUNCH-1`, prefix `suite:`, evidence `docs/evidence/2026-12-DD-launch-1.md`, summary starting with a recognized imperative verb (Add, Fix, Remove, Update, Verify). Subjects `suite-maintenance:`, same rule. Landing is the author's, with an explicit summary: `python3 scripts/land-unit.py unit/suite/LAUNCH-1 --kind maintenance --summary "Add ..."`.
- Deliveries: a chunk is a commit checked only by `cargo check -p` and filtered tests of what it touches. Battery, `/simplify`, review, landing once. **No smoke, no nest, no screenshots, nothing in the background**; never start an application against the real session, not even `--help`. No release build. `CARGO_BUILD_JOBS=3`.
- Tests that spawn use a temporary `XDG_DATA_DIRS` with a fake `.desktop` whose `Exec` is a script writing its arguments to a file, polled with a bound. Never `kitty`, never a real application.
- No `unsafe`, no production `unwrap`/`expect`/`panic!`, no `#[allow]`. New files start with a 1-2 line header. Comments say only what the code does not. Spanish only in `copy.rs` (head `language-contract: product-copy`).
- **Simulate the sealed commit before handing over** (throwaway worktree, `git reset --soft main`, commit with the hooks, delete it). Run `python3 scripts/check-crate-size.py` for `celestina-core` and `siderita`.
- Root `AGENTS.md` at budget: add nothing without removing as much.

## Deliveries → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| LAUNCH-1 · no `gtk-launch` | 1 `celestina-core` launch; 2 Siderita switch and text | 1 |

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session LAUNCH-1 | Sonnet 5.5 | medium | small, pure function plus one call site |
| 1 `launch_argv` | Sonnet (session) | medium | table-driven tests, spec codes |
| 2 Siderita | Sonnet (session) | medium | wiring, copy, comments |
| `.R` review | Opus 5.5 | high | a model other than the implementer; `/code-review`; it spawns processes from file names |

No subagents. Raise reasoning before model. Evidence records model, reasoning, rounds, defects.

---

## Chunk 1: `celestina-core` launch

**Files:** `celestina-rs/crates/celestina-core/src/desktop_entry.rs` (or a sibling module `launch.rs` if the file grows past what the crate-size guard wants), `celestina/src/launcher/spawn.rs` (decision 2a, one import).

- [ ] Parse `Path=` and `DBusActivatable=` into `DesktopEntry`; extend the existing parser tests.
- [ ] `TERMINAL` const (decision 2a); the shell's `spawn.rs` imports it; `cargo check -p celestina` and its `spawn` tests pass.
- [ ] `launch_argv` with tests: `%f`, `%F`, `%u`, `%U`, two targets under `%f`, none under `%F`, no file code in `Exec`, `%i`, `%c`, `%%`, an unknown code, quoted `Exec` words, a target with spaces and one that starts with `-` (made absolute), `Terminal=true`, `Path=` existing and missing, an `Exec` of only codes (`None`).
- [ ] Check: `cargo check -p celestina-core`, `cargo test -p celestina-core desktop_entry`.

## Chunk 2: Siderita

**Files:** `siderita/model/src/apps.rs`, `copy.rs`, `suite.rs` (comment at 66), `siderita/ROADMAP.md`, `siderita/VALIDATION.md`.

- [ ] Rewrite `launch_with` as above; drop the `gtk-launch` wording from the doc comments at `apps.rs:24,144` and `suite.rs:66`.
- [ ] Tests with the fake entry: the file reaches the script as the argument; an unknown id; an `Exec` that is only codes; a `Terminal=true` entry builds the argv with the terminal words (assert the argv, do not run it).
- [ ] `siderita/ROADMAP.md:198`: say the asynchronous failure no longer applies, or remove the sentence if nothing else in it holds.
- [ ] `siderita/VALIDATION.md`: add `VAL-SID-LAUNCH-1` (pending): in the real session, "Abrir con…" on a text file with Grafita, on an image with Fluorita, with an entry that has `Terminal=true`, and Hematita's hand-off with a folder.
- [ ] Check: `cargo check --manifest-path siderita/Cargo.toml -p siderita`, `cargo test --manifest-path siderita/Cargo.toml -p siderita-model apps`, `bash scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`.

## Delivery exit

- [ ] `cargo fmt`, then `python3 scripts/session-checks.py celestina` and `python3 scripts/session-checks.py siderita` once each; count runs in the evidence.
- [ ] Simulate the sealed commit. `/simplify` on the code, `stop-slop` on the docs.
- [ ] Final review `LAUNCH-1.R` with `/code-review` by a model other than the implementer, at most 2 rounds.
- [ ] `rg -n 'gtk-launch'` outside history, evidence and archives lists only the restore-list entries named in the audit.
- [ ] Evidence: model, reasoning, rounds, defects, runs, "no smoke ran", what nobody saw on screen (`VAL-SID-LAUNCH-1`).
- [ ] Hand the author the landing command with `--summary`.

## Not in this plan

- `DBusActivatable` through `org.freedesktop.Application.Open`.
- Removing `gtk3` from the system, or changing the terminal choice.
- The icon-theme read of `settings.ini`, which links nothing.
