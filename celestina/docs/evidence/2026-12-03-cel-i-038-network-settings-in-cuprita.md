# Evidence: CEL-I-038 — the network page's advanced settings open Cuprita

- **Date:** 2026-12-03
- **Scope:** light unit; `CEL-I-038`, bug: `celestina/src/connectivity/editor.rs`, `celestina/src/copy.rs`, `celestina-rs/crates/celestina-shell/src/connectivity.rs`
- **Environment:** worktree `celestina-CEL-I-038` on `961f10e6`; toolchain pinned by `celestina/rust-toolchain.toml`; the session's dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies

The `Editar…` row's fixed program is now `cuprita` instead of `nm-connection-editor`; the lookup, the detached start and the missing-program note are unchanged. Cuprita takes no section argument, so a new window opens on its first section, Red, and a running one only comes forward. No other sheet starts a settings program of its own: Bluetooth starts none since `CEL-I-027`; the shell's other fixed programs are Selenita's capture actions.

## Procedure

```sh
python3 scripts/session-checks.py celestina
bash scripts/check-architecture-contract.sh
```

## Result

- **Exit:** `session-checks.py celestina` 0 (fmt, clippy `-D warnings`, workspace tests; stamp written); `check-architecture-contract.sh` 0; 24 counted lines, light
- **Review:** one round (Sonnet); fixed: the editor module's comments named the row `Editar…`; deferred: none

## Limits

- No nest and no live start of Cuprita from the shell: the author's live check is `VAL-CEL-I-038`.

## Follow-up

- ADR 0019 and ADR 0029 still name `nm-connection-editor` as the network page's hand-over; they record the decision of their day and are not rewritten here.

## Landing

- **Base revision:** `27addbee595e5bf4d2900d2e3747aa826340894b`
- **Tier:** medium (bug, 49 lines, 3 zones: celestina-rs/crates/celestina-shell, celestina/src/connectivity, celestina/src/copy)
- **Check:** `production_artifact.py check celestina --require-verified` exit 0: artifact: celestina current; `production_artifact.py check celestina-rs --require-verified` exit 0: artifact: celestina-rs current
- **Build:** artifact current; no build
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
