# Evidence: CEL-I-071 — the portal's access dialog

- **Date:** 2026-12-25
- **Scope:** `CEL-I-071`, critical layer (consent UI): `celestina-rs/crates/celestina-shell/src/access.rs` and `access/`, `celestina/src/providers/access/`, `celestina/src/access/`, the duty's wiring in `celestina/src/app.rs`, `main.rs`, `message.rs`, `copy.rs`, `celestina-rs/crates/celestina-settings/src/shell_file.rs`, `celestina/scripts/smoke/access.sh`, `celestina/tests/access_guards.rs`, `celestina/contrib/xdg-desktop-portal/celestina-shell.portal`, ADR 0032, the sensitive paths in `docs/standards/verification.md` and `scripts/landing-tiers.toml`
- **Environment:** worktree `celestina-CEL-I-071`, rebased on main `f652e4e1`; toolchain pinned by `celestina/rust-toolchain.toml`; load 5–13 during the runs
- **Artifact:** not applicable in the session: the landing builds and verifies
- **Design:** `docs/superpowers/specs/2026-12-25-celestina-portal-access-design.md` (preview variant A, approved 2026-12-25); plan `docs/superpowers/plans/2026-12-25-celestina-portal-access-plan.md`
- **Prefix:** `suite:`, by the author's word of 2026-12-25: the duty lives in `celestina-settings` and the security paths in the verification standard and the landing tiers, which `celestina:` does not cover

## Procedure

Chunks, each checked only with `cargo check -p` and its filtered tests:

| Chunk | Model, effort | Filtered tests |
|---|---|---|
| .1 request model and gate | Opus 5.5, medium | `cargo test --locked -p celestina-shell access::`: 22 |
| .2 session-bus worker | Opus 5.5, high | `cargo test --locked -p celestina providers::access`: 16 on `PrivateBus` |
| .3 loop state, card, copy | Opus 5.5, high | `cargo test --locked -p celestina access::`: 26; `keyring::` 60 and `polkit::state` 68 still pass |
| .4 wiring, duty, guards, documents | Sonnet 5.5, medium | `--lib access` 54, `app::tests` 46, `duty_files` 8, `access_guards` 8, `keyring_guards` 8, `polkit_guards` 30, `lock_guards` 8, settings `access` 1; `python3 scripts/test-land-unit.py` 202 |

.2 and .3 ran in parallel worktrees; the session cherry-picked both and replaced .3's stand-in worker types with .2's.

With every chunk done: `cargo fmt --all`, then `python3 scripts/session-checks.py celestina` and `bash scripts/check-architecture-contract.sh`. `/simplify` ran in the session between run 1 and run 2; `stop-slop` on the documents.

## Result

- `session-checks` **run 5**, green (fmt, clippy over the workspace, `cargo test --workspace --locked`, stamp written). Runs 3 and 4 were green too: 3 before the review, 4 after round 1's fixes and a rebase, 5 after round 2's. Run 1 failed on clippy's `type_complexity` for the raw `choices` tuple, now `celestina_shell::access::RawChoice`. Run 2 failed on `nest_run::the_smoke_lists_its_phases`, whose expected list lacked the new `access` phase.
- `python3 scripts/test-land-unit.py`: one run beside a build had 2 failures of 202, whose names were not kept; the rerun passed all 202.
- `check-architecture-contract.sh`: OK. `cargo clippy --all-targets` and `cargo test` of `celestina-shell` and `celestina-settings` from `celestina-rs/`: OK.
- First landing attempt, 2026-12-26: stopped at `build_if_stale` on a test of Barita that this unit does not touch, `connections::tests::the_search_filters_the_rest_and_says_when_nothing_matches`. `Env::now` read the real clock in tests; 36 h after the preview's `2026-12-24T12:38Z` stamp its age reads two days, the age column grows and the destination's title is cut. Proof with the clock fixed: 00:36Z of 2026-12-26 passes 113 of 113, 00:39Z fails that test alone, a clock in 2027 fails that test alone. Barita's tests now stand at `TEST_NOW` (`barita/src/source.rs`, the same lines the open unit BAR-4 carries): `cargo test --locked` 113 of 113, clippy and fmt clean from `barita/`. The shipped code reads the real clock as before.
- Mutation checks by the chunks: weakening the trust rule's `0o022` to `0o002` fails both group-writable tests; forcing the pointer's freshness fails `a_pointer_already_on_grant_must_leave_and_come_back`.
- Beyond the plan: `AccessDialog`'s signature is `osssssa{sv}` (the plan's text missed one `s`, now fixed); every other call to the backend's name gets a reply (`UnknownMethod`, `Ping` returns, a stranger `AccessDenied`), so xdp never waits on an introspection; `MAX_LIVE` 32 held calls; empty and duplicate choice ids are refused.
- Review: see the round table below.

| Round | Model, effort | Defects | Fixed |
|---|---|---|---|
| R1 | Fable 5.2, high | 0 critical, 2 important, 3 minor | one-element and digit-led desktop ids accepted (xdp reads a host app's id from its scope: `firefox` was refused); a resting pointer no longer denies; two residuals added to ADR 0032; two inherited comments; the keyboard guard (important) now waits for quiet, the author's choice of 2026-12-25; the worker's dead start (minor) is parked |
| R2 (fixes only) | Fable 5.2, high | 0 critical, 0 important, 3 minor | the guard's limits and the resting pointer's dead click written in ADR 0032 and `VAL-CEL-I-071`; clicks inside the guard do not restart it (kept, recorded); stale comments |

## Limits

- No smoke unless asked: no smoke, nest or capture ran; the `access` phase script is written and listed (`smoke.sh --list`), never run. The landing waits for the blocking phases, `access` among them.
- Unseen on screen: the card drawn by niri, its blur, the card on DP-1 at scale 1.5, the focus ring, the non-modal surface's resize.
- No real xdg-desktop-portal asked: the worker was tested only against a fake portal on a private bus. Not seen: a non-modal screenshot request, `choices` (no caller in 1.22.2).
- `src/access/duty.rs` repeats the duty lifecycle of polkit and the keyring (ADR 0032, Consequences); its extraction is left to a unit of its own.
- If the worker cannot take its name at start (a session bus slower than 2 s), the backend stays down for the session with no retry and no notice; requests fail closed. The keyring's worker does the same.
- The choice controls have no accessible name of their own; the label sits beside them.
- Nothing installed: the `.portal` and the `portals.conf` line are the author's step after `VAL-CEL-I-071`.

## Landing

- **Base revision:** `f652e4e18bc3323aea3129064ee2bb7827709fcb`
- **Tier:** critical (sensitive path celestina/AGENTS.md)
- **Check:** `production_artifact.py check celestina --require-verified` exit 0: artifact: celestina current; `production_artifact.py check celestina-rs --require-verified` exit 0: artifact: celestina-rs current; `production_artifact.py check siderita --require-verified` exit 0: artifact: siderita current; `production_artifact.py check magnetita --require-verified` exit 0: artifact: magnetita current; `production_artifact.py check grafita --require-verified` exit 0: artifact: grafita current; `production_artifact.py check fluorita --require-verified` exit 0: artifact: fluorita current; `production_artifact.py check hematita --require-verified` exit 0: artifact: hematita current; `production_artifact.py check barita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; artifact is not verified yet; run verify-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check pirita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check turmalina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check berilo --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** barita build: build-production.sh exit 0, verify-production.sh exit 0, 26 s, manifest source_fingerprint sha256:19971f48cfe579afe72db9b663e364b5ab9dabd4bc08fee28bf50921008e6486, verification_fingerprint sha256:8fb088490b12f341cac07c1543f513b7712de8e081c38c85c1dd5f7c0efcce7a; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 18 s, manifest source_fingerprint sha256:7508905c384df2745cfe2b9cbacae260ea0d41560efce7a7eb2fcc4246fb0538, verification_fingerprint sha256:277455f7800e9b51ea80606cdcd86646e4d6f05452af19e946813992f051de3d; calcita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 14 s, manifest source_fingerprint sha256:52be30025f37fcaa6adf71bfcf41834a4c2f13b1ff52aba82d5c52d2090e9877, verification_fingerprint sha256:acb2d2eed5c89f3b9773e5c59b048fb87d2430c9e61c40a76fcd4986949b99e4; pirita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 22 s, manifest source_fingerprint sha256:6b7ca8a568603e8df8e2f4ac568fd252ce80abc68e7b6403a8423f57b123ae47, verification_fingerprint sha256:f2e882d593734d641b2cbfc7920ccfa693c7a9a0f227bb08c62e422fbbfea7f1; turmalina build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 10 s, manifest source_fingerprint sha256:574592fc0f8c02275141c0a9c3a8100253d3b19401b9401061690b7a12fc7054, verification_fingerprint sha256:bd92ffd097688c01c36d3f6d5208a019a8044c9d91dc0b5a91c76099adf2fcd7; berilo build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 27 s, manifest source_fingerprint sha256:4637c9eddaabaae570a06eac57e3d8cc2455502935839cc08fbde9ee25588c88, verification_fingerprint sha256:f1d6e9f2ed8aaba8cc442f9e705e6f7833eaf1d4a1607fbef2414081155c055a; selenita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 9 s, manifest source_fingerprint sha256:ca9968a0f14a5265a84c28d3e3c0a074ca824d2f75c11d331b750a43d3c314b6, verification_fingerprint sha256:9b65e796953a5cb0a11587ab9b5ccd4b3d65e29492e697c32b98f95945cc9f45
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; barita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; pirita: deploy-production.sh, status-production.sh; turmalina: deploy-production.sh, status-production.sh; berilo: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
