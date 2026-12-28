# SEL-6 — Monitor recordings go through wlr-screencopy again

- **Opened:** 2026-12-05
- **Plan ID:** sel-6-portal-screencopy
- **Status:** active
- **Authorization:** the author reported on 2026-12-05 that a recording
  stopped with Selenita's interrupted-recording message, and asked on 2026-12-05 to land
  the fix that was already installed in his session
- **Scope:** selenita
- **Implementation checkpoint:** SEL-6
- **Author-validation checkpoint:** VAL-SEL-SCREENCOPY

## Hypothesis

The niri the author runs now offers `ext-image-copy-capture` besides
`zwlr_screencopy_manager_v1`. The suite's xdg-desktop-portal-wlr picks the
newer protocol whenever it exists. On that path the backend asks for a new
frame before the previous one is destroyed, which breaks niri's protocol, so
niri ends the client and the recording stops. The suite's own fixes (patch
0001) are on the wlr-screencopy path. Sending monitors back to that path
fixes the recording; windows can only be captured through
`ext-image-copy-capture` and keep it.

## Tangible outcome

`selenita/packaging/xdg-desktop-portal-wlr/0002-screencast-prefer-wlr-screencopy-for-monitors.patch`,
applied by `selenita/scripts/build-portal.sh` after 0001, and the folder's
README describing it.

## Scope

- `SEL-6-A` — the patch, its README section, this plan, the roadmap row,
  the evidence and `VAL-SEL-SCREENCOPY`.
- `SEL-6-B` — every pending validation row closed as deferred.

## Exclusions

- Any change to Selenita's own source.
- The `ext-image-copy-capture` path itself: windows still use it unchanged.

## Build order

1. `SEL-6-A`.
2. `SEL-6-B`.

## Implementation exit

The checkpoint closes when `SEL-6-A` is `done`: the portal builds with both
patches and the documentation guard passes on the sealed commit.

## Change and commit ledger

| Unit | Commit prefix | Status | Files / areas | Diffstat | Intended change | Automated evidence | Author validation |
|---|---|---|---|---|---|---|---|
| SEL-6-A | `selenita:` | done | [inventory](../../inventories/2026-12-05-sel-6-portal-screencopy/SEL-6-A.numstat.tsv) | 11 files, +206/-11 | Fix monitor recordings that niri cut with a protocol error: the suite's portal captures a monitor through wlr-screencopy whenever the compositor offers it (the author's report of 2026-12-05) | [evidence](../../evidence/2026-12-05-portal-screencopy.md) | VAL-SEL-SCREENCOPY |
| SEL-6-B | `selenita:` | done | [inventory](../../inventories/2026-12-05-sel-6-portal-screencopy/SEL-6-B.numstat.tsv) | 5 files, +68/-21 | Close every pending validation row as deferred on the author's word of 2026-12-05: six rows are closed as `deferred` and not run (the author's request of 2026-12-05) | [evidence](../../evidence/2026-12-05-deferred-validations.md) | None |
| SEL-6-C | `selenita:` | done | [inventory](../../inventories/2026-12-05-sel-6-portal-screencopy/SEL-6-C.numstat.tsv) | 8 files, +100/-6 | Fix the error shown after cancelling the chooser | [evidence](../../evidence/2026-12-28-cancelled-chooser.md) | VAL-SEL-CANCEL |

This plan records intent; it grants no authority.
