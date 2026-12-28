# Evidence: CEL-D-052, loose Island activities

- **Date:** 2026-12-28
- **Scope:** delivery `CEL-D-052` (`maintenance`), plan `docs/planes/2026-12-28-isla-sueltas-plan.md` (outside the repo, approved with preview A and A on 2026-12-28); `siderita-parts`, `siderita`, `celestina`
- **Environment:** worktree `suite-CEL-D-052`; session on Sonnet 5.5 (S1, S3, close), Opus subagent for S2
- **Artifact:** none built in the session; the landing builds
- **Session checks runs:** 3 (`celestina` once; `siderita` twice, the second after the review fix)

## Procedure

```sh
cargo fmt --all
python3 scripts/session-checks.py celestina
python3 scripts/session-checks.py siderita
python3 scripts/check-crate-size.py
bash scripts/check-architecture-contract.sh
```

Chunks used `cargo check -p` and filtered `cargo test -p` (`ops`, `bar`, `live`, `drop`, `pages::live`, `page_sheet`).

## Result

- **Exit:** all 0.
- **S1, percent by bytes (Siderita):** the paste worker sums the bytes it will write (`paste::bytes_to_write`; a move inside one volume and a skipped source write none; any unreadable entry means no total) and sends `OpEvent::Sized`. `Reached` carries cumulative bytes. Percent, ring share and time left use bytes with a total, else entries.
- **S2, one capsule per activity (`celestina`):** zones `LIVE_ZONE..+4`, never inside `end`; ring and percent, or time for a running command; fixed width; 3 px line only with a percent; dragging back goes home to the capsule's own rect.
- **S3, wide menu:** `SHEET_ACTIVITY` 520; row with whole title and detail, line, percent, buttons below at the right; a sheet opened from a capsule lists only that activity (`Island::live_only`), titled by its kind (`copy::live_kind_title`).
- **Decisions beyond the plan:**
  - A restart and a finished command show their icon alone, no ring: they no longer run.
  - A capsule that does not fit is dropped whole, last first; it stays on the «En vivo» page.
  - `page_sheet_size` caps at `SHEET_ACTIVITY`, not at the Island's width; other pages measure at 420 or less, so none grows.
  - The Island page's row height is a character-count estimate (the sheet is measured for real); the scroll test pins it for single-line rows.
  - Kind `Progress` has no «Copia» of its own (any app's live notice), so its menu title is «En curso».
- **Review:** 1 round, `/code-review` high, by the implementing session's own pass (not a separate Opus run): 4 nits, no defect of behaviour. Fixed: the paste size walk now stops on cancel. Left: the ended-command test goes by its title prefix; a Progress sheet is titled «En curso», not «Copia»; the Island page's row height is an estimate.
- **Class:** not a defect fix.

## Limits

- No smoke, no nest, no captures; nothing seen on screen: `VAL-CEL-D-052`.
- Wrapped rows on the Island page are estimated; a very long title could scroll slightly short there.
- Not run: clippy of the whole workspace beyond what `session-checks.py` runs.

## Landing

- **Base revision:** `eb8ef1913b2cdc358b56343b2aabcf7a47ccb81f`
- **Tier:** medium (maintenance, 1112 lines, 8 zones: celestina/src/bar, celestina/src/copy, celestina/src/island, celestina/src/pieces, celestina/src/sheet, celestina/src/widths, siderita/parts, siderita/src)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, no smoke, crates celestina: -p celestina -p celestina-lock-verify -p celestina-wayland, 213 s, manifest source_fingerprint sha256:8c8a3750a783043103ca84224a4b4aadab4337577ac3404934eaaa0a12c513d6, verification_fingerprint sha256:90c595372a3a24b7020c4f2fd746d2d9996f7992dadb19197c4e9d85dfd67a0e; siderita build: build-production.sh exit 0, verify-production.sh exit 0, 65 s, manifest source_fingerprint sha256:8c4a1bccdfac7482b7b88e6234bea1477d477903991133d217ac67792ca97eea, verification_fingerprint sha256:891c7b0b679463658cf28c7d9e2da5c03bbdd4ec8c4ac4cc7ae33edd85e0ede6
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh
