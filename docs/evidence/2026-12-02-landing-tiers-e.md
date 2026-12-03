# Evidence: verify main in full in the background, and the landing times before and after (DEV-4-E)

- **Date:** 2026-12-03
- **Scope:** ordinary unit on sensitive paths (`scripts/`, `docs/standards/`,
  `docs/contracts/`, `.github/`); `DEV-4-E`: `scripts/followup-verify.sh` and
  `scripts/test-followup-verify.sh`, the request after the deploy step, the
  `preflight` report, `--followup` and `--followup-ack` in
  `scripts/land-unit.py` and `scripts/landing.py`, their CI wiring, the
  norms, the measurements below, the DEV-4-E plan opened and closed here, the
  root roadmap and status, closing DEV-4
- **Environment:** worktree `suite-DEV-4-E` on `ffe6ca3d` (DEV-4-D); the
  measurements in a reflink copy of the canonical checkout
- **Artifact:** not built here; the landing scripts are verification inputs of
  every project, so they are verified again after this commit

## Procedure

```sh
sh scripts/test-followup-verify.sh
python3 scripts/test-land-unit.py -k followup
sh scripts/test-land-unit.sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
sh scripts/check-documentation-contract.sh
sh -n scripts/followup-verify.sh
python3 scripts/check-staged-units.py --root . docs/inventories/2026-12-02-landing-tiers-e/DEV-4-E.numstat.tsv
```

The measurements: `cp -a --reflink=always` of the canonical checkout to
`/home/toni/CODIGO/.dev4-measure/CELESTINA` with `main` at DEV-4-D plus this
unit's work, its `origin` a local bare clone, `HOME` and `XDG_STATE_HOME`
throwaway directories (the deploy, the stamps and the follow-up wrote there),
the shell's artifact made current first (a full verification, 489 s, not
counted), and five fixture units landed one after another with
`land-unit.py`, each under the 1 s process sampler that timed `CEL-I-020`.
Nothing else ran on the machine. Each background verification was left to
finish before the next landing.

## Result

- **Exit:** every command exits 0. `test-followup-verify.sh`: 13 tests over a
  fixture repository: one run at a time, a burst of requests verifying only
  the newest `main`, a retry before `failed`, the environment and the nest
  lock's timeout as `inconclusive`, no lock held by children, an unwritable
  result stopping the loop, the cache cap, never a deploy.
  `test-land-unit.py`: 192 tests, among them the request only after a
  partial shell landing, the `preflight` report and `--followup-ack`, and an
  unfinished request started again.
- **Times:**

| Change | Tier | Before | After | Target |
|---|---|---|---|---|
| A document edit (`celestina/README.md`) | documents | ~30 s of guards, plus a full verification when the artifact's last smoke was partial | 19 s | ~30 s |
| A two-line `bug` in `celestina/src/glance.rs`, session stamp present | small | ~7–8 min | 46 s | 40–60 s |
| The same without a stamp | small | ~7–8 min | 181 s | (no stamp) |
| A 200-line `milestone` in `celestina/src/osd/` | medium | ~7–8 min | 224 s (smoke `cutover`, `notify`, `osd`: 48 s) | ~3 min |
| A one-line change under `celestina/src/lock/` | critical | ~7–8 min | 462 s | as today |
| A 4-line change to `celestina-rs/Cargo.lock` with the shell (`CEL-I-020`) | critical | 1890 s, 24 min of them for eight unchanged apps | the eight apps no longer rebuild (DEV-4-A) | |

  "Before" is the shell's verification measured on `CEL-I-020`'s landing
  (432 s) plus its build, guards and push, as the author reported (seven
  minutes for a two-line fix). The real landing of `CEL-I-035`, the first
  with tiers, printed `tier critical (sensitive path
  celestina/crates/celestina-lock/src/clock.rs)` and took 368 s.
- **Where the time goes after:** small with a stamp: build 19 s,
  verification 6 s, guards, seal, push and deploy 21 s. Small without a
  stamp: build 19 s, verification 140 s (the release tests 118 s). Medium:
  build 19 s, verification 185 s (tests 114 s, smoke 48 s).
- **Background verification:** each partial landing started one through
  `systemd-run`; all three ended `ok`, in 8 min 39 s (the first, which
  copied the canonical target by reflink), 7 min 46 s and 7 min 38 s, at
  nice 19, without delaying the next landing. `session-checks.py` on the
  stamped fixture took 145 s on a cold private target.
- **Review:** 2 rounds (Fable 5.2, high), then the session's own fix. Round
  1: a request whose run was killed stayed unverified in silence (now
  started again by the next `preflight`); children inherited the lock;
  an unwritable result looped; failures of the environment counted as
  `failed` and a missing `niri` as `ok` (now `inconclusive` with a reason);
  the follow-up's command lines looked like a landing's; its cache had no
  cap. Round 2: a restart rewrote `requested` with an older sha (now it only
  launches), and the cap could empty and copy the cache on every run (raised
  to 80 GiB).

## Limits

- Not measured: the push to GitHub (the copy pushed to a local bare clone)
  and the deploy into the author's real prefix (a throwaway `HOME`); the
  copy's fixtures carry no real ledger work.
- A large tier was not landed; it runs the medium tier's steps with `bar` and
  `overview` added.
- A medium or large unit still spends about two minutes in the release
  tests; the stamp covers only the small tier.
- A critical landing does not clear a pending request; the follow-up then
  verifies a `main` the landing already verified in full.
- Sealed by hand with `scripts/landing.py`'s `numstat_rows`,
  `render_inventory` and `sealed_diffstat`.
