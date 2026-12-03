# Evidence: the desktop index follows its directories (CEL-I-034)

- **Date:** 2026-12-02
- **Scope:** `CEL-I-034`, a bug: `celestina/src/providers/desktop.rs`, the unit's row and `VAL-CEL-I-034`. Not light: 190 changed lines with the tests.
- **Environment:** worktree `celestina-CEL-I-034`; the toolchain of `celestina/rust-toolchain.toml`.
- **Artifact:** not applicable in the session: the landing builds and verifies.

On 2026-12-02 the author reported that after installing something the launcher takes minutes to
show it. The cause: the index worker read the XDG application directories at start and every five
minutes only. It now also watches them (`notify-debouncer-full`, already a dependency), coalesces
a burst for two seconds and ends its wait early; the five-minute rescan stays.

## Procedure

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p celestina providers::desktop
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- **Exit:** every command 0; 7 tests passed.
- **Review:** none. A review round was started and stopped before it reported, when the author asked on 2026-12-02 for no further checks in the session.
- **Author trial:** the author ran a release build of this branch on 2026-12-02 and said it works.

## Limits

- The tests use temporary directories: no application was installed, and the author's real
  directories were not read by a test.
- A directory that does not exist when the shell starts is not watched; the five-minute rescan
  covers it.
- Nothing was run against the live session.

## Follow-up

None.

## Landing

- **Base revision:** `0f7c15c17ac04640830ae8a6e2f50b886718145c`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:7d8c46e120b18b88c830da68935de5d9117fda80393850941b50925325fe3ca4, verification_fingerprint sha256:6c6345b5a8a3838f9abb285c587d4ed83aa70abad34da82f4dd58945472ac195
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
