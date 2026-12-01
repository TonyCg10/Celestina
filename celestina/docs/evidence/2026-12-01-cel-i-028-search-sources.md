# Evidence: launcher search sources without disk (CEL-I-028)

- **Date:** 2026-12-01
- **Scope:** `celestina:` unit `CEL-I-028`, a maintenance unit; new files under
  `celestina/src/launcher/search/` and one line in `celestina/src/launcher/mod.rs`.
- **Environment:** worktree `celestina-CEL-I-028`, shared target dir of
  `scripts/worktree.sh`.
- **Artifact:** not built here: the landing builds it.

The unit adds the mode commands (`/b`, `/n`, `/p`, `/e`), open windows, the
switches by name, the web search URL and the clipboard previews as pure modules.
The design is `docs/superpowers/specs/2026-12-01-celestina-global-search-design.md`
and the plan `docs/superpowers/plans/2026-12-01-celestina-global-search-plan.md`.

## Procedure

```sh
cd celestina
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p celestina launcher::search
cd ..
bash scripts/check-architecture-contract.sh
```

## Result

- **Exit:** all four 0; 21 tests passed, 0 failed (7 in `mod.rs`, 7 in
  `windows.rs`, 2 in `actions.rs`, 2 in `web.rs`, 3 in `clip.rs`).
- **Observed:** each rule of the plan has a test: the mode letter and space,
  the modes a slash lists, the bounds on text and terms, the window tiers and
  their cap, a minimised window listed once, a hostile title giving one bounded
  hit, the switch names, the percent-encoded URL and the clipboard previews with
  and without terms.
- **Review:** 1 round (Opus, read only, `code-review` high): 5 findings fixed, and control and bidirectional-override characters flattened after the files review (a `Debug` that printed a clipboard preview, a fixture with Spanish words, accented letters in `modes_for`, a title starting with a blank line, images listed for a punctuation query); 2 deferred (see Follow-up). After the fixes: fmt 0, clippy 0, 23 tests passed.

## Limits

- Nothing uses the modules yet: no smoke and no nest.
- The unit is not light: more than 150 lines changed outside documents.
- Only the `launcher::search` tests ran; the landing runs the rest.

## Follow-up

- `CEL-I-029` wires the modules.
- `windows::hits` builds a hit for every matching window before keeping four; with 1024 hostile titles a debug build takes tens of milliseconds per keystroke (a release build about 5 ms). Rank by index first if it shows.
- `search::bounded` counts characters where `celestina_shell::bounded::bounded` counts UTF-16 units; one of the two should own the rule.

## Landing

- **Base revision:** `91ad4ecfe8280b848526f9e6f611f0b5c585a407`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:8badf750057d1e3f9e5205109c0065973900eb5b2130cd299fe1e2f5535f5094, verification_fingerprint sha256:fba77c1c89373ff4b4458c37a5292519c89766b08e401071819b064340ab0a49
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
