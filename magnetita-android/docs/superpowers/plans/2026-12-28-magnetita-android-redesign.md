# Magnetita Android Redesign Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task.

**Goal:** the approved four-tab Magnetita app (unit `AND-6-B`), one delivery, one landing.

**Architecture:** Compose UI only. A pure `HomeState` decides what the home shows; screens render it; `MainActivity` gathers and wires. No change to `magnetita-mobile`, the wire or the link rules.

**Tech Stack:** Kotlin, Jetpack Compose, haze, JUnit.

**Spec:** `magnetita-android/docs/superpowers/specs/2026-12-28-magnetita-android-redesign-design.md`. Visual reference: <https://claude.ai/artifact/63DtgWiMGSydNQEkw9oDPE> (local copy `/home/toni/CODIGO/docs/planes/2026-12-28-magnetita-android-preview-artefactos/`; read a screen's `*.dc.html` for sizes and spacing, px = dp, font px / 1.15 = sp).

## Global Constraints

- Worktree `/home/toni/CODIGO/CELESTINA.worktrees/magnetita-android-AND-6-B`, branch `unit/magnetita-android/AND-6-B`. One commit per task, prefix `magnetita-android:`.
- `magnetita-android/AGENTS.md`: a protocol rule in Kotlin is a defect; no new third-party SDK.
- Product copy Spanish in `res/values/strings.xml`; identifiers and comments English. Every new source file starts with a header comment.
- Colours, radii and glow: the spec's "Look" section, exact. Screens paint no colour of their own outside `ui/theme`.
- Touch targets at least 48 dp; every icon-only control has a `contentDescription`.
- Per task: `cd magnetita-android && ./gradlew testDebugUnitTest --tests '<class>'` (or `compileDebugKotlin`). `CARGO_BUILD_JOBS` at most 3. No smoke, no nest, no install on the phone.
- Once, after all tasks: `/simplify`, then `python3 scripts/session-checks.py magnetita-android` from the worktree root.

## Review Focus

1. File picker cancelled, or a document with unknown size: no send, no crash; unknown size shows the failure toast.
2. Clipboard empty or not text: toast `No hay texto copiado`, nothing sent.
3. Link drops while on Principal or Scripts: tiles and run buttons disable; no stale "Conectado".
4. Long desktop or script names at font scale 1.3: wrap or ellipsize, the control on the right keeps its size.
5. Pairing confirm restyle: the 500 ms arm delay, focus re-arm and `setHideOverlayWindows` stay.

## Files

| Path (under `magnetita-android/app/src/main/java/org/celestina/magnetita/`) | Role |
|---|---|
| `ui/theme/{Color,Theme,Type}.kt` | dark-only tokens |
| `ui/components/{OneUi,BottomTabs}.kt` | glow canvas, headers, group, row, chip, buttons, pill |
| `ui/home/HomeState.kt` (new) | pure home decisions |
| `ui/screens/HomeScreen.kt` (new, replaces `DeviceScreen.kt`) | Principal and unpaired |
| `ui/screens/{ControlScreen,ScriptsScreen,SettingsScreen,TechScreen}.kt` | trackpad, scripts, settings, technical data |
| `share/FileOffer.kt` (new) | `Uri` to `Outbound.File` |
| `MainActivity.kt`, `link/LinkService.kt` | wiring |

## Tasks and models

Models are a heuristic estimate.

| Task | Delivers | Model | Effort | Why |
|---|---|---|---|---|
| 1 | theme, icons, components, pill | Sonnet 5.6 | medium | visual base every screen uses |
| 2 | Principal and send actions | Sonnet 5.6 | medium | state logic with tests |
| 3 | Trackpad and Scripts | Sonnet 5.6 | medium | gesture code must survive the move |
| 4 | Ajustes and technical data | Sonnet 5.6 | medium | permission flows |
| 5 | pairing, scan, documents | Sonnet 5.6 | medium | consent screen |
| R | final review | Opus 5.6 | high | not the implementer |

The delivery session: Sonnet 5.6, medium.

---

### Task 1: Look and shell

**Files:** `ui/theme/*`, `ui/components/*`, `res/drawable/ic_*.xml`, `res/values/themes.xml`, `app/build.gradle.kts`, `gradle/libs.versions.toml`, `test/.../ThemeTest.kt`

**Produces:**
- `MagnetitaTheme(content: @Composable () -> Unit)`: dark only; light colours removed.
- Colors: `CardDark = 0xFF0F141C` (`surface`), `InnerDark = 0xFF1A2230` (`surfaceVariant`, `outlineVariant`).
- `Canvas(content)`: black plus radial glow, centre top-left, accent alpha 0.25, radius 420 dp. Applied once, around the whole app; no header or screen paints a background.
- `Header(progress: Float, title: String, subtitle: String?)`: transparent; large title centred, weight 500, 32 sp; collapsed title 20 sp bold with accent subtitle; a fade from black behind it only as `progress` reaches 0.
- `PageTitle(title: String, subtitle: String?)`: left-aligned 32 sp title for the other tabs.
- `IconRow(icon: Int, title: String, detail: String?, onClick: (() -> Unit)?, last: Boolean, trailing)`; `RoundButton(icon: Int, label: String, primary: Boolean, enabled: Boolean, onClick)`; `ActionTile(icon: Int, label: String, enabled: Boolean, onClick)`.
- `enum class Destination { Home, Trackpad, Scripts, Settings }`; `BottomTabs(selected: Destination, onSelect: (Destination) -> Unit, haze: HazeState)`: icon and label. `GlassVeil` removed.

- [ ] **Step 1:** update `ThemeTest`: canvas `0xFF000000`, accent `0xFF4D9FFF`, `CardDark == 0xFF0F141C`, `InnerDark == 0xFF1A2230`. Run; expect compile failure.
- [ ] **Step 2:** convert to vector drawables from `celestina-style/icons` (stroke white 2.5, tinted at use; circles, rects and lines become paths): monitor, mouse, terminal, settings, share-2, clipboard-paste, music, media-play-fill, media-pause-fill, media-skip-back-fill, media-skip-forward-fill, check, chevron-right, chevron-left, bell, phone, folder, info, unlink, wifi, qr-code, camera, keyboard, circle-alert.
- [ ] **Step 3:** theme and components; `themes.xml` keeps black; `enableEdgeToEdge(SystemBarStyle.dark(...))`. Remove `material-icons-extended`.
- [ ] **Step 4:** `./gradlew testDebugUnitTest --tests org.celestina.magnetita.ThemeTest` passes (old screens adapted only as far as compiling needs).
- [ ] **Step 5:** commit.

### Task 2: Principal

**Files:** create `ui/home/HomeState.kt`, `ui/screens/HomeScreen.kt`, `share/FileOffer.kt`, `test/.../ui/home/HomeStateTest.kt`; modify `ShareActivity.kt`, `MainActivity.kt`, `strings.xml`; delete `DeviceScreen.kt` (its permission rows come back in Task 4's `SettingsScreen`).

**Produces:**
```kotlin
enum class Permission { Notifications, Phone, ScreenControl, Files }
enum class PcStatus { Searching, Connecting, Waiting, Connected }
sealed interface HomeState {
    data object Unpaired : HomeState
    data class Paired(val pc: String, val status: PcStatus, val missing: Permission?) : HomeState {
        val canSend: Boolean  // status == Connected
    }
}
fun homeState(link: LinkState, pinnedName: String?, granted: Set<Permission>): HomeState
fun describeFile(resolver: ContentResolver, uri: Uri): Outbound.File?  // moved from ShareActivity
```

- [ ] **Step 1:** tests: `noPinIsUnpaired`; `connectedCanSend` (name from `Connected.desktopName`); `searchingKeepsThePinnedNameAndCannotSend`; `firstMissingPermissionFollowsDeclarationOrder` (granted `{Phone}` gives `Notifications`); `allGrantedHasNoWarning`. Run; fail.
- [ ] **Step 2:** `homeState`. Run; pass.
- [ ] **Step 3:** `HomeScreen` as the preview (`Main`, `Collapsed`, `Unpaired`, `Searching`, `Ringing`). `"Enviar archivo"`: `OpenMultipleDocuments` for `*/*`, each uri through `describeFile` and `LinkService.send`, toast `files_offered`; a null description toasts `file_unreadable` (`"No se pudo leer el archivo"`). `"Enviar portapapeles"`: read the clip in the activity, `LinkService.sendClipboard`, toasts `clipboard_sent` or `clipboard_empty`. Player: buttons 2 (play/pause) and 3 (next), as today's codes.
- [ ] **Step 4:** strings: `tab_home`=`"Principal"`, `tab_trackpad`=`Trackpad`, `tab_scripts`=`Scripts`, `title_home`=`"Celestina"`, `action_send_file`=`"Enviar archivo"`, `action_send_clipboard`=`"Enviar portapapeles"`, `state_searching_pc`=`"Buscando el PC…"`, `state_connected_battery`=`"Conectado · batería del móvil %1$d %%"`, `hint_same_network_title`=`"¿No aparece?"`, `hint_same_network`=`"El PC y el móvil deben estar en la misma red"`, `ringing_title`=`"El PC está buscando este móvil"`, `permission_missing`=`"Falta un permiso"`, `unpaired_title`=`"Conecta tu PC"`, `unpaired_hint`=`"Abre Magnetita en el PC y escanea el código que muestra"`, `action_scan`=`"Escanear código"`. The app's launcher name stays `Magnetita`.
- [ ] **Step 5:** tests pass, commit.

### Task 3: Trackpad and Scripts

**Files:** `ControlScreen.kt` (trackpad only), create `ScriptsScreen.kt`, `LinkService.kt`, `strings.xml`.

**Produces:** `LinkService.commandResult: StateFlow<Pair<Int, Boolean>?>` replacing `commandNote`; `ScriptsScreen(commands: List<Pair<Int, String>>, result: Pair<Int, Boolean>?, pc: String, connected: Boolean, run: (Int) -> Unit)`.

- [ ] **Step 1:** pad fills the height between title and field; keep the existing gesture loop verbatim; add the two click buttons (`remote.button(0|1, true/false)`), descriptions `Clic izquierdo`, `Clic derecho`; hint `Dos dedos desplazan`; field hint `Escribir en el PC`.
- [ ] **Step 2:** `ScriptsScreen`: subtitle `"Se ejecutan en %1$s"`; row detail `"Hecho"` or `"La orden falló"` under the id that answered; empty state `"Todavía no hay scripts"` / `"Añádelos en los ajustes de Magnetita en el PC y aparecerán aquí"`; run disabled when not connected.
- [ ] **Step 3:** `./gradlew testDebugUnitTest --tests '*TrackpadMathTest'` and `compileDebugKotlin` pass; commit.

### Task 4: Ajustes and technical data

**Files:** `SettingsScreen.kt`, create `TechScreen.kt`, `MainActivity.kt`, `strings.xml`.

**Consumes:** `Permission`. **Produces:** `SettingsScreen(granted: Set<Permission>, wholePhone: Boolean, pc: String?, mediaNotifications, onMediaNotifications, onGrant: (Permission) -> Unit, onFolder: () -> Unit, onTech: () -> Unit)`; `TechScreen(address: String?, pc: PinnedDesktop?, identity: Identity?, coreFailed: Boolean, onForget: (String) -> Unit, onBack: () -> Unit)`.

- [ ] **Step 1:** rows as the preview (`Settings`, `Tech`). Granted shows `Activo`; missing shows `Permitir`, launching the same intents as today. Files row opens a sheet with `Todo el almacenamiento` and `Una carpeta`; its detail names what is shared.
- [ ] **Step 2:** `Tech`: without a session the address reads `"Sin conexión"`; `"Olvidar este PC"` asks in a sheet (`"¿Olvidar este PC?"`, `"Olvidar"`, `"Cancelar"`); `coreFailed` shows `error_core`. System back returns to `"Ajustes"`.
- [ ] **Step 3:** delete strings no longer referenced; `./gradlew lintDebug` reports no unused resource of this app's strings; commit.

### Task 5: Pairing, scan, documents

**Files:** `PairConfirmScreen.kt`, `ScanScreen.kt`, `magnetita-android/{DESIGN,STATUS,ROADMAP,VALIDATION,README}.md`, plan ledger, `app/build.gradle.kts` only if the landing does not bump the version itself.

- [ ] **Step 1:** confirm as a bottom sheet (preview `Confirm`), title `"¿Emparejar con este PC?"`, same hint, offer data and timing rules; scan restyled, same behaviour. `./gradlew testDebugUnitTest --tests '*PairingConsentTest'` passes.
- [ ] **Step 2:** `DESIGN.md`: dark only; four destinations with labels; card tokens; app-wide glow; icons from `celestina-style`. Ledger row `AND-6-B`: intended change to this redesign, in progress. `VALIDATION.md`: new row `VAL-AND-5` (install the release APK; check each tab, send a file, send the clipboard, pause the PC's player, run a script, grant and revoke one permission, re-pair).
- [ ] **Step 3:** commit. Then the delivery steps of `docs/standards/verification.md`: `/simplify`, session checks, evidence `magnetita-android/docs/evidence/2026-12-28-and-6-b.md` (say: no smoke, nothing seen on a screen), final review, landing command for the author. Kind: `milestone`.

## Landing

One: `AND-6-B`. Installing on the phone only on the author's request (`adb install -r`).
