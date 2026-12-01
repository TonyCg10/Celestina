# Evidence: the Now Bar menu (CEL-D-036)

- **Date:** 2026-11-30
- **Scope:** `CEL-D-036`; ordinary unit.
- **Environment:** worktree `celestina-CEL-D-036`, from `origin/main` `82c95ff8`.
- **Artifact:** not applicable in the session (the landing builds and verifies).
- **Preview:** the author approved, on 2026-11-30, version 5 of the Now Bar preview
  (<https://claude.ai/artifact/14MT8bUQ9QhaB4DYkd5uNg>; private).

## Procedure

From `celestina/`, with a private target directory:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo +1.100.0 clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked --no-fail-fast
bash ../scripts/check-architecture-contract.sh
```

## Result

- **Checks:** all exit 0 on `e9889512`; 3793 tests passed, none failed, 2 ignored. The first
  of the unit's commits alone fails clippy on an unused import, removed in the next one.
- **Review:** 1 round (Opus, read only): no important finding, 4 minor. This record answers
  one; three are listed under `Follow-up`.
- **Smoke:** the landing runs the full smoke, as the last unit of the series.

## Limits

- At the author's request of 2026-11-30 there was no nest check, capture or cost
  measurement: nothing of the card has been seen on screen, the clipping of the cover and
  the chip, the drop and the travel between menus and the fit of the overflow button's word
  included. The spec's cost gate was measured for the capsule (CEL-D-035), not for the open
  menu.
- `/simplify` was not run.

## Follow-up

- On the Island's page the card is narrower than the decoded cover, which is placed from
  its left edge: 32 px are cut on the right, so the cover sits 16 px off centre.
- A player name or artist wider than its room is cut at a word without an ellipsis.
- In the window, the player rows that fit are counted as if it carried the Island's chrome,
  so a short output builds about two fewer than it could.
- On the Island's page, which has no overflow button, the player's name still leaves room
  for it.

## Landing

- **Base revision:** `82c95ff85293c8a41833a346c25ddcf7b8a01af6`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:700c3bf313b7b4053491e4d216e637134e9f472749cd8fe0ee2302895043256b, verification_fingerprint sha256:17f6810ff205fd2f29ce796d9d60bcb2973e790a60d2daadd69b6fb791f8f98f
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
