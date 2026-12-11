# TRK-1 — Documents of the shell's standing tracks

- **Opened:** 2026-11-25
- **Plan ID:** cel-tracks-docs
- **Status:** active
- **Standing:** yes. It hosts a unit whenever an entry of the shell's standing
  tracks needs a suite document, and it is not archived while the author keeps
  the tracks
- **Authorization:** the author approved
  [the standing-tracks design](../../superpowers/specs/2026-11-24-celestina-standing-tracks-design.md)
  and its first plan on 2026-11-24, and the CEL-I-004 audio design and plan on
  2026-11-25; on 2026-11-25 too, the previews of the session menu,
  the icon tabs and the per-app mute button (variant A of each); on
  2026-11-25 as well, the capsule sheets preview (version 7) and design for
  CEL-D-002 to CEL-D-005; on 2026-11-26, the preview of CEL-D-007 (O1 and P1); on 2026-11-26 too, the notifications and tray preview and design for CEL-I-010 to CEL-I-012 (variant A, list G2); on 2026-11-26 as well, the launcher preview (tabs variant A, hold Backspace with the clear button, localized names), its approaches and its design for CEL-I-014 to CEL-I-017, STYLE-ICONS-2 and CEL-D-012; on 2026-11-26 as well, variant A of the Island notices preview for CEL-D-011; on 2026-11-27, version 3 of the menu drop preview (drop G1, the grey card, the open piece at 80 %, the travelling switch) for CEL-D-013 to CEL-D-016; on 2026-11-27 too, drop D1 of the drop preview's version 4 in place of G1 and rule B of the menu placement preview for CEL-D-017; on 2026-11-28, version 9 of the drag-to-bubble preview, the corner of minimized windows design and the CEL-D-019 plan; on 2026-11-28 too, version 1 of the bar and workspaces preview (hit cells H1, the 32 px pill, system load S3, network N1, mission control M1) for CEL-I-019 and CEL-D-020 to CEL-D-022; on 2026-11-29, the window thumbnails design and the CEL-D-023 plan; on 2026-11-29 too, version 3 of the workspace unfold preview, its design and the CEL-D-027 plan with its model table; on 2026-11-29 as well, version 2 of the visual organizer preview (A1, P1, F2) and the window shelf design, and on 2026-11-29 and 2026-11-30 the CEL-D-030, CEL-D-031 and Melibea U06 plans with their model table; on 2026-12-03, the session transitions preview (variant A, variant C for lock and unlock, synchronized wake) and its design, and CEL-I-040's one dot per character; on 2026-12-04, the third wave preview (removable storage A, updates B, unresponsive notice A, the keyring card), its design, and the plans of STYLE-ICONS-7, CEL-I-042 to CEL-I-047 and Melibea U11 with their model table; on 2026-12-06, the suite identity design and plan with the direction design of 2026-11-26 they build on, with the units hosted in the existing ledgers (the plan's `IDN-1` is `CEL-TRACKS-DOCS-33`)
- **Scope:** suite
- **Implementation checkpoint:** TRK-1
- **Author-validation checkpoint:** none

## Hypothesis

The shell's standing tracks, design (`CEL-D`) and improvements (`CEL-I`), keep
their entries' design notes and task plans under `docs/superpowers/`, which is
outside the shell's commit roots. A standing suite plan whose documents-only
units commit those files keeps each shell entry a shell-only unit.

## Tangible outcome

- The tracks' design and plans in `docs/superpowers/`. The shell's standing
  plan, `CEL-TRACKS`, is opened by the shell's first entry, `CEL-I-004`, as
  its own open row: one landing changes one active plan.

## Scope

- `CEL-TRACKS-OPEN`: the standing-tracks design and its first plan, the
  CEL-I-004 audio design and plan, this plan, and the suite's roadmap and
  status lines.
- Later rows: one documents-only unit per batch of new design notes or task
  plans of the tracks.

## Exclusions

- Any code, and any file of a project.

## Build order

1. `CEL-TRACKS-OPEN`.
2. Later rows as the tracks need them.

## Implementation exit

Standing: the checkpoint stays open while the author keeps the tracks. Each row
closes on its own landing; the plan is archived when the author ends the
tracks.

## Change and commit ledger

| Unit | Commit prefix | Status | Files / areas | Diffstat | Intended change | Automated evidence | Author validation |
|---|---|---|---|---|---|---|---|
| CEL-TRACKS-OPEN | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-OPEN.numstat.tsv) | 10 files, +900/-7 | Add the standing design and improvement tracks of the shell: their design and first plan, the CEL-I-004 audio design and plan, and this plan | [evidence](../../evidence/2026-11-25-cel-tracks-open.md) | None |
| CEL-TRACKS-DOCS-2 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-2.numstat.tsv) | 6 files, +223/-3 | Record the audio entry's revisions (collapsible sections, the speaker mute button) in its design and add the session menu's task plan | [evidence](../../evidence/2026-11-25-cel-tracks-docs-2.md) | None |
| CEL-TRACKS-DOCS-3 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-3.numstat.tsv) | 6 files, +1151/-2 | Add the capsule sheets design and its task plan for CEL-D-002 to CEL-D-005, which supersede §6.2 to §6.5 of the standing-tracks design | [evidence](../../evidence/2026-11-25-cel-tracks-docs-3.md) | None |
| CEL-TRACKS-DOCS-4 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-4.numstat.tsv) | 5 files, +68/-8 | Replace the spotlight of the capsule sheets design with the focus indicator the author approved, and add Task B5 to its plan | [evidence](../../evidence/2026-11-25-cel-tracks-docs-4.md) | None |
| CEL-TRACKS-DOCS-5 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-5.numstat.tsv) | 5 files, +214/-47 | Update the capsule sheets design to the author's two requests of 2026-11-26 (full opacity around the open sheet, CEL-D-007; the capsule that never narrows, with the open piece flying down as the menu's subtitle, CEL-D-008) and add the CEL-D-008 plan | [evidence](../../evidence/2026-11-26-cel-tracks-docs-5.md) | None |
| CEL-TRACKS-DOCS-6 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-6.numstat.tsv) | 5 files, +184/-35 | Update the capsule sheets design to the menu as its own window the author approved on 2026-11-26 (CEL-D-009) and add the CEL-D-009 plan | [evidence](../../evidence/2026-11-26-cel-tracks-docs-6.md) | None |
| CEL-TRACKS-DOCS-7 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-7.numstat.tsv) | 5 files, +131/-9 | Update the capsule sheets design to the menu close the author approved on 2026-11-26 (CEL-D-010) and add the CEL-D-010 plan | [evidence](../../evidence/2026-11-26-cel-tracks-docs-7.md) | None |
| CEL-TRACKS-DOCS-8 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-8.numstat.tsv) | 7 files, +509/-1 | Add the notifications and tray design the author approved on 2026-11-26 and the CEL-I-010, CEL-I-011 and CEL-I-012 plans | [evidence](../../evidence/2026-11-26-cel-tracks-docs-8.md) | None |
| CEL-TRACKS-DOCS-10 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-10.numstat.tsv) | 9 files, +1232/-1 | Add the launcher design the author approved on 2026-11-26 (tabs, grid, scrolling, search, quick clear, calculator) and the CEL-I-014 to CEL-I-017 and CEL-D-012 plans | [evidence](../../evidence/2026-11-26-cel-tracks-docs-10.md) | None |
| CEL-TRACKS-DOCS-9 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-9.numstat.tsv) | 5 files, +520/-1 | Add the Island notices design the author chose on 2026-11-26 (variant A, CEL-D-011) and the CEL-D-011 plan | [evidence](../../evidence/2026-11-26-cel-tracks-docs-9.md) | None |
| CEL-TRACKS-DOCS-11 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-11.numstat.tsv) | 9 files, +1965/-1 | Add the menu drop design the author approved on 2026-11-27 (drop G1, the open piece in its slot, the travelling switch, app menus born from their icon) and the CEL-D-013 to CEL-D-016 plans | [evidence](../../evidence/2026-11-27-cel-tracks-docs-11.md) | None |
| CEL-TRACKS-DOCS-12 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-12.numstat.tsv) | 7 files, +370/-48 | Update the menu drop design and the CEL-D-013 and CEL-D-016 plans to drop D1, which the author chose over G1 after the nested check, and add the rule that opens a menu next to its piece with the CEL-D-017 plan | [evidence](../../evidence/2026-11-27-cel-tracks-docs-12.md) | None |
| CEL-TRACKS-DOCS-13 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-13.numstat.tsv) | 5 files, +653/-1 | Add the design of the corner of minimized windows the author approved on 2026-11-28 (the shell's part of Melibea M13) and the CEL-D-019 plan | [evidence](../../evidence/2026-11-28-cel-tracks-docs-13.md) | None |
| CEL-TRACKS-DOCS-14 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-14.numstat.tsv) | 9 files, +1154/-2 | Add the bar and workspaces design the author approved by preview on 2026-11-28, the CEL-I-019 and CEL-D-020 to CEL-D-022 plans, and the amendment that removes the launcher's sweep from the launcher design | [evidence](../../evidence/2026-11-29-cel-tracks-docs-14.md) | None |
| CEL-TRACKS-DOCS-15 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-15.numstat.tsv) | 5 files, +617/-1 | Add the window thumbnails design the author approved on 2026-11-29 and the CEL-D-023 plan | [evidence](../../evidence/2026-11-29-cel-tracks-docs-15.md) | None |
| CEL-TRACKS-DOCS-16 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-16.numstat.tsv) | 5 files, +660/-1 | Add the workspace unfold design the author approved by preview on 2026-11-29 and the CEL-D-027 plan | [evidence](../../evidence/2026-11-29-cel-tracks-docs-16.md) | None |
| CEL-TRACKS-DOCS-17 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-17.numstat.tsv) | 4 files, +82/-10 | Update the menu drop design for the tray's row blur by distance and the hidden-apps window's wheel order the author approved by preview on 2026-11-29 (CEL-D-028) | [evidence](../../evidence/2026-11-29-cel-tracks-docs-17.md) | None |
| CEL-TRACKS-DOCS-18 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-18.numstat.tsv) | 8 files, +3018/-1 | Add the window shelf design the author approved by preview on 2026-11-29, the CEL-D-030 and CEL-D-031 plans, a copy of the Melibea U06 plan and the prototype's contact sheet | [evidence](../../evidence/2026-11-30-cel-tracks-docs-18.md) | None |
| CEL-TRACKS-DOCS-20 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-20.numstat.tsv) | 5 files, +413/-0 | Add the keymap dot design the author approved by preview on 2026-11-30 and the CEL-D-033 plan | [evidence](../../evidence/2026-11-30-cel-tracks-docs-20.md) | None |
| CEL-TRACKS-DOCS-21 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-21.numstat.tsv) | 6 files, +501/-0 | Add the Now Bar design the author approved by preview on 2026-11-30 and the CEL-D-035 and CEL-D-036 plans | [evidence](../../evidence/2026-11-30-cel-tracks-docs-21.md) | None |
| CEL-TRACKS-DOCS-26 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-26.numstat.tsv) | 5 files, +969/-0 | Add the greeter design the author approved on 2026-12-01 (preview variant B, fixed dots) and its plan for CEL-I-020 and CEL-I-021 | [evidence](../../evidence/2026-12-01-cel-tracks-docs-26.md) | None |
| CEL-TRACKS-DOCS-25 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-25.numstat.tsv) | 5 files, +402/-0 | Add the global search design the author approved by preview on 2026-12-01 and the plan of CEL-I-028 to CEL-I-031 | [evidence](../../evidence/2026-12-01-cel-tracks-docs-25.md) | None |
| CEL-TRACKS-DOCS-22 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-22.numstat.tsv) | 4 files, +167/-0 | Add the CEL-I-032 plan for the capture menu whose preview the author chose on 2026-12-01 | [evidence](../../evidence/2026-12-01-cel-tracks-docs-22.md) | None |
| CEL-TRACKS-DOCS-24 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-24.numstat.tsv) | 5 files, +573/-0 | Add the network and Bluetooth sheets design the author approved by preview on 2026-12-01 and its plan | [evidence](../../evidence/2026-12-01-cel-tracks-docs-24.md) | None |
| CEL-TRACKS-DOCS-27 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-27.numstat.tsv) | 6 files, +154/-14 | Add amendment 1 of the network and Bluetooth sheets, which the author approved with version 2 of the preview on 2026-12-03 (a row click opens its card and never acts), and write it into the design and the plan | [evidence](../../evidence/2026-12-03-cel-tracks-docs-27.md) | None |
| CEL-TRACKS-DOCS-29 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-29.numstat.tsv) | 7 files, +480/-3 | Add the session transitions design the author approved on 2026-12-03 (preview variant A for suspend, power off, reboot, log out and the greeter, variant C for lock and unlock, synchronized wake, idle wake included) and its plan for Melibea U07 and U08 and CEL-D-040 to CEL-D-042, and amend the polkit and greeter designs for CEL-I-040's one dot per character | [evidence](../../evidence/2026-12-03-cel-tracks-docs-29.md) | None |
| CEL-TRACKS-DOCS-30 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-30.numstat.tsv) | 9 files, +3397/-1 | Add the third wave design the author approved on 2026-12-04 (preview variants A for removable storage, B for updates in the session menu, A for the unresponsive notice, and the keyring card) and its plans for STYLE-ICONS-7, CEL-I-042 to CEL-I-047 and Melibea U11 | [evidence](../../evidence/2026-12-04-cel-tracks-docs-30.md) | None |
| CEL-TRACKS-DOCS-31 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-31.numstat.tsv) | 5 files, +53/-1 | Add the keyring prompter's paths to the sensitive paths of the landing tiers and of the verification standard, beside polkit and the secret field: `CEL-I-047` landed them as an ordinary path (the author's request of 2026-12-05) | [evidence](../../evidence/2026-12-05-cel-tracks-docs-31.md) | None |
| CEL-TRACKS-DOCS-32 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-32.numstat.tsv) | 9 files, +118/-9 | Record the author's review of the shell's open items on 2026-12-05: close `CEL-D-043` and `CEL-I-033`, close the third wave's pending encrypted-disk unlock and exact column restore while Flatpak updates stay wanted, archive the greeter's non-goals as not important, archive the shell split study with the landing's later units in a new build-speed archive, and amend the greeter design's §5.5 with the profile's `numlock` and `focus-at-startup` that `CEL-I-041` added (the author's request of 2026-12-05) | [evidence](../../evidence/2026-12-05-cel-tracks-docs-32.md) | None |
| CEL-TRACKS-DOCS-33 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-33.numstat.tsv) | 9 files, +1558/-1 | Add ADR 0014 for the suite identity the author approved on 2026-12-06 (Geist, level tokens, a wallpaper tone on neutral fills only) with the identity design, its direction design and its plan; this is the plan's `IDN-1` | [evidence](../../evidence/2026-12-06-suite-identity-previews.md) | None |
| IDN-2 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/IDN-2.numstat.tsv) | 50 files, +1363/-600 | Change the style tokens to the suite identity of ADR 0014: graphite window and floating tints, the capsule and floating shadow tokens, four levels with a hairline per level, grey content hover, one secondary text tone `#bfc5ce`, no grain; make the contrast guard composite translucent surfaces; paint the Qt style components with the levels; rewrite the design contract's level sections; this is the plan's `IDN-2` (plan approved 2026-12-06; one secondary tone chosen by the author on 2026-12-06 on a board) | [evidence](../../evidence/2026-12-06-idn-2-token-base.md) | VAL-STYLE-11 |
| IDN-5 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/IDN-5.numstat.tsv) | 32 files, +2390/-120 | Extract one tone per output from the mean colour of its wallpaper and publish the tones to `$XDG_STATE_HOME/celestina/palette.toml`, owned by `celestina-settings`, with the new `wallpaper_tint` key of `appearance.toml` and `follow_look` for clients; nothing visible changes; stacked on `IDN-2`; this is the plan's `IDN-5` (plan approved 2026-12-06) | [evidence](../../evidence/2026-12-09-idn-5-wallpaper-tone.md) | None |
| IDN-3 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/IDN-3.numstat.tsv) | 36 files, +260/-77 | Replace Inter with Geist for the interface and ship Geist Mono as the mono face, as ADR 0014 decides: the style module carries both with their licence, and the shell, the lock, the greeter and the Qt applications load Geist; this is the plan's `IDN-3` (plan approved 2026-12-06; the author allowed the download and chose this ledger on 2026-12-09) | [evidence](../../evidence/2026-12-09-idn-3-geist.md) | VAL-STYLE-12 |
| CEL-TRACKS-DOCS-34 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/CEL-TRACKS-DOCS-34.numstat.tsv) | 33 files, +427/-57 | Add revision 1 of the app base plan, amendment 1 of its design and the screenshots of Cuprita's preview, which the author approved on 2026-12-10 with the revision; this is the plan's `D2` | [evidence](../../evidence/2026-12-10-cuprita-preview.md) | None |
| IDN-7 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/IDN-7.numstat.tsv) | 30 files, +670/-117 | Tint the hover fills of rows and tonal controls in the Qt applications with the published wallpaper tone, which each adapter takes from `follow_look`; pressed fills, ghost controls, accent and selection stay as they are; this is the plan's `IDN-7` (plan approved 2026-12-06; the author approved the preview, the grey pressed row, the white ghost hover and this ledger on 2026-12-10) | [evidence](../../evidence/2026-12-10-idn-7-qt-tint.md) | VAL-STYLE-13 |
| IDN-8 | `suite:` | done | [inventory](../../inventories/2026-11-25-cel-tracks-docs/IDN-8.numstat.tsv) | 9 files, +162/-19 | Fade the wallpaper tone towards grey when the wallpaper mean is nearly grey: the tone's saturation is scaled by the mean's sRGB chroma over a new `[tint]` token `chromaFull` (0.06), so a grey, black or white wallpaper gives a neutral grey tone instead of a hue taken from noise; ADR 0014 amended; the author chose this variant (c) on 2026-12-10 on a board; lands before `CEL-D-045` | [evidence](../../evidence/2026-12-10-idn-8-grey-tone.md) | None |

This plan records intent; it grants no authority.
