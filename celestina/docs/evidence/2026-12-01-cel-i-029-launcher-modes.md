# Evidence: launcher default search, modes, web and clipboard (CEL-I-029)

- **Date:** 2026-12-01
- **Scope:** `celestina:` unit `CEL-I-029`, a milestone unit stacked on
  `CEL-I-028`; `celestina/src/launcher/{state,view,mod,commands,spawn}.rs`,
  `celestina/src/app.rs` and `celestina/src/copy.rs`.
- **Environment:** worktree `celestina-CEL-I-029`, shared target dir of
  `scripts/worktree.sh`.
- **Artifact:** not built here: the landing builds it.

The unit wires the sources of `CEL-I-028`: the default search answers open
windows and the switches by name, a command's letter and a space enter a
search mode, and the web and clipboard modes act. The design is
`docs/superpowers/specs/2026-12-01-celestina-global-search-design.md` and the
plan `docs/superpowers/plans/2026-12-01-celestina-global-search-plan.md`.

The author approved the preview, variant B, on 2026-12-01:
<https://claude.ai/artifact/P7DBYgpw6d1D1Kwb7TVv6n>.

## Procedure

```sh
cd celestina
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p celestina launcher::
cargo test --workspace --locked
cd ..
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- **Exit:** all seven 0, run again after the review's fixes. `launcher::`:
  199 passed, 0 failed. The workspace: 3853 passed, 0 failed, 2 ignored,
  summed over 49 result lines.
- **Observed:** the tests the plan lists pass: the merge of windows and
  switches among the applications by tier and their caps; `/` and `/b`; the
  command and space entering a mode, typed or pasted, and never in the
  selector; Backspace giving the command back; the modes stepped with the
  query kept; the chip, the mode row and the new rows of the view; Enter on a
  window, a web and a clipboard row; a refused selection leaving the launcher
  open and unmarked.
- **Component record:** `LauncherState` owns the mode and its rows; the view
  and the input read it. The one new recipe is `spawn::open`, built on the
  private `start` that `spawn` and `spawn_program` already use. The textures
  of the clipboard thumbnails are the launcher's, since the Island's
  `Textures` builds the Island's own panel; a dropped launcher leaves them in
  a bin the app frees with its other dead textures.
- **Loose matches:** the controller added a filter (`plainly_answers` in
  `state.rs`): a window or a switch found only loosely is listed when the
  query has at least three characters and one of its texts holds it whole.
- **Review:** 1 round (Opus, read only, by hand): 6 findings fixed (a refused
  selection left stale rows; the selection kept its index and not its row
  when the context changed; windows and switches were cut to four and two
  before the loose-match filter; every niri or clipboard event prepared the
  whole desktop index again; any refusal of the clipboard worker unmarked
  the launcher; the thumbnail textures waited when the launcher was dropped
  outside its own close), 1 not a defect (files and emoji modes are staging
  for `CEL-I-031`).

## Limits

- Not seen on screen: no nest and no smoke in the session, by the author's
  fast lane of 2026-11-30. `VAL-CEL-I-029` is the visual check.
- `xdg-open` was never started: only its argument vector is tested.
- The thumbnail's upload and release need a painter; only the bin a dropped
  launcher fills and the view built from an uploaded texture are tested.
- A selection the worker refuses later arrives as a clipboard event; the
  launcher's side (`awaits_selection`, `selection_refused`) is tested, the
  app's two calls of it are not.
- The app frees a dropped launcher's textures at the next frame of any
  surface; that path has no test.
- The files and emoji modes show one note and no rows until `CEL-I-031`.

## Follow-up

- [VAL-CEL-I-029](../../VALIDATION.md).
- `CEL-I-030` and `CEL-I-031` add the files and emoji sources and modes.
- A one-letter query still lists the windows and switches with a word that
  starts with it; the author judges it in `VAL-CEL-I-029`.

## Landing

- **Base revision:** `6d5a7ee39b1b1f3b3d37588f688ccf143f11a758`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:f0f66df6e2674e92487153ed25b9dd38c6c0fdac0996e76ce976c98332f877bb, verification_fingerprint sha256:fba77c1c89373ff4b4458c37a5292519c89766b08e401071819b064340ab0a49
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
