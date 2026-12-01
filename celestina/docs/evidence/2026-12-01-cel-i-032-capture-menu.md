# Evidence: the capture menu (CEL-I-032)

- **Date:** 2026-12-01
- **Scope:** `celestina:` unit `CEL-I-032`, a `milestone`; new `src/screenshot/` and
  `src/pieces/screenshot.rs`, wired through `src/sheet/body.rs`, `src/island/`,
  `src/app.rs` and `src/launcher/spawn.rs`; off the sensitive paths.
- **Environment:** worktree `celestina-CEL-I-032`, rebased onto `origin/main` `6165f266`.
- **Artifact:** not built here: the landing builds it.
- **Preview:** the author chose variant A (the bar piece) on 2026-12-01:
  <https://claude.ai/artifact/ApVG1iFNcKVxMM1uqmhM2n>, version 1 (private).

## Procedure

```sh
bash scripts/check-architecture-contract.sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test -p celestina --lib --locked
```

## Result

- **Exit:** all four 0; 2884 tests passed, 0 failed; 14 of them are this unit's. The
  language and documentation guards exit 0.
- **Observed:** each row's command line equals its binding in the author's niri
  `tools` mode, read on 2026-11-30; a chosen row leaves the Island only when no menu
  window is on the screen; a click on the piece while recording asks for the stop at
  once.
- **Review:** 1 round (Opus, read only), 8 findings. Fixed: a waiting capture is given
  up when another menu opens, when the piece stops a recording and on a lock; a
  recording that starts or ends asks for a frame; the command leaves after the
  Island's frame, not after an input; the subtitle follows the recording; the log
  says `asked`. Deferred: see Limits.

## Limits

- Nothing was seen on screen and no command was run: no nest, no capture. The tests
  replace the runner.
- Differences from the preview: the text row reads «Copiar un texto» (the longer label
  did not fit 240 px); the stop glyph does not pulse; while recording the second record
  row is absent.
- The piece is in no default zone: it shows once `bar.end` names `screenshot`.
- The five glyphs come with `STYLE-ICONS-4`; without it the rows show no icon.
- Recording is read from the title of Selenita's bar («Grabando»); a new title there
  breaks the state, not the commands.

- A missing tool is not reported: `setsid -f` exits 0 before the program is looked
  up.
- Not checked: whether «Grabar esta pantalla» records the output of the clicked bar
  (the command records the monitor niri has focused), and the window row's focus.

## Follow-up

`VAL-CEL-I-032`. A verb to open the menu from a key is not part of this unit.

## Landing

- **Base revision:** `63d6ab0737de537b01ec90cb6c12ce52799e9eea`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: artifact is not verified yet; run verify-production.sh
- **Build:** celestina verify: verify-production.sh exit 0, manifest source_fingerprint sha256:756d3ccfcf033709f20d3fb2f42ab88df9ba230d54a1ea5b6f2409c717c1465e, verification_fingerprint sha256:fba77c1c89373ff4b4458c37a5292519c89766b08e401071819b064340ab0a49
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
