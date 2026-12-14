# Evidence: HEM-RUST-APP: the six sections of the Rust Hematita

- **Date:** 2026-12-13
- **Scope:** units H2, H3, H4 and H5 of the [Hematita-in-Rust plan](../superpowers/plans/2026-12-13-hematita-rust-plan.md), joined by the author into one unit that is verified, reviewed and landed once: Rendimiento (H2), Procesos and Aplicaciones (H3), Sensores and Servicios (H4), Almacenamiento (H5). `hematita/rust/` only, plus the copy of USAGE's two controls described below.
- **Environment:** worktree `suite-HEM-RUST-APP`, branch `unit/suite/HEM-RUST-APP`; nested niri only (`dev-session.sh --own-bus --monitor none`, host-wide nest lock), the scripted machine (`HEMATITA_FAKE=1`); nothing against the live session, no real signal, unit or disk action.
- **Artifact:** not applicable; no production artifact changes (`hematita/rust/` is not in `docs/projects.toml`; the smoke phase builds it beside the shell's binary).
- **Models:** H2, H3, H4 implemented by Sonnet 5.5, H5 by Opus 5.5 (commit trailers; reasoning as the plan's table). Final review `HEM-RUST-APP.R`: Opus 5.5, high, `/code-review`. This session (Sonnet 5.5) ran the checks, `/simplify`, the captures and the fixes.
- **Ledger:** row `HEM-RUST-APP` in TRK-1, born `active`; the landing closes it.

## What each section delivers

- **Rendimiento (H2):** side list of CPU, memory, GPU, disks and networks with a sparkline each; the detail graph (60 samples, `DrawShape::Area` at 0.14 alpha, stroke 2, kind colours as the Qt build, warning at 80 %, danger at 90 %), the facts below it, a per-core grid toggle, an unplugged disk reads unavailable. No glide: AREA measured 7.1 points of one core and dropped it, so a new sample jumps.
- **Procesos (H3):** virtual list (rows in view only), search with a 150 ms debounce, header sort, cursor kept on the same PID across refreshes, Terminar and Matar through a confirm dialog; the engine's gate runs again at send time, so a process that exited or whose PID was reused is refused with a line saying why; a foreign process asks through privilege.
- **Aplicaciones (H3):** the same table grouped by application, folded at start; Right unfolds, Left folds, Enter or Space toggles; `app-window` icon fallback.
- **Sensores (H4):** one card per hwmon chip, one row per channel with the session's extremes and the kernel's limit beside the value; a vanished chip reads unavailable and the others keep updating.
- **Servicios (H4):** the three scope toggles (system, session, services only), search over name and description, start, stop, restart through a confirmation, the bus-error line, only listed units are acted on; stale answers are dropped.
- **Almacenamiento (H5):** locations with fill meters, folder browsing with crumbs and Backspace up, scan with progress and cancel, the analysed view (usage list and treemap at 42/58, duplicates and empty filters, details card), trash and permanent deletion through a dialog; a folder argument opens the section on it and a second launch hands a folder over.

## Decisions outside the plan (from the chunk hand-overs and the code)

- **Enter and Space are one `UiEvent::Activate` in the toolkit.** Pages cannot tell them apart. Procesos/Aplicaciones treat Activate as the fold or the row action; Almacenamiento's analysed list uses it to toggle the mark, so Enter marks like Space (the Qt build had Enter open). Right arrow and a double click (400 ms) enter a folder there and the hint says `Derecha entra`. **Pending fix in the toolkit:** deliver Enter and Space separately.
- Servicios asks for confirmation also on Iniciar (the plan listed all three; the Qt build did not confirm Iniciar).
- The three scope toggles and the unit buttons are this package's own (`services::toggle`, `pub(crate)`), not the base's `icon_toggle`, because the base's toggle animates and a filter must not.
- `SectionView` gained hooks the plan did not list: `shown`, `open_folder`, `focus_key`. `activation::Raise` holds a post closure (`connect`) so a second launch posts `Message::Open`; `args` takes a positional `[FOLDER]`.
- Almacenamiento has no search field (neither Qt nor the preview has one); a test proves the toolkit field eats Delete and Shift+Delete and the page ignores Delete from non-list nodes. Scanning shows one panel (preview), not two (Qt). Dialog button `Borrar definitivamente` (preview). Locations enter on one click; the scan-failed note clears on the next scan.
- Extra file `storage/view.rs` beyond the plan's list; `storage/mod.rs` is 1613 lines (no size guard refuses it: `check-architecture-contract.sh` and `check-crate-size.py` pass).
- Dev-dependency `celestina-wayland` for the text-field test (Cargo.lock changed).
- Commit `00288164` copied USAGE's `treemap` and `usage_list` controls into this branch because USAGE had not landed; it was dropped in the rebase onto `main` (see "Landing").

## Procedure

```sh
export CARGO_BUILD_JOBS=3
cargo clippy --manifest-path hematita/rust/Cargo.toml --all-targets -- -D warnings
python3 scripts/session-checks.py hematita
bash scripts/check-architecture-contract.sh; python3 scripts/check-crate-size.py
CARGO_TARGET_DIR=target/session-checks cargo build --offline --locked --release --manifest-path hematita/rust/Cargo.toml
sh celestina/scripts/smoke.sh --binary target/session-checks/debug/celestina --only hematita
# nest captures and the CPU passes: a wrapper under the host-wide nest lock, inside dev-session.sh --own-bus --monitor none --once
```

## Result

| What | Result |
|---|---|
| `cargo clippy --manifest-path hematita/rust/Cargo.toml --all-targets -- -D warnings` | first run refused 29 items (24 in tests: `expect`/`unwrap`/`panic`; five in code: `chunks_exact`, `is_multiple_of`, `Some(..).filter`, `let..else`); all fixed, no `#[allow]`; clean |
| `python3 scripts/session-checks.py hematita` | **run 3**, exit 0, 64 tests. Run 1: code finished, after the review's fixes. Run 2: after the three layout fixes below. Run 3: after the rebase onto `main` with USAGE landed (see "Landing"). |
| `scripts/check-architecture-contract.sh`, `check-crate-size.py` | OK; no file-size guard refused `storage/mod.rs` |
| `smoke.sh --binary target/session-checks/debug/celestina --only hematita` | `smoke: OK (only: hematita)` three times (before the layout fixes, after them, after the rebase), one window with the app id, Ctrl+2 and Ctrl+6 show Procesos and Almacenamiento, second launch exits 0 without a second window. One earlier attempt failed before any phase: the private target lacked `celestina-lock` and `celestina-lock-verify` (built, then re-run). |
| Private build | `target/session-checks` of this worktree; the release `hematita-rust` is built there for the CPU and the captures only |

### Idle CPU, Rendimiento, fake mode

`hematita-rust --exit-after 80` in a nest at scale 1.5, release build, Ctrl+1; `utime+stime` from `/proc/<pid>/stat` between second 10 and second 70 (100 Hz), as a percentage of one core. Load before each pass 0.5, 0.1, 0.1; a watcher logged load and `pgrep -x cargo`/`rustc` every 5 s: the highest load was 2.6 and neither process appeared in any pass (another session's `followup-verify.sh` ran meanwhile and did not overlap).

| Pass | ticks in 60 s | % of one core |
|---|---|---|
| 1 | 11 | 0.183 |
| 2 | 11 | 0.183 |
| 3 | 10 | 0.167 |
| mean | | **0.178** |

Against `VAL-H1`'s 1 %: under it. The passes ran before the layout fixes below; those touch Sensores, Servicios and Almacenamiento only, not this section.

### Captures

Nest, scale 1 and 1.5, 1000×680, the six sections: [`2026-12-13-hem-rust-app/`](2026-12-13-hem-rust-app/) (`performance-x1.png`, `processes-x1.png`, `applications-x1.png`, `sensors-x1.png`, `services-x1.png`, `storage-x1.png`, and the same with `-x1.5`). References: the Qt boards (`qt-1` to `qt-6`, 1000×680) and the preview sheets in [`2026-12-13-hematita-preview/`](2026-12-13-hematita-preview/). No side-by-side composite was made; I compared by eye. Fake data differs from the boards' real data by design.

## Review

Round 1 of 3, `HEM-RUST-APP.R`: Opus 5.5, high, `/code-review high` plus a hand read of the five review-focus items; it ran no code. Focus items 1 to 3 (signals and the PID gate, unit actions, trash and permanent deletion) read as correct: the dialog keeps pid, start ticks and uid, `confirm` checks them against the newest listing and the gate rereads `/proc`; only listed units are acted on; Delete in the search field edits text, Shift+Delete and the Borrar button always open the dialog, a selection changed after the question is refused. No unwrap, expect, panic, `unsafe` or `#[allow]` in production.

Findings and what was done (fixed here, no second reviewer):

1. Defect, minor: `start_failed` in Almacenamiento stayed true for the whole session and hid the result of Papelera and Borrar. Now cleared on the next key, press or dialog answer.
2. Nit, left: a second launch with a folder switches section even with a dialog open on another page (the dialog comes back on return; `confirm` re-checks the gate, so no safety loss).
3. Nit, fixed: Escanear with Enter now moves focus to Cancelar.
4. Nit, fixed: Procesos' note line cut at 4096 px; it now cuts at the page width.
5. Nit, fixed: `member_groups[at]` indexed unchecked in the details card; now `.get`.
6. Nit, fixed: a stray comment left by the helper move.
7. Nit, fixed: the temp-folder helpers lost the `io::Error` in the failure message; it is in the message again.

Defects found: 1 minor, 6 nits (5 fixed, 1 left). A second round was not run: the fixes are small and the cap is a ceiling.

### Defects the captures found after the review

The first nest captures showed three layout defects the reviewer could not see (it ran nothing): a row or card built without an explicit width took the window's width, not the page's, so its right end was clipped by the list.

- Sensores: cards 1000 px wide in a 768 px page; the values at the right were not visible. Fixed (`.width(width)` on the card entry); test `a_card_is_as_wide_as_the_page_so_the_value_shows`.
- Servicios: rows 1000 px wide; the scope chip (`Sistema`, `Usuario`) was clipped. Fixed; test `a_row_is_as_wide_as_the_card_so_the_scope_chip_shows`.
- Almacenamiento locations: rows wider than the card; the usage words (`x GiB de y GiB`) were clipped. Same fix on the locations, folder and duplicate rows; the locations test asserts the row ends inside the page.

Captures, session-checks (run 2) and smoke were repeated after these fixes; the second smoke passed. The fixes were not reviewed by a second model.

`/simplify` (in this session, no subagents): the four test modules' copies of `texts` and `measure` moved to `crate::tests`; a worker-spawn dedup in Almacenamiento was tried and reverted because it loses the thread names the module doc cites.

## Limits

- **50,000-file scan** (plan H5 step 3) and the **1,500-row list held on Down for 5 s with frame time** (H3 step 3): not run.
- Almacenamiento's browsing, scanning, analysed view and treemap, and every dialog, were not captured: the nest shows only the locations list. The treemap's labels at 640×420 and text scale 1.5 and the rail at 640×420 were not captured for these sections (only 1000×680, scale 1 and 1.5).
- Differences from the boards seen and not decided: the locations' meters stop short of the usage words (the Qt board runs them nearly to the words); Procesos and Servicios leave an empty band between the toolbar and the card (the note line's height); the application rows show no icon in the nest, so the `app-window` fallback and real icons were not seen. Hover, focus ring and the real sampler were not seen either.
- Selection, deletion, signals and unit actions ran only against the fake recorder and the tests; nothing real was acted on.
- Rounds: one review round, no second. `session-checks` run 3 (why above 2: the layout fixes found in the captures, then the rebase); clippy was also run by hand while fixing; smoke four times (one aborted before any phase).
- The `/code-review` reviewer ran no code; the 640×420 layout of Servicios' toolbar (search, counter and six buttons) at text scale 1.5 was only read, not measured.

## Landing

USAGE landed on `main` (`0a799dc6`) while this unit was being closed, and the commit hook reads the canonical ledger, so the branch was rebased onto `main` here: the copy `00288164` of USAGE's controls was dropped, the ledger conflict was resolved by taking `main`'s file and adding the `HEM-RUST-APP` row, and run 3 and a third smoke ran on the result. The captures and the CPU passes ran before the rebase. The branch before the rebase is kept as `backup/HEM-RUST-APP-pre-rebase`. Landing is the parent session's, with `scripts/land-unit.py unit/suite/HEM-RUST-APP --kind maintenance`.

## Landing

- **Base revision:** `0a799dc6b9c7c51da18b901794ba092b0c5378f2`
- **Tier:** medium (maintenance, 9982 lines, zone hematita/rust)
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
