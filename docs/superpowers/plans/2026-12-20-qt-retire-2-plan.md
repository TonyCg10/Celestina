# Qt retirement, second pass Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Close what `QT-RETIRE-1` (landed 46fe596e, 2026-12-20) left: the language scanner's QML branches, stale `commit_roots`, one dead colour module, and two texts that still describe Qt files that are gone.

**Size:** small. One delivery `QT-RETIRE-2`, four chunks, one landing, one session. Precedent and lessons: [`2026-12-20-qt-remnants-retirement-plan.md`](2026-12-20-qt-remnants-retirement-plan.md).

## Audit (main 46fe596e)

| Item | Fact |
|---|---|
| `scripts/check-language-contract.py` | `.qml` in the suffix list (line 20), `QSTR_LITERAL` (35), the `.qml` branch (216-222); `test-language-contract.py` has 6 QML/`qsTr` cases. No tracked `.qml` exists. |
| `docs/projects.toml` | `commit_roots` of Siderita (213) and Fluorita (369) still list `siderita-qt/`, `siderita-embedded/`, `fluorita-qt/` crates. None exists in `celestina-rs/crates`. `QT-RETIRE-1` kept them on purpose; the reason is not recorded: find it first. |
| `celestina-rs/crates/celestina-tokens/src/niri_colours.rs` | `SEALED` holds 4 literal colours; `include_text()` has no caller anywhere (`rg niri_colours` finds only `lib.rs:11`). No guard ties the literals to `tokens.toml`. Header says "Copied from the halted tree". |
| `celestina-style/icons/LICENSE-phosphor.txt` (26-28) | Names `CelestinaIconShapes.qml` and `scripts/sync-phosphor-shapes.sh`, both deleted. `celestina/crates/celestina-app-kit/src/file_icon/shapes.rs` has no generator now. |
| Rust comments | 258 lines say "Qt"; nearly all are history ("the Qt build's strings"). Known false present tense: `hematita-engine/src/lib.rs:9` ("the Qt build today, the Rust build next"). |

## Decisions (author approved both on 2026-12-20)

1. **`niri_colours.rs`:** (a) delete the module and its `lib.rs` line, since nothing calls it; or (b) keep it and add a test that checks the 4 literals against `tokens.toml`. **Approved: (a).** If a consumer turns up in the shell or `config.kdl` scripts, switch to (b).
2. **Comments:** no bulk sweep (`~/.config/claude/CLAUDE.md`, "no se quitan comentarios viejos en bloque"). Fix only the lines whose present tense is false, found with `rg -n -i 'qt (build )?today|qt thread'` plus the one above. Approved, at most 10 lines.

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. Worktree `scripts/worktree.sh open suite QT-RETIRE-2`; never edit the canonical checkout. `python3 scripts/agent-context.py PATH` and `code-map PATH` before each area.
- Ledger: one row in TRK-1, id `QT-RETIRE-2`, prefix `suite:`, evidence `docs/evidence/2026-12-DD-qt-retire-2.md`. Subjects `suite-maintenance:` with a recognized imperative verb (Add, Fix, Remove, Update, Verify; not Let, not Retire). Landing is the author's, with an explicit summary: `python3 scripts/land-unit.py unit/suite/QT-RETIRE-2 --kind maintenance --summary "Remove ..."`.
- Deliveries: a chunk is a commit checked by what it touches. Battery, `/simplify`, review, landing once. No smoke, no nest, no screenshots, nothing in the background. No release build. `CARGO_BUILD_JOBS=3`.
- **Simulate the sealed commit before handing over** (lesson of `QT-RETIRE-1`: the hook measures the squashed index against the baselines of `main`, so a guard change plus a baseline change that each pass alone can fail together): in a throwaway worktree, `git reset --soft main`, commit with the hooks, then delete it.
- Root `AGENTS.md` at budget: each edit removes as much as it adds. Spanish in docs only as quoted code-span literals.

## Deliveries → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| QT-RETIRE-2 · second pass | 1 language scanner; 2 registry roots; 3 colour module; 4 texts | 1 |

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session QT-RETIRE-2 | Opus 5.5 | medium | the scanner is a landing hook; the last unit failed on exactly that |
| 1 scanner | Opus (session) | high | remove branches without opening a hole |
| 2 roots | Opus (session) | medium | history audit must keep resolving |
| 3, 4 | Sonnet 5.5 (session) | medium | a deletion and text |
| `.R` review | Sonnet 5.5 | high | a model other than the implementer; `/code-review` |

No subagents. Evidence records model, reasoning, rounds, defects.

---

## Chunk 1: language scanner

**Files:** `scripts/check-language-contract.py`, `scripts/test-language-contract.py`, `AGENTS.md`, `docs/standards/language.md`.

- [ ] Remove `.qml` from the suffix list, `QSTR_LITERAL` and the `.qml` branch; the `language-contract: product-copy` head stays the only way to declare product copy. Remove the 6 QML/`qsTr` test cases; keep the prose case ("`qsTr` in prose") only if it tests something still true.
- [ ] Root `AGENTS.md` "Repository language": drop "`qsTr()` in QML or" (net shorter). Same line in `docs/standards/language.md`.
- [ ] `rg -n 'language-baseline'`: no row names a `.qml` (all gone in `QT-RETIRE-1`). If one does, remove it in the same commit.
- [ ] Check: `python3 scripts/test-language-contract.py`, `python3 scripts/check-language-contract.py`, `bash scripts/check-documentation-contract.sh`.

## Chunk 2: registry roots

**Files:** `docs/projects.toml`, `scripts/test-*` that read it.

- [ ] Find why `QT-RETIRE-1` kept `siderita-qt/`, `siderita-embedded/` and `fluorita-qt/` (`git log -S` on `docs/projects.toml`, its evidence `docs/evidence/2026-12-20-qt-retire-1.md`). If the history audit or `commit_scope.py` needs them to resolve old commits, move them to a `[[retired_projects]]` row instead of deleting; otherwise remove.
- [ ] Check: `python3 scripts/audit-version-commits.py --since <first commit of 2026-09>`, `bash scripts/test-commit-scope.sh`, `python3 scripts/agent-context.py siderita`.

## Chunk 3: colour module (decision 1a)

**Files:** `celestina-rs/crates/celestina-tokens/src/{lib.rs,niri_colours.rs}`.

- [ ] `rg -n 'niri_colours|SEALED|include_text'` across the repo, `~/.config/niri` scripts excluded: confirm no caller. Delete the file and `pub mod niri_colours;`. Fix the crate docs that name it.
- [ ] Check: `cargo check -p celestina-tokens`, `cargo test -p celestina-tokens`, then `cargo check -p celestina-shell` and `-p celestina-paint` (its consumers).
- [ ] If a caller exists, stop and use decision 1b: a test in `celestina-tokens` asserting the 4 literals equal their `tokens.toml` entries.

## Chunk 4: texts

- [ ] `celestina-style/icons/LICENSE-phosphor.txt`: say the Phosphor fill geometry lives in `celestina/crates/celestina-app-kit/src/file_icon/shapes.rs`, maintained by hand; drop the QML and script names. Add the same one line to the head of `shapes.rs` only if it states the source.
- [ ] Decision 2: fix the false present-tense comments (known: `celestina-rs/crates/hematita-engine/src/lib.rs:9`), at most 10 lines.
- [ ] Check: `cargo check -p hematita-engine`, `bash scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`.

## Delivery exit

- [ ] `cargo fmt`, then `python3 scripts/session-checks.py celestina` once; count runs in the evidence.
- [ ] Simulate the sealed commit (Global Constraints).
- [ ] `/simplify` on the scripts changed, `stop-slop` on the docs; final review `QT-RETIRE-2.R` with `/code-review`, at most 2 rounds.
- [ ] Evidence: model, reasoning, rounds, defects, runs, "no smoke ran", what nobody saw.
- [ ] Hand the author the landing command with `--summary`.

## Not in this plan

- A bulk rewrite of Rust comments that say "the Qt build" as history.
- `magnetita-android`, token values, any app behaviour.
