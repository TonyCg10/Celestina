# Qt remnants retirement Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** No Qt, QML, C++, CMake or qmllint left that nothing runs: the shared style package becomes data (tokens, fonts, icons) read by Rust only, the guards and CI stop scanning for what no longer exists, and the stale Qt wording in status files goes.

**Architecture:** One branch `unit/suite/QT-RETIRE-1`, five chunks, one landing. `celestina-style/` keeps its path (about 50 files include or read it): only its QML module role ends.

**Spec:** none; scope from the 2026-12-20 audit (below). Precedent: `CEL-QT-REMOVE` (`docs/history/qt-shell-halt-and-salvage.md`).

## Audit (2026-12-20, `git ls-files`)

Every app is Rust and installed: shell, Cuprita, Hematita, Selenita, Magnetita, Grafita, Calcita, Siderita, Fluorita. Left that is Qt-shaped:

| Where | What | Live consumer |
|---|---|---|
| `celestina-style/` | 60 tracked `.qml/.cpp/.h`, `CMakeLists.txt`, `qmldir`, `fonts.qrc`, `icons.qrc`, `tests/quicktest_main.cpp`, `gallery/run.sh`, `CelestinaDesignTokens.qml` (generated), `check-style-contract.sh`, `glass-reference.py` | none |
| `celestina-style/` | `tokens.toml`, `fonts/`, `icons/`, `scripts/gen-tokens.py`, contrast scripts | **yes**: `celestina-tokens`, `celestina-paint`, `celestina-lock` (`include_bytes!`), greeter, Calcita/shell deploy scripts |
| `docs/projects.toml` | `celestina-style` `kind = "qml-module"`, `version_source = cmake-project`, toolchains `cmake cxx qt`; stale `siderita-qt` and `fluorita-qt` in `commit_roots` | registry |
| `scripts/` | QML rules in `architecture_scanners.py` (84 hits) and `check-architecture-contract.sh` (91), `qmllint-cxxqt.sh`, `qmllint-baseline.tsv`, `qml-dev.sh` and their tests, Qt bits of `production_artifact.py`, `commit_scope.py`, `code_map.py` | CI `contracts.yml` lines 62 and 88 |
| `docs/standards/rust-cpp-qt-qml.md` | Qt rules | registry reading trigger |
| `scripts/fixtures/architecture/` | 13 `.qml` fixtures | the QML scanner tests |
| `fluorita/spikes/` | `qt_probe.qml`, two Python probes | none |
| Text | `celestina-rs/AGENTS.md` and `STATUS.md` ("Qt render-seam"), `magnetita/STATUS.md` ("Qt app"), `VAL-STYLE-13` (Qt tint), qsTr wording in root `AGENTS.md` | none |
| Ignored dirs | `celestina/build/` (CMake cache, 75 `.qml` copies), `celestina-style/build/` | none |

Untouched: historical `docs/evidence`, `docs/history`, `docs/plans/archive`, `docs/inventories` (bytes stay), `magnetita-android` (Kotlin app), the `celestina-qt` retired row.

## Decisions (author approved all three on 2026-12-20)

1. **Version source of `celestina-style`:** (a). Today the CMake project line carries 1.13.4 and `version_contract.py` reads only `cmake-project`, `cargo-package`, `gradle-version-name`. Add a `toml-key` kind and put `version` in `tokens.toml`. Rejected: retiring the project and moving the assets under `celestina-rs/crates/celestina-tokens` (about 50 path edits).
2. **Delete ignored build dirs** `celestina/build` and `celestina-style/build`: yes, caches nothing reads.
3. **`fluorita/spikes/`:** delete the three Qt probes (their report is in `docs/informes-spikes`).

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One worktree: `scripts/worktree.sh open suite QT-RETIRE-1`. `python3 scripts/agent-context.py PATH` and `code-map PATH` before each area, then `rg`.
- Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `QT-RETIRE-1`, prefix `suite:`, evidence `docs/evidence/2026-12-DD-qt-retire-1.md`. Subjects `suite-maintenance:`. Landing is the author's: `python3 scripts/land-unit.py unit/suite/QT-RETIRE-1 --kind maintenance`. Registry and guard files are landing tooling: critical tier.
- Deliveries: a chunk is one commit checked only by what it touches (`cargo check -p`, the script's own `test-*` file). Battery, `/simplify`, review and landing happen once, with all chunks done. No second landing without asking.
- **No smoke, no nest, no screenshots, nothing in the background.** The evidence says so and lists what nobody saw. Touch no `celestina/scripts/smoke*`.
- `CARGO_BUILD_JOBS=3`, load < 8 before the battery. No release build. No `unsafe`, no `#[allow]`.
- Root `AGENTS.md` is at budget: every edit removes at least as much as it adds.
- Language guard: Spanish in docs only as quoted code-span literals.
- Delete, never recover from history; a moved or removed guard row goes with its baseline row in the same commit (`commit_policy.shared_ratchet_files`).

## Deliveries → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| QT-RETIRE-1 · all Qt remnants | 1 style package; 2 registry and version; 3 guards, CI, standard; 4 spikes and ignored dirs; 5 text sweep | 1 |

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session QT-RETIRE-1 | Opus 5.5 | medium | registry, version contract and guards are landing tooling |
| 1 style package | Sonnet 5.5 (session) | medium | deletions plus one generator edit |
| 2 registry, version | Opus (session) | medium | `version_contract.py` new kind, history rows |
| 3 guards, CI | Opus (session) | high | removing rules without opening a hole in the Rust ones |
| 4, 5 | Sonnet (session) | medium | deletions and text |
| `.R` review | Sonnet 5.5 | high | a model other than the implementer; `/code-review` |

No subagents: no chunk writes enough new code. Raise reasoning before model. Evidence records model, reasoning, rounds and defects.

---

## Chunk 1: style package becomes data

**Files:** `celestina-style/`.

- [ ] `git rm` every tracked `*.qml`, `*.cpp`, `*.h`, `CMakeLists.txt`, `qmldir`, `fonts.qrc`, `icons.qrc`, `tests/`, `gallery/run.sh`, `scripts/{build,smoke}-production.sh` only if nothing else calls them (`rg` first), `scripts/check-style-contract.sh`, `scripts/glass-reference.py` (reads the generated QML; delete with `gallery/reference/*.png` only if `rg` finds no other reader).
- [ ] `gen-tokens.py`: drop `--out-qml`, `render_qml` and `CelestinaDesignTokens.qml`; `--check` still verifies the Rust output. `celestina-style/scripts/test-gen-tokens.py` keeps passing: update it to the Rust-only contract. Run both.
- [ ] Keep `contrast` scripts, `sync-lucide-icons.sh`; `sync-phosphor-shapes.sh` mentions Qt: read it, drop the Qt part only.
- [ ] `verify-production.sh`: replace `all_qmllint` with `gen-tokens.py --check` plus the contrast test; `build-production.sh` becomes a no-op that checks the data files exist, or goes if the registry (chunk 2) lets a data project have none.
- [ ] `DESIGN.md`, `README.md`, `AGENTS.md`, `STATUS.md`, `ROADMAP.md` of the package: say it is data; drop QML sections. `STYLE-M1` stays a planned row, reworded to tokens and icons.
- [ ] Check: `python3 celestina-style/scripts/gen-tokens.py --check`, `python3 celestina-style/scripts/test-gen-tokens.py`, `python3 celestina-style/scripts/test-contrast-contract.py`, `cargo check -p celestina-tokens`, `cargo check -p celestina-paint`.

## Chunk 2: registry and version contract

**Files:** `docs/projects.toml`, `scripts/version_contract.py`, `scripts/project_registry.py`, `scripts/test-version-contract.py`, `docs/version-history.tsv` only if the contract demands a row.

- [ ] Decision 1 option (a): `toml-key` kind (path, key); `celestina-style` reads `version` from `tokens.toml`, value stays 1.13.4. A test for the new kind next to the `cmake-project` ones; remove the `cmake-project` kind only when no project uses it.
- [ ] `celestina-style` entry: `kind = "data"` (or the registry's nearest existing kind; check `project_registry.py`), `toolchains = ["python"]`, production inputs without QML, CMake, `.qrc`; drop `artifact_paths` of `.so`.
- [ ] Remove `celestina-rs/crates/siderita-qt/` and `fluorita-qt/` from `commit_roots` of Siderita and Fluorita (crates deleted by SID-RUST-2).
- [ ] Check: `python3 scripts/test-version-contract.py`, `python3 scripts/test-production-artifacts.py`, `python3 scripts/agent-context.py celestina-style`.

## Chunk 3: guards, CI, standard

**Files:** `scripts/architecture_scanners.py`, `check-architecture-contract.sh`, `test-architecture-scanners.sh`, `qmllint-cxxqt.sh`, `qmllint-baseline.tsv`, `test-qmllint-target.sh`, `qml-dev.sh`, `test-qml-dev.sh`, `production_artifact.py`, `commit_scope.py`, `code_map.py`, `glass_canvas_contract.py`, `radius_contract.py`, `check-language-contract.py`, `check-sealed-colours.py`, their tests, `scripts/fixtures/architecture/`, `.github/workflows/contracts.yml`, `docs/standards/rust-cpp-qt-qml.md`, `docs/projects.toml` reading triggers.

- [ ] Per file: `rg -n -i 'qml|qmllint|\.qrc|qt'` and remove only the QML/C++ branch; the Rust rules and their tests stay byte for byte. `code_map.py` keeps reading `.rs`; drop QML header parsing only if no tracked file needs it.
- [ ] Delete the whole-purpose files (`qmllint-*`, `qml-dev*`, QML fixtures); their CI steps (`contracts.yml` lines 62 and 88) go with them. Rename the standard to `rust.md` and cut it to the Rust rules, or delete it if the Rust rules live in `architecture.md`; fix the registry trigger and every link (`documentation_contract` finds the strays).
- [ ] Ratchets: lower or drop each baseline row the removal empties, in the same commit (`qmllint-baseline.tsv`, `architecture-baseline.tsv`, `language-baseline.tsv`, `radius-baseline.tsv`, `glass-canvas-baseline.tsv`).
- [ ] Check after each file: its own `test-*`. A rule that loses its only QML case keeps a Rust case or goes whole; none is left asserting nothing.
- [ ] Do not weaken a security guard: `check-lock-alignment.py`, `check-smoke-paths.py`, the PAM/polkit paths are out of scope even if they mention Qt in a comment.

## Chunk 4: spikes and ignored dirs

- [ ] `git rm fluorita/spikes/qt_probe.qml fluorita/spikes/measure_closure.py fluorita/spikes/probe_environment.py` after `rg` confirms nothing reads them (decision 3).
- [ ] Decision 2 yes: `rm -rf celestina/build celestina-style/build`, naming the two paths; check they are ignored and hold no source (`git status --ignored`, `git ls-files celestina/build` empty).

## Chunk 5: text sweep

- [ ] `celestina-rs/AGENTS.md` and `STATUS.md`: drop the "Qt render-seam" exception text; say what the crates hold today (check `Cargo.toml` members first).
- [ ] `magnetita/STATUS.md` and other STATUS heads that still describe a Qt app as current: `rg -n -i '\bqt\b|qml|qsTr' */STATUS.md */README.md */AGENTS.md AGENTS.md`; fix the ones that state present tense, leave history sections.
- [ ] `celestina-style/VALIDATION.md`: `VAL-STYLE-13` (Qt tint) marked obsolete with the date and reason.
- [ ] Root `AGENTS.md` and `docs/standards/language.md`: product copy is declared by the `language-contract: product-copy` head; the `qsTr()` clause goes (net shorter).
- [ ] Update `ROADMAP.md`/`STATUS.md` of the suite with one line: Qt fully retired, date.
- [ ] Check: `bash scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`.

## Delivery exit

- [ ] `cargo fmt`, then `python3 scripts/session-checks.py celestina-style` and the projects whose files changed; count runs in the evidence (more than 2 explained).
- [ ] `/simplify` on the scripts changed (in the session), `stop-slop` on the docs.
- [ ] final review `QT-RETIRE-1.R` with `/code-review`; at most 2 rounds (3 if it touches a security guard, which it must not).
- [ ] Evidence file: model, reasoning, rounds, defects, run count, "no smoke ran", what nobody saw (the deploy scripts that read `celestina-style/icons` and `fonts`: `rg`-verified paths only).
- [ ] `rg -l -i 'qml|cmake|cxx-qt|qmllint' -- . ':!docs/evidence' ':!docs/history' ':!docs/plans/archive' ':!docs/inventories' ':!magnetita-android'` lists nothing that is not a historical or retired-row mention.

## Not in this plan

- Renaming `celestina-style` (decision 1 option (b) would reopen it).
- Any change to the Rust apps, `celestina-paint`, or token values.
- `magnetita-android`.
