# Pirita environments and runners, implementation plan

> For agentic workers: REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.

**Goal:** edit, manage and tool every environment; delete and update Pirita-owned runners.
**Spec:** `docs/superpowers/specs/2026-12-27-pirita-environments-design.md`
**Architecture:** pure edits and matching in `pirita-core`, files and processes in `pirita-io`, views and copy in `pirita`.
**Stack:** Rust, `celestina-app`; no new dependency.

## Global constraints

The spec's "Constraints". One branch `unit/pirita/PIR-7`, one commit per chunk. A chunk runs only
`cargo check -p` and its filtered tests; battery, `/simplify`, review and landing once at the end.
No smoke. Never run against the author's real data: tests use temporary folders.

## Review focus

1. Delete or duplicate while a game of that environment runs: refused.
2. Import from Bottles over a newer Pirita save: kept and counted.
3. A symlink in a prefix (workshop mods, home folders): copied as a link, never followed or deleted through.
4. A failed prefix copy while moving runners: no manifest changes, nothing deleted.
5. A name that cleans to an existing slug: gets its own folder.

## Chunks

| Delivery | Chunk | Model | Effort | Why |
|---|---|---|---|---|
| PIR-7 | 1 runners domain and page | Sonnet 5.6 | high | deletes folders, moves prefixes |
| | 2 bottle settings and card page | Sonnet 5.6 | medium | reuses program rows |
| | 3 variables and DLL dialog | Sonnet 5.6 | medium | one dialog |
| | 4 create, rename, duplicate, delete | Sonnet 5.6 | high | destructive |
| | 5 prefix tools | Sonnet 5.6 | medium | follows the winetricks path |
| | 6 import data from Bottles | Sonnet 5.6 | high | overwrites saves |
| | R final review | Opus 5.6 | high | differs from implementer |

### 1. Runners

Files: `pirita-core/src/catalogue/inventory.rs`, `pirita/src/app/runners.rs`, `copy.rs`, tests beside each.

- `Runner { tag: Option<String> }`: second word of `<dir>/version` (bounded read, 256 bytes), else `None`.
- `update_offer` matches `installed.id` or `installed.tag`; `runners::offers` includes `RunnerSource::Bottles`.
- `detect` renames a duplicate id to `"<name> (Steam)"`; Pirita's own keeps its id.
- Delete in use: `runners::replace_and_delete(dirs, library, runner, to, stamp, cancel)` =
  `affected` + `update_runner` + `delete_runner` with fresh usage.
- `runners::copy_steam(dirs, runner) -> PathBuf`: `copy::reflink_tree`, `real_tree` fallback, `unique_dir`.
- Tests: `a_bottles_copy_is_offered_the_newer_release_of_its_tag`, `two_runners_never_share_an_id`,
  `deleting_a_used_runner_moves_its_programs_first`, `a_failed_copy_deletes_nothing`.

### 2. Bottle settings

Files: `pirita/src/app/{state,bottle,program,mod}.rs`.

- `BottleEdit::Set(Field, Edit)` applied to `BaseSettings` for every `Field` (today: Runner, Wayland,
  Isolate, Network, Folders stay).
- Bottle page rows come from `program::rows(section, base, program, false)` with an empty placeholder
  program; no `"Propio"` pill, no reset. Two more rows: FSR sharpness, MangoHud on start.
- Runner change on a bottle keeps the downgrade warning (`runner_choice`, shared).
- Cards in the spec's order through `page::cards`.
- Tests: `every_field_edits_the_bottle`, `a_program_with_its_own_value_keeps_it`.

### 3. Variables and DLL dialog

Files: new `pirita/src/app/entries_dialog.rs`, `state.rs` edits `SetEntry`/`RemoveEntry` for bottle and program.

- Name rule: non-empty, no `=`, no NUL; value no NUL; at most 64 entries, 4096 bytes each.
- Tests: `an_entry_without_a_name_is_refused`, `removing_leaves_the_others`.

### 4. Environments

Files: new `pirita-io/src/manage.rs`, new `pirita/src/app/manage.rs`, `nav.rs`, `copy.rs`.

- `manage::create(dirs, name, runner, sandbox, layout, env)` via `prefix::create`; partial folder removed on failure.
- `manage::rename(dir, name)`, `duplicate(dirs, dir) -> PathBuf`, `delete(dirs, dir, live: &[ProgramId])`;
  `delete` only a direct child of `dirs.bottles` or `dirs.loose`.
- `manage::remove_program(dir, id)`.
- Tests: `delete_refuses_a_running_game`, `delete_refuses_a_folder_outside`, `duplicate_has_new_ids`,
  `a_taken_slug_gets_its_own_folder`.

### 5. Tools

Files: new `pirita-io/src/prefix_tool.rs`, `bottle.rs`.

- `run(sandbox, runner, prefix, tool: Tool { Winecfg, Regedit, Uninstaller }, env, cancel)`; same
  `sandbox::Place` and `Run::Tool` as the winetricks call in `app/mod.rs`; unavailable while installing.
- Test: `a_tool_runs_inside_the_bottles_sandbox` (argv only).

### 6. Import data from Bottles

Files: new `pirita-core/src/import/sync.rs` (match and plan), new `pirita-io/src/bottles_sync.rs`, `bottle.rs`, dialog in `manage.rs`.

- `matching(program_ids, candidates) -> Vec<usize>` by shared ids.
- `apply(src_users, dst_users, backup_dir, cancel) -> SyncReport { copied, kept_newer }`: backup first
  (reflink, real fallback); copy a file when the source is newer and differs; links copied as links.
- Tests: `newer_saves_are_copied`, `a_newer_pirita_file_is_kept`, `a_link_is_never_followed`, `nothing_is_deleted`.

### Close

`cargo fmt`; `python3 scripts/session-checks.py pirita`; `/simplify`; evidence; `VALIDATION.md` rows
(runners, settings, management, tools, import); one Opus review; fixes;
`python3 scripts/land-unit.py unit/pirita/PIR-7 --kind maintenance --summary "..."` from the canonical checkout.
