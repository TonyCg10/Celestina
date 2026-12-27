# Evidence: CEL-D-047, sheet headers, no overflow menu, Wi-Fi motion, notification stack

- **Date:** 2026-12-27
- **Scope:** `CEL-D-047`, the approved plan below; preview approved by the
  author on 2026-12-27, kept outside the repository.
- **Environment:** `celestina/rust-toolchain.toml`, cargo with 3 jobs.
- **Artifact:** debug test builds from the session worktree; no production
  artifact.
- **Models:** session Sonnet 5.6, medium.

## Plan

- **Repo:** shell (`celestina/`), unit `CEL-D-047` in the suite plan `cel-tracks-docs` (planned as CEL-D-046, taken by the minimize dock).
- **Approved design and plan (author, 2026-12-27):** https://claude.ai/artifact/1axJtt9ynKm9udu1yJe4wf. Sheets: variant **B**. Wi-Fi motion: **A**. Stack: **A**. Open it before coding.
- **Delivery:** one branch, one landing. No smoke, no nest.

Per chunk: `cargo check -p celestina` and filtered `cargo test`; one commit. `celestina` crates live in workspace `celestina/Cargo.toml`. Paths below are under `celestina/src/`.

### Chunk 1: remove the overflow menu (`"Más"`)

- Remove the button: Island page (`island/view.rs:375`), page sheets (`island/view.rs:439`), Media sheet (`island/page_sheets.rs:193`).
- Delete the menu: `island/menu.rs`, `MenuChoice`/`MenuState`/`menu_state`/`menu_chose` in `app.rs` (≈703, 3355-3372, 3716-3735), `more_key`/`sheet_more_key` routing (`island/page_sheets.rs:556`, `sheet/body.rs:163`, `island/sheets.rs:1483`), `copy::{MORE,MENU_REOPEN_PAGE,MENU_QUIT}` and the held-DND menu copy, the menu width in `widths.rs:10`. Keep `open_menu` if another popup uses it; remove `Island::reopen` if unused.
- `session_menu/mod.rs:1116` uses `menu::view` as a test fixture: replace.
- Quit stays only as the `celestina quit` verb (`command.rs`). No replacement button. `"Cerrar"` on the Island page stays.
- Exit: `rg 'copy::MORE|MenuChoice' celestina/src` empty; tests pass.

### Chunk 2: one header per sheet, controls as round buttons

Rule: the header shows the piece's **name**, never a value; its master switches are round buttons at its right.

- `PageView` gains `fn header(&self, cx: &PageCx<'_>) -> Option<View>` (default `None`); drawn as `trailing` of `sheet/subtitle.rs::subtitle` and beside the title on the Island page.
- `subtitle()` takes the name as its text; `Face.text` no longer replaces it (`sheet/subtitle.rs:47-50`). Where a value disappears from a header, make sure the body shows it (volume, brightness, sysmon, clock, weather already do).
- Round button: 28 px circle, `ControlFill` off, accent fill with dark ink on, glyph 16 px (moving `ToggleGlyph` where one exists), focusable, with an accessible name. One shared function.
- Notifications (`island/pages/notifications.rs`): header = DND round button (`"No molestar"`) and the `"Borrar todo"` capsule; delete `dnd_switch` row (`:264`) and the clear bar (`:298`). Disabled state (no notification server): dimmed, out of focus order, as today.
- Network (`island/pages/network.rs`): title `"Red"`; header = Wi-Fi and airplane buttons; delete rows `wifi_line` (`:213`) and `airplane_line` (`:241`).
- Bluetooth (`island/pages/bluetooth.rs`): header = adapter power and airplane buttons; delete the `power_line` row (`:149`).
- A removed row's status, blocked and error texts (`apply_status`, `NET_WIFI_BLOCKED`, `NET_AIRPLANE_WIFI`) show as one note line under the header. Pending and disallowed actions disable the button.
- Keys `wifi_key()`, `airplane_key()`, the BT power key and `switch_key()` move to the buttons, so `action_for` stays.
- Exit: per page, a test that the header holds the buttons, the old rows are gone, and a click yields the same `Action`.

### Chunk 3: Wi-Fi dot and connecting motion

- Dot: `celestina/crates/celestina-app-kit/src/glyph.rs:21` `M12 20h.01` is under femtovg's 0.01 px tolerance at size×scale < 24. Use `M11.75 20h.5`. Test: the segment survives size 16 at scale 1.
- While `Glance::Connecting` (`pieces/network.rs:31-115`): dot and three arcs light from the inside out, 1.2 s loop, opacity 0.25 → 1; on connect all stay lit. Accent ink, as today.
- Same 1.2 s opacity pulse on the whole glyph for Bluetooth connecting or searching and VPN connecting; the `"Buscando…"` word pulses with it.
- Frames are requested only while one of these states shows. Reduced motion: static accent glyph.
- Exit: unit tests for phase → opacity, for "no frames once connected" and for reduced motion.

### Chunk 4: notification stack

Today: `notifications/banners.rs` (`MAX_BANNERS = 3`, `SURFACE_H = 440`), `notifications/island_notice.rs` (`MAX_SHEETS = 2`, `SHEET_H = 24`). Sheets are painted whole under a translucent Island (`banners.rs:1149-1162`), so their outlines show across the front card.

- **At rest:** front card plus up to **3** edges behind, each 12 px lower and narrower, only the part **outside** the front card's rounded rect painted (and in its blur region), with a shadow per card and blur and fade growing with depth (≈0.9 px and −0.11 opacity per step).
- **Hovered:** a list of every notification that fits the output's height (surface height from the output, as `sheet/geometry.rs::max_height`), 8 px apart, then an `"N más"` pill when some do not fit. No fixed cap of three. Input region = painted cards.
- Check what caps the toast list upstream of `shown()` and lift it if it hides notifications from the list.
- **Crossfade:** the outgoing face ends before the incoming starts (today `FACE_OUT_MS = 160` > `FACE_DELAY_MS = 120`, texts overlap), on advance and on dismiss.
- Keep `ext-background-effect` rects inside the painted outline (LIQ-7, `sheet/silhouette.rs`).
- Exit: tests for the count that fits at 1080 and 1440, the `"N más"` count, sheets not covering the front card, and no instant with two faces visible.

### Chunk 5: header icons, clipboard, system, dividers (added and approved 2026-12-27)

- **Every header action is a round icon button**, no text: notifications `"Borrar todo"` becomes a trash button (replaces chunk 2's capsule).
- **Clipboard** (`island/pages/clipboard.rs`): header = pause/resume and clear buttons; the text toolbar (`:412`) goes. Clear confirmation in the header: question, cancel, destructive check. The list scrolls (`celestina_ui::scrolling`) through all published rows (`MAX_PUBLISHED_ROWS = 50`); `rows_fitting`/`more_note` go.
- **Clipboard bar icon** (`pieces/clipboard.rs:59`, now `clipboard-paste`): variant **A**, a plain Lucide `clipboard` (new SVG `celestina-style/icons/clipboard.svg`), also in the sheet header.
- **Copy motion** on the bar icon when a new entry arrives, not while paused: variant **A** (icon scales to 1.22, becomes a check, returns; 0.9 s). Frames only while it runs; reduced motion: none.
- **System** (`island/pages/sysmon.rs`): `open_row` becomes a header button (`SYSMON_OPEN_MONITOR` as its accessible name).
- **Dividers:** a 1 px `Role::Divider` line with `spacing.xs` margins between groups in every sheet with more than one (audio `osd/popup.rs::card`, network, Bluetooth), shared with `session_menu/view.rs:606` and `screenshot/view.rs`. Heights (`body_size`) count it.
- Model: Sonnet 5.6, medium.

### Close

`cargo fmt`, `python3 scripts/session-checks.py celestina`, `/simplify`, evidence, one review (two rounds at most), `VALIDATION.md` rows for: no `"Más"`, three headers, dot on a scale-1 output, connecting motion, stack with five `notify-send`. Landing needs the author's word; give the command.

### Models (estimate)

| Chunk | Model | Effort | Why |
|---|---|---|---|
| 1 | Sonnet 5.6 | medium | deletion with a clear exit |
| 2 | Sonnet 5.6 | medium | known pattern, three pages |
| 3 | Sonnet 5.6 | medium | contained |
| 4 | Sonnet 5.6 | high | painting, blur regions, surface size |
| R | Opus 5.6 | high | different from the implementer |

## Procedure

Per chunk `cargo check` and filtered `cargo test`; then
`python3 scripts/session-checks.py celestina` and
`bash scripts/check-architecture-contract.sh`, then the final review. No smoke,
nest or capture: the author did not ask for one.

## Result

- Chunks 1 to 5 implemented; commits `7f963019` to `6cbf938f`; `6cc1f433` merges `main`.
- `session-checks.py`: 2 runs. Run 1 failed in clippy (a doc comment left
  orphaned by chunk 5); the architecture guard also found `popup_input.rs`
  unclaimed by the smoke path map. Run 2 passed (3950 shell tests, 1 ignored).
  Run 3 ran after the review fixes and the merge of `main`, and passed.
- Architecture contract: OK.

Differences from the plan or the mock:

- The unit lands as `suite:`: the clipboard icon lives in `celestina-style`.
- The output and brightness sliders gained a percentage; the plan assumed the
  sheet already showed one and the mock has none.
- `celestina-shell`'s `MAX_VISIBLE` went from 5 to 50: the server's cap kept
  notices out of the new list.
- Each clipboard row has a cross, as the mock draws it; the plan omits it.
- A long clipboard sheet scrolls as a whole window, so its header scrolls away;
  the mock keeps it in place.

## Review

One round, Opus, `/code-review` high, by reading the code. Three defects, all
fixed in `6cbf938f` and covered by tests, except the paint order's effect on
screen:

- The clipboard's Island page, which does not scroll, built every row; rows
  past its bottom could not be seen but took focus. Only the sheet draws them
  all now; the page keeps its `"N más"` line.
- Closing a notice in the hovered list erased the card that took its place
  while it faded.
- The network and Bluetooth list trimming did not count the dividers.

No second round: the fixes are small and were reread by the session.

## Limits

Nothing was seen on screen.

## Landing

- **Base revision:** `2c121d648a697a522982562b7d1a0314a8b4f084`
- **Tier:** critical (sensitive path celestina/scripts/smoke/clipboard.sh)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; artifact digest or set does not match the recorded build; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check barita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check malaquita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check pirita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check turmalina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check berilo --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, no smoke, crates celestina: --workspace, 263 s, manifest source_fingerprint sha256:c478f2ef17d4ac4845753c9d496c1360433b568f7e1b767a50395c79dc6cbe3b, verification_fingerprint sha256:d03e32c45559ce42911e6b98c2818a982d5ed195c99ea57cc62ee31baea756c8; celestina-style build: build-production.sh exit 0, verify-production.sh exit 0, 0 s, manifest source_fingerprint sha256:165b3fd660fec5b53145f57d835655d750964b8b4ab87ac05ce1a72667d77a68, verification_fingerprint sha256:181c5ffdda3cadd6e855747e5e917c98e29d2ebdaa93c8e3780197433e35ffdb; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, crates celestina-rs: -p celestina-shell, 19 s, manifest source_fingerprint sha256:43af29298bb37b0596487024593e7dd494faf729497f2d1a8512561b6d693d16, verification_fingerprint sha256:35c5020a18075d4bafe925d21ceaf32cd9aacb2c49b9c1d8a0e1ffd313c77d79; siderita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 26 s, manifest source_fingerprint sha256:5b2fb8aedca399604ffb4ae4d3fd0f64fa2a4d4323b65b81604ed9d467544334, verification_fingerprint sha256:891c7b0b679463658cf28c7d9e2da5c03bbdd4ec8c4ac4cc7ae33edd85e0ede6; magnetita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 46 s, manifest source_fingerprint sha256:dc290951db754f3f0ff73bb97f2eb664c73ba78e52afa22720d0bf2e7d0ea357, verification_fingerprint sha256:a845d8c66f4a9c6c8ecfdf3a6cff1c5f178216fcb98289b8b0117356f6bcba88; grafita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 15 s, manifest source_fingerprint sha256:7059768ef846634ca758d90a6c4156c8c62ffc199897d39ab47dbb113e5526a3, verification_fingerprint sha256:11a0e7d5a2e8b5f7e3161de92366cefcea58c5e8cdee83173ab3f8a33ccd4097; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 39 s, manifest source_fingerprint sha256:3951edfa6013b2990fd9d3e20264bca0a50fe77397a5d58d0b04bb2b336b1dc4, verification_fingerprint sha256:10fd38439383164574892c6f20f57e8115c19b3caf23a75a0077eebbaf3389fd; hematita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 16 s, manifest source_fingerprint sha256:21f644237c62accdff34f691df43a9bbded896fad5bbcc39fa1d07d4ed0e0a8c, verification_fingerprint sha256:985b5bed0f3a7c101004b4c78d41159d2ea716986db0ef96701e1bfcb4e6a212; barita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 23 s, manifest source_fingerprint sha256:df935260b84c2dd7f9b1457cf668216bcea6bc4f336bacea3463c2d015d7d3ea, verification_fingerprint sha256:88f2b3977d16446dbe1ffbf82941100f1575eea415fc57adf33500f3c9076c46; malaquita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 19 s, manifest source_fingerprint sha256:923067c1eae4b0468db16a8ae0393944243aadf2539218730fa884516d4ec868, verification_fingerprint sha256:f2eb12300bc59ffc61685e88fe6e074ef065e7a65940663e7bbd7ce7380dfc0c; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 20 s, manifest source_fingerprint sha256:4a65c7b666ad3fd9fce0b02ef65b3d1301c2b8b4f228c9be6980abc4b1ca31cb, verification_fingerprint sha256:faac146aa9b88cefdc2734d0aa5da0d04e04ba91126cab8c77f391b0a72ce9ec; calcita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 16 s, manifest source_fingerprint sha256:a966ad8c7b714d3c61c79b3ebfabab7d23ec275b4ca0a33018f6a529696c7e0d, verification_fingerprint sha256:13aef3308238e00c84e048ed135d00030b47ecec991d79127382c0c3d91f313d; pirita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 17 s, manifest source_fingerprint sha256:31c5deecd2be5efef5d7842f0fe116422dfe6adf9de81112910a5a18c73b6b14, verification_fingerprint sha256:cdbdc9db944a0452977fd0d7e1ba88bdf757351e8aa585f2d5af1770027733a5; turmalina build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 14 s, manifest source_fingerprint sha256:d33b9924b7df6c861db159104b2ef9a8f61b00357fb4451b810b01ac04ec1447, verification_fingerprint sha256:58420bc59af3b085110385f786aa3f2e0916b2e8db73ecf86e99fe427384056d; berilo build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 50 s, manifest source_fingerprint sha256:54f196935bd434f5bc56c349c99fce5a11e36398dcf16d9be4d665d4c7f6d6cd, verification_fingerprint sha256:a528bc32605504873bfe4941665f4bdabbe094d0a48100b890311f230d81d717; selenita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 14 s, manifest source_fingerprint sha256:eacee778f3c4aa1fd2c022b90f4f9cb3489b72fd242bcd774767b483bd1cb47b, verification_fingerprint sha256:fd32a15f844ead23174ec646a715863ccc3d2dd72647272070854897afbf4fab
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; barita: deploy-production.sh, status-production.sh; malaquita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; pirita: deploy-production.sh, status-production.sh; turmalina: deploy-production.sh, status-production.sh; berilo: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
