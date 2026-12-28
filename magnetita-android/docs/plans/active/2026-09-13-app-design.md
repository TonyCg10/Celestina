# AND-6 — The application's design

- **Opened:** 2026-09-13
- **Plan ID:** app-design
- **Status:** active
- **Authorization:** the author asked on 2026-09-13 to close the whole
  development and leave one checkpoint open, the applications' design
- **Scope:** magnetita-android
- **Implementation checkpoint:** AND-6
- **Author-validation checkpoint:** none; the author's eye is the measure

## Hypothesis

With every capability of the link in the application and in daily use,
what remains is how it looks and feels, against MilaHub's One UI reading
of the suite's language; refined as the author judges it, one change at a
time, nothing behind it changes.

## Tangible outcome

An application the author calls finished.

## Scope

- `AND-6-A` — the checkpoint opened: `AND-5` archived with `VAL-MAG-15`
  passed.
- `AND-6-B` — the screens reviewed against MilaHub's language: the tab
  pill, the collapsing header, the groups, the icons. Redesign approved by
  the author on 2026-12-28
  ([spec](../../superpowers/specs/2026-12-28-magnetita-android-redesign-design.md),
  [preview](https://claude.ai/artifact/63DtgWiMGSydNQEkw9oDPE)).
- `AND-6-C` — MilaHub's look: its screens and frosted glass in Magnetita's
  blue, approved by the author on 2026-12-28
  ([spec](../../superpowers/specs/2026-12-28-magnetita-android-milahub-design.md)).
- `AND-6-D` (P-3) — the audit's consent and data-loss fixes: a pairing
  intent pairs only after a confirmation screen and only with a LAN address,
  desktop keys and global actions need an active mirror stream, a non-empty
  folder delete is refused instead of recursive, and keys and pins are
  excluded from backup and transfer. It comes from the 2026-09-26 monorepo
  audit, whose whole program the author asked for, and is a row of this plan
  because the project has one active checkpoint (ruling R-A8 of
  [the audit evidence](../../../../docs/evidence/2026-09-26-monorepo-audit.md)).
  The audit finding named AND-6 (keys with no mirror session) is unrelated to
  this checkpoint's name; the findings are in
  [the Magnetita audit record](../../../../docs/evidence/2026-09-26-monorepo-audit-magnetita.md).
- `AND-6-E` — the author found the release APK too heavy: R8 and resource
  shrinking on for the release build.
- `AND-6-F` — the author's bug of 2026-12-27: with two players on the phone,
  one paused and one playing, the desktop showed the paused one.

## Exclusions

- The core, the link, the mirror's capture, except for the recorded audit
  defects `AND-6-D` fixes.

## Build order

1. `AND-6-A`, `-B`, then `-C` for as long as the author asks.
2. `AND-6-D` from `main`, landed after the suite plan's `AUD-1-D` (P-2); the
   suite plan's `AUD-1-E` (P-13) follows it.
3. `AND-6-E` from `main`, after `AND-6-D`.

## Implementation exit

The author says the application looks finished. `AND-6-D` closes on its own
row's automated evidence and Magnetita Android's build and verify entries.

## Change and commit ledger

| Unit | Commit prefix | Status | Files / areas | Diffstat | Intended change | Automated evidence | Author validation |
|---|---|---|---|---|---|---|---|
| AND-6-A | `magnetita-android:` | done | [inventory](../../inventories/2026-09-13-app-design/AND-6-A.numstat.tsv) | 13 files, +225/-75 | The checkpoint opened; `AND-5` archived | [record](../../evidence/2026-09-13-checkpoint-opened.md) | none |
| AND-6-B | `magnetita-android:` | done | [inventory](../../inventories/2026-09-13-app-design/AND-6-B.numstat.tsv) | 59 files, +2701/-967 | Redesign the app around four destinations with a home that sends files and the clipboard | [evidence](../../evidence/2026-12-28-and-6-b.md) | `VAL-AND-5` |
| AND-6-C | `magnetita-android:` | done | [inventory](../../inventories/2026-09-13-app-design/AND-6-C.numstat.tsv) | 30 files, +1035/-316 | Update the Android app to MilaHub's look with frosted glass | [evidence](../../evidence/2026-12-28-and-6-c.md) | `VAL-AND-6` |
| AND-6-D | `magnetita-android:` | done | [inventory](../../inventories/2026-09-13-app-design/AND-6-D.numstat.tsv) | 25 files, +1312/-48 | Pair from an intent only after a confirmation screen showing id, fingerprint and address, and refuse non-LAN addresses. Gate `MirrorKey`/`MirrorGlobal` on `Streaming`. Answer ENOTEMPTY for non-empty document-tree deletes. Exclude keys and pins from backup and transfer. (P-3: AND-1, AND-6, AND-4 (phone half), AND-8) | [evidence](../../evidence/2026-09-26-pairing-consent.md) | `VAL-AND-1` |
| AND-6-E | `magnetita-android:` | done | [inventory](../../inventories/2026-09-13-app-design/AND-6-E.numstat.tsv) | 6 files, +101/-1 | Enable R8 and resource shrinking for the release APK, keeping JNA and the generated bindings | [evidence](../../evidence/2026-12-17-release-shrinking.md) | `VAL-AND-3` |
| AND-6-F | `magnetita-android:` | done | [inventory](../../inventories/2026-09-13-app-design/AND-6-F.numstat.tsv) | 9 files, +158/-5 | Show the desktop the phone player that is playing, not the first of Android's list | [evidence](../../evidence/2026-12-27-and-6-f.md) | `VAL-AND-4` |
