# Code map — implementation plan

> **For agentic workers:** executed natively by the session that wrote it
> (superpowers:executing-plans). Steps use checkbox (`- [ ]`) syntax.

**Goal:** `code-map PATH` prints a one-line-per-file map of a project's code
from its header comments (or public items), for Celestina, Melibea and the
niri fork, and every session is told to read it before searching.

**Architecture:** one Python 3 module, `scripts/code_map.py` in Celestina
(standard library only), is both the CLI and the library the header guard
imports. `~/.local/bin/code-map` is a symlink to it. Repository options live
in an optional `.code-map.toml` at a repository's root.

**Spec:** `~/CODIGO/2026-11-25-code-map-design.md` (approved 2026-11-25),
committed with this unit under `docs/superpowers/specs/`.

## Global constraints

- Celestina unit `DEV-3-A`, prefix `suite`, kind `maintenance`; sensitive
  paths (`scripts/*.py`, the root `AGENTS.md`): ordinary unit, at most 3
  review rounds. Hosted, like DEV-2, by a born-archived suite plan sealed by
  hand (TRK-1 excludes code).
- Do not change `docs/projects.toml`, `scripts/production_artifact.py`,
  `scripts/check-architecture-contract.sh`, `scripts/architecture_scanners.py`
  or any `*-baseline.tsv`: they are verification inputs of every project.
- Development truth in English. Python 3.11+ standard library (`tomllib`).

## Decisions (implementation calls on the design)

- **The header rule without a baseline.** The design's ratchet baseline is
  replaced by a simpler rule with the same effect: the pre-commit hook fails a
  commit that ADDS a source file without a header. Existing files are not
  listed anywhere; adding a header to one later needs no baseline edit, and
  no project prefix needs a new shared ratchet (which would mean editing
  `docs/projects.toml`). The guard is `scripts/check-code-headers.py`, run by
  `scripts/git_hooks.py` `pre_commit` after `check-staged-units.py`.
- **Sources:** `.rs .py .qml .sh .cpp .cc .h .hpp .kt` and executable files
  with a `sh`/`python3` shebang and no extension.
- **Always skipped directories:** `.git target build node_modules __pycache__
  dist .landing` and any name starting with `.cargo-target`; plus the globs in
  `.code-map.toml` `skip`.
- **Header extraction** (`header(path) -> str | None`): the first comment
  block before code, skipping a shebang, `#![...]`/`#pragma once`/`set -eu`
  lines, `import`/`package`/`#include`/`pragma` lines and blank lines; SPDX
  and `Copyright` lines are not a header. Rust: `//!` lines. Python: the module
  docstring, else a `#` block. Shell: a `#` block. QML, C++, Kotlin: a `//`
  block or a `/* */` block. Result: the first sentence (to the first `. `, or
  the block's end), whitespace collapsed, cut to 160 characters with `…`.
- **Public items** (`symbols(path) -> list[str]`, at most 8, then `…`): Rust
  top-level `pub [async] fn|struct|enum|trait|mod|const|static|type NAME`;
  Python top-level `def|class NAME` not starting with `_`; QML the root type
  and its `signal NAME`; shell `NAME() {`; C++ `class|struct NAME`; Kotlin
  `[modifiers] class|object|interface|fun NAME`.
- **Output:** a header line `# code map: <path> — N files[, * = changed since
  <fork_base>]`, then per directory (repository-relative, sorted) a line
  `dir/` and per file `  name  text`, text = header, or `[no header] ` +
  symbols. `--symbols` appends `  {symbols}` to every file. A `*` before the
  name marks a file in `git diff --name-only <fork_base>` (committed and
  working-tree changes).
- **CLI:** `code_map.py [PATH ...] [--symbols]`. The repository is
  `git rev-parse --show-toplevel` of the first PATH (cwd by default); with no
  PATH, the config's `roots` (default `.`). Exit 2 on a PATH outside a Git
  repository. Resolves everything from the repository, never from the
  script's own location, so the symlink works from any repo.
- **Install:** `scripts/install-code-map.sh [--remove]`: `ln -sfn
  <canonical checkout>/scripts/code_map.py ~/.local/bin/code-map`; refuses to
  run from a session worktree (`scripts/worktree.sh`'s marker).

## Review focus

1. A Rust file whose first lines are `#![forbid(unsafe_code)]` then `//!`:
   the header is found.
2. A QML file with `import` lines before its comment: found; a QML file whose
   first comment is inside the root object: not a header.
3. A Python script with a shebang and a `#` block but no docstring: found.
4. `fork_base` naming a revision that does not exist: one clear error line,
   exit 1, not a traceback.
5. A staged rename of a file without a header (not an addition): the guard
   accepts it.

---

### Task 1: the map (`scripts/code_map.py`, tests)

**Files:** create `scripts/code_map.py`, `scripts/test-code-map.py`,
`scripts/test-code-map.sh` (runs the Python test like
`scripts/test-land-unit.sh`).

**Interfaces (produce):** `header(path: Path) -> str | None`,
`symbols(path: Path) -> list[str]`, `is_source(path: Path) -> bool`,
`load_config(repo: Path) -> Config` (`roots: list[str]`, `skip: list[str]`,
`fork_base: str | None`), `source_files(repo: Path, paths: list[Path],
config: Config) -> list[Path]`, `changed_since(repo: Path, base: str) ->
set[str]` (raises `MapError`), `render(repo, files, changed, with_symbols)
-> str`, `main(argv) -> int`.

- [ ] Tests first, each on files written to a temporary directory:
  `test_rust_header_after_inner_attribute`, `test_python_docstring_and_hash_block`,
  `test_shell_header_after_shebang_and_set`, `test_qml_header_after_imports`,
  `test_qml_comment_inside_root_is_not_a_header`, `test_cpp_block_comment`,
  `test_kotlin_header_after_package`, `test_spdx_is_not_a_header`,
  `test_first_sentence_and_cut_at_160`, `test_symbols_per_language`,
  `test_skipped_directories_and_config_globs`,
  `test_render_marks_files_changed_since_fork_base` (a temporary Git repo with
  two commits), `test_unknown_fork_base_is_one_error_line`,
  `test_main_maps_another_repository_than_its_own` (runs the module with cwd
  in a temporary repo).
- [ ] Run `python3 scripts/test-code-map.py`: they fail.
- [ ] Implement until they pass.
- [ ] Measure on the real trees and record in the evidence: line count and
  bytes of `code_map.py celestina`, `code_map.py selenita`,
  `code_map.py ../MELIBEA`, `code_map.py ../NIRI-MELIBEA` (after Task 3's
  config). The shell's must be under 64 KB.

### Task 2: the header guard

**Files:** create `scripts/check-code-headers.py`; modify
`scripts/git_hooks.py` (`pre_commit`); tests in `scripts/test-code-map.py`.

- [ ] Tests: `test_guard_refuses_an_added_source_without_header`,
  `test_guard_accepts_added_with_header_renamed_and_modified_without`,
  `test_guard_skips_config_globs_and_non_sources` (temporary Git repo, staged
  changes, `check-code-headers.py --root`).
- [ ] Implement: `git diff --cached --name-only --diff-filter=A
  --no-renames`… then drop renames (`--find-renames` with `R` status are not
  additions); each added source without a header gives `code header: PATH
  starts with no header comment; add one line that says what the file is`;
  exit 1 when any.
- [ ] Wire it in `pre_commit` after `check-staged-units.py`.
- [ ] Run `sh scripts/test-code-map.sh` and `sh scripts/test-land-unit.sh`
  (its real-guard test runs the hooks): both pass.

### Task 3: wiring and the other repositories

**Files (Celestina):** root `AGENTS.md` (preflight step 5), 
`scripts/install-code-map.sh`, `CONTRIBUTING.md` only if it lists the hooks'
guards, `docs/contracts/landing.md` only if it lists them, the DEV-3 records
(plan born archived, evidence, design and plan copies, root `ROADMAP.md` and
`STATUS.md`, inventory).

**Outside Celestina** (plain commits on `main`, no push without the author's
request):
- `MELIBEA/AGENTS.md`: run `code-map` before searching; new `.rs` files start
  with a `//!` line.
- `NIRI-MELIBEA/AGENTS.md` (new, short: what the fork is, its base
  `8ed0da4`, `code-map`, where the fork's notes are) and
  `NIRI-MELIBEA/.code-map.toml` (`roots = ["src", "niri-config", "niri-ipc"]`,
  `fork_base = "8ed0da4"`, `skip = ["**/snapshots/**"]`).
- The author's global `CLAUDE.md`: one line, before exploring a repository's
  code run `code-map` (or `scripts/code_map.py` in Celestina).
- Run `scripts/install-code-map.sh` from the canonical checkout once DEV-3-A
  is on `main`; check `code-map --help` from `~/CODIGO/MELIBEA`.

- [ ] Step 5 of the root `AGENTS.md`: "Map the area with
  `python3 scripts/code_map.py PATH` (one line per file), then search with
  `rg`…", keeping the file under its 16384-byte budget.
- [ ] `/simplify` over the code; `stop-slop` over the new prose.
- [ ] Guards: `bash scripts/check-documentation-contract.sh`,
  `python3 scripts/check-language-contract.py`,
  `bash scripts/check-architecture-contract.sh`, `sh scripts/test-code-map.sh`,
  `sh scripts/test-land-unit.sh`, `python3 scripts/check-staged-units.py
  --root . <inventory>`.
- [ ] Review `DEV-3-A.R`, fix, seal, commit; the author merges by
  fast-forward, pushes and closes the worktree; then the install and the
  other repositories' commits.

## Models (heuristic estimate)

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| Tasks 1–3 | this session (Opus) | as set | Small and tightly coupled; touches the commit hooks; done in-session, no subagents |
| DEV-3-A.R · final review | Sonnet | high | Different from the implementer; `/code-review` |
