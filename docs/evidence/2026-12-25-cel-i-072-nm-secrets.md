# Evidence: CEL-I-072 — NetworkManager's secrets asked by the shell

- **Date:** 2026-12-25
- **Scope:** `CEL-I-072`, critical layer (secrets, prompt family): the NetworkManager secret agent of the shell
- **Environment:** worktree `celestina-CEL-I-072`, opened from main `dd52ec2a`, rebased on `7d70601d` (BT-1) before the review and on `2f979c66` (MAL-1) after its first round; toolchain pinned by `celestina/rust-toolchain.toml`
- **Artifact:** not applicable in the session: the landing builds and verifies
- **Design:** `docs/superpowers/specs/2026-12-25-celestina-nm-secrets-design.md` (preview variant A, approved 2026-12-25); plan `docs/superpowers/plans/2026-12-25-celestina-nm-secrets-plan.md`

## Procedure

### Checked before relying on it

- External-UI protocol, `networkmanager-openvpn 1.12.5-2.1`: `/usr/lib/nm-openvpn-auth-dialog` run by hand with a made-up UUID, empty environment, no secret on stdin. Key file with `[VPN Plugin UI]` (`Version`, `Description`, `Title`) and one group per secret (`Value`, `Label`, `IsSecret`, `ShouldAsk`, `ForceEcho`), as spec §4.5. With nothing to ask it writes one `[no-secret]` group (`ShouldAsk=false`, `Value=true`). A server challenge comes as the hints `x-vpn-message:<text>` and `x-dynamic-challenge:challenge-response`, or `x-dynamic-challenge-echo:challenge-response` with `ForceEcho=true`; the group carries the hint's name.
- NetworkManager 1.58.1 waits 120 s for `GetSecrets` (`src/core/settings/nm-secret-agent.c:432`, `g_dbus_connection_call(..., 120000, ...)`) and sends no `CancelGetSecrets` when that wait ends.

### Chunks

Each checked with `cargo check -p` and its filtered tests only.

| Chunk | Model, effort | Filtered tests |
|---|---|---|
| .1 request model, shared gate | Opus subagent, session default | `celestina-shell`: `nm_secrets::` 23, `access::` 22, `prompt_gate::` 2; `celestina access::` 53 |
| .2 system-bus worker, VPN dialog | Opus subagent, session default | `celestina --lib nm_agent` 33 on `PrivateBus` with a fake NetworkManager |
| .3 loop state, card, copy | Opus subagent, session default | `celestina nm_secrets` 47 |
| .4 wiring, duty, sheet, guards | Sonnet subagent, session default | `nm_secrets` 54, `nm_agent` 33, `connectivity` 167, `island::` 886, `app::` 47; `nm_secret_guard`, `nm_secret_guards`, `polkit_guards`, `access_guards`, `duty_files`; `celestina-settings` 118; `cuprita-core join` 27 |
| documents, integration | Opus 5.6, the session | |

.2 and .3 ran in parallel worktrees; the session cherry-picked .3. No strict red phase in .1 to .3.

With every chunk done: `cargo fmt`, `python3 scripts/session-checks.py celestina`, `bash scripts/check-architecture-contract.sh`, `python3 scripts/test-land-unit.py`, and clippy (all targets, warnings denied) and tests of `celestina-shell`, `celestina-settings` and `cuprita-core`. `/simplify` ran in the session after run 1; `stop-slop` on the documents.

## Result

- `session-checks` **run 4**, green (fmt, clippy, `cargo test --workspace --locked`, stamp). Run 1: clippy's `wrong_self_convention` on `from_owner`, now `sent_by_owner`. Run 2, after `/simplify`: `lock_guards::tm_11` refuses the word `secret` in `message.rs`; the messages are now `NmAgent*` and the guard is unchanged. Run 3: a half-applied rename did not compile.
- **Run 5**, on `main` at `2f979c66` with the fixes of review round 1: green. **Run 6**, with those of round 2: green. More than two runs: 1 to 3 failed as said, 4 preceded the rebases and the pointer rule, 5 and 6 follow a review round each.
- `test-land-unit.py`: 202, OK. An earlier run started with `&` from a script failed two interruption tests (`test_interrupt_after_the_fast_forward_restores_main`, `test_interrupted_seal_abort_removes_inventory`); a shell's background job ignores SIGINT, which is the likely cause. The foreground run passed both.
- `check-architecture-contract.sh`: OK. The three `celestina-rs` crates: clippy and tests OK.
- Mutations of the worker (.2): three deliberate weakenings failed 4 tests, then restored.
- Defect found by the session in .2: a silent `GetSecrets` (`nmcli -s connection show`) withdrew the open card of the same connection. Now only a request that may ask replaces it; `a_silent_request_leaves_the_card_of_the_same_connection_alone`.
- `/simplify`: the reply's unused layout type and an unused accessible-name function removed; the quote block is shared with the access card.

### Defect of CEL-I-071 fixed here

- The author saw the access card's buttons look dead on screen (2026-12-26): no hover, no press. The state asked for a frame when the pointer lit a button but did not mark the view stale, so the button was never built again. The secret card had copied the same gap; the keyring's state too, whose buttons draw no hover of their own, so nothing changes on it. Fixed once in `polkit::state::Surf::pointer`, which every prompt card now uses.
- Test, failing before the fix on `access` and `nm_secrets`: `a_button_under_the_pointer_is_built_again`.
- **Class:** a view that reads the tree's highlight without being built again when it changes; for the prompt cards, `Surf`'s `input` is private, so the compiler refuses the pattern.

### The access card's pointer rule

- The author's decision of 2026-12-26, relayed by the coordinating session: a movement over the card after the guard is enough; the pointer need not leave (`celestina/src/access/state.rs`, `pointer_told`, `pointer_fresh`; ADR 0032 decision 9; spec CEL-I-071 §4.5; `VAL-CEL-I-071` step 7). On screen the cause was confirmed: with the pointer out and back, `"Permitir"` gave `AccessCamera code 0`.
- Not a movement: a motion without a change of place, the first place told, one change alone, one inside the guard, one after the press, one outside the card; a change of the outputs or of the card's size starts the count again. Each has a test.
- The network card has no such rule: a click there submits only typed secrets or cancels.

### Decisions beyond the plan

- A waiting card learns its outcome from NetworkManager's `StateChanged`, watched by the agent's worker: the network lane keys its rows by SSID.
- A second request for the same connection and setting reuses the waiting card, outside the gate. Its error shows when `REQUEST_NEW` is set or the kind is not a VPN: NetworkManager omits the flag while it has retries left.
- Hints go to a VPN dialog as `-t` only when its `.name` file has `supports-hints=true`.
- `cuprita-core`'s `JOIN_TIMEOUT` is 600 s, not 120 s: a new profile is saved only by the follower of its join.
- `nmcli connection up` without `--ask` registers its own agent, cannot ask, and withdraws it; NetworkManager then asks the shell (`src/nmcli/common.c:801-809`, 1.58.1).
- `src/nm_secrets/` sits among the shared sensitive paths of `landing-tiers.toml`, claimed by no smoke phase.

### Review

| Round | Model, effort | Defects | Fixed |
|---|---|---|---|
| R1 | Fable 5.2, high | 0 critical, 4 important, 12 minor | important: a motion of the compositor's (outputs moved, configure before its frame) counted as the pointer's; VPN secret keys with spaces (vpnc) refused; a refused registration never tried again; a queued request without a card lost its timer. Minor: a press survived the keyboard's return, and another button opened a click begun in the guard; other settings now ask the secret their hint names; the WPA3 limit; the hint limit; a dead worker left the card and `registered` standing; a second setting closes the waiting card; a dropped call; wider journal guard; residuals in ADR 0032 and 0033. Kept: a full answer queue drops an answer (64 places for 32 calls, NetworkManager's 120 s end it); a dialog's own children are not killed |
| R2, fixes of R1 only | Fable 5.2, high | 0 critical, 0 important, 6 minor | a new try of the registration unregistered under a held call; a journal line per try; the dropped call did not close its card; the pointer rule's wording in spec and ADR; the limits below |

## Limits

- No smoke in the session: no smoke, nest or capture ran, and there is no phase for this duty, because a nest reaches the host's system bus. The landing waits for its blocking phases.
- Never run against the real NetworkManager, nor with a real network or VPN. Unseen on screen: the card, its blur, its focus ring, the waiting spinner. `VAL-CEL-I-072` covers both.
- A saved network's password step that is already open when the agent registers stays open, and its submit still replaces the profile.
- Not shown: a VPN question that is not a secret, fields past the fourth, an inner-TLS private key password. `ForceEcho` is shown masked. Wired 802.1X reads as WPA2 Enterprise.
- A VPN dialog that fails leaves a journal line and no notice.
- A second request that never reaches the card (refused, or behind a VPN dialog) ends the first card's wait by its 30 s limit, not at once.
- WireGuard's per-peer preshared keys are not asked.
- No test of their own: the timer kept for a queued request (`app.rs`), the worker's status after a panic, the hint limit, the held call that puts off a new registration.
- An interactive nest with the duty on registers with the real NetworkManager (ADR 0033, Residual).
- The copies of a secret inside `zbus` are not wiped (ADR 0033, Residual).
- `src/nm_secrets/duty.rs` is the fourth copy of the duty lifecycle, left to a unit of its own (ADR 0032, 0033).
- Nothing was changed in the author's profiles, `nm-applet` or autostart. The duty is off.

## Landing

- **Base revision:** `a581d5d568ab7cfd07eee293f5da6a04817cc59d`
- **Tier:** critical (sensitive path celestina-rs/crates/celestina-shell/src/access.rs)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check barita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check malaquita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check pirita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check turmalina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check berilo --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, smoke phases access,bar,clipboard,cutover,energy,keyring,notify,polkit only, crates celestina: -p celestina -p celestina-app -p celestina-app-contract -p celestina-app-overlay -p celestina-gallery -p celestina-lock-verify -p celestina-media -p celestina-video -p celestina-wayland, 309 s, manifest source_fingerprint sha256:9b5d72eeb9ba43dc543665a34972fb1e7ba35aa9267681ae637d119930153c25, verification_fingerprint sha256:af51d77a4ce1cb97fa3059b0f5f80d0ce98b8bf7ac0ba6341051b72689fffa4f; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, crates celestina-rs: -p celestina-settings -p celestina-shell -p cuprita-core, 49 s, manifest source_fingerprint sha256:c6eddad1d952652c47c835b6ebfdc9b30a93f242fc926e5f2d950929fcf1df7e, verification_fingerprint sha256:9d9db352b49d3c847b83c5a8be43bca573eff7e51167a31608863736d2054094; siderita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 27 s, manifest source_fingerprint sha256:c33ce601d1ed0c79da165147e8962cacb9fc7178256f2a90fcd08cde32e67afe, verification_fingerprint sha256:5c12cf629394d3064e8f43704ddf70b2b7eed54ceb70d3616742de2ae0a6ae89; magnetita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 45 s, manifest source_fingerprint sha256:431763c5f4062c9798f34cbf314b452d759575c077cf4372cde5936b87aeb568, verification_fingerprint sha256:441f2abb7139e9d7b061ec4c1e58f05ca95b2fa42f94a104be7909a8afd05aa3; grafita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 13 s, manifest source_fingerprint sha256:4896baa8abb5dc3e51ef9c4e9134f8d91fc8c920b6f9004d36c63f4b21efefe0, verification_fingerprint sha256:d0d25aa1574722b3de1aa1c8670fe24eafa55f515355602c6fb1a350be9d07e4; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 44 s, manifest source_fingerprint sha256:3f5d0e0592f09e5969c59ab1e1b212dbc7774295126277fcb5b1cb539099ac63, verification_fingerprint sha256:a831b74d0ef2f120b94d9aa3c1b07569fb1755536fa87bb86c32de14ecd6004a; hematita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 15 s, manifest source_fingerprint sha256:07ca5a26da793c4e9b25d9e5afa1184eb78a3b8f9b3829f5dae8fe0c783ce317, verification_fingerprint sha256:d1905a7164c436ea2679e14669774fc67fd45692a21c9a2ef8c6d512d04c59f7; barita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 21 s, manifest source_fingerprint sha256:99a4f82dea85a518120e4a96f7ebb291d1a3201efd91a0845f217f9796bfa2a6, verification_fingerprint sha256:8fb088490b12f341cac07c1543f513b7712de8e081c38c85c1dd5f7c0efcce7a; malaquita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 14 s, manifest source_fingerprint sha256:a0279b47d1b1919ad9a0dea046f92601f75fbfcb920854bba68ff2a2bfdbbbba, verification_fingerprint sha256:0d4d7275bae598ba0de1d0f7e9a5f97381427dd20d3f8e4b68d48563aedfed80; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, 27 s, manifest source_fingerprint sha256:1190e76e7e582ac11470307029b32e7764878d7c8bbbf96a7d9c1be07a1e0ef7, verification_fingerprint sha256:d5d81a2243537e4ec08d2bf1ecce097b9ddb9c4938c39326dd6791f6bebeb745; calcita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 16 s, manifest source_fingerprint sha256:454a6859f107abef0d8b6f34a10bf496287d0f68280e8adf60d148f127776608, verification_fingerprint sha256:acb2d2eed5c89f3b9773e5c59b048fb87d2430c9e61c40a76fcd4986949b99e4; pirita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 21 s, manifest source_fingerprint sha256:15439edd0871d1c8b2935b16293af2534d100b206015d4e64b07a68e04347534, verification_fingerprint sha256:f2e882d593734d641b2cbfc7920ccfa693c7a9a0f227bb08c62e422fbbfea7f1; turmalina build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 11 s, manifest source_fingerprint sha256:1bbca0fa8f92a2e8371711051ce65bd93a3324410bf9398f7def55dc20cc20ae, verification_fingerprint sha256:bd92ffd097688c01c36d3f6d5208a019a8044c9d91dc0b5a91c76099adf2fcd7; berilo build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 34 s, manifest source_fingerprint sha256:193f8c2f77d60fde8e9dd8e96ff6100faefc775229e84b9e1cb179cd519b19a7, verification_fingerprint sha256:3789a4a547e0894d45dae33a8a0dd4ca9f3f83594c102c7fa3bf15a9b04033ec; selenita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 9 s, manifest source_fingerprint sha256:856471cf2fc6b2e13c54bfae60fbf83f5a360c4e395a56dfebc1347826e56890, verification_fingerprint sha256:9b65e796953a5cb0a11587ab9b5ccd4b3d65e29492e697c32b98f95945cc9f45
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; barita: deploy-production.sh, status-production.sh; malaquita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; pirita: deploy-production.sh, status-production.sh; turmalina: deploy-production.sh, status-production.sh; berilo: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
