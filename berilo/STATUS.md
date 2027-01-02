# Berilo status

- **Updated:** 2027-01-02
- **Implementation:** `BER-1` (plan chunks 1–22) on branch `unit/suite/BER-1`;
  evidence [2026-12-20-ber-1.md](../docs/evidence/2026-12-20-ber-1.md).
- **Author validation:** none yet; nobody has run Berilo. Rows `VAL-BER-1-*` in
  [VALIDATION.md](VALIDATION.md).
- **Known gaps:** the evidence's Limits: file upload and HTTP auth, DevTools,
  `mlock`, package storage and link install, split view
  control, fullscreen notice.

## Current checkout truth

- Packages `berilo` (library and binary), `berilo-engine` (system CEF,
  off-screen), `berilo-pinentry` and the pure crate `berilo-core`.
- Profiles (BER-5): the picker lists every saved profile, switches the window to one, opens one
  in a second window of the same process, and creates, edits and deletes them. Packages
  `berilo-tabs`, `berilo-profiles`, `berilo-page`, `berilo-vault-io` and `berilo-guard` hold the tab lifecycle,
  the profile registry, the shield and clipboard helpers, and the vault calls (crate size cap).
- Command line: `[URL...]`, `--perfil ID` (`[a-z0-9-]`, up to 32),
  `--ventana-nueva`, `--exit-after`, `--metrics`.
- The vault needs the suite's `rbw` under `/usr/lib/berilo/` and
  `berilo-pinentry` under `/usr/bin/`.
- A blank tab shows Berilo's home page (search and most visited sites);
  the home button and Alt+Home take the active tab there (BER-6). Ajustes can
  turn its sites off per profile; notices sit at the lower right and close on
  a press (BER-7).
- A page can take the screen, shows its hovered link and tooltips, drags inside itself and takes
  dropped files; dark mode can dim a page; a link or a selection opens in a glance (BER-15).
  `berilo-copy` holds the product copy and `berilo-web` those states and views. In the icon column a
  top bar holds navigation, address, downloads, settings and the space selector. Not seen on screen.
- The shield menu offers following the setting beside the dark choices, and Ajustes lists every site
  with a choice of its own (BER-16). Not seen on screen.
- The icon column's frame has a thickness setting (48, 56 or 64 px), one hover size per thickness,
  corners concentric with the window, a separator before each block and an order of bar and column
  the person edits (BER-17). Not seen on screen.
- The key button opens the vault menu (BER-19): every item type, detail, create and edit,
  generator, trash, site icons and a one-time code fill. The vault page of the settings creates an own password
  (with a setting to ask the master password at each start). It needs the suite's `rbw` with
  patches `0003` and `0004`, and `berilo-pinentry` updated in `/usr/bin/` by hand. Not seen on
  screen, not run against Bitwarden's cloud. Also: the reload button turns while a page loads and
  the icon column's separators are plain lines.
- BER-22: the accounts of a site list under the focused field; Glance sits over the blurred page;
  Ctrl+K opens a finder; a resting pointer shows a tab's picture; `+` and `−` size the open image
  viewer. `berilo-ui` is a package of its own. Not seen on screen.
- BER-24: the vault menu scrolls and has the compositor's glass on a surface of its own; user name
  generator; a chosen account fills at once; a card offers to save a new account. Needs the niri fork's
  plates in popups. Not seen on screen, not run against a real site or vault.
- BER-29: the image viewer opens at no more than a picture's own size and then looks for a sharper
  original (page names, linked page, Image Max URL in a view with no network), with two switches and a
  memory per site (threat model 6.5). Not seen on screen, not run against a real site.
- Video keys (speed, skip), pin/copy/save and video and GIF in the image zoom, and a page's
  images downloaded together (BER-30; `berilo-gallery`, threat model 6.6). Not seen on screen.
- Cookie notices are rejected, never accepted, with the result read from storage; reading mode;
  SponsorBlock (off from the factory); right-button mouse gestures; full-page capture opened in
  Selenita. The page work runs in Berilo's isolated world without `Runtime.enable` (BER-31; threat
  model 6.7 to 6.11). Not seen on screen, not run against a real site.
- The `>` and `<` gestures go to the page's next and previous page; `Ctrl+Alt+I` pauses the image
  zoom, and a small picture waits behind a spinner for its larger one (BER-36; threat model 6.17). Not
  seen on screen, not run against a real site.
- A `v` gesture presses the page's "load more". With several paginators or "load more" buttons, Berilo
  numbers them on the page, asks once and remembers the answer per site and kind of page; the page menu and a
  settings row forget it (BER-38; threat model 6.17). Not seen on screen, not run against a real site.
- Menu rows send a page's, a link's or an image to a connected phone through Magnetita (BER-32;
  `berilo-phone`, threat model 6.12). Not seen on screen, not run against a phone.
- A site's own button floats its video in a layer over everything (BER-32; `web/src/float.rs`, threat
  model 6.13). Berilo's own button and page menu row do it for a video that plays, through a script in the
  isolated world (`src/window/float_offer.rs`, `world/script/float.js`); a video of another site's frame fills its
  tab's view there, without playback controls. The CEF harness covers both requests. Not seen on screen, not run
  against a real site.
- Pages are translated on this machine (BER-32; `berilo-translate`, threat model 6.14 to 6.16): a button offers it
  or a rule does it alone, the models are fetched after a yes and run in a confined view
  (`engine/src/cef/translator.rs`), and a script in the isolated world reads the text and puts the translation in
  its place. Inner frames stay as they were. `it_translates_a_fixture` of the CEF harness needs
  `BERILO_TEST_MODELS`, a folder of models as Berilo keeps them, and skips itself without it. Not seen on screen,
  not run against a real site.
- Importing again adds only what the profile lacks: pins and tabs by address, spaces and bookmark folders
  by name (BER-33). Not seen on screen.
- Every choice lives in `ajustes.toml` (BER-11): `berilo-settings` holds the
  registry and the file, `berilo-settings-ui` draws the page from it, and each
  consumer reads its values there. The eight cases no setting reaches are in
  section 11 of the threat model.
- `python3 scripts/session-checks.py berilo` runs the CEF and vault security
  harnesses (`berilo/scripts/security-harness.sh`).
