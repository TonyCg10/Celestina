# Evidence: CEL-I-059 — the updates runner test no longer flakes under load

- **Date:** 2026-12-10
- **Scope:** light unit; `CEL-I-059`, `celestina/tests/updates_runner.rs`
- **Environment:** worktree `celestina-CEL-I-059`; load = three busy shell loops plus six copies of the test binary looping at once
- **Artifact:** not applicable: test-only change; the landing builds and verifies the shell

Cause: the tests run in parallel threads. A child forked by one test keeps a copy of every open file until its `exec`; when another test was writing its `nice` stub at that moment, starting that stub failed with `ETXTBSY` and `SystemRunner::run` returned `Run { exit: None, .. }`. Only this test writes a `nice` stub that Rust starts itself, so only it saw `None`. The runner is not at fault: it never starts a file that is being written. Stubs are now written under the write side of a lock whose read side each run holds while it starts its child.

## Procedure

```sh
# before: 6 parallel loops x 40 runs of the whole test binary, with load
loop.sh updates_runner-<before> 40
# cause: a temporary eprintln in the spawn error path, same load
# fix: the same loops on the fixed binary
python3 scripts/session-checks.py celestina
bash scripts/check-architecture-contract.sh
```

## Result

- **Exit:** before: 0 failures in a first 60 sequential runs with load alone; 1 in 240 with the parallel loops, `left: (None, "")`; with the diagnostic, one more failure, whose spawn error was `Os { code: 26, kind: ExecutableFileBusy, message: "Text file busy" }`. A stub held open for writing gives the same `Run` on demand
- **Exit:** fixed: 600 runs of the binary (6 x 100) under the same load, 0 failures and no spawn error
- **Exit:** `session-checks.py celestina` 0; `check-architecture-contract.sh` 0; light unit, +25/-10 outside documents
- **Review:** one round by the session over the diff; no findings

## Limits

- The lock holds for a whole run, not only its spawn, so the binary's tests start their stubs a little later; the runner offers no narrower hook.
- The failure is rare (about 1 in 240 or less), so 600 clean runs alone are weak proof; the cause rests on the captured spawn error and the on-demand reproduction.
- Not run: the smoke, the nested compositor and the live session; nothing they cover changed.

## Follow-up

None.

## Landing

- **Base revision:** `fd8e1e324bf4f137d8578b78fe8adaf53238e552`
- **Tier:** small (maintenance, 35 lines, no zone)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again
- **Build:** celestina verify: verify-production.sh exit 0, tier small, no smoke, manifest source_fingerprint sha256:c28c39c0ac21c6fbc4fdb0ff0f62131da2e156cf453f80d55198e82418284340, verification_fingerprint sha256:eefe86d60777fb00ed2c51755b05b43159bf7400d51199f4e45bbffd70e27bc2
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
