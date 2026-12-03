# Landing tiers (DEV-4) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `land-unit.py` picks a tier from the diff and runs only what that tier needs, with a background full verification of `main` behind every landing that was not full.

**Architecture:** A pure classifier in `scripts/landing.py` reads `scripts/landing-tiers.toml`; `land-unit.py` keeps the tier in its state and passes it to the shell's entries as `CELESTINA_VERIFY_TIER`; `celestina/scripts/verify-production.sh` runs the tier's steps and records them in `verify-scope`. The smoke phases declare their paths, a stamp proves the session's clippy and tests, and `scripts/followup-verify.sh` runs the full verification of `main` afterwards. The shared workspace manifests count for an app only in the part its build reads.

**Tech Stack:** Python 3 (stdlib only: `tomllib`, `fnmatch`-free glob matcher of our own, `unittest`), POSIX sh, Cargo, `systemd-run --user`.

**Spec:** [the design](../specs/2026-12-02-landing-tiers-design.md), including its section "Settled after the builder check", which binds this plan.

## Global Constraints

- Repository text is English; the author is answered in Spanish.
- No change to the release profile; no incremental compilation in production builds.
- Python stdlib only; no new dependency.
- A missing or unknown tier anywhere means `critical` (fail-safe); a doubtful path means the full smoke.
- The session never runs `build-production.sh`, `verify-production.sh`, `complete-production.sh` or `deploy-production.sh` in its worktree; only fixtures and the landing do.
- Never `celestina`, `celestina-lock` or `niri msg` against the live session; nests only through `celestina/scripts/dev-session.sh --own-bus`, `env -i`, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, bounded by `timeout -k 60 2700`; never `pkill -f "niri -c"`; never two smokes at once.
- Check `pgrep -af land-unit.py` before a heavy build, a smoke or a landing; another session may be landing.
- Every unit is critical (it touches `scripts/` and `docs/standards/`): positive and negative fixtures, up to 3 review rounds with a model other than the implementer's.
- Landing and pushing only with the author's direct permission in the session's chat.

## Review Focus

1. **A unit whose only code change is a `bug` fix but whose rebase brings a sensitive file from main.** Expected: the tier reads the unit's own paths (branch diff against the merge base), not main's; main's files never raise or lower it. Test in Task B1 (`test_landing_tier_ignores_paths_main_brought`).
2. **A path that matches no pattern at all** (a new top-level directory, a renamed crate). Expected: it is a zone of its own and, for the shell, an unclaimed input, so the smoke is full. Test in Task C1 (`test_unclaimed_shell_input_means_full_smoke`).
3. **A stale `verify-scope` left by an aborted landing, or one with a field missing or misspelled.** Expected: read as covering nothing, so the landing verifies again. Test in Task B2 (`test_verify_scope_unreadable_covers_nothing`).
4. **A stamp written while files changed mid-run, or by a run whose commands partly failed.** Expected: no stamp. Test in Task D1 (`test_session_checks_writes_no_stamp_when_inputs_move` and `..._when_a_command_fails`).
5. **Two landings in a row while a background run is going.** Expected: one run at a time; when it ends it picks the newest request; it never verifies an older `main` after a newer one. Test in Task E1 (`test_followup_coalesces_requests`).

---

## Units, models and order

The table is a heuristic estimate.

| Unit / task | Model | Reasoning | Why |
|---|---|---|---|
| DEV-4-A · workspace manifests | Sonnet 5.5 | medium | narrow, clear slice rule, strong existing tests |
| DEV-4-B · tiers, scope, `--tier`, norms | Opus 5.5 | high | the core of the landing; fail-safe rules, state and resume |
| DEV-4-C · phase map and guard | Sonnet 5.5 | medium | data plus one guard; the reviewer checks the map |
| DEV-4-D · the stamp | Opus 5.5 | high | trust and fingerprint semantics |
| DEV-4-E · background verification, after measurements | Opus 5.5 | high | concurrency, locks, real runs |
| Each unit's review (`/code-review`), up to 3 rounds | Fable 5.2 | high | a model other than the implementers' |

Order: A, B, C, D, E, each landed (by hand, see "Landing each unit") before the next opens. C, D and E all edit `landing.py`, `land-unit.py`, `verify-production.sh` and `test-land-unit.py`: never in parallel.

## Commands

From the unit's worktree (`scripts/worktree.sh open suite DEV-4-<X>`):

```sh
python3 scripts/test-land-unit.py -k <filter>        # focused
sh scripts/test-land-unit.sh                         # the whole landing suite (~126+ tests)
sh scripts/test-production-artifacts.sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
sh scripts/check-documentation-contract.sh
sh -n celestina/scripts/verify-production.sh
sh celestina/scripts/smoke.sh --list
```

## Landing each unit

As DEV-2-A: each plan is born archived (TRK-1 is the active suite checkpoint, and `land-unit.py` needs an open row in an active plan). The archive accepts only closed plans whose rows are all `done`, so each unit has its own plan, opened and closed in its commit: `docs/plans/archive/2026-12-02-landing-tiers.md` for DEV-4-A, `docs/plans/archive/2026-12-02-landing-tiers-<x>.md` (Plan ID `landing-tiers-<x>`) for each later unit. Seal by hand with `scripts/landing.py`'s `numstat_rows`, `render_inventory` and `sealed_diffstat` into `docs/inventories/<plan slug>/DEV-4-<X>.numstat.tsv`; evidence at `docs/evidence/2026-12-02-landing-tiers-<x>.md`; ROADMAP gets a `DEV-4` section in DEV-4-A's commit, each unit ticking its line. Commit with `git -c core.hooksPath=.githooks commit`, subject `suite-maintenance: <imperative>`; `main` moves by fast-forward from the registered base; push only with the author's permission. A committed inventory is immutable: to fix one, recreate the commit, never amend. The production entries of affected projects (all of them for A and B, since `scripts/` is everyone's verification input) are run afterwards by hand from the canonical checkout with `production_artifact.py run-build`/`run-verification`, then deployed, as DEV-2-A's evidence describes; the evidence says what ran.

---

## DEV-4-A — Workspace manifests count by slice

### Task A1: slice the shared workspace manifests

**Files:**
- Modify: `scripts/production_artifact.py` (`input_slice`, `feed_input`/`digest_paths`, `production_fingerprint`, `input_digests`, `inputs_changed`, `FINGERPRINT_SCHEMA`)
- Test: `scripts/test-production-artifacts.py`, `scripts/test-land-unit.py` (`test_affected_projects_*`)

**Interfaces:**
- Produces: `WORKSPACE_MANIFEST_TABLES = ("package", "dependencies", "lints")`; `owns_lockfile(registry: dict, project: dict) -> bool` (true when a `cargo_manifests` entry's directory holds a `Cargo.lock` listed in the project's own `production_inputs`); `input_slice(logical, raw, project, registry)` gains the two workspace-manifest cases. Later units use nothing else from A.

- [ ] **Step 1: Write the failing tests** in `test-production-artifacts.py` on the existing fixture (add a second workspace `lib/Cargo.toml` with `[workspace] members`, `[workspace.package]`, `[workspace.dependencies]`, `[workspace.lints.clippy]`, and `lib/Cargo.lock`, listed in `commit_policy.workspace_manifests`; the app has `include_workspace_manifests = true` and its own `app/Cargo.lock`):
  - `test_shared_lockfile_change_keeps_an_app_with_its_own_lock_current`: append a package to `lib/Cargo.lock` → `check app --require-verified` exits 0.
  - `test_workspace_members_change_keeps_the_app_current`: add a member → exit 0.
  - `test_workspace_dependencies_change_makes_the_app_stale`: change a version in `[workspace.dependencies]` → exit ≠ 0, message names `lib/Cargo.toml`.
  - `test_workspace_lints_and_package_changes_make_the_app_stale`: one each → exit ≠ 0.
  - `test_unparseable_workspace_manifest_counts_whole`: write invalid TOML → stale.
  - `test_project_listing_the_manifests_itself_reads_them_whole`: the `lib` project (lists both as its own `production_inputs`) goes stale on a lock change.
  And in `test-land-unit.py`, `test_affected_projects_skip_apps_for_a_shared_lock_change`: `affected_projects` with changed `{"lib/Cargo.lock"}` returns only the owner and `lib`.
- [ ] **Step 2:** Run `python3 scripts/test-production-artifacts.py -k workspace` and `python3 scripts/test-land-unit.py -k shared_lock`; expected FAIL (the app goes stale on the lock).
- [ ] **Step 3: Implement.** A workspace manifest is sliced only when it reaches the project through `include_workspace_manifests` (not through its own `production_inputs`) and `owns_lockfile` is true. `Cargo.lock` slices to `b""`; `Cargo.toml` to the canonical JSON of `{"workspace": {k: v for k in WORKSPACE_MANIFEST_TABLES}}`. Wire the slice into the production fingerprint and into `inputs_changed`'s production branch (today `path_reaches` only), comparing the base slice with the tip slice. Raise `FINGERPRINT_SCHEMA` by one.
- [ ] **Step 4:** Run both focused commands, then `sh scripts/test-production-artifacts.sh` and `sh scripts/test-land-unit.sh`; expected PASS, including `test_input_guard_requires_the_inherited_workspace_manifest` unchanged.
- [ ] **Step 5:** Create the archived plan, ROADMAP section, evidence (state that every app's fingerprint changes once and this landing re-verifies every app), seal and commit: `suite-maintenance: Count the shared Cargo workspace manifests for an app only in the part its build reads`.

---

## DEV-4-B — Tiers, verify scope, `--tier`, norms

### Task B1: the classifier

**Files:**
- Create: `scripts/landing-tiers.toml`
- Modify: `scripts/landing.py`
- Test: `scripts/test-land-unit.py` (class `LandingFunctions`)

**Interfaces:**
- Produces:
  - `TIERS = ("documents", "small", "medium", "large", "critical")` (ascending).
  - `@dataclass(frozen=True) class Tier: name: str; reason: str` and `def rank(name: str) -> int`.
  - `@dataclass(frozen=True) class TierRules: sensitive: tuple[str, ...]; documents: tuple[str, ...]; uncounted: tuple[str, ...]; landing_written: tuple[str, ...]; zone_roots: tuple[str, ...]; zoneless: tuple[str, ...]; shared: tuple[str, ...]` loaded by `def tier_rules(root: Path) -> TierRules` from `scripts/landing-tiers.toml`, or from the path in `LAND_UNIT_TIERS` (fixtures).
  - `def glob_match(path: str, pattern: str) -> bool` (`*` within a segment, `**` across, trailing `/` = the directory and all below).
  - `def zone_of(path: str, rules: TierRules) -> str | None` (None for documents and `zoneless`).
  - `def landing_tier(changed: set[str], numstat: Mapping[str, tuple[int, int]], kind: str, base_has: Callable[[str], bool], rules: TierRules, inputs_touched: bool) -> Tier`.
- `landing-tiers.toml` holds exactly the sensitive paths of `docs/standards/verification.md` "Sensitive paths" as globs (for example `**/*-production.sh`, `**/smoke*.sh`, `**/qml-tests.sh`, `**/scripts/smoke/`, `celestina/scripts/`, `scripts/*.py`, `scripts/*.sh`, `scripts/fixtures/`, `scripts/documentation-errata.tsv`, `scripts/landing-tiers.toml`, `.githooks/`, `.github/`, `docs/projects.toml`, `**/AGENTS.md`, `CONTRIBUTING.md`, `docs/contracts/`, `docs/governance/`, `docs/standards/`, the lock, polkit, PAM, secret and greeter paths); `documents = ["**/*.md", "**/docs/evidence/**", "**/docs/inventories/**", "**/*.numstat.tsv", "**/docs/**/*.png"]`; `uncounted = ["**/*.md", "**/Cargo.lock", "scripts/*-baseline.tsv"]`; `landing_written = ["docs/version-history.tsv"]` plus, at call time, the owner's version source and mirrors; `zone_roots = ["celestina/src/*", "celestina/crates/*", "celestina-rs/crates/*", "celestina-style/icons", "celestina-style/fonts", "celestina-style/tokens.toml"]`; `zoneless = ["celestina/tests/**", "celestina/examples/**"]`. Any other path's zone is its first two segments.

- [ ] **Step 1: Write the failing tests:**
  - `test_landing_tier_is_critical_for_any_sensitive_path` (one path under `celestina/src/lock/` among small ones → `critical`, reason names the path).
  - `test_landing_tier_documents_needs_only_documents_and_no_input` (`README.md` + `docs/evidence/x.md` + `inputs_touched=False` → `documents`; same with `inputs_touched=True` → not `documents`).
  - `test_landing_tier_small_bug_one_zone_at_most_150_lines` (`celestina/src/glance.rs` 2/1 lines, kind `bug` → `small`; 151 counted lines → `medium`; `Cargo.lock` lines not counted; kind `milestone` → `medium`).
  - `test_landing_tier_small_ignores_zoneless_and_landing_written` (`celestina/tests/glance.rs` and `docs/version-history.tsv` added to a one-zone bug → still `small`).
  - `test_landing_tier_large_on_new_zone_or_three_zones` (milestone adding `celestina/src/radio/mod.rs` where `base_has` is false → `large`; milestone over three existing zones → `large`; over two → `medium`).
  - `test_glob_match_segments_and_directories` (`*` does not cross `/`; `**` does; `celestina/scripts/` matches `celestina/scripts/smoke/bar.sh`).
  - `test_tier_rules_match_the_verification_standard`: every backquoted path in the standard's "Sensitive paths" section, a file or a directory, matches some `sensitive` pattern; and every `sensitive` pattern is named there (the section will cite the file, so this test reads the list the standard keeps as an appendix table, see Task B4).
  - `test_landing_tier_ignores_paths_main_brought` (Review Focus 1): `landing_tier` is called by `land-unit.py` with the branch's own paths; the land-unit fixture in Task B3 covers it end to end.
- [ ] **Step 2:** `python3 scripts/test-land-unit.py -k tier` → FAIL.
- [ ] **Step 3:** Implement the functions in `landing.py` and write `landing-tiers.toml`. Order of decision exactly as the design's §1 table; the reason string names the rule and its numbers (`bug, 3 lines, zone celestina/src/glance`).
- [ ] **Step 4:** Focused tests PASS.

### Task B2: `verify-scope` and what covers what

**Files:**
- Modify: `scripts/landing.py` (replace `smoke_scope` with `verify_scope`), `celestina/scripts/verify-production.sh`
- Test: `scripts/test-land-unit.py`

**Interfaces:**
- Produces: `@dataclass(frozen=True) class VerifyScope: tier: str; lint: str; smoke: str`; `def verify_scope(root: Path, project_id: str) -> VerifyScope | None` (None for a project without phases; missing file → `VerifyScope("critical", "ran", "full")`; the old `smoke-scope` file is read as `critical/ran/<its value>`; any unreadable or incomplete file → `VerifyScope("", "", "")`, which covers nothing); `def scope_covers(recorded: VerifyScope, tier: str, phases: frozenset[str] | None) -> bool` (`phases` None = full). `SMOKE_PHASES` values become `(driver, "celestina/target/release/verify-scope")`; `TIER_ENV = "CELESTINA_VERIFY_TIER"`.
- Coverage: `critical` needs `lint == "ran"` and `smoke == "full"`; `large`/`medium` need `lint == "ran"` and the recorded phases ⊇ `phases` (full ⊇ all); `small` needs `lint` `ran` or `stamp:…` and recorded phases ⊇ `--smoke`'s; `documents` needs nothing.

- [ ] **Step 1: Failing tests:** `test_verify_scope_reads_three_lines`, `test_verify_scope_missing_file_is_full`, `test_verify_scope_reads_the_old_smoke_scope`, `test_verify_scope_unreadable_covers_nothing` (Review Focus 3: a file with only `tier=small` → covers nothing, even for `small`), `test_scope_covers_by_tier` (a table of recorded × needed with expected booleans, including `stamp:abc` covering small but not medium).
- [ ] **Step 2:** FAIL.
- [ ] **Step 3:** Implement. In `verify-production.sh`: read `tier=${CELESTINA_VERIFY_TIER:-critical}`, refuse an unknown value by treating it as `critical`; run `test-production-artifacts.sh` only for `critical`; run fmt, the architecture guard, clippy, tests, the two rebuilds, the closure test and `check_lock_artifacts` for every tier but `documents` (which the landing never runs); build `fake-mpris-player` only when the smoke runs `media` (full or named); for `small` with empty `CELESTINA_SMOKE_ONLY` run no smoke and write `smoke=none`; remove `smoke-scope` and write `verify-scope` (`tier=`, `lint=ran`, `smoke=`) only after everything passed. The stamp branch comes in D.
- [ ] **Step 4:** PASS; `sh -n celestina/scripts/verify-production.sh` exits 0.

### Task B3: `land-unit.py` uses the tier

**Files:**
- Modify: `scripts/land-unit.py` (`parse_arguments`, `preflight`, `build_if_stale`, `check_and_build`, `seal`), `scripts/landing.py` (`LandState.tier`, `landing_section`)
- Test: `scripts/test-land-unit.py` (class `LandUnitFixture`; the fixture's verify double writes `verify-scope` from `CELESTINA_VERIFY_TIER` and `CELESTINA_SMOKE_ONLY`)

**Interfaces:**
- Consumes: B1, B2.
- Produces: `LandState.tier: str` (empty in older states → computed again); `--tier {small,medium,large,critical}` (`documents` cannot be asked for); `def unit_tier(ctx: LandContext, rev: str) -> Tier` (paths = `git diff --name-only <merge-base(rev, origin/main)>..<branch>` minus `landing_written` and the owner's version source and mirrors; numstat from the same diff; `inputs_touched` from `affected_projects` beyond the owner or the owner's `inputs_changed`); the printed line `land-unit: tier <name> (<reason>)`; the evidence line `- **Tier:** <name> (<reason>)` in the Landing section.

- [ ] **Step 1: Failing fixture tests:**
  - `test_tier_is_printed_and_written_into_the_evidence`.
  - `test_lower_tier_is_refused_at_preflight` (`--tier small` on a medium unit → stop at `preflight`, message gives the computed tier and reason, nothing built).
  - `test_higher_tier_is_kept_and_survives_continue` (`--tier critical` on a small unit, stop at a fixture guard, `--continue` → still critical; full smoke recorded).
  - `test_documents_tier_runs_no_entry_and_deploys_nothing` (no `.app-entries-ran`, evidence `Check` says "documents tier", no deploy).
  - `test_small_tier_builds_and_verifies_without_smoke` (`verify-scope` `tier=small`, `smoke=none`).
  - `test_critical_tier_verifies_again_a_small_scope` (main's artifact current with `tier=small` → a critical unit runs verify; scope back to `critical/ran/full`).
  - `test_medium_tier_runs_the_full_smoke_until_the_map_exists` (until C, medium and large write `smoke=full`).
  - `test_smoke_adds_phases_to_a_small_tier` (`--smoke osd` on a small unit → `smoke=osd`).
  - `test_rebase_can_only_raise_the_tier` and `test_landing_tier_ignores_paths_main_brought` (main gains a sensitive file between branch and landing; the unit stays small).
  - Update the three DEV-2 tests (`test_a_landing_with_smoke…`, `…partially_smoked…`, `…enough_for_another_series_unit`) to the new scope file and the new rule; delete the evidence line "the last landing of the series runs the full smoke".
- [ ] **Step 2:** FAIL.
- [ ] **Step 3:** Implement. `preflight` computes `unit_tier` on the branch and refuses a lower `--tier`; `build_if_stale` computes it again on the tip, stores `max(preflight, tip, --tier)` in `state.tier`, prints it; for `documents` it sets `state.check`/`state.build` as the design's settled point 4 and returns; otherwise `check_and_build` passes `{TIER_ENV: state.tier, SMOKE_ENV: phases}` (phases: `state.smoke` for small; empty meaning full for medium, large and critical until C) and accepts a current artifact only when `scope_covers`.
- [ ] **Step 4:** `python3 scripts/test-land-unit.py -k "tier or smoke"` PASS; `sh scripts/test-land-unit.sh` PASS.

### Task B4: the norms

**Files:**
- Modify: `docs/standards/verification.md` (new section "Landing tiers" after "Light units"; "Sensitive paths" keeps its prose list, now stating that `scripts/landing-tiers.toml` holds the same list as patterns and that `test_tier_rules_match_the_verification_standard` keeps them equal; the light-unit section says the light unit is the session's rule and the tier the landing's, measured the same way; the series sentence replaced), `docs/contracts/landing.md` (`build_if_stale` step: the tier, `--tier`, `CELESTINA_VERIFY_TIER`, `verify-scope`, the coverage rule; the `--smoke` paragraph), `celestina/AGENTS.md` and `celestina/README.md` (the series sentence), `ROADMAP.md` (tick B).
- [ ] **Step 1:** Write the sections; each tier's row says what runs, as the design's §2 table, and the limits (settled points 5 and 8).
- [ ] **Step 2:** `sh scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`, `python3 scripts/test-land-unit.py -k tier_rules` → exit 0.
- [ ] **Step 3:** `stop-slop` on the new prose; seal and commit: `suite-maintenance: Pick the landing's tier from the unit's diff and verify the shell only as far as that tier needs`.

---

## DEV-4-C — Smoke phases by path

### Task C1: the map and its guard

**Files:**
- Modify: the 15 `celestina/scripts/smoke/<id>.sh` heads (one `# smoke-paths:` line each), `scripts/landing-tiers.toml` (`shared`), `scripts/landing.py`, `scripts/land-unit.py` (`check_and_build`'s phases), `scripts/check-architecture-contract.sh` (calls the guard)
- Create: `scripts/check-smoke-paths.py`
- Test: `scripts/test-land-unit.py`, `scripts/test-check-smoke-paths.py` (positive and negative fixture trees)

**Interfaces:**
- Produces: `def phase_paths(root: Path, driver: str) -> dict[str, tuple[str, ...]]` (each phase's globs from its head); `def smoke_phases_for(changed: set[str], tier: str, phase_map, rules: TierRules, shell_inputs: Callable[[str], bool]) -> frozenset[str] | None` (None = full): `critical` → None; any changed path that is a shell input and either matches `shared` or no phase's paths → None (Review Focus 2); otherwise the union of matching phases, plus `{"bar", "overview"}` for `large`, plus `--smoke`'s; `small` → only `--smoke`'s; empty set for `medium` with no matching phase means no smoke.
- `shared` (first version, the reviewer checks it against the code): `celestina/src/app.rs`, `celestina/src/main.rs`, `celestina/src/lib.rs`, `celestina/src/bus.rs`, `celestina/src/bus_signal.rs`, `celestina/src/command.rs`, `celestina/src/message.rs`, `celestina/src/metrics.rs`, `celestina/src/providers/`, `celestina/src/sheet/`, `celestina/crates/celestina-wayland/`, `celestina/crates/celestina-paint/`, `celestina/crates/celestina-ui/`, `celestina-rs/crates/celestina-shell/`, `celestina/Cargo.toml`, `celestina-style/`.
- First map (the guard proves coverage; the reviewer reads each against its phase head): notify ← `notifications/`, `island/`, `catcher.rs`; launcher ← `launcher/`; bar ← `bar/`, `pieces/`; wallpaper ← `wallpaper/`; energy ← `energy/`; glance ← `glance.rs`, `tray/`; clipboard ← `clipboard/`; connectivity ← `connectivity/`; osd ← `osd/`; keymap ← `keymap/`; phone ← `phone/`, `bubbles/`, `shelf/`; media ← `media/`; overview ← `overview/`, `scrolling.rs`, `session_menu/`; polkit ← `polkit/`; cutover ← `copy.rs`, `capture/`, `screenshot/`, `test_support.rs` (all `celestina/src/` relative). Any zone the guard still finds unclaimed is assigned by the implementer to the phase that starts it, or to `shared`, and named in the evidence.

- [ ] **Step 1: Failing tests:** `test_check_smoke_paths_passes_when_every_zone_is_claimed`, `…_names_an_unclaimed_zone`, `…_refuses_a_path_claimed_by_a_missing_phase_file`; `test_medium_tier_runs_the_phases_of_its_paths` (`celestina/src/osd/x.rs` → `osd`), `test_large_tier_adds_bar_and_overview`, `test_shared_path_means_full_smoke`, `test_unclaimed_shell_input_means_full_smoke` (`celestina-rs/crates/celestina-core/src/x.rs` → None), `test_medium_tier_without_a_phase_runs_no_smoke` (only `celestina/tests/x.rs` changed in a medium unit).
- [ ] **Step 2:** FAIL.
- [ ] **Step 3:** Implement and write the 15 head lines and `shared`.
- [ ] **Step 4:** PASS; `bash scripts/check-architecture-contract.sh` exit 0 on the real tree; `sh celestina/scripts/smoke.sh --list` unchanged.
- [ ] **Step 5:** Contract and standard: the map, the guard, `shared`; seal and commit: `suite-maintenance: Run only the smoke phases a medium or large unit's paths reach`.

---

## DEV-4-D — The session stamp

### Task D1: `session-checks.py` and the stamp check

**Files:**
- Create: `scripts/session-checks.py`
- Modify: `scripts/production_artifact.py` (`stamp_digest`, subcommand `stamp`), `celestina/scripts/verify-production.sh` (small branch), `celestina/AGENTS.md` ("Local verification" names the script as the way to run the fast checks), `docs/standards/verification.md`, `docs/contracts/landing.md`
- Test: `scripts/test-production-artifacts.py`, `scripts/test-session-checks.py`, `scripts/test-land-unit.py`

**Interfaces:**
- Produces: `def stamp_digest(root: Path, registry: dict, project: dict) -> str` (sha256 of the production fingerprint, the verification fingerprint and `toolchain()`, with the version source and its cargo-lock mirror read without the owner package's `version`, as settled point 2); `production_artifact.py stamp PROJECT` exits 0 and prints `stamp:<digest>` when `$XDG_STATE_HOME/celestina/check-stamps/<project>/<digest>` exists (default `~/.local/state`), else exits 1; `session-checks.py PROJECT` runs the project's three fast-check commands (for `celestina`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, from `celestina/`), computes the digest before and after, writes the stamp only when all exit 0 and the digests match, and deletes stamps older than 14 days. `CELESTINA_CHECK_STAMPS` overrides the directory (fixtures).
- In `verify-production.sh`, tier `small`: if `python3 "$artifact_tool" stamp celestina` exits 0, skip clippy, the tests and the two rebuilds after them, and record `lint=<its output>`.

- [ ] **Step 1: Failing tests:** `test_stamp_digest_ignores_only_the_owner_version` (bumping `version` in the source and the lock mirror keeps the digest; any other byte changes it), `test_stamp_subcommand_finds_and_misses`, `test_session_checks_writes_the_stamp_after_passing_commands` (fixture commands `true`), `test_session_checks_writes_no_stamp_when_a_command_fails`, `test_session_checks_writes_no_stamp_when_inputs_move` (a fixture command edits a source file), `test_session_checks_prunes_old_stamps`; land fixture `test_small_tier_with_a_stamp_skips_lint` (scope `lint=stamp:…`, the double records no clippy/test), `test_small_tier_without_a_stamp_runs_lint`, `test_medium_tier_ignores_the_stamp`.
- [ ] **Step 2:** FAIL.
- [ ] **Step 3:** Implement. `session-checks.py` refuses to run outside a session worktree (needs `.celestina-worktree`) and inside the canonical checkout, so the stamp always comes from a session's own run.
- [ ] **Step 4:** PASS; whole suites PASS.
- [ ] **Step 5:** Norms (the profile and trust limits of the design's §5); seal and commit: `suite-maintenance: Let a small unit skip clippy and the tests its session already passed on the same inputs`.

---

## DEV-4-E — Background full verification and the after measurements

### Task E1: `followup-verify.sh` and its report

**Files:**
- Create: `scripts/followup-verify.sh`
- Modify: `scripts/land-unit.py` (after `deploy`: request; `preflight`: report; `--followup`, `--followup-ack SHA`), `scripts/landing.py` (`followup_requested`, `followup_results`), norms
- Test: `scripts/test-followup-verify.sh` (fixture repo, fixture entries), `scripts/test-land-unit.py`

**Interfaces:**
- Produces: state directory `$XDG_STATE_HOME/celestina/followup/` (override `CELESTINA_FOLLOWUP_DIR`) holding `requested` (one sha), `lock`, `<sha>.result` (`status = "ok" | "failed" | "inconclusive"`, `log = "<path>"`, `step = "<entry or phase>"`, `finished = "<UTC>"`), `acknowledged` (shas, one per line), `<sha>.log`; worktree `<parent>/CELESTINA.followup/` (override `CELESTINA_FOLLOWUP_TREE`); the launcher is `systemd-run --user --collect --nice=19 -p IOSchedulingClass=idle --unit=celestina-followup` unless `CELESTINA_FOLLOWUP_LAUNCH` names another command (fixtures: `sh`). `def followup_results(directory: Path) -> list[tuple[str, dict]]`; the preflight line `land-unit: main <sha> failed its full verification at <step>: open a corrective unit (log <path>); land-unit.py --followup-ack <sha> once it exists`.
- Behaviour of the script: take `lock` with `flock -n` or exit 0 (the running one will pick the request); loop: read `requested`, stop if it already has a result; `git worktree add --detach` or `git checkout --detach` the sha in the tree; first run only, `cp -a --reflink=always <canonical>/celestina/target <tree>/celestina/target`; run `production_artifact.py run-build celestina` then `run-verification celestina` with `CELESTINA_VERIFY_TIER=critical`, never deploy; before the verification wait while `pgrep -f land-unit.py` finds one; a failing entry is retried once; status 69 or a missing tool is `inconclusive`; write the result; loop again if `requested` moved.
- `land-unit.py` requests only when the shell was verified with a tier below `critical` (settled point 7), after the deploy step, never before the push.

- [ ] **Step 1: Failing tests:** `test_followup_requested_only_after_a_partial_shell_landing` (critical and documents → no `requested`), `test_followup_coalesces_requests` (Review Focus 5: two requests while a fixture run holds the lock → one more run, on the newest sha, older sha gets no result), `test_followup_retries_once_then_fails`, `test_followup_lock_timeout_is_inconclusive`, `test_preflight_prints_unacknowledged_failures_and_lands_anyway`, `test_followup_ack_silences_a_failure`, `test_followup_never_deploys`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement. **Step 4:** PASS, whole suites PASS.

### Task E2: the after measurements

**Files:**
- Create: `docs/evidence/2026-12-02-landing-tiers-e.md` (the table), measuring scripts kept out of the repository (scratch)

- [ ] **Step 1:** With no landing running, make a reflink copy of the canonical checkout (`cp -a --reflink=always`), point its `origin` at a local bare clone, set `HOME` to a throwaway directory for the landing runs only (so the deploy writes there; keep `CARGO_HOME`, `RUSTUP_HOME` explicit), and create five fixture branches with `scripts/worktree.sh` in the copy: a document edit; a two-line `bug` in `celestina/src/glance.rs` with `session-checks.py` run first; the same without a stamp; a 200-line milestone in `celestina/src/osd/`; a one-line change under `celestina/src/lock/`.
- [ ] **Step 2:** Land each with `land-unit.py` under the 1 s process sampler used for "Before", one at a time, never with another smoke running; record the total and the per-step times; then let the background verification of the last partial landing finish and record its time.
- [ ] **Step 3:** Write the before/after table (tier, before, after, target) into the evidence; state what was not measured (push to GitHub, the real author's prefix).
- [ ] **Step 4:** Norms for the background verification; seal and commit: `suite-maintenance: Verify main in full in the background after every landing that verified less`.

---

## Self-review notes

- Spec coverage: §1 → B1/B3; §2 → B2/B3 (+C, D); §3 → B2; §4 → C1; §5 → D1; §6 → E1; §7 → A1; "After" → E2; settled points 1–11 → B1 (1, 11), D1 (2), C1 (3), B3 (4, 5), E1 (6, 7), B4 (8), A1 (9), B2 (10).
