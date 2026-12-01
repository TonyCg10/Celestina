# Evidence: the weather's place picker (CEL-I-023)

- **Date:** 2026-12-01
- **Scope:** `celestina:` unit `CEL-I-023`, a `milestone`; the places module of
  `celestina-shell`, the place search worker, the settings setter, the Reloj
  page's picker, the Island's wiring, `src/copy.rs`; not a light unit.
- **Environment:** worktree `celestina-CEL-I-023`, from `origin/main` `91cd13d4`.
- **Artifact:** not built here: the landing builds it.

On 2026-12-01 the author asked to set the weather's place from the shell and
approved the preview, with the search by name and `Quitar lugar`:
<https://claude.ai/artifact/RMome5ykiLttt1rp8T4jjK>.

## Procedure

```sh
bash scripts/check-architecture-contract.sh
(cd celestina-rs && cargo fmt -p celestina-shell -- --check && cargo clippy -p celestina-shell --all-targets --locked -- -D warnings && cargo test -p celestina-shell --locked)
(cd celestina && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked)
```

## Result

- **Exit:** all 0; `celestina-shell` 597 tests passed; the `celestina` workspace
  3829 passed, 0 failed, 2 ignored, run again after the review's fixes.
- **Observed:** on 2026-12-01 the geocoding service answered a name search in
  the shape the domain reads (a `results` list with postcodes, region and
  country; no `results` key for a name it does not know).
- **Review:** one round, by a different model. Fixed: a click into the field
  searched or chose like Enter; search ids repeated across Islands; searches
  passed over by a newer one were left waiting; text from the service had no
  width bound.

## Limits

- Nothing was seen on screen: no nested session and no capture; the author
  checks it live (`VAL-CEL-I-023`).
- No smoke ran here; the landing's runs the whole smoke, which asks for no
  search and so reaches no network.
- Typing is checked on the field's own editing and the Island's routing, not on
  a real keyboard; text input through an input method (composition) is not
  enabled on the Island, so only keys that produce text work.
- The picker's title and back button sit in the page content, not in the
  sheet's subtitle row as the preview drew them, and the current place row of
  the preview (with its degrees) is not drawn: the weather block already names
  the place.
- The notice under the field is shorter than the preview's, to fit one line.
- The click-into-the-field guard of the page sheet (`apply_outcome`) has no test
  of its own; the Island page's has.
- `IslandAction::SearchPlace` and the picker's state derive `Debug` with the
  typed name; nothing logs them today.

## Follow-up

`VAL-CEL-I-023`.

## Landing

- **Base revision:** `9076a5e1782e8263239c63e20a54225dc63e3439`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:e7068db74da19a17ca3da17ead62ca6580a32a54096082ea22bb8d5087bbfada, verification_fingerprint sha256:fba77c1c89373ff4b4458c37a5292519c89766b08e401071819b064340ab0a49; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:b0b1d4715df3011845ddd0bdd60c1b9af8e13d71851773fa3a5b326926004604, verification_fingerprint sha256:bdf1f01d055fc0616141444c2e06baaf7d79efae197885f3f16168729c9be91b
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
