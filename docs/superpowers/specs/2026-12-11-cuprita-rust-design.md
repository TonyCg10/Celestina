# Cuprita in Rust: design

Status: approved by the author on 2026-12-11. Size: a project (several units, several sessions).
Inputs: the base's [ADR 0015](../../decisions/0015-app-windows-on-the-shell-toolkit.md), its
[design](2026-12-06-app-base-design.md) and [plan](../plans/2026-12-06-app-base-plan.md) (revision 1); the
preview the author approved on 2026-12-10 ([record](../../evidence/2026-12-10-cuprita-preview.md); its page
and sources live outside the repository, and its screenshots sit in
[the evidence folder](../../evidence/2026-12-10-cuprita-preview/)); the Qt Cuprita as it stands (1.1.0).

## 1. Intent

Cuprita is the suite's settings and personalization application: Red, Bluetooth and Audio today, plus an
Appearance section that now also chooses the wallpaper. This work writes it again in Rust on the shell's
toolkit (`celestina-app`), so the first application leaves Qt and proves the base. The author wants the Rust
build to replace the Qt build, and the Qt build to stay until the Rust one passes the author's validation.

## 2. Goals, non-goals, anti-goals

Goals

- The scope the author approved on 2026-12-10: Red, Bluetooth and Audio as they work today, and an
  Appearance section with the wallpaper (folder, an image per output, fit), the tint of the interface from the
  wallpaper, text size and reduced motion. Navigation must take more sections later.
- The look of the approved preview, the reference for every unit's review.
- Every behaviour the Qt Cuprita has and its validation rows (`VAL-C` to `VAL-F`) check: join and forget a
  network, pair and unpair, switch output and mute an application, change the appearance and watch every window
  follow, keyboard use, single instance, `CUPRITA_FAKE=1`.
- One owner for each rule: the domain stays in `cuprita-core` and `celestina-settings`; what the shell and
  Cuprita both read or write moves to one shared owner and is not copied.

Non-goals

- New domain features beyond Appearance's wallpaper. No light scheme, no per-application tint.
- A file picker (unit `DIALOG` of the base); the wallpaper folder is a typed path until then.
- Accessibility through AT-SPI (unit `A11Y`).
- Any change to tokens or the shell's look: tokens are the identity program's, and this work asks them for any it
  lacks.

Anti-goals (a failure even if it technically works)

- The author's Cuprita of every day broken while the Rust one is validated.
- A second copy of the wallpaper configuration's schema, of the image decoding, or of the activation hand-off.
- A visible difference from the approved preview that nobody decided.

## 3. Constraints

- The base's constraints (ADR 0015, plan "Global Constraints"): no new `unsafe`, no production `unwrap`,
  `expect` or `panic!`, one loop with workers, `cargo` with 3 jobs, nested niri only.
- Product copy is Spanish, in one file whose head says `language-contract: product-copy`; the rest is English.
- ADR 0015 point 5: the Qt build stays installed, and is what the desktop entry starts, until the Rust build
  passes the application's validation rows.
- The shell finds `cuprita` on `PATH` and starts it (`celestina/src/connectivity/editor.rs`); the desktop entry
  and the single-instance name `org.celestina.Cuprita` are the Qt build's until the switch.
- A unit that changes anything visible has the approved preview as its reference and puts its screenshots beside
  it in the evidence.

## 4. Approaches considered

How the author validates the Rust build before it replaces the Qt one (the author chose A on 2026-12-11).

- **A. Validate first, replace after (chosen).** The Rust package is built beside the Qt one and not installed.
  The author starts it by its path with the Qt Cuprita closed (a second `cuprita` would only wake the running
  one), and runs the validation rows. When they pass, one unit makes the installed `cuprita` and its desktop
  entry the Rust build, and a later one removes the Qt code. Cost: the integration with the shell (the `PATH`
  lookup, the desktop entry, niri's rules for `org.celestina.*`) is first exercised at the switch; a smoke phase
  that starts the Rust build as the shell does covers it before.
- **B. Replace first, validate on the installed app.** Rejected: it breaks ADR 0015 point 5 and the author's
  daily Cuprita is the unvalidated one.
- **C. Rewrite in place, no coexistence.** Rejected by the same point.

Where the Rust code lives while both exist (my call, the author may change it): a second Cargo package in the
project folder, `cuprita/rust/`, with its own lockfile, depending on `celestina-app` by path. It builds a binary
called `cuprita-rust`. At the switch unit its files move to the project root over the Qt files and the binary is
renamed `cuprita`. The ADR's rule that an application's state and views live in its `src/` holds after the move.

## 5. The design

### 5.1 The application

One window of the base's `App` contract. The structure the preview shows, which belongs to Cuprita and not to the
base (one consumer): a side list of sections (208 px; a rail of icons under 720 px of width), a top bar with the
section's name and a status line, and a content column of at most 720 px, centred. It is built from the base's
`row`, `card`, `scroll_area`, `select`, `segmented`, switches, `slider`, menu, modal and notice. The tokens it
needs are in the identity program's unit T (landed as IDN-9).

State is one `App` value with a model per section and an enum of the messages the workers send. Workers (one
thread each for network, Bluetooth, audio, the appearance file and the wallpaper) keep the domain crates'
blocking calls off the loop and send messages through `celestina_app::Sender`. `CUPRITA_FAKE=1` keeps selecting
the scripted backends of `cuprita-core`.

### 5.2 Sections

- **Audio**: output and input device selectors, volume sliders with the mute glyph and the 100 % mark, the
  applications' streams with their own mute. The simplest section; it comes first and shakes out the controls.
- **Bluetooth**: the adapter switch, paired and nearby devices, connect and disconnect, a menu per device, and
  Cuprita as the pairing agent: the agent's requests (confirm a code, enter a PIN) arrive from the bus worker and
  open the modal dialog.
- **Red**: Wi-Fi, saved networks, VPNs, the connection list, scanning, the Wi-Fi password dialog on a
  `SecretInput`, errors in the card and as a notice.
- **Apariencia**: reduced motion (disabled and explained when the environment forces it), the four text sizes,
  the wallpaper tint, and the wallpaper: the folder by typed path, a thumbnail grid with an image per output
  (the preview's two-output board), and the fit. States the preview shows: loading, empty folder, unreadable
  image.

### 5.3 What has to exist outside the application, each with one owner

1. **`shell.json`'s wallpaper section.** The typed owner already exists, in the shell's domain crate
   (`celestina-rs/crates/celestina-shell/src/settings.rs`: `WallpaperSettings`, its caps `MAX_FOLDER_BYTES`,
   `MAX_OUTPUTS`, `MAX_NAME_BYTES`, `plain_name`, and `Store::stage`, which writes). Unit SET is a **move, not new
   code**: the file's schema and its `Store` go to `celestina-settings` (which must not depend on the shell; the
   shell depends on it), with the same semantics and the shell's tests moving with them. Cuprita becomes a second
   writer, so the write re-reads the file under an advisory lock (`flock` on a sibling lock file) just before the
   atomic rename and changes only its own keys; the shell takes the same lock. Last write wins per key. (My call.)
2. **Images in an application window.** A thumbnail control in `celestina-app` fed by a decode worker. The
   shell already decodes wallpapers and makes thumbnails (`celestina/src/wallpaper/decode.rs`, `thumbnail.rs`,
   the `image` crate with png, jpeg and webp): that code is shared, not rewritten. Where the shared part lives
   (`celestina-paint`, a new small crate, or the shell's module opened up) is for the plan's first task to settle
   with evidence.
3. **The hand-off.** `celestina_core::activation` already gives the single instance. The Rust application uses
   it unchanged. Raising a running Cuprita from the launcher needs an activation token the hand-off does not
   carry; the Qt Cuprita has the same limit. Not in this work: a window that never held the keyboard is only
   marked urgent by niri, as the base's evidence recorded. Recorded as a follow-up for the launcher.

4. **Outputs for the per-output image.** Cuprita reads the output names from niri's IPC through a small reader in
   `celestina-settings`' neighbour domain code if the shell has one already; the first task of R5 looks, and if
   none exists asks for one rather than copying it. `CUPRITA_FAKE=1` gets a fake wallpaper folder of fixture
   images and two fake outputs. (My call.)

### 5.4 Delivery

Units, in order, with what each waits for. `CEL`-prefixed ones are the shell's workspace rows; `cuprita`-prefixed
ones are the project's own.

| Unit | Delivers | Waits for |
|---|---|---|
| D | This design and its plan in the repository | the author's approval |
| SET | the shared wallpaper section in `celestina-settings`; the shell reads through it | D |
| IMG | the thumbnail control and the shared decoding | D |
| R1 | the package `cuprita/rust/`, the window, side list, top bar, column, appearance following, hand-off, `CUPRITA_FAKE`, a smoke phase that starts it as the shell does | D |
| R2 | Audio | R1 |
| R3 | Bluetooth and the pairing agent | R2 |
| R4 | Red and the Wi-Fi password dialog | R3 |
| R5 | Apariencia | R1, SET, IMG |
| V | validation rows for the Rust build, run by the author on its path | R2 to R5 |
| S | the switch: installed `cuprita`, desktop entry, `PATH` lookup, Qt code kept, uninstalled | V passed |
| Q | removal of the Qt code and of the QML only Cuprita uses | S validated |

SET, IMG and R1 can run at the same time (different files; R5 waits for the first two). R2 to R4 are sequential
because each leaves a shared control or a pattern the next uses.

### 5.5 Validation

A failed row blocks the switch S for the whole application (not per section): one `cuprita`, one entry. The
author may revise this. `VAL-C` to `VAL-F` are rewritten for the Rust build and gain a row for the wallpaper (a folder, an image per
output, the shell following it live) and one for the single instance by path. The author runs them in the real
session; this work's evidence covers what a nested niri and the fake backends can show.

Layout guards (my call, first task of R1 proves it): `cuprita/rust/` is its own workspace root with its own
lockfile. If the architecture guards or the landing tiers reject a second package in a project folder, the first
task adjusts the guards or proposes another layout to the author before going on. Units SET, R1 (smoke phase) and
S touch `celestina/scripts/` or the install, so they land in the critical tier; the author runs every landing and
S needs his own go-ahead. Ledger rows are created by each unit's session in the registers named at the top of the
plan. IMG keeps the shell's behaviour and tests identical; the shell's existing tests are its safety net.

## 6. Left to the builder

The names of modules and messages; how the section models are shaped; the exact Cargo manifest of
`cuprita/rust/` (dependency comments, lints, the path dependency on the `celestina` workspace and what it does to
the lockfile and the architecture guards); where the shared decoding lives; the smoke phase's script.

## 7. Open points, mine, for the author to confirm or change

- A half-typed Wi-Fi password is wiped when the keyboard leaves the window, as the base's secret field does.
- The first version has no disabled-state text field except where the preview draws one.
- The activation token is a follow-up, not part of this work.

## 8. The base's open items (the author, 2026-12-11)

The author accepted a recommendation for each of the seven items A1 left open, and for one more:

- The role for `compositor_glass_fallback` is closed: A2 added it.
- Cuprita registers only shortcuts with Ctrl or Alt, because a shortcut fires before a focused text field sees the key.
- The appearance file is read with `load_stored`, so a malformed file reads as the defaults. A save then replaces it with the defaults plus the changed value; the evidence of R5 records that risk.
- Copy, cut and paste match Latin keysyms only. The Wi-Fi dialog is tested with a real input method (R4).
- The scroll bar keeps its thin resting width in the first version; the author looks at it in R1.
- A wheel glide that starts two frames late is not fixed unless the author notices it.
- Cuprita's opening window size is a constant beside its code, listed as a token candidate.
- R2 checks with the keyboard that a focus ring at the viewport's edge is not clipped.

Point 2 of section 7 is stale: A3 gave `text_field` its disabled state. The plan's units and steps for these decisions are in the plan's section "Decisions on the base's open items".
