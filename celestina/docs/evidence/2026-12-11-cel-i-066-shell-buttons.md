# Evidence: CEL-I-066, the shell's capsule and icon buttons

- **Date:** 2026-12-11
- **Scope:** unit SC4 of `docs/superpowers/plans/2026-12-11-shell-controls-plan.md`: `celestina/src/island/{view,mod}.rs`, `island/pages/{steps,clipboard,notifications,place,clock,rows,network,bluetooth}.rs`, `notifications/banners.rs`, `polkit/{view,state}.rs`, `storage/view.rs`
- **Environment:** toolchain pinned by `celestina/rust-toolchain.toml`, `cargo -j 3 --locked`, session worktree `unit/celestina/CEL-I-066`, debug build
- **Artifact:** not applicable (no production build run in the worktree)
- **Approved preview:** `docs/superpowers/specs/2026-12-11-shell-controls-preview/index.html`, section 3, column `Nuevo`

## Procedure

```sh
cd celestina
cargo test -p celestina --locked --lib -j 3
cargo clippy --workspace --all-targets --locked -j 3 -- -D warnings
cargo fmt --all -- --check
cd .. && bash scripts/check-architecture-contract.sh
```

## Result

- **Exit:** 0 for every command above.
- **Observed:**
  - `celestina` lib: 3662 tests pass. Clippy and `fmt --check` are clean. The architecture contract passes.
  - Text buttons of the steps, clipboard, notifications, place and clock pages, the banners and the polkit card are `celestina_app::controls::button`: 32 px (`control::CAPSULE_BUTTON_HEIGHT`) at text scales 1.0 and 1.3. Kinds: Connect, Pair and Authenticate are `Main`; Cancel and "No" are `Cancel`; Forget, Remove place and a banner's dangerous action are `Destructive`; the rest are `Normal`.
  - Back, rescan and eject are `icon_button`: 32 px circles whose plate shows only under the pointer. An ejecting drive shows a disabled eject and its spinner.
  - Every event key and `Action` is unchanged (`every_button_keeps_its_key_and_its_action`).
  - Polkit: only the two buttons' drawing changed, plus a `ControlSurface` in the surface so they can glide and a focus ring radius that follows the capsule. The key path, the secret's wipe, `SecretField` and the field are untouched. An Authenticate with nothing typed still looks off, takes the click and the focus, and sends nothing.
  - Final review (Fable 5.2, high, round 1): five defects fixed (the steps built at rest, so no hover; the banner stopped asking for frames one frame early; the network label jumped 8 px during a scan; banner buttons became tab stops that did nothing; the focus ring was clipped in two button rows) and one minor (the eject plate stayed pressed after a long press). No second round: each fix is local.

## Visible differences from the preview (section 3, column `Nuevo`)

| Difference | Cause |
|---|---|
| A banner never has a `Main` button | `ActionStyle` has only Neutral and Danger; no notice asks for an accent action |
| The Tab order skips a dim Connect, Pair or Send | an inert button takes no focus |
| Rescan without an action is dimmed | the suite's icon button has a disabled state |
| Section labels with a control or a scan word are 36 px high | the circle is 32 px plus the padding below |
| The title row's "More" and "Close", the page sheet's back, the session menu and the keyring prompt keep the 28 px button | outside the unit's list; they stay for the author to decide |

## Limits

- No nest capture was taken: the nest kit needs a fake UDisks drive, a Wi-Fi row to click and a notification with actions, none of which `fake_system_bus` offers. Nothing was seen on screen: hover, press, the focus ring and text scale 1.3 are covered by `Tree` tests without GL only.
- The frame loops of the banner, the polkit card and the storage sheet are covered by `Tree` tests, not by a run.
- The author validates on screen (`VAL-CEL-I-066`).

## Follow-up

`button_filled`, `BUTTON_H`, `back_control`, `steps::view` and the cfg(test) `polkit::view::card_surface` remain for the sites above. A later unit moves them and removes these.

## Landing

- **Base revision:** `4a343bd9f8d0425f755dd297921b2415e47b0f04`
- **Tier:** critical (sensitive path celestina/src/polkit/state.rs)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:6e41aaea3663f3d78a002c996d86298c47abeb0b77990594e626584918353e86, verification_fingerprint sha256:4a845ec1efa117fce123c508dc41421319a1e307a50fba5ca7abe7a49a2f518a
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
