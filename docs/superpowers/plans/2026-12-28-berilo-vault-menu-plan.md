# Vault menu (BER-19) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or executing-plans. Checkboxes track progress.

**Goal:** Manage the whole Bitwarden vault from a menu under Berilo's key button.

**Architecture:** Two new patches to the suite's `rbw` (item commands, own password); a pure menu model in
`berilo/vault-io`; views in `berilo/web`; icon fetch in `berilo/engine`. `berilo/src` only wires.

**Spec:** [the vault menu design](../specs/2026-12-28-berilo-vault-menu-design.md) (read it whole). Preview:
<https://claude.ai/artifact/VxZHjFjxSJoW6SPudq4VHj>, approved by the author 2026-12-28.

## Global Constraints

- One delivery, one landing, unit `BER-19`, branch `unit/suite/BER-19`, one worktree. Chunks are commits.
- Start from a `main` that has `BER-18` (it touches `vault-io/src/worker.rs` and `tests/fake-rbw`).
- Chunk proof: `cargo check -p <crate>`, `cargo test -p <crate> <filter>`. Battery once:
  `python3 scripts/session-checks.py berilo`. `CARGO_BUILD_JOBS=3`. No smoke, no nest.
- `berilo/src` is at 19096 of 20000 lines: no views or model there.
- Sensitive (`berilo/AGENTS.md`): `engine`, `vault-io`, `pinentry`, `rbw` patches, `Cargo.lock`.
- No new crate in the `rbw` build or in Berilo beyond what is already locked.
- Never run Berilo or `rbw` against the author's vault or profiles; only the harness's local Vaultwarden
  and temporary `HOME`/`XDG_*`.
- Product copy in Spanish in `berilo-copy`, as the preview writes it. Code and docs in English.
- Secrets: stdin/stdout only, `Secret` buffers, never argv, env, log or a `String` that outlives the call.
- `DELETE /ciphers` is never called.

## Review Focus

1. Editing an item with passkey, attachment, favourite, reprompt or its own key: all survive (test in T1).
2. Item changed on the phone while its form is open: save refused, nothing written (T1, T4).
3. Vault locks or menu closes with a changed form holding a password: buffers wiped, author told (T4).
4. Organisation item the account may only read: server error shown, form kept (T4).
5. Screen share running: `"Mostrar"` refused and anything shown is hidden (T4).

## File Structure

| File | Responsibility |
|---|---|
| Create `berilo/rbw/patches/0003-item-commands.patch` | `rbw suite`, `rbw item …` |
| Create `berilo/rbw/patches/0004-own-password.patch` | Agent actions, `own.json`, `unlock --own`, `own …` |
| Modify `berilo/vault-io/src/{rbw,ops,worker}.rs` | Calls, caps, jobs |
| Create `berilo/vault-io/src/menu/{mod,list,detail,form,trash,generator,icons}.rs` | Pure model and clicks; replaces `panel.rs`, `shown.rs` |
| Create `berilo/web/src/vault_menu/{mod,list,detail,form,trash,generator}.rs` | Views; replaces `vault_panel.rs` |
| Create `berilo/web/src/secret_field.rs` | Masked field on a `Secret`, from `pinentry/src/dialog.rs`'s |
| Create `berilo/engine/src/icon_fetch.rs` | Cookie-less bounded GET and decode |
| Modify `berilo/pinentry/src/{prompt,copy}.rs` | Own-password prompts |
| Modify `berilo/settings`, `settings-ui`, `copy`, `src/ui/settings/vault_page.rs`, `src/window.rs` | Settings and wiring |

## Task T1: `rbw` item commands

rbw facts (commit `e673049e…`, clone as `build.sh` does): `src/bin/rbw/commands.rs` (`edit`, `add`,
`remove`), `src/api.rs` (`CiphersPutReq` lacks favorite, reprompt, key, fido2, attachments;
`SyncResCipher::to_entry` drops entries with `deletedDate`), `src/db.rs` (`Entry`), `src/protocol.rs`
(`Action::Encrypt` has no `entry_key`: add it).

**Interfaces produced** (stdout JSON):
- `rbw suite` → `berilo-2`
- `item list` → `[{"id","type":"Login|Note|Card|Identity|SSH Key","name","user","uris":[],"folder","favorite":bool,"deleted":null|"RFC3339"}]`
- `item meta <uuid>` → `{"revision","fields":["username",…],"custom":[{"name","hidden":bool}],"history":N,"edited"}`
- `item get <uuid> <field>` / `item history <uuid> <n>` → the value
- `item save` stdin `{"id":null|uuid,"type":…,"revision":null|str,"changes":{"name","username","password","totp","uris":[],"notes","folder","favorite","custom":[],"card":{},"identity":{}}}` (absent key = untouched) → `{"id"}`; exit ≠ 0 with `changed` on stderr for a stale revision
- `item trash|restore <uuid>`, `item folders` → `[string]`

- [ ] Harness cases first, in `berilo/tests/vault_harness.rs` (seed via Vaultwarden's API in `tests/vault/`):
  `edit_keeps_passkey_attachment_favorite_reprompt_and_key` (raw GET before/after equal except the changed
  keys and dates), `stale_revision_writes_nothing`, `trash_then_restore`, `stock_list_hides_trash`,
  `history_moves_only_with_password`, `create_each_type_roundtrips`.
- [ ] Run `BERILO_TEST_RBW_DIR=<out> cargo test -p berilo --features vault-harness --test vault_harness`: fail.
- [ ] Write patch 0003. Request body = allowlist copied from the raw response (`type, folderId,
  organizationId, name, notes, favorite, reprompt, login, card, identity, secureNote, sshKey, fields,
  passwordHistory, key`) plus `lastKnownRevisionDate`; never send response-shaped `attachments`; a changed
  URI drops or recomputes its `uriChecksum`. A new folder name: `POST /folders` first. Then sync.
- [ ] `berilo/rbw/build.sh <out>` and harness: pass. Commit.

## Task T2: own password

Agent facts: `State { priv_key, org_keys }`, `State::clear()` on lock; derivation in `src/actions.rs::unlock`;
Argon2 already a dependency; `pinentry::getpin(pinentry, prompt, desc, err, env, grab)`.

**Interfaces produced:** `rbw own set [--memory]`, `rbw own remove`, `rbw own status` → `none|disk|memory`,
`rbw unlock --own`; stderr `own-gone` after the fifth failure. Pinentry prompts: `"Contraseña propia"`,
`"Repítela"`; errors `"(attempt N/5)"`.

- [ ] Harness first: `own_unlock_opens_the_vault`, `fifth_wrong_try_deletes_the_blob`,
  `short_password_is_refused`, `master_change_deletes_the_blob`, `memory_blob_dies_with_the_agent`,
  `disconnect_deletes_the_blob`, `reprompt_item_still_asks_master`, `blob_is_0600_and_has_no_plain_key`.
- [ ] Pinentry tests: the two new prompt lines map to fixed Spanish strings; unknown text stays generic.
- [ ] Write patch 0004 (parameters and file as in the spec; write the counter before trying; atomic
  replace). Pass, commit.

## Task T3: `vault-io` calls

**Interfaces produced:**
- `Call::{Suite, ItemList, ItemMeta(String), ItemGet(String, Field), ItemHistory(String, u32), ItemSave, ItemTrash(String), ItemRestore(String), ItemFolders, Generate(GenSpec), OwnSet{memory: bool}, OwnRemove, OwnStatus, UnlockOwn}`
- `enum ItemKind { Login, Note, Card, Identity, SshKey }`, `struct Entry { id, kind, name, user, uris, folder, favorite, deleted: Option<String> }`
- `struct GenSpec { len: u8, symbols: bool, digits_only: bool, nonconfusable: bool, words: bool }`
- Caps: `item list` 16 MiB, `get` 64 KiB (notes), `save` input 256 KiB. Timeouts: reads 20 s, writes 30 s,
  prompting 120 s. Only `get`, `history`, `own`, `unlock` may prompt (nonce rule).

- [ ] Tests with `tests/fake-rbw`: exact argv per call, `--` before ids, secrets only on stdin,
  `old_rbw_disables_management`, output over cap fails. Implement, pass, commit.

## Task T4: menu model (pure)

**Interfaces produced:** `menu::Menu` with `enum Screen { Off, Locked, List, Detail, Form, Generator, Trash }`,
`Menu::click(MenuClick) -> Vec<Out>`, `Menu::done(Done) -> Vec<Out>`, `Menu::shown(now) -> MenuShown`,
`Menu::close() -> CloseAnswer { Closed, AskSave }`. `Control` keeps lock, fill and first-fill logic as today
and owns the `Menu`.

- [ ] Tests: `suggestions_then_favorites_then_all`, `filters_and_search_combine`,
  `reveal_hides_after_30s_on_close_and_on_lock`, `reveal_refused_while_sharing`,
  `dirty_form_asks_before_close`, `lock_wipes_the_form`, `stale_save_keeps_the_form`,
  `server_refusal_keeps_the_form`, `offline_disables_writes`, `trash_needs_the_confirmation`,
  `fill_rules_unchanged` (port the `panel.rs` tests). Implement, pass, commit.

## Task T5: views and wiring

Copy sizes and strings from the preview's `gen.py`; use theme metrics and roles, no literals
(`scripts/check-style-literals.py`). Anchor under the key button in every mode (`rail::anchor` takes the
key's right edge). Height `min(800, window - bar - 16)`, list scrolls. Check `celestina-app` for a
multi-line field; if none, add it there with its own test.

- [ ] View tests as `vault_panel.rs`'s: `keys_map_back_to_clicks`, each screen lays out at 1280×600 without
  overflow; `secret_field` draws dots, exposes no text, zeroizes on drop.
- [ ] Implement `vault_menu/*`, `secret_field.rs`, wiring in `src/window.rs`. Move, if needed, vault glue out
  of `src` to stay under 20000. `python3 scripts/check-crate-size.py`. Commit.

## Task T6: icons

**Interfaces produced:** `icons::eligible(uri: &str) -> Option<String>` (host),
`icons::url(server: Option<&str>, host: &str) -> String`, engine `fetch_icon(url) -> Option<(Vec<u8>, (u32, u32))>`.

- [ ] Tests: the refused list of the spec, one case each; own-server URL; `setting_off_asks_nothing`;
  CEF harness case: no cookie sent, redirect to another host refused, over 64 KiB dropped.
- [ ] Implement, pass, commit. Memory cache only, dropped on lock.

## Task T7: settings and docs

- [ ] `vault_icons: bool = true`, `vault_master_on_start: bool = false` in `berilo-settings`, with the
  round-trip test; Ajustes > vault gets `"Contraseña propia"` (Crear/Cambiar/Quitar), the two switches and
  their lines as the preview writes them.
- [ ] Threat model: §7 amendments from the spec. Copy spec and plan to `docs/superpowers/{specs,plans}/`.
  Ledger row, `STATUS.md`, `VAL-BER-19-*` (scratch item edited on the real account keeps passkey and
  attachment; own password after restart; icons on and off; trash and restore). Commit.

## Close

Battery → `/simplify` → evidence → final review → up to 3 rounds (security) → landing. Before using it the
author installs the new build:

```bash
sudo install -Dm755 <out>/rbw <out>/rbw-agent -t /usr/lib/berilo/
```

## Models (estimate; needs the author's yes)

| Chunk | Model | Effort | Why |
|---|---|---|---|
| T1, T2 | Opus 5.6 | high | crypto, server data loss |
| T3, T6, T7 | Sonnet 5.6 | medium | typed calls and settings under tests |
| T4, T5 | Sonnet 5.6 | medium | model and views from an approved preview |
| Final review | Fable 5.2 | high | security; not the implementer |

## Notes from the design session

The author
- Wants it as close to the Bitwarden extension as possible: a menu in the top bar. A full-window `"Bóveda"`
  page was shown first and rejected as not what was asked; do not build one.
- Wants the own password because the master password is very long, so it must work when Berilo opens
  (the default, `vault_master_on_start = false`).

rbw 1.15.0, read in the source, not run
- The agent enforces reprompt by the sha256 of each protected ciphertext, rebuilt on `sync`
  (`state.rs::set_master_password_reprompt`). So `item save` must sync (or rebuild the set) before any
  later decrypt, and history values (`item history`) are not in the set: decide whether they join it
  (they should: an old password of a protected item).
- `State::clear()` keeps that set; `lock` in memory mode must keep only the own-password blob.
- The client quits an agent of another version, but the patched build keeps `1.15.0`: an agent already
  running keeps the old actions after install. Close Berilo (it stops the agent) before `sudo install`,
  and have `rbw suite` or the first `own` call detect an old agent.
- `db` cache file is created without a chmod (only its directory is 0700); do not copy that for
  `own.json`.
- Sync drops any cipher with no login, card, identity, note or SSH key, and the stock `edit` hits
  `unreachable!()` on SSH keys: `item save` refuses them.
- `generate <len>` without a name prints and touches nothing.
- "`DELETE /ciphers/{id}` is permanent" comes from knowledge of the Bitwarden API, not from this source;
  confirm `PUT .../delete` against Vaultwarden in T1's harness.
