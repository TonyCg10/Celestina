# Evidence: CEL-TRACKS-DOCS-36: the base's open items in the Cuprita plan

- **Date:** 2026-12-11
- **Scope:** light unit (`maintenance`, documents only, no sensitive path); `CEL-TRACKS-DOCS-36`, suite: records in the plan and design of Cuprita in Rust the decisions the author took on 2026-12-11 on the seven open items of the app base's first unit (A1), and this row
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-36` on `86d2af56` (`origin/main` at open)
- **Artifact:** not applicable: documentation only

## Approval

The author accepted each recommendation of the audit on 2026-12-11: item 1 closed, item 2 Ctrl or Alt shortcuts only, item 3 the defaults with the risk noted, item 4 Latin keys with a real input method test, item 5 the thin resting scroll bar, item 6 no fix unless he notices it, item 7 the window size as a constant beside the code. He also asked for a keyboard check of a clipped focus ring in R2. The audit read `celestina-app` (`host.rs`, `scroll.rs`, `app.rs`, `examples/gallery.rs`), `celestina-settings`' `appearance.rs` and the evidence of A1, A2 and A3.

## Procedure

```sh
python3 scripts/agent-context.py docs
scripts/worktree.sh open suite CEL-TRACKS-DOCS-36
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
```

## What changed

- The plan gains the section "Decisions on the base's open items" (a table of the seven items) and one step in R1 (step 7), R2 (step 4), R4 (step 4) and R5 (step 5), plus two lines in its self-review.
- The design gains section 8 and a note that point 2 of its section 7 is stale: A3 gave `text_field` its disabled state.
- No unit's scope, order or model changed. No value, token or code changed.

## Result

- **Exit:** `bash scripts/check-architecture-contract.sh`: 0 (`Architecture contract: OK`); `python3 scripts/check-language-contract.py`: 0; `bash scripts/check-documentation-contract.sh`: `Documentation contract: OK`
- **Review:** one round, as a light unit. Read-through of the prose the unit adds, with `stop-slop`; no em dash.

## Limits

- Documents only. No code, no build, no test, no `cargo` run, no app run.
- The audit read the code and did not run it: the input method, the scroll bar's look and the glide's two-frame delay were not seen in any compositor.
- Whether the bar of `CelestinaScrollBar.qml` widens under the pointer was not checked.

## Follow-up

- A `celestina-settings` load that can fail, the scroll bar's hover width and the glide's late start stay out, to be opened only if the author asks.

## Landing

- **Base revision:** `86d2af56c339f9e641ecb8f2ebb1a004f22cfebf`
- **Tier:** documents (documents only; no production or verification input changed)
- **Check:** documents tier: no production input changed
- **Build:** none
