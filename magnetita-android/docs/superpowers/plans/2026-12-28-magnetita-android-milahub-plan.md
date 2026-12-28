# AND-6-C: MilaHub's look, implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans (or subagent-driven-development).

**Goal:** the app looks like the approved preview.
**Spec:** `docs/superpowers/specs/2026-12-28-magnetita-android-milahub-design.md` (all values live there).
**Stack:** Kotlin, Compose, haze 1.6.10 (already a dependency).

## Delivery and model table

One delivery, one landing: unit `AND-6-C`, project `magnetita-android`, ledger `magnetita-android/docs/plans/active/2026-09-13-app-design.md`, branch `unit/magnetita-android/AND-6-C`.

| Chunk | Content | Model | Effort | Why |
|---|---|---|---|---|
| C1 | Tokens, glow, shared components, tab bar | Sonnet 5.5 | medium | values are fixed |
| C2 | Principal, Scripts, Ajustes | Sonnet 5.5 | medium | layout from the preview |
| C3 | Glass notice and sheet backdrop | Sonnet 5.5 | medium | copies MilaHub's two files |
| C.R | Final review | Opus 5.5 | medium | differs from the implementer |

Heuristic estimate.

## Global constraints

- Paths are under `magnetita-android/app/src/main/java/org/celestina/magnetita/`.
- Spanish copy only in `res/values/strings.xml`. Every new source file starts with a header comment.
- Touch targets 48 dp and spoken names stay.
- Per chunk: `./gradlew testDebugUnitTest` for the touched tests, one commit. No emulator, no smoke.

## Review focus

1. Long PC or song name: one line, ellipsis, no pushed buttons.
2. Large system font: hero figure and tab labels stay readable, pills grow.
3. Content shorter than the screen: header still collapses cleanly, last card clears the tab bar.
4. Android 12 blur unavailable or a sheet closed mid-animation: page returns sharp and full size.
5. A second notice while one shows: it replaces the first.

## C1: tokens and shared parts

Modify `ui/theme/{Color,Theme,Type}.kt`, `ui/components/{OneUi,BottomTabs}.kt`; test `app/src/test/java/org/celestina/magnetita/ThemeTest.kt`.

- [ ] Test `theme_follows_milahub`: hero surface `0xFF07080A`, item `0xFF10141A`, pill `0xFF232323`, accent `0xFF4D9FFF`.
- [ ] `Canvas`: glow of the spec. `Header`: action slot `action: (@Composable () -> Unit)? = null`.
- [ ] Add `SectionTitle(title: String, subtitle: String? = null)`, `HeroCard(content)`, `ItemCard(content)`, `PillButton(label: String, @DrawableRes icon: Int, enabled: Boolean, onClick: () -> Unit)`.
- [ ] `BottomTabs`: glass row of the spec. Commit.

## C2: screens

Modify `ui/screens/{HomeScreen,ScriptsScreen,SettingsScreen}.kt`, `MainActivity.kt` (header per tab, collapse from each tab's scroll), `res/values/strings.xml`; test `app/src/test/java/org/celestina/magnetita/ui/home/HomeStateTest.kt`.

- [ ] Test `status_figure_names_each_state`: each `PcStatus` maps to one of the four figure strings.
- [ ] Screens as in the spec. Remove the parts left unused (`ActionTile`, `PageTitle`). Commit.

## C3: glass

Create `ui/components/{Notice,SheetBackdrop}.kt`; modify `ui/components/Sheet.kt`, `MainActivity.kt`. Model them on MilaHub's `OneUISnackbar.kt` and `SheetBackdrop.kt`.

- [ ] `toast(text)` in `MainActivity` shows the glass notice. Toasts from the share and clipboard activities and the service stay: they appear over other apps.
- [ ] An open sheet blurs and shrinks the page and shrinks the tab bar. Commit.

## Close

`DESIGN.md` rewritten to the spec, version 1.2.0, `python3 scripts/session-checks.py magnetita-android`, `/simplify`, evidence, ledger row with validation `VAL-AND-6` (look on the phone, each tab, a sheet, a notice), final review, `./gradlew :app:assembleRelease`. The author runs the landing and installs.
