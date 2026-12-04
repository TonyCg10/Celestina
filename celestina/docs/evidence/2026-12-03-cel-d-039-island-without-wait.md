# Evidence: CEL-D-039 — the Island opens while a capsule's menu closes

- **Date:** 2026-12-03
- **Scope:** light unit; `CEL-D-039`, bug: `celestina/src/island/mod.rs`, `celestina/src/island/sheets.rs`, `celestina/src/island/tests/page_sheets.rs`, `celestina/src/sheet/mod.rs`
- **Environment:** worktree `celestina-CEL-D-039` on `961f10e6`; toolchain pinned by `celestina/rust-toolchain.toml`; the session's dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies

`Island::open` queued the page behind an open sheet (`Next::Page`) and opened it only once the sheet's 400 ms close had ended. It now starts the sheet's close and opens the page in the same turn; a closing sheet takes no input, so the page gets it. `Next::Page` is gone. A capture chosen in a menu that is still closing is given up when the Island opens, as when another menu opens. A sheet asked for while the page is open still waits for the page to close, as before. No preview: the change removes a wait and adds no look of its own.

## Procedure

```sh
python3 scripts/session-checks.py celestina
bash scripts/check-architecture-contract.sh
```

## Result

- **Exit:** `session-checks.py celestina` 0 (fmt, clippy `-D warnings`, workspace tests; stamp written); `check-architecture-contract.sh` 0; 143 counted lines, light
- **Review:** one round (Sonnet); fixed: two stale comments, a capture that waited for its menu now gives up when the Island opens (test added); deferred: none

## Limits

- No nest: a closing corner menu and the growing page overlap for up to 400 ms only where they meet; the author's live check is `VAL-CEL-D-039`.

## Follow-up

None.

## Landing

- **Base revision:** `40c24b08c941f57155d02b51071f26350815dfe5`
- **Tier:** medium (bug, 143 lines, 2 zones: celestina/src/island, celestina/src/sheet)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:52e5432fa99f29583bbe23b02da6a5a3d37e6ff97a40ad280c41d73f625d92a7, verification_fingerprint sha256:cf48ca89038909c8f98a18e9d5920851d1fdf61fc00579fe5da1238348bf1c38
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
