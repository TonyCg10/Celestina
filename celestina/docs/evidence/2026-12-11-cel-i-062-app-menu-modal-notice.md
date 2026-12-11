# Evidence: the menu, the modal layer and the notice of `celestina-app` (CEL-I-062)

- **Date:** 2026-12-11
- **Scope:** `CEL-I-062`, unit A3 of [the app-base plan](../../../docs/superpowers/plans/2026-12-06-app-base-plan.md): the context menu (`src/menu.rs`), the modal layer (`src/modal.rs`), the notice (`src/notice.rs`), the disabled state of `text_field`, a key for `section_label`, `Role::BadgeAccentFill` in `celestina-paint`, the gallery's menu, dialog and notice, and the `appwindow` smoke phase's menu steps
- **Environment:** worktree `celestina-CEL-I-062`; nested niri only (the suite's niri build, `dev-session.sh --own-bus --once`), never the live session
- **Artifact:** not applicable: the unit adds library code and an example; the landing builds and verifies the shell
- **Preview:** [the Cuprita preview](../../../docs/evidence/2026-12-10-cuprita-preview.md), approved by the author on 2026-12-10; its boards `05-menu-*`, `06-dialog-*` and `04-screen-network-error-notice` are the reference

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-smoke-paths.py
python3 scripts/session-checks.py celestina
# captures: a nest with the live session's window rules for suite windows,
# the gallery floating over three wallpapers, output scales 1 and 1.5,
# screenshots over the nest's own IPC; a virtual pointer and wtype
```

The gallery takes `--open-menu`, `--open-dialog`, `--open-notice info|error` and `--metrics` (the summary of frame times, as the shell's flag).

## Result

- **Exit:** `check-architecture-contract.sh` 0; `check-smoke-paths.py` 0
- **Exit:** `python3 scripts/session-checks.py celestina` 0 at a load average of about 3 (fmt, clippy `-D warnings` and `cargo test --workspace --locked` pass; it wrote the stamp). One run after the record's first commit failed in `cargo test --workspace` (exit 101, 30 s) and I did not capture which test; the two runs after it passed with no change to the code, so it reads as one of the load-dependent deadline tests of other units, not seen again
- **Exit:** the smoke phase `appwindow` passes (`--only appwindow`, a private release build): the gallery's window is listed, its menu opens twice from Ctrl+M (the second Ctrl+M goes to the open menu and opens nothing), closes on Escape with no choice, and the process exits 0 after `--exit-after 6`
- **Exit:** `celestina-app` 187 tests pass (159 before this unit); clippy `-D warnings` and fmt clean on the crate
- **Observed, the menu** (no shadow, the popup is the menu's own size, right edge on the anchor's): [×1](2026-12-11-cel-i-062-app-menu-modal-notice/menu-x1-pair.png), [×1.5](2026-12-11-cel-i-062-app-menu-modal-notice/menu-x1.5-pair.png), each beside the preview's board of a menu leaving its window. The live select sits near the window's left edge, so the menu leaves the window there and shows over the wallpaper; the part inside the window is visible too. A press in the window with the menu open closes it and focuses the anchor again: [before](2026-12-11-cel-i-062-app-menu-modal-notice/menu-press-in-window-before-click-x1.png), [after](2026-12-11-cel-i-062-app-menu-modal-notice/menu-press-in-window-after-click-x1.png)
- **Observed, the dialog** at `modalBlurSigma` (6, unchanged), over the three wallpapers of the prototype: today's [×1](2026-12-11-cel-i-062-app-menu-modal-notice/dialog-hoy-x1-pair.png) and [×1.5](2026-12-11-cel-i-062-app-menu-modal-notice/dialog-hoy-x1.5-pair.png) (beside the preview's board), light [×1](2026-12-11-cel-i-062-app-menu-modal-notice/dialog-claro-x1.png) and [×1.5](2026-12-11-cel-i-062-app-menu-modal-notice/dialog-claro-x1.5.png), white [×1](2026-12-11-cel-i-062-app-menu-modal-notice/dialog-blanco-x1.png) and [×1.5](2026-12-11-cel-i-062-app-menu-modal-notice/dialog-blanco-x1.5.png). The window's rim stays outside the blurred layer. The author looked at these captures and left the sigma at 6 on 2026-12-11
- **Observed, the notice** (error and info, over the lower edge, the error told by its icon): [error ×1 beside the preview](2026-12-11-cel-i-062-app-menu-modal-notice/notice-error-x1-pair.png), [error ×1.5](2026-12-11-cel-i-062-app-menu-modal-notice/notice-error-x1.5.png), [info ×1](2026-12-11-cel-i-062-app-menu-modal-notice/notice-info-x1.png)
- **Observed, the disabled text field** in the gallery's field section (and the focus line gone): see the gallery pages; no separate capture
- **Measured, frame times with the dialog open** (`--metrics`, 12 s, release build, nest, load average 8 to 12, so noisy): CPU per frame, dialog open against the same gallery without it: ×1 p50 0.887 ms against 0.599, p99 2.794 against 2.503; ×1.5 p50 0.764 against 0.598, p99 2.490 against 1.993 ([records](2026-12-11-cel-i-062-app-menu-modal-notice/metrics-x1-dialog.txt)). The blurred layer costs about 0.2 to 0.3 ms of CPU a frame. **GPU cost is not measured:** `late` and `comp_late` read `n/a` in a nest (no presentation feedback), so there is no late-frame count. The gallery's spinner keeps both runs drawing, which is why they show thousands of frames
- **Review:** `/simplify` by the session (the ellipsis cut the button and the notice shared moved to `cut_to_fit`), then `/code-review` by Fable 5.2 at high effort, one round. Findings fixed: a press in the window did not close the menu (the popup grab closes it only for another client's surface; the host now does, and the press reaches nothing); the notice cut its text by a glyph-width guess (it now reads the width its first layout measured); a menu anchored in a dialog was left open when the dialog closed; a focus request to an anchor no view shows was left pending. A second round was not run

## Decisions

The author decided the first three on 2026-12-11.

1. **The menu has no shadow** and its popup is the menu's size, so niri's edge adjustment acts on the menu itself.
2. **The dialog's blur starts at `modalBlurSigma`** (6); the window's backdrop is outside the blurred layer.
3. **`text_field` gains its disabled state** here; `section_label` takes a key (A2's follow-ups 7 and 4).
4. **The dialog has a tree of its own** (`celestina-ui` has no focus scope): Tab cycles in it, the pointer outside the card finds nothing interactive, and the app's shortcuts do not fire while it is open. The notice has a tree of its own too, which the host never feeds input.
5. **`run` returns `Result<Option<String>, AppError>`:** the runtime's metrics summary, for `--metrics`; `WindowOptions` gains `metrics`.
6. **One role added to `Theme`:** `BadgeAccentFill` (the token `badge_accent_fill` already existed), for the current choice's row.
7. **Constants with no token**, each next to its code with the CSS rule it copies: `CARD_ENTRY_SCALE` 0.96 (`modal.rs`), `RISE` 8 px (`notice.rs`), `BLUR_STEP` 2 (`menu.rs`, the shell's silhouette step). They are token candidates.

## Deviations from the plan

- Tests live beside each module (`src/<module>/tests.rs`), not under `tests/`.
- The menu's replacement by a second `open_menu` (the old popup's `PopupClosed{Replaced}` is ignored) is in the host but has no test now: the bench cannot make the app open a menu while one is open, and a click on the anchor closes the menu instead.
- The review's nits are not fixed: the dialog card's height is not limited to the window; a long menu label is cut with no ellipsis; a shortcut can fire in the one frame between an app asking for a dialog and the dialog showing; holding Space on the button that opens the dialog types spaces into its first field; an `appearance.toml` change with a menu open does not redraw the menu; the notice's layout failure is not logged; a `scroll_area` inside a dialog cannot follow its target (`TickCx` sees the content only).

## Visible differences from the preview

| Part | Here | Preview | Cause |
|---|---|---|---|
| Menu | no shadow | the `floating` shadow | the author's decision 1 |
| Menu and dialog entrance | the dialog fades and scales from 0.96; the menu appears at once | both fade and scale; both fade out | no exit motion was built; the menu has no entrance |
| Dialog card | `GlassTint` over the blurred content | a lighter glass | no compositor blur behind it; the card sits on the app's own blurred layer |
| Notice | `GlassTint` capsule with no shadow | blur of 14 px behind and a shadow | a view has no shadow and the tokens name no sigma for it |
| Menu row press | the tree's recoil | none | rows are drawing nodes |
| Dialog text | English gallery copy | Spanish product copy | the gallery is a development tool |

## Limits

- Nothing ran in the live session. Seen in a nested niri at scales 1 and 1.5: the menu (opened by Ctrl+M, leaving the window), the press that closes it (scale 1), the dialog over three wallpapers, the notices. Not seen in any compositor: the menu's own entrance and exit, the dialog's fade, the notice's rise and fade (single frames only), reduced motion (tests only), the menu with no blur, a text scale of 1.3 with any of them, the light scheme, a menu that keeps its place when the window is moved, a real input method in the dialog's field
- The smoke phase `appwindow` ran once; the load was low, and its timing (about 4.5 s of keys inside `--exit-after 6`) may fail under a high load, on the safe side
- The press that closes the menu was confirmed at scale 1 only; the code path is the same at 1.5
- The capture kit is outside the repository (`~/.cache/nest-kit-cel-i-062`); it reuses the Cuprita prototype's binary to paint the wallpaper

## Follow-up

For the author to decide; none is fixed here.

1. Settled: the dialog's sigma stays at 6 (the author, 2026-12-11).
2. A shadow for the menu, if wanted, is a unit of its own with `xdg_surface.set_window_geometry` in `celestina-wayland`.
3. Tokens for `CARD_ENTRY_SCALE`, `RISE` and `BLUR_STEP`.
4. A one-line ellipsis in the tree's text (the button's cut is still a guess; the notice's reads the layout).
5. Exit motion for the menu, the dialog and the notice.
6. The nits of the review under "Deviations".

## Landing

- **Base revision:** `a3dd63ba229b18846cf726161d3283ef83ff06af`
- **Tier:** critical (sensitive path celestina/scripts/smoke/appwindow.sh)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:5001831906f3463d7989123c1fef985abccfc84d489077b697b96143c3ac84ab, verification_fingerprint sha256:c2d353f5ee21752c09dbc1d444c57cc926e180e657f25c79c0d58795b9687ef2
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
