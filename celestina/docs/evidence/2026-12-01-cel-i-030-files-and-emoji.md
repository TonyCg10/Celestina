# Evidence: the launcher's file search worker and emoji table (CEL-I-030)

- **Date:** 2026-12-01
- **Scope:** `CEL-I-030`: `celestina/src/launcher/search/{files.rs,emoji.rs,emoji_es.rs}`, three lines in `search/mod.rs`, `walkdir` in `celestina/Cargo.toml` and `Cargo.lock`, the unit's row. Not a light unit. Stacked on `CEL-I-028`.
- **Environment:** worktree `celestina-CEL-I-030`; the toolchain of `celestina/rust-toolchain.toml`; debug profile.
- **Artifact:** not applicable in the session: the landing builds and verifies.

## Procedure

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p celestina launcher::search
cargo test --locked -p celestina launcher::search::files -- --ignored --nocapture
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

The emoji table was generated once by a throwaway script kept outside the repository, from
Unicode CLDR 46 `common/annotations/es.xml` and Unicode Emoji 16.0 `emoji-test.txt`, which the
author allowed the session to download on 2026-12-01. The table's head names both and their
licence.

## Result

- **Exit:** every command 0. 46 tests passed, 1 ignored (the measurement): 20 in `files.rs`, 5 in `emoji.rs`, the rest `CEL-I-028`'s.
- **Cost, measured once:** over 130 000 generated entries on tmpfs with a warm cache, debug profile: the walk 226 ms, one filter 22 ms, both on the worker thread.
- **Table:** 1570 emoji.
- **Review:** 1 round (Opus, read only, `code-review` high) over the worker: no defect in the thread's lifetime or the generations; 2 findings fixed (a name with control or bidirectional-override characters is now one flat row and is no longer cut at a line break; the walk stays on the home's file system); 5 deferred (Follow-up). The emoji module and table were read by the session only.

## Limits

- Nothing uses the modules yet: no smoke, no nest, nothing seen on screen.
- The real home was never walked by a test; no release-profile measure; resident memory not measured.
- A hung mount point can still block one `stat`; the walk cannot be interrupted inside a single system call.
- Flags and keycaps are not in the table: CLDR names them in another file.
- Only the `launcher::search` tests ran; the landing runs the rest.

## Follow-up

- Each entry keeps its whole relative path: with very deep trees of long names 200 000 entries could take hundreds of megabytes. Store each directory once, or add a byte budget that also cuts the walk.
- The walk is depth-first, so past the entry bound a deep tree can use the quota before a shallow folder is reached.
- `cut` is also raised by children the walk would not have listed.
- A long parent path keeps its head; its tail is the useful part.
- The owner cannot tell that the worker died: `CEL-I-031` must time the wait out.

## Landing

- **Base revision:** `a2adf6b4072eae120acc5437fff473ce1665505f`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: artifact is not verified yet; run verify-production.sh
- **Build:** celestina verify: verify-production.sh exit 0, manifest source_fingerprint sha256:06f09768453f7f4dbe659bf891c3f0939cde5709387db314175a879a225f9310, verification_fingerprint sha256:fba77c1c89373ff4b4458c37a5292519c89766b08e401071819b064340ab0a49
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
