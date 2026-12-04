# Evidence: CEL-I-039 — window pictures are there when a menu opens

- **Date:** 2026-12-03
- **Scope:** `CEL-I-039`, milestone, ordinary unit: `celestina/src/island/mission_shots.rs`, `celestina/src/capture/windows.rs`, `celestina/src/sheet/{shots,mission,body,mod}.rs`, tests in `celestina/src/island/tests/`; [ADR 0030](../decisions/0030-menu-pictures-outlive-their-menu.md)
- **Environment:** worktree `celestina-CEL-I-039` on `95905e69`; toolchain pinned by `celestina/rust-toolchain.toml`; the session's dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies
- **Preview:** none. The author chose on 2026-12-03 to see it landed: the change removes the icon-first moment and adds no look of its own.

## Change

`MissionShots` (one per Island) keeps the textures of a menu that left the screen as each window's last picture, at most 64, oldest out first. A menu that opens is lent them on its first frame (`ShotHolder::set_shot`), marked as stand-ins; every tile is still asked for once landed, and a reply replaces the stand-in and frees it. The worker now reports a window that gave no picture (`ShotReply::picture` is `None`); the stand-in then goes (`ShotHolder::forget_shot`) and the tile shows its icon. A kept picture goes when niri no longer lists its window, when its tile leaves an open menu, on a lock and when the output goes. The pictures stay on the GPU; nothing reaches disk, a log or the bus.

## Procedure

```sh
python3 scripts/session-checks.py celestina
bash scripts/check-architecture-contract.sh
```

## Result

- **Exit:** `session-checks.py celestina` 0 (fmt, clippy `-D warnings`, workspace tests; stamp written); `check-architecture-contract.sh` 0; language contract OK
- **Review:** one round (Sonnet); fixed: a stand-in freed while a body could still draw it (a reply refused for a tile that just left), a kept picture lent over a fresh one, a refused window's kept picture not lent to the menu, stale comments in `mission_shots.rs` and ADR 0027; deferred: lending calls `set_shot` once per window, so up to 64 rebuilds on the first frame

## Limits

- No nest: the first-frame picture, the replacement and the memory are the author's `VAL-CEL-I-039`. The memory figures in ADR 0030 are estimates from the code.

## Follow-up

- Lend the kept pictures in one batch instead of one `set_shot` per window (review nit).
- A worker that gives up an opening sends no answer for the wishes still queued; ADR 0030 records it as a consequence.

## Landing

- **Base revision:** `d61f10472756ff9e1bdb9146fbe7709dfad1aca1`
- **Tier:** large (milestone, 3 zones: celestina/src/capture, celestina/src/island, celestina/src/sheet)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier large, full smoke, manifest source_fingerprint sha256:a857d266b7280c990cbce56c4ca5bcc21888014ce38f7d5ac0fa2077c7b54de9, verification_fingerprint sha256:cf48ca89038909c8f98a18e9d5920851d1fdf61fc00579fe5da1238348bf1c38
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
