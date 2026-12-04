# Evidence: CEL-D-038 — notches stand for a hidden shelf

- **Date:** 2026-12-03
- **Scope:** `CEL-D-038`, bug, ordinary unit (329 counted lines, over the light limit): `celestina/src/shelf/scale.rs`, `state.rs`, `paint.rs`, `mod.rs`
- **Environment:** worktree `celestina-CEL-D-038` on `961f10e6`; toolchain pinned by `celestina/rust-toolchain.toml`; the session's dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies
- **Approved preview:** membrane preview, variant B, approved by the author on 2026-12-03: [artifact](https://claude.ai/artifact/LW5oh2WFavn8W5kNjsQ4Ni), source `/home/toni/CODIGO/previews/2026-12-03-membrana-repisa/index.html` (outside the repository)

## Change

The 48 px concave scale in the bottom-left corner is gone. A hidden shelf shows one notch per listed window, at most five, on the left edge, centred where the column shows (`(height + bar_top) / 2`): 5 × 22 px, 6 px apart, rounded on the inner end, `controlHover` over the compositor's blur. Within 40 px of the edge and 20 px past the notches' ends they widen to 8 px in `controlPressed`, from the pointer's last sample, which a leave, a bar menu and a move forget. The pointer peeks within 24 px of the edge and 12 px past their ends; a peek hides and returns exactly as before. The notches fade in `normal` and grow from nothing in `slow`, as the scale did. The input region of a hidden shelf is the 40 px zone where they widen; the blur is the notches at their near width.

## Procedure

```sh
python3 scripts/session-checks.py celestina
bash scripts/check-architecture-contract.sh
```

## Result

- **Exit:** `session-checks.py celestina` 0 (fmt, clippy `-D warnings`, workspace tests; stamp written); `check-architecture-contract.sh` 0
- **Review:** one round (Sonnet); fixed: the input region was smaller than the zone where the notches widen (they never widened live), the nearness outlived a menu and a list change (now derived from the pointer sample), the radius grew with the width, stale comments; deferred: the notches vanish without a fade when the list empties while they fade

## Limits

- No nest and no screenshot of the shell: the author's live check is `VAL-CEL-D-038`. The preview's screenshot is not under `docs/evidence/`: no headless browser on this machine; the artifact and its source are linked above.
- The near colour switches as the widening starts rather than blending.

## Follow-up

- `celestina-style/DESIGN.md` (the band exception) and the window-shelf design (`docs/superpowers/specs/2026-11-29-celestina-window-shelf-design.md`) still describe the concave scale; they belong to other commit roots.

## Landing

- **Base revision:** `41a9935c6a873cd01f4da60bb2764fe6c9d38e26`
- **Tier:** medium (bug, 329 lines, zone celestina/src/shelf)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: artifact digest or set does not match the recorded build; artifact is not verified yet; run verify-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, smoke phases connectivity,cutover,launcher,overview,phone only, manifest source_fingerprint sha256:b81edcce70d6ce3fde2f77e6d9eaaf50188603891ce2531c9f44db2cd7c07107, verification_fingerprint sha256:cf48ca89038909c8f98a18e9d5920851d1fdf61fc00579fe5da1238348bf1c38
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
