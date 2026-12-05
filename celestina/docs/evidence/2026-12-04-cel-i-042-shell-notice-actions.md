# Evidence: CEL-I-042 — the shell's own notices

- **Date:** 2026-12-04
- **Scope:** small unit; `CEL-I-042`: `celestina-rs/crates/celestina-shell/src/notifications.rs`, `celestina/src/providers/notifications.rs`, `celestina/src/notifications/`, `celestina/src/island/`, `celestina/src/app.rs`, `celestina/src/copy.rs`, `celestina/tests/notifications_bus.rs`
- **Environment:** worktree `celestina-CEL-I-042` on `64b10c04`; toolchain pinned by `celestina/rust-toolchain.toml`
- **Artifact:** not applicable in the session: the landing builds and verifies

The shell now raises notices of its own through `App::raise_notice`. Each carries a producer and a slot (`ShellOrigin`): a second post to the same slot replaces the notice in place, and a bus `replaces_id` or `CloseNotification` never touches it. A shell notice with no deadline stays until someone closes it. It may draw one action as a danger button (`ActionStyle::Danger`) or show a spinner instead of its buttons (`busy`); a busy notice takes no action, and a click on its body only opens the page. Its action, close and expiry reach the loop as `ShellNoticeEvent`, never the bus.

When the stack is full, the oldest notice that is not sticky goes to the history. Failing that, a bus notice never pushes a persistent shell notice out, the author's rule of 2026-12-04: it goes to the history itself, unless it is critical and an older bus notice can go. A shell newcomer pushes out the oldest notice that is not critical, else goes itself, and only a stack of nothing but critical notices gives up its oldest. A shell notice pushed out, the newcomer included, owes its producer a `Closed` event, sent on the next post or tick unless the producer published that slot again first.

The spinner turns in 30° steps on the banners and on the island page's card, and stands still under reduced motion.

## Procedure

```sh
python3 scripts/session-checks.py celestina
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

## Result

- **Exit:** `session-checks.py celestina` 0 after the rebase on `64b10c04`, with `RUST_TEST_THREADS=3` (fmt, clippy `-D warnings`, workspace tests; stamp written); documentation and language contracts 0
- **Review:** two rounds (Opus, `/code-review` high). Round one: eight findings, fixed in `309669a4` (a stale end sent for a slot published again, a busy notice taking its default action, routine bus notices starved by sticky shell ones, a still spinner on the page card, the spinner's name, a rebuild every frame, busy history rows, misplaced comments). Round two: two defects in those fixes, fixed without another reviewer (a shell newcomer pushed straight out with no end sent, a click closing a busy notice); its nits are deferred below. The author's eviction rule came after the review; the session read it alone.

## Limits

- No producer exists yet: `App::shell_notice` only logs. The events are covered by unit tests and the private-bus test, not by a real producer; `VAL-CEL-I-042` waits for `CEL-I-044` or `CEL-I-045`.
- Nothing was run on screen: no shell, nest or capture. The danger tint, the spinner and the in-place update are covered by structure tests only.
- The spinner's name `"En curso"` reaches the tests alone: the UI tree has no accessible names yet.
- A busy row in the island's history list shows the spinner still.
- With five persistent shell notices live, every bus notice goes straight to the history without a banner. The author accepted this on 2026-12-04 (round one's third finding, undone by that rule).

## Follow-up

- The island rebuilds the whole surface at each spinner step, and the banner painter asks for a frame every frame while it turns, though the picture changes only at each 30° step.
- A bus notice pushed out of a full stack sends no `NotificationClosed` (older than this unit).

## Landing

- **Base revision:** `da255aafbc296ab4547e2d5671c72883a2f7baf3`
- **Tier:** large (milestone, 6 zones: celestina-rs/crates/celestina-shell, celestina/src/app, celestina/src/copy, celestina/src/island, celestina/src/notifications, celestina/src/providers)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier large, full smoke, manifest source_fingerprint sha256:6d3b20dad591503bb21d3dcb95e48e5dd111fdf9d437c09a093898a3231e2341, verification_fingerprint sha256:104c2b5d54ae638f98cecb980d50ab7f4279d786339357b015c9d20a1461b976; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:0f926425557ce138fdd111ff354aa1cdc4dc87289f269d495d21c9460170c5ae, verification_fingerprint sha256:3b00034216706e0eee0f7c38648b4e38186933d8b7ccd54750cb421f2c08b305
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
