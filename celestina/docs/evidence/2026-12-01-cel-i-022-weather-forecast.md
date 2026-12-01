# Evidence: the weather's states and forecast (CEL-I-022)

- **Date:** 2026-12-01
- **Scope:** `celestina:` unit `CEL-I-022`, a `milestone`; the weather's domain
  (`celestina-shell/src/weather.rs`), worker, piece and Reloj page, the
  capsule's reading, `src/copy.rs`, and one line of `scripts/smoke/glance.sh`
  (a sensitive path: the request's URL the smoke compares).
- **Environment:** worktree `celestina-CEL-I-022`, from `origin/main` `200e4a33`.
- **Artifact:** not built here: the landing builds it.

The author chose variant B of the weather preview on 2026-12-01:
<https://claude.ai/artifact/MdcF5VokfFAdRKgMmG6YQZ>.

## Procedure

```sh
bash scripts/check-architecture-contract.sh
(cd celestina-rs && cargo fmt -p celestina-shell -- --check && cargo clippy -p celestina-shell --all-targets --locked -- -D warnings && cargo test -p celestina-shell --locked)
(cd celestina && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked)
sh -n celestina/scripts/smoke/glance.sh
```

## Result

- **Exit:** all 0; `celestina-shell` 591 tests passed; `celestina` workspace
  3796 passed, 0 failed, 2 ignored.
- **Observed:** on 2026-12-01 the service answered the new URL, with the
  README's example coordinates, in the shape the domain reads (a `daily` block
  of four days).
- **Review:** one round, by a different model: no defect of the unit; two
  missing tests, a stale comment, the ADR's wording and the row's paths fixed.

## Limits

- Nothing was seen on screen: no nested session and no capture; the author
  checks it live (`VAL-CEL-I-022`).
- No smoke ran here; the landing's runs the `glance` phase with the new URL.
- One line of copy differs from the preview: a place without a reading says
  "sin lectura reciente" where the preview said "no se pudo consultar",
  because the same state shows while the first request is still on its way.
- A forecast cell with two-digit negative figures was estimated to fit its
  109 px, not measured with real text.
- A weather worker that could not start leaves the page saying no place is set.
- The glance design of CEL-2-K still lists the forecast as excluded; ADR 0016's
  amendment of 2026-12-01 is the record.

## Follow-up

`VAL-CEL-I-022`.

## Landing

- **Base revision:** `200e4a33bf7cf3ad7eb8a6b48352f3f69b4ba2b1`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:a966f2aaaa7c060b56494f9a53cad5a9e2d40320299358a91b855f4496d6c92f, verification_fingerprint sha256:fba77c1c89373ff4b4458c37a5292519c89766b08e401071819b064340ab0a49; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:8d1992a9354fe2f1c906ba112ebe0a8a3150c97a38d0652e6ddbf59a9353fc92, verification_fingerprint sha256:bdf1f01d055fc0616141444c2e06baaf7d79efae197885f3f16168729c9be91b
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
